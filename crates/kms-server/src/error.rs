use std::io;

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("cannot listen on {address}: {source}")]
    Bind { address: String, source: io::Error },
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),
    #[error("protocol error: {0}")]
    Protocol(#[from] kms_core::Error),
    #[error(transparent)]
    Store(#[from] kms_store::Error),
    #[error("the stored hardware ID {0:?} is not 16 hex digits")]
    StoredHwid(String),
    #[error("worker failed: {0}")]
    Worker(#[from] tokio::task::JoinError),
    #[error("connection timed out")]
    Timeout,
    #[error("RPC PDU of {0} bytes is too large")]
    Oversized(u16),
    #[error("unexpected RPC packet type {0}")]
    UnexpectedPacket(u8),
    #[error("unknown RPC operation {0}")]
    UnexpectedOperation(u16),
}
