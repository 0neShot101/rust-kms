use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use kms_core::KmsVersion;
use kms_core::rpc::{self, Header, Request};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use crate::error::{Error, Result};
use crate::service::KmsService;

/// Far above any KMS request (about 300 bytes), far below what a peer could claim.
const MAX_PDU_SIZE: u16 = 4096;

/// Windows Server 2008 R2 rejects v4 answers that arrive immediately.
const V4_DELAY: Duration = Duration::from_secs(1);

pub(crate) struct Session {
    pub(crate) stream: TcpStream,
    pub(crate) peer: SocketAddr,
    pub(crate) port: u16,
    pub(crate) service: Arc<KmsService>,
    pub(crate) idle_timeout: Duration,
}

impl Session {
    /// Serves RPC calls until the client disconnects.
    pub(crate) async fn run(mut self) -> Result<()> {
        let mut is_bound = false;

        while let Some((kind, pdu)) = within(self.idle_timeout, read_pdu(&mut self.stream)).await? {
            let reply = match kind {
                rpc::BIND => {
                    let reply = rpc::answer_bind(&pdu, self.port)?;
                    is_bound = reply.is_accepted;
                    reply.bytes
                }
                rpc::REQUEST if is_bound => self.activate(pdu).await?,
                other => return Err(Error::UnexpectedPacket(other)),
            };

            let write = async { Ok(self.stream.write_all(&reply).await?) };
            within(self.idle_timeout, write).await?;
        }

        Ok(())
    }

    async fn activate(&self, pdu: Vec<u8>) -> Result<Vec<u8>> {
        let service = Arc::clone(&self.service);
        let address = self.peer.ip().to_canonical();

        let worker = tokio::task::spawn_blocking(move || {
            let request = Request::parse(&pdu)?;
            if request.operation != 0 {
                return Err(Error::UnexpectedOperation(request.operation));
            }

            let answer = service.answer(request.payload, address)?;
            Ok((request.respond(&answer.bytes)?, answer.version))
        });
        let (reply, version) = worker.await??;

        if version == KmsVersion::V4 {
            tokio::time::sleep(V4_DELAY).await;
        }

        Ok(reply)
    }
}

async fn within<T>(limit: Duration, work: impl Future<Output = Result<T>>) -> Result<T> {
    tokio::time::timeout(limit, work)
        .await
        .map_err(|_| Error::Timeout)?
}

/// Reads one whole PDU, or `None` when the client closed the connection cleanly.
async fn read_pdu(stream: &mut TcpStream) -> Result<Option<(u8, Vec<u8>)>> {
    let mut pdu = vec![0; rpc::HEADER_SIZE];
    if stream.read(&mut pdu[..1]).await? == 0 {
        return Ok(None);
    }
    stream.read_exact(&mut pdu[1..]).await?;

    let header = Header::parse(&pdu)?;
    if header.length > MAX_PDU_SIZE {
        return Err(Error::Oversized(header.length));
    }

    pdu.resize(usize::from(header.length), 0);
    stream.read_exact(&mut pdu[rpc::HEADER_SIZE..]).await?;

    Ok(Some((header.kind, pdu)))
}
