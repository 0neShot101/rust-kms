use crate::crypto::{self, Block, Cipher, constant_time_eq, v4_hash};
use crate::error::{Error, Result};
use crate::wire::{Reader, decode_text, encode_text, length_field};

use super::{Call, KmsRequest, KmsVersion, padding, seal};

const BODY_SIZE: usize = 236;
const NAME_SIZE: usize = 128;
const HASH_SIZE: usize = 16;

/// Parses and authenticates a request payload.
///
/// Bytes past the declared length are ignored: some clients pad their requests
/// and some do not.
///
/// # Errors
///
/// Fails on truncated, corrupt or unsupported requests.
pub fn parse_request(payload: &[u8]) -> Result<Call> {
    let mut reader = Reader::new("KMS request", payload);
    let length = reader.u32()?;
    let repeated = reader.u32()?;
    if length != repeated {
        return Err(Error::InvalidValue {
            field: "KMS body length",
            detail: format!("length fields disagree: {length} and {repeated}"),
        });
    }

    let message = reader.bytes(length as usize)?;
    let mut header = Reader::new("KMS request", message);
    let version_minor = header.u16()?;
    let version = KmsVersion::from_major(header.u16()?)?;

    let call = match version {
        KmsVersion::V4 => open_plain(message)?,
        KmsVersion::V5 => open_sealed(&crypto::V5, header)?,
        KmsVersion::V6 => open_sealed(&crypto::V6, header)?,
    };

    let request = &call.request;
    if (request.version, request.version_minor) != (version, version_minor) {
        return Err(Error::InvalidValue {
            field: "KMS version",
            detail: "envelope and request disagree".to_owned(),
        });
    }

    Ok(call)
}

/// Encodes and seals a request, as a KMS client would send it.
///
/// # Errors
///
/// Fails when the machine name does not fit its field.
pub fn build_request(request: KmsRequest) -> Result<(Vec<u8>, Call)> {
    let body = encode(&request)?;

    let salt: Block = rand::random();

    let payload = match request.version {
        KmsVersion::V4 => seal_plain(body),
        KmsVersion::V5 => envelope(&seal(&crypto::V5, &request, salt, body)),
        KmsVersion::V6 => envelope(&seal(&crypto::V6, &request, salt, body)),
    };

    Ok((payload, Call { request, salt }))
}

fn open_plain(message: &[u8]) -> Result<Call> {
    let mut reader = Reader::new("KMS v4 request", message);
    let body = reader.bytes(BODY_SIZE)?;
    let hash: [u8; HASH_SIZE] = reader.array()?;
    reader.finish()?;

    if !constant_time_eq(&hash, &v4_hash(body)) {
        return Err(Error::Authentication);
    }

    Ok(Call {
        request: decode(body)?,
        salt: Block::default(),
    })
}

fn open_sealed(cipher: &Cipher, mut reader: Reader<'_>) -> Result<Call> {
    let salt = reader.array()?;
    let body = cipher.decrypt(salt, reader.rest())?;

    Ok(Call {
        request: decode(&body)?,
        salt,
    })
}

fn seal_plain(mut body: Vec<u8>) -> Vec<u8> {
    let hash = v4_hash(&body);
    body.extend_from_slice(&hash);

    let mut payload = envelope(&body);
    payload.resize(payload.len() + padding(body.len()), 0);
    payload
}

fn envelope(message: &[u8]) -> Vec<u8> {
    let length = length_field(message);

    [&length, &length, message].concat()
}

fn encode(request: &KmsRequest) -> Result<Vec<u8>> {
    let name = encode_text("machine name", &request.machine_name)?;

    let mut body = Vec::with_capacity(BODY_SIZE);
    body.extend_from_slice(&request.version_minor.to_le_bytes());
    body.extend_from_slice(&request.version.major().to_le_bytes());
    body.extend_from_slice(&request.is_client_vm.to_le_bytes());
    body.extend_from_slice(&request.license_status.to_le_bytes());
    body.extend_from_slice(&request.grace_time.to_le_bytes());
    body.extend_from_slice(&request.application_id.to_bytes_le());
    body.extend_from_slice(&request.sku_id.to_bytes_le());
    body.extend_from_slice(&request.kms_counted_id.to_bytes_le());
    body.extend_from_slice(&request.client_machine_id.to_bytes_le());
    body.extend_from_slice(&request.required_client_count.to_le_bytes());
    body.extend_from_slice(&request.request_time.to_le_bytes());
    body.extend_from_slice(&request.previous_client_machine_id.to_bytes_le());
    body.extend_from_slice(&name);
    body.resize(BODY_SIZE, 0);

    Ok(body)
}

fn decode(body: &[u8]) -> Result<KmsRequest> {
    let mut reader = Reader::new("KMS request body", body);

    let version_minor = reader.u16()?;
    let request = KmsRequest {
        version_minor,
        version: KmsVersion::from_major(reader.u16()?)?,
        is_client_vm: reader.u32()?,
        license_status: reader.u32()?,
        grace_time: reader.u32()?,
        application_id: reader.uuid()?,
        sku_id: reader.uuid()?,
        kms_counted_id: reader.uuid()?,
        client_machine_id: reader.uuid()?,
        required_client_count: reader.u32()?,
        request_time: reader.u64()?,
        previous_client_machine_id: reader.uuid()?,
        machine_name: decode_text("machine name", reader.bytes(NAME_SIZE)?)?,
    };
    reader.finish()?;

    Ok(request)
}

#[cfg(test)]
mod tests {
    use rand::{Rng, RngCore};

    use super::*;

    /// Reaches the code behind the encryption, which outside fuzzers cannot.
    #[test]
    fn sealed_garbage_never_panics() {
        let mut random = rand::thread_rng();

        for _ in 0..20_000 {
            let mut body = vec![0; random.gen_range(4..=BODY_SIZE + 32)];
            random.fill_bytes(&mut body);
            if random.gen_bool(0.75) {
                body.resize(BODY_SIZE, 0);
            }

            let (cipher, major) = if random.gen_bool(0.5) {
                (&crypto::V5, 5)
            } else {
                (&crypto::V6, 6)
            };
            body[..4].copy_from_slice(&[0, 0, major, 0]);

            let salt: Block = random.r#gen();
            let sealed = cipher.encrypt(salt, body);
            let message = [&[0, 0, major, 0], &salt[..], &sealed].concat();

            if let Ok(call) = parse_request(&envelope(&message)) {
                assert!(call.request().machine_name.encode_utf16().count() < NAME_SIZE / 2);
            }
        }
    }
}
