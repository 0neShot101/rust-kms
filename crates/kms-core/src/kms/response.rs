use crate::crypto::{
    self, Block, Cipher, constant_time_eq, hmac_tag, mac_key, sha256, v4_hash, xor,
};
use crate::error::{Error, Result};
use crate::wire::{Reader, decode_text, encode_text, length_field};

use super::{Call, KmsConfig, KmsRequest, KmsResponse, KmsVersion, padding, seal};

/// Constant between the two length fields, stored big-endian.
const ENVELOPE_MARKER: [u8; 4] = [0, 0, 2, 0];

const TAG_SIZE: usize = 16;

#[derive(Clone, Debug)]
pub struct BuiltResponse {
    pub bytes: Vec<u8>,
    pub response: KmsResponse,
}

/// Answers `call` as the host named by `epid`.
///
/// # Errors
///
/// Fails when the ePID does not fit its field.
pub fn build_response(call: &Call, config: &KmsConfig, epid: String) -> Result<BuiltResponse> {
    let request = &call.request;
    let response = KmsResponse {
        epid,
        client_machine_id: request.client_machine_id,
        response_time: request.request_time,
        current_client_count: calculate_client_count(
            request.required_client_count,
            config.client_count,
        ),
        activation_interval_minutes: config.activation_interval_minutes,
        renewal_interval_minutes: config.renewal_interval_minutes,
        hwid: (request.version == KmsVersion::V6).then_some(config.hwid),
    };

    let body = encode(request, &response)?;
    let message = match request.version {
        KmsVersion::V4 => seal_v4(body),
        KmsVersion::V5 => seal_v5(call, body),
        KmsVersion::V6 => seal_v6(call, body, config.hwid),
    };

    Ok(BuiltResponse {
        bytes: envelope(&message),
        response,
    })
}

/// Parses a response and proves that it answers `call`.
///
/// # Errors
///
/// Fails on malformed responses and on any that do not authenticate.
pub fn parse_response(payload: &[u8], call: &Call) -> Result<KmsResponse> {
    let mut reader = Reader::new("KMS response", payload);
    let length = reader.u32()?;
    let marker = reader.array()?;
    let repeated = reader.u32()?;
    if length != repeated || marker != ENVELOPE_MARKER {
        return Err(Error::InvalidValue {
            field: "KMS response envelope",
            detail: format!("lengths {length} and {repeated}, marker {marker:02x?}"),
        });
    }

    let message = reader.bytes(length as usize)?;
    let response = match call.request.version {
        KmsVersion::V4 => open_v4(message, call)?,
        KmsVersion::V5 => open_v5(message, call)?,
        KmsVersion::V6 => open_v6(message, call)?,
    };

    let is_answer = response.client_machine_id == call.request.client_machine_id
        && response.response_time == call.request.request_time;
    if !is_answer {
        return Err(Error::Authentication);
    }

    Ok(response)
}

/// Keeps the reported count between what the product needs and twice that.
fn calculate_client_count(required: u32, configured: Option<u32>) -> u32 {
    let ceiling = required.saturating_mul(2);

    match configured {
        Some(count) if count < required => required.saturating_add(1),
        Some(count) => count.min(ceiling),
        None => ceiling,
    }
}

fn seal_v4(mut body: Vec<u8>) -> Vec<u8> {
    let hash = v4_hash(&body);
    body.extend_from_slice(&hash);
    body
}

fn seal_v5(call: &Call, mut body: Vec<u8>) -> Vec<u8> {
    push_proof(&mut body, crypto::V5.decrypt_block(call.salt));

    seal(&crypto::V5, &call.request, call.salt, body)
}

fn seal_v6(call: &Call, mut body: Vec<u8>, hwid: [u8; 8]) -> Vec<u8> {
    let mask = crypto::V6.decrypt_block(call.salt);
    push_proof(&mut body, mask);
    body.extend_from_slice(&hwid);
    body.extend_from_slice(&mask);

    let salt = rand::random();
    let tag = v6_tag(call, salt, &body);
    body.extend_from_slice(&tag);

    seal(&crypto::V6, &call.request, salt, body)
}

/// Proves knowledge of the request: a masked secret, then the secret's hash.
fn push_proof(body: &mut Vec<u8>, mask: Block) {
    let secret: Block = rand::random();
    body.extend_from_slice(&xor(mask, secret));
    body.extend_from_slice(&sha256(&secret));
}

fn check_proof(reader: &mut Reader<'_>, mask: Block) -> Result<()> {
    let secret = xor(mask, reader.array()?);
    let hash: [u8; 32] = reader.array()?;

    ensure_equal(&hash, &sha256(&secret))
}

