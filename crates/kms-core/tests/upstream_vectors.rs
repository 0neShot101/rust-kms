//! Checks the Rust codec against bytes captured from Py-KMS.

use kms_core::{
    Error, KmsConfig, KmsVersion, Uuid, build_request, build_response, parse_request,
    parse_response,
};

const EPID: &str = "03612-00206-553-855809-03-1033-17763.0000-1402023";
const HWID: [u8; 8] = [0x36, 0x4f, 0x46, 0x3a, 0x88, 0x63, 0xd3, 0x5f];
const CLIENT_ID: &str = "11111111-2222-3333-4444-555555555555";

struct Exchange {
    version: KmsVersion,
    request: Vec<u8>,
    response: Vec<u8>,
}

fn exchanges() -> [Exchange; 3] {
    [
        Exchange {
            version: KmsVersion::V4,
            request: decode_hex(include_str!("fixtures/request_v4.hex")),
            response: decode_hex(include_str!("fixtures/response_v4.hex")),
        },
        Exchange {
            version: KmsVersion::V5,
            request: decode_hex(include_str!("fixtures/request_v5.hex")),
            response: decode_hex(include_str!("fixtures/response_v5.hex")),
        },
        Exchange {
            version: KmsVersion::V6,
            request: decode_hex(include_str!("fixtures/request_v6.hex")),
            response: decode_hex(include_str!("fixtures/response_v6.hex")),
        },
    ]
}

fn decode_hex(text: &str) -> Vec<u8> {
    text.trim()
        .as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            let digits = std::str::from_utf8(pair).unwrap();
            u8::from_str_radix(digits, 16).unwrap()
        })
        .collect()
}

fn config() -> KmsConfig {
    KmsConfig {
        hwid: HWID,
        client_count: None,
        activation_interval_minutes: 120,
        renewal_interval_minutes: 10_080,
    }
}

#[test]
fn parses_upstream_requests() {
    for exchange in exchanges() {
        let call = parse_request(&exchange.request).unwrap();
        let request = call.request();

        assert_eq!(request.version, exchange.version);
        assert_eq!(request.machine_name, "TESTMACHINE");
        assert_eq!(
            request.client_machine_id,
            Uuid::parse_str(CLIENT_ID).unwrap()
        );
        assert_eq!(request.required_client_count, 25);
        assert_eq!(request.license_status, 2);
        assert_eq!(request.grace_time, 43_200);
    }
}

#[test]
fn verifies_upstream_responses() {
    for exchange in exchanges() {
        let call = parse_request(&exchange.request).unwrap();
        let response = parse_response(&exchange.response, &call).unwrap();

        assert_eq!(response.epid, EPID);
        assert_eq!(response.current_client_count, 50);
        assert_eq!(response.activation_interval_minutes, 120);
        assert_eq!(response.renewal_interval_minutes, 10_080);

        let expected_hwid = (exchange.version == KmsVersion::V6).then_some(HWID);
        assert_eq!(response.hwid, expected_hwid);
    }
}

#[test]
fn v4_response_matches_upstream_byte_for_byte() {
    let [exchange, ..] = exchanges();
    let call = parse_request(&exchange.request).unwrap();

    let built = build_response(&call, &config(), EPID.to_owned()).unwrap();

    assert_eq!(built.bytes, exchange.response);
}

#[test]
fn built_responses_verify_and_match_upstream_length() {
    for exchange in exchanges() {
        let call = parse_request(&exchange.request).unwrap();
        let built = build_response(&call, &config(), EPID.to_owned()).unwrap();

        assert_eq!(built.bytes.len(), exchange.response.len());
        assert_eq!(parse_response(&built.bytes, &call).unwrap(), built.response);
    }
}

#[test]
fn client_requests_survive_a_round_trip() {
    for exchange in exchanges() {
        let original = parse_request(&exchange.request).unwrap();
        let (payload, _) = build_request(original.request().clone()).unwrap();
        let reparsed = parse_request(&payload).unwrap();

        assert_eq!(payload.len(), exchange.request.len());
        assert_eq!(reparsed.request(), original.request());
    }
}

/// Leaves out v5, whose format does not authenticate the response body.
#[test]
fn v4_and_v6_reject_a_response_altered_at_any_byte() {
    let [v4, _, v6] = exchanges();

    for exchange in [v4, v6] {
        let call = parse_request(&exchange.request).unwrap();
        let padding = 4;

        for index in 0..exchange.response.len() - padding {
            let mut altered = exchange.response.clone();
            altered[index] ^= 0x01;

            assert!(parse_response(&altered, &call).is_err(), "byte {index}");
        }
    }
}

/// The request length its own header declares, without optional padding.
fn declared_length(request: &[u8]) -> usize {
    let body = u32::from_le_bytes(request[..4].try_into().unwrap());

    8 + usize::try_from(body).unwrap()
}

#[test]
fn rejects_truncated_requests_at_every_length() {
    for exchange in exchanges() {
        for length in 0..declared_length(&exchange.request) {
            assert!(parse_request(&exchange.request[..length]).is_err());
        }
    }
}

#[test]
fn accepts_requests_without_trailing_padding() {
    for exchange in exchanges() {
        let length = declared_length(&exchange.request);
        let call = parse_request(&exchange.request[..length]).unwrap();

        assert_eq!(call.request().machine_name, "TESTMACHINE");
    }
}

#[test]
fn rejects_a_tampered_v4_hash() {
    let [mut exchange, ..] = exchanges();
    exchange.request[20] ^= 0x01;

    let error = parse_request(&exchange.request).unwrap_err();
    assert!(matches!(error, Error::Authentication));
}
