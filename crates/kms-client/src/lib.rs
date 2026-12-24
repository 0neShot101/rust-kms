//! Blocking KMS client for testing servers.

use std::io::{self, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use kms_core::rpc::{self, Header, Request};
use kms_core::{KmsRequest, KmsResponse, KmsVersion, Sku, Uuid, build_request, parse_response};

/// 1970-01-01 in Windows file time, which counts 100 ns ticks from 1601.
const UNIX_EPOCH_TICKS: u64 = 116_444_736_000_000_000;
const TICKS_PER_SECOND: u64 = 10_000_000;

const GRACE_PERIOD: u32 = 2;
const GRACE_MINUTES: u32 = 43_200;

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("connection failed: {0}")]
    Io(#[from] io::Error),
    #[error(transparent)]
    Protocol(#[from] kms_core::Error),
}

/// Describes a machine that asks to activate `sku`.
///
/// # Errors
///
/// Fails when the product uses an unknown protocol version.
pub fn describe(sku: &Sku, client_id: Uuid, machine_name: &str) -> Result<KmsRequest> {
    Ok(KmsRequest {
        version: KmsVersion::from_major(sku.protocol)?,
        version_minor: 0,
        is_client_vm: 0,
        license_status: GRACE_PERIOD,
        grace_time: GRACE_MINUTES,
        application_id: sku.application_id,
        sku_id: sku.id,
        kms_counted_id: sku.counted_id,
        client_machine_id: client_id,
        required_client_count: sku.required_clients,
        request_time: file_time(),
        previous_client_machine_id: Uuid::nil(),
        machine_name: machine_name.to_owned(),
    })
}

/// Sends `request` to a KMS server and verifies its answer.
///
/// # Errors
///
/// Fails when the server is unreachable, too slow, or answers incorrectly.
pub fn activate(
    server: impl ToSocketAddrs,
    request: KmsRequest,
    timeout: Duration,
) -> Result<KmsResponse> {
    let mut stream = connect(server, timeout)?;
    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(timeout))?;

    stream.write_all(&rpc::bind_request(1)?)?;
    rpc::check_bind_ack(&read_pdu(&mut stream)?)?;

    let (payload, call) = build_request(request)?;
    stream.write_all(&Request::new(2, &payload).encode()?)?;

    let answer = read_pdu(&mut stream)?;
    Ok(parse_response(rpc::response_payload(&answer)?, &call)?)
}

/// Tries every address the server name resolves to.
fn connect(server: impl ToSocketAddrs, timeout: Duration) -> io::Result<TcpStream> {
    let mut last_error = io::ErrorKind::NotFound.into();

    for address in server.to_socket_addrs()? {
        match TcpStream::connect_timeout(&address, timeout) {
            Ok(stream) => return Ok(stream),
            Err(error) => last_error = error,
        }
    }

    Err(last_error)
}

fn read_pdu(stream: &mut TcpStream) -> Result<Vec<u8>> {
    let mut pdu = vec![0; rpc::HEADER_SIZE];
    stream.read_exact(&mut pdu)?;

    let header = Header::parse(&pdu)?;
    pdu.resize(usize::from(header.length), 0);
    stream.read_exact(&mut pdu[rpc::HEADER_SIZE..])?;

    Ok(pdu)
}

fn file_time() -> u64 {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    UNIX_EPOCH_TICKS + seconds * TICKS_PER_SECOND
}