fn v6_tag(call: &Call, salt: Block, body: &[u8]) -> Block {
    let key = mac_key(call.request.request_time);
    let message = [&crypto::V6.decrypt_block(salt), body].concat();

    hmac_tag(&key, &message)
}

fn open_v4(message: &[u8], call: &Call) -> Result<KmsResponse> {
    let split = message.len().saturating_sub(TAG_SIZE);
    let (body, hash) = message.split_at(split);
    ensure_equal(hash, &v4_hash(body))?;

    let mut reader = Reader::new("KMS v4 response", body);
    let response = decode(&mut reader, &call.request)?;
    reader.finish()?;
    Ok(response)
}

fn open_v5(message: &[u8], call: &Call) -> Result<KmsResponse> {
    let (salt, body) = open(&crypto::V5, message, &call.request)?;
    ensure_equal(&salt, &call.salt)?;

    let mut reader = Reader::new("KMS v5 response", &body);
    let response = decode(&mut reader, &call.request)?;
    check_proof(&mut reader, crypto::V5.decrypt_block(call.salt))?;
    reader.finish()?;
    Ok(response)
}

fn open_v6(message: &[u8], call: &Call) -> Result<KmsResponse> {
    let (salt, body) = open(&crypto::V6, message, &call.request)?;
    let (signed, tag) = body.split_at(body.len().saturating_sub(TAG_SIZE));
    ensure_equal(tag, &v6_tag(call, salt, signed))?;

    let mask = crypto::V6.decrypt_block(call.salt);
    let mut reader = Reader::new("KMS v6 response", signed);
    let response = decode(&mut reader, &call.request)?;
    check_proof(&mut reader, mask)?;
    let hwid = reader.array()?;
    ensure_equal(&reader.array::<16>()?, &mask)?;
    reader.finish()?;

    Ok(KmsResponse {
        hwid: Some(hwid),
        ..response
    })
}

fn open(cipher: &Cipher, message: &[u8], request: &KmsRequest) -> Result<(Block, Vec<u8>)> {
    let mut reader = Reader::new("KMS sealed response", message);
    check_version(&mut reader, request)?;
    let salt = reader.array()?;
    let body = cipher.decrypt(salt, reader.rest())?;

    Ok((salt, body))
}

fn check_version(reader: &mut Reader<'_>, request: &KmsRequest) -> Result<()> {
    let minor = reader.u16()?;
    let major = reader.u16()?;
    if (major, minor) == (request.version.major(), request.version_minor) {
        return Ok(());
    }

    Err(Error::InvalidValue {
        field: "KMS response version",
        detail: format!("got {major}.{minor}"),
    })
}

fn envelope(message: &[u8]) -> Vec<u8> {
    let length = length_field(message);

    let mut payload = [&length, &ENVELOPE_MARKER, &length, message].concat();
    payload.resize(payload.len() + padding(message.len()), 0);
    payload
}

fn encode(request: &KmsRequest, response: &KmsResponse) -> Result<Vec<u8>> {
    let epid = encode_text("ePID", &response.epid)?;

    let mut body = Vec::new();
    body.extend_from_slice(&request.version_minor.to_le_bytes());
    body.extend_from_slice(&request.version.major().to_le_bytes());
    body.extend_from_slice(&length_field(&epid));
    body.extend_from_slice(&epid);
    body.extend_from_slice(&response.client_machine_id.to_bytes_le());
    body.extend_from_slice(&response.response_time.to_le_bytes());
    body.extend_from_slice(&response.current_client_count.to_le_bytes());
    body.extend_from_slice(&response.activation_interval_minutes.to_le_bytes());
    body.extend_from_slice(&response.renewal_interval_minutes.to_le_bytes());

    Ok(body)
}

fn decode(reader: &mut Reader<'_>, request: &KmsRequest) -> Result<KmsResponse> {
    check_version(reader, request)?;
    let epid_size = reader.u32()? as usize;

    Ok(KmsResponse {
        epid: decode_text("ePID", reader.bytes(epid_size)?)?,
        client_machine_id: reader.uuid()?,
        response_time: reader.u64()?,
        current_client_count: reader.u32()?,
        activation_interval_minutes: reader.u32()?,
        renewal_interval_minutes: reader.u32()?,
        hwid: None,
    })
}

fn ensure_equal(left: &[u8], right: &[u8]) -> Result<()> {
    if constant_time_eq(left, right) {
        return Ok(());
    }

    Err(Error::Authentication)
}
