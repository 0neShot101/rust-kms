use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use tokio::net::TcpListener;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio::task::JoinSet;

use crate::admission::{Admission, Admissions};
use crate::error::Result;
use crate::listener;
use crate::service::KmsService;
use crate::session::Session;

/// Keeps a persistent accept failure, such as too many open files, from spinning.
const ACCEPT_RETRY_DELAY: Duration = Duration::from_millis(100);

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub max_connections: usize,
    /// Counts an IPv6 /64 network as one address.
    pub max_per_address: usize,
    pub idle_timeout: Duration,
}

pub struct Server {
    listeners: Vec<TcpListener>,
    service: Arc<KmsService>,
    limits: Limits,
}

impl Server {
    /// Binds every address. Must be called from within a Tokio runtime.
    ///
    /// # Errors
    ///
    /// Fails when any address cannot be bound.
    pub fn bind(
        addresses: &[SocketAddr],
        service: Arc<KmsService>,
        limits: Limits,
    ) -> Result<Self> {
        let listeners = addresses
            .iter()
            .map(|address| listener::bind(*address))
            .collect::<Result<_>>()?;

        Ok(Self {
            listeners,
            service,
            limits,
        })
    }

    /// The addresses actually bound, with any requested port 0 resolved.
    ///
    /// # Errors
    ///
    /// Fails when the operating system cannot report a socket address.
    pub fn local_addresses(&self) -> Result<Vec<SocketAddr>> {
        self.listeners
            .iter()
            .map(|listener| Ok(listener.local_addr()?))
            .collect()
    }

    /// Serves clients until `shutdown` completes, then drops open connections.
    ///
    /// # Errors
    ///
    /// Fails when a listener's address cannot be read or its task panics.
    pub async fn run(self, shutdown: impl Future<Output = ()>) -> Result<()> {
        let permits = Arc::new(Semaphore::new(self.limits.max_connections));
        let admissions = Admissions::new(self.limits.max_per_address);
        let mut acceptors = JoinSet::new();

        for listener in self.listeners {
            let acceptor = Acceptor {
                port: listener.local_addr()?.port(),
                listener,
                service: Arc::clone(&self.service),
                permits: Arc::clone(&permits),
                admissions: Arc::clone(&admissions),
                idle_timeout: self.limits.idle_timeout,
            };
            acceptors.spawn(acceptor.run());
        }

        tokio::select! {
            () = shutdown => Ok(()),
            Some(Err(error)) = acceptors.join_next() => Err(crate::Error::Worker(error)),
        }
    }
}

struct Acceptor {
    listener: TcpListener,
    port: u16,
    service: Arc<KmsService>,
    permits: Arc<Semaphore>,
    admissions: Arc<Admissions>,
    idle_timeout: Duration,
}

impl Acceptor {
    async fn run(self) {
        let mut sessions = JoinSet::new();

        // The semaphore is never closed, so this loop ends only by cancellation.
        while let Ok(permit) = Arc::clone(&self.permits).acquire_owned().await {
            while sessions.try_join_next().is_some() {}

            let (stream, peer) = match self.listener.accept().await {
                Ok(connection) => connection,
                Err(error) => {
                    log::warn!("cannot accept a connection: {error}");
                    tokio::time::sleep(ACCEPT_RETRY_DELAY).await;
                    continue;
                }
            };

            let Some(admission) = self.admissions.admit(peer.ip()) else {
                log::warn!("{peer} refused: too many connections from its address");
                continue;
            };

            let session = Session {
                stream,
                peer,
                port: self.port,
                service: Arc::clone(&self.service),
                idle_timeout: self.idle_timeout,
            };
            sessions.spawn(supervise(session, permit, admission));
        }
    }
}

async fn supervise(session: Session, permit: OwnedSemaphorePermit, admission: Admission) {
    let peer = session.peer;
    log::debug!("{peer} connected");

    match session.run().await {
        Ok(()) => log::debug!("{peer} disconnected"),
        Err(error) => log::warn!("{peer} dropped: {error}"),
    }

    drop(admission);
    drop(permit);
}
