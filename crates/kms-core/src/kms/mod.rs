//! KMS activation messages, from plain structures to sealed payloads.

mod request;
mod response;

use uuid::Uuid;

use crate::crypto::{Block, Cipher};
use crate::error::{Error, Result};

pub use request::{build_request, parse_request};
pub use response::{BuiltResponse, build_response, parse_response};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KmsVersion {
    V4,
    V5,
    V6,
}

impl KmsVersion {
    pub fn from_major(major: u16) -> Result<Self> {
        match major {
            4 => Ok(Self::V4),
            5 => Ok(Self::V5),
            6 => Ok(Self::V6),
            other => Err(Error::UnsupportedVersion(other)),
        }
    }

    pub const fn major(self) -> u16 {
        match self {
            Self::V4 => 4,
            Self::V5 => 5,
            Self::V6 => 6,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KmsRequest {
    pub version: KmsVersion,
    pub version_minor: u16,
    pub is_client_vm: u32,
    pub license_status: u32,
    pub grace_time: u32,
    pub application_id: Uuid,
    pub sku_id: Uuid,
    pub kms_counted_id: Uuid,
    pub client_machine_id: Uuid,
    pub required_client_count: u32,
    pub request_time: u64,
    pub previous_client_machine_id: Uuid,
    pub machine_name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KmsResponse {
    pub epid: String,
    pub client_machine_id: Uuid,
    pub response_time: u64,
    pub current_client_count: u32,
    pub activation_interval_minutes: u32,
    pub renewal_interval_minutes: u32,
    /// Hardware ID of the host, which only v6 responses carry.
    pub hwid: Option<[u8; 8]>,
}

#[derive(Clone, Debug)]
pub struct KmsConfig {
    pub hwid: [u8; 8],
    pub client_count: Option<u32>,
    pub activation_interval_minutes: u32,
    pub renewal_interval_minutes: u32,
}

/// A request plus the salt that ties its response to it.
///
/// The server gets one from [`parse_request`] and the client from
/// [`build_request`], so both ends check responses against the same facts.
#[derive(Clone, Debug)]
pub struct Call {
    request: KmsRequest,
    /// Unused by v4, which sends its messages unencrypted.
    salt: Block,
}

impl Call {
    pub fn request(&self) -> &KmsRequest {
        &self.request
    }
}

/// Encrypts `body` and prefixes it with the version and salt it needs.
fn seal(cipher: &Cipher, request: &KmsRequest, salt: Block, body: Vec<u8>) -> Vec<u8> {
    let mut message = Vec::new();
    message.extend_from_slice(&request.version_minor.to_le_bytes());
    message.extend_from_slice(&request.version.major().to_le_bytes());
    message.extend_from_slice(&salt);
    message.extend_from_slice(&cipher.encrypt(salt, body));
    message
}

/// Zero bytes that follow a message: four, plus alignment to four.
fn padding(length: usize) -> usize {
    4 + length.wrapping_neg() % 4
}
