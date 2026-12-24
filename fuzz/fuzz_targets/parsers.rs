//! Feeds arbitrary bytes to everything that reads from the network.
//!
//! Errors are expected and ignored: only panics and hangs are findings.

#![no_main]

use kms_core::{parse_request, rpc};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = rpc::answer_bind(data, 1688);
    let _ = rpc::check_bind_ack(data);
    let _ = rpc::response_payload(data);
    let _ = parse_request(data);

    if let Ok(request) = rpc::Request::parse(data) {
        let _ = parse_request(request.payload);
    }
});
