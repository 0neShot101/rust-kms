//! Times one full exchange: parse a request, then build its response.
//!
//! Run with `cargo run --release -p kms-core --example throughput`.

use std::hint::black_box;
use std::time::Instant;

use kms_core::{KmsConfig, Result, build_response, parse_request};

const ROUNDS: u32 = 20_000;
const EPID: &str = "03612-00206-553-855809-03-1033-17763.0000-1402023";

const REQUESTS: [(&str, &str); 3] = [
    ("v4", include_str!("../tests/fixtures/request_v4.hex")),
    ("v5", include_str!("../tests/fixtures/request_v5.hex")),
    ("v6", include_str!("../tests/fixtures/request_v6.hex")),
];

fn main() -> Result<()> {
    let config = KmsConfig {
        hwid: [0x36, 0x4f, 0x46, 0x3a, 0x88, 0x63, 0xd3, 0x5f],
        client_count: None,
        activation_interval_minutes: 120,
        renewal_interval_minutes: 10_080,
    };

    for (name, fixture) in REQUESTS {
        let request = decode_hex(fixture);
        let start = Instant::now();

        for _ in 0..ROUNDS {
            let call = parse_request(black_box(&request))?;
            black_box(build_response(&call, &config, EPID.to_owned())?);
        }

        println!("{name}: {:?} per exchange", start.elapsed() / ROUNDS);
    }

    Ok(())
}

fn decode_hex(text: &str) -> Vec<u8> {
    text.trim()
        .as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            let digits = std::str::from_utf8(pair).expect("fixtures are ASCII");
            u8::from_str_radix(digits, 16).expect("fixtures are hex")
        })
        .collect()
}
