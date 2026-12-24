//! The slice of DCE/RPC that KMS needs: bind, request and response PDUs.

use uuid::{Uuid, uuid};

use crate::error::{Error, Result};
use crate::wire::{Reader, length_field};

pub const HEADER_SIZE: usize = 16;

pub const REQUEST: u8 = 0;
pub const RESPONSE: u8 = 2;
pub const BIND: u8 = 11;
pub const BIND_ACK: u8 = 12;

/// First and last fragment at once, so the PDU holds a complete call.
const WHOLE_CALL: u8 = 0x03;
const MULTIPLEX: u8 = 0x10;
const HAS_OBJECT: u8 = 0x80;

const LITTLE_ENDIAN: u32 = 0x10;
const MAX_FRAGMENT: u16 = 5840;
const ASSOCIATION_GROUP: u32 = 0x1063_bf3f;

const KMS_INTERFACE: Uuid = uuid!("51c82175-844e-4750-b0d8-ec255555bc06");
const NDR32: Uuid = uuid!("8a885d04-1ceb-11c9-9fe8-08002b104860");
const TIME_FEATURES: Uuid = uuid!("6cb71c2c-9812-4540-0300-000000000000");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    pub kind: u8,
    pub flags: u8,
    pub representation: u32,
    /// Size of the whole PDU, this header included.
    pub length: u16,
    pub call_id: u32,
}

impl Header {
    /// Parses the common header that starts every PDU.
    ///
    /// # Errors
    ///
    /// Fails on other RPC versions, authenticated PDUs and fragmented calls.
    pub fn parse(pdu: &[u8]) -> Result<Self> {
        let mut reader = Reader::new("RPC header", pdu);
        let [major, _, kind, flags] = reader.array()?;
        let representation = reader.u32()?;
        let length = reader.u16()?;
        let auth_length = reader.u16()?;
        let call_id = reader.u32()?;

        let is_supported = major == 5
            && auth_length == 0
            && flags & WHOLE_CALL == WHOLE_CALL
            && usize::from(length) >= HEADER_SIZE;
        if !is_supported {
            return Err(Error::InvalidValue {
                field: "RPC header",
                detail: format!(
                    "version {major}, flags {flags:#04x}, length {length}, auth {auth_length}"
                ),
            });
        }

        Ok(Self {
            kind,
            flags,
            representation,
            length,
            call_id,
        })
    }

    /// Parses the header of a complete PDU and returns a reader for its body.
    fn open(pdu: &[u8], kind: u8) -> Result<(Self, Reader<'_>)> {
        let header = Self::parse(pdu)?;
        if header.kind != kind || usize::from(header.length) != pdu.len() {
            return Err(Error::InvalidValue {
                field: "RPC PDU",
                detail: format!("type {}, expected {kind}", header.kind),
            });
        }

        Ok((header, Reader::new("RPC body", &pdu[HEADER_SIZE..])))
    }

    fn frame(
        kind: u8,
        flags: u8,
        representation: u32,
        call_id: u32,
        body: &[u8],
    ) -> Result<Vec<u8>> {
        let length = u16::try_from(HEADER_SIZE + body.len()).map_err(|_| Error::InvalidValue {
            field: "RPC PDU",
            detail: "larger than 65535 bytes".to_owned(),
        })?;

        let mut pdu = vec![5, 0, kind, WHOLE_CALL | flags];
        pdu.extend_from_slice(&representation.to_le_bytes());
        pdu.extend_from_slice(&length.to_le_bytes());
        pdu.extend_from_slice(&[0, 0]);
        pdu.extend_from_slice(&call_id.to_le_bytes());
        pdu.extend_from_slice(body);
        Ok(pdu)
    }
}

/// A bind acknowledgement, and whether it accepted any context.
#[derive(Clone, Debug)]
pub struct BindReply {
    pub bytes: Vec<u8>,
    pub is_accepted: bool,
}

