//! Async TCP server that answers KMS v4, v5 and v6 activation requests.

mod admission;
pub mod cli;
mod error;
mod identity;
mod listener;
pub mod logging;
mod server;
mod service;
mod session;

pub use error::{Error, Result};
pub use server::{Limits, Server};
pub use service::{HostOptions, KmsService};
