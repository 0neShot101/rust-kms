use std::io;
use std::net::{Ipv4Addr, SocketAddr};

use socket2::{Domain, Protocol, Socket, Type};
use tokio::net::TcpListener;

use crate::error::{Error, Result};

const BACKLOG: i32 = 128;

/// Listens on `address`, falling back to IPv4 when `::` is unavailable.
pub(crate) fn bind(address: SocketAddr) -> Result<TcpListener> {
    let result = match open(address) {
        Err(error) if is_ipv6_missing(address, &error) => {
            log::warn!("IPv6 is unavailable ({error}), listening on IPv4 only");
            open(SocketAddr::from((Ipv4Addr::UNSPECIFIED, address.port())))
        }
        other => other,
    };

    result.map_err(|source| Error::Bind {
        address: address.to_string(),
        source,
    })
}

fn is_ipv6_missing(address: SocketAddr, error: &io::Error) -> bool {
    let is_wildcard = address.is_ipv6() && address.ip().is_unspecified();
    let is_conflict = matches!(
        error.kind(),
        io::ErrorKind::AddrInUse | io::ErrorKind::PermissionDenied
    );

    is_wildcard && !is_conflict
}

fn open(address: SocketAddr) -> io::Result<TcpListener> {
    let socket = Socket::new(
        Domain::for_address(address),
        Type::STREAM,
        Some(Protocol::TCP),
    )?;

    // Windows defaults to IPv6-only sockets, which would shut out IPv4 clients.
    if address.is_ipv6() && address.ip().is_unspecified() {
        socket.set_only_v6(false)?;
    }

    // On Windows this option would let another process take over the port.
    #[cfg(unix)]
    socket.set_reuse_address(true)?;

    socket.set_nonblocking(true)?;
    socket.bind(&address.into())?;
    socket.listen(BACKLOG)?;

    TcpListener::from_std(socket.into())
}