/// Answers a bind PDU received on `port`.
///
/// # Errors
///
/// Fails when the PDU is malformed.
pub fn answer_bind(pdu: &[u8], port: u16) -> Result<BindReply> {
    let (header, mut reader) = Header::open(pdu, BIND)?;
    let fragment_sizes: [u8; 4] = reader.array()?;
    let _association = reader.u32()?;
    let [count, ..] = reader.array::<4>()?;

    let mut results = Vec::new();
    let mut is_accepted = false;
    for _ in 0..count {
        let transfers = read_context(&mut reader)?;
        is_accepted |= transfers.contains(&NDR32);
        push_result(&mut results, &transfers);
    }

    let address = format!("{port}\0");
    let mut body = fragment_sizes.to_vec();
    body.extend_from_slice(&ASSOCIATION_GROUP.to_le_bytes());
    body.extend_from_slice(&length_field(address.as_bytes())[..2]);
    body.extend_from_slice(address.as_bytes());
    body.resize(body.len().next_multiple_of(4), 0);
    body.extend_from_slice(&[count, 0, 0, 0]);
    body.extend_from_slice(&results);

    let bytes = Header::frame(
        BIND_ACK,
        MULTIPLEX,
        header.representation,
        header.call_id,
        &body,
    )?;
    Ok(BindReply { bytes, is_accepted })
}

/// Reads one presentation context and returns the transfer syntaxes it offers.
fn read_context(reader: &mut Reader<'_>) -> Result<Vec<Uuid>> {
    let [_, _, count, _] = reader.array()?;
    reader.bytes(20)?;

    (0..count)
        .map(|_| {
            let syntax = reader.uuid()?;
            reader.u32()?;
            Ok(syntax)
        })
        .collect()
}

fn push_result(results: &mut Vec<u8>, transfers: &[Uuid]) {
    let (code, reason, syntax, version) = if transfers.contains(&NDR32) {
        (0u16, 0u16, NDR32, 2u32)
    } else if transfers.contains(&TIME_FEATURES) {
        (3, 3, Uuid::nil(), 0)
    } else {
        (2, 2, Uuid::nil(), 0)
    };

    results.extend_from_slice(&code.to_le_bytes());
    results.extend_from_slice(&reason.to_le_bytes());
    results.extend_from_slice(&syntax.to_bytes_le());
    results.extend_from_slice(&version.to_le_bytes());
}

/// Builds the bind PDU a KMS client opens its connection with.
///
/// # Errors
///
/// Never fails in practice, since the PDU has a fixed size.
pub fn bind_request(call_id: u32) -> Result<Vec<u8>> {
    let size = MAX_FRAGMENT.to_le_bytes();
    let mut body = [size, size, [0; 2], [0; 2]].concat();
    body.extend_from_slice(&[1, 0, 0, 0]);
    body.extend_from_slice(&[0, 0, 1, 0]);
    body.extend_from_slice(&KMS_INTERFACE.to_bytes_le());
    body.extend_from_slice(&1u32.to_le_bytes());
    body.extend_from_slice(&NDR32.to_bytes_le());
    body.extend_from_slice(&2u32.to_le_bytes());

    Header::frame(BIND, MULTIPLEX, LITTLE_ENDIAN, call_id, &body)
}

/// Checks that a server accepted the context offered by [`bind_request`].
///
/// # Errors
///
/// Fails when the PDU is malformed or the context was refused.
pub fn check_bind_ack(pdu: &[u8]) -> Result<()> {
    let (_, mut reader) = Header::open(pdu, BIND_ACK)?;
    reader.bytes(8)?;

    let address_size = usize::from(reader.u16()?);
    reader.bytes(address_size)?;
    reader.bytes((10 + address_size).wrapping_neg() % 4)?;

    let [count, ..] = reader.array::<4>()?;
    let code = reader.u16()?;
    if (count, code) == (1, 0) {
        return Ok(());
    }

    Err(Error::InvalidValue {
        field: "RPC bind",
        detail: format!("server refused it with result {code}"),
    })
}

/// A request PDU, borrowing its payload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request<'a> {
    pub representation: u32,
    pub call_id: u32,
    pub context_id: u16,
    pub operation: u16,
    pub payload: &'a [u8],
}

impl<'a> Request<'a> {
    /// The PDU a client sends to activate, using the context it bound first.
    pub fn new(call_id: u32, payload: &'a [u8]) -> Self {
        Self {
            representation: LITTLE_ENDIAN,
            call_id,
            context_id: 0,
            operation: 0,
            payload,
        }
    }

    /// # Errors
    ///
    /// Fails when the PDU is malformed or not a request.
    pub fn parse(pdu: &'a [u8]) -> Result<Self> {
        let (header, mut reader) = Header::open(pdu, REQUEST)?;
        let _allocation_hint = reader.u32()?;
        let context_id = reader.u16()?;
        let operation = reader.u16()?;
        if header.flags & HAS_OBJECT != 0 {
            reader.uuid()?;
        }

        Ok(Self {
            representation: header.representation,
            call_id: header.call_id,
            context_id,
            operation,
            payload: reader.rest(),
        })
    }

    /// # Errors
    ///
    /// Fails when the payload does not fit in one PDU.
    pub fn encode(&self) -> Result<Vec<u8>> {
        self.frame(REQUEST, self.operation, self.payload)
    }

    /// Wraps `payload` in the response PDU that answers this request.
    ///
    /// # Errors
    ///
    /// Fails when the payload does not fit in one PDU.
    pub fn respond(&self, payload: &[u8]) -> Result<Vec<u8>> {
        self.frame(RESPONSE, 0, payload)
    }

    fn frame(&self, kind: u8, last_field: u16, payload: &[u8]) -> Result<Vec<u8>> {
        let mut body = length_field(payload).to_vec();
        body.extend_from_slice(&self.context_id.to_le_bytes());
        body.extend_from_slice(&last_field.to_le_bytes());
        body.extend_from_slice(payload);

        Header::frame(kind, 0, self.representation, self.call_id, &body)
    }
}

/// Returns the payload of a response PDU.
///
/// # Errors
///
/// Fails when the PDU is malformed or reports an RPC fault.
pub fn response_payload(pdu: &[u8]) -> Result<&[u8]> {
    let (_, mut reader) = Header::open(pdu, RESPONSE)?;
    reader.bytes(8)?;
    Ok(reader.rest())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bind_is_accepted_by_our_own_client() {
        let reply = answer_bind(&bind_request(7).unwrap(), 1688).unwrap();

        assert!(reply.is_accepted);
        assert_eq!(Header::parse(&reply.bytes).unwrap().call_id, 7);
        check_bind_ack(&reply.bytes).unwrap();
    }

    #[test]
    fn bind_without_ndr32_is_refused() {
        let mut bind = bind_request(1).unwrap();
        let transfer_syntax = bind.len() - 20;
        bind[transfer_syntax] ^= 0xff;

        let reply = answer_bind(&bind, 1688).unwrap();
        assert!(!reply.is_accepted);
        assert!(check_bind_ack(&reply.bytes).is_err());
    }

    #[test]
    fn request_and_response_carry_their_payloads() {
        let request = Request::new(2, b"payload");
        let pdu = request.encode().unwrap();
        assert_eq!(Request::parse(&pdu).unwrap(), request);

        let response = request.respond(b"answer").unwrap();
        assert_eq!(response_payload(&response).unwrap(), b"answer");
    }

    #[test]
    fn truncated_pdus_are_errors() {
        let bind = bind_request(1).unwrap();
        for length in 0..bind.len() {
            assert!(answer_bind(&bind[..length], 1688).is_err());
        }
    }
}
