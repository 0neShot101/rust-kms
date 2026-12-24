//! Drives a real server over TCP.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use kms_core::rpc::{self, Request};
use kms_core::{KmsResponse, ProductDatabase, Uuid};
use kms_server::{HostOptions, KmsService, Limits, Server};
use kms_store::Store;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::task::JoinHandle;

const EPID: &str = "03612-00206-553-855809-03-1033-17763.0000-1402023";
const HWID: [u8; 8] = [0x36, 0x4f, 0x46, 0x3a, 0x88, 0x63, 0xd3, 0x5f];
const CLIENT_ID: Uuid = Uuid::from_u128(0x1111_1111_2222_3333_4444_5555_5555_5555);
const PATIENCE: Duration = Duration::from_secs(10);

fn options() -> HostOptions {
    HostOptions {
        epid: Some(EPID.to_owned()),
        lcid: 1033,
        hwid: Some(HWID),
        client_count: None,
        activation_interval_minutes: 120,
        renewal_interval_minutes: 10_080,
        client_lifetime: Duration::from_secs(3_600),
    }
}

fn limits(idle_timeout: Duration) -> Limits {
    Limits {
        max_connections: 4,
        max_per_address: 4,
        idle_timeout,
    }
}

struct TestServer {
    port: u16,
    task: JoinHandle<()>,
}

impl TestServer {
    fn start(ip: &str, idle_timeout: Duration, store: Option<Store>) -> Self {
        Self::launch(ip, limits(idle_timeout), &options(), store)
    }

    fn launch(ip: &str, limits: Limits, options: &HostOptions, store: Option<Store>) -> Self {
        let products = ProductDatabase::bundled().unwrap();
        let service = Arc::new(KmsService::new(options, products, store).unwrap());

        let address = SocketAddr::new(ip.parse().unwrap(), 0);
        let server = Server::bind(&[address], service, limits).unwrap();
        let port = server.local_addresses().unwrap()[0].port();
        let task = tokio::spawn(async move {
            server.run(std::future::pending()).await.unwrap();
        });

        Self { port, task }
    }

    fn address(&self) -> SocketAddr {
        (Ipv4Addr::LOCALHOST, self.port).into()
    }

    async fn connect(&self) -> TcpStream {
        TcpStream::connect(self.address()).await.unwrap()
    }

    async fn activate(&self, protocol: u16) -> KmsResponse {
        let address = self.address();
        let client = move || {
            let products = ProductDatabase::bundled().unwrap();
            let sku = products
                .skus()
                .iter()
                .find(|sku| sku.protocol == protocol)
                .unwrap();
            let request = kms_client::describe(sku, CLIENT_ID, "TESTMACHINE").unwrap();

            kms_client::activate(address, request, PATIENCE).unwrap()
        };

        tokio::task::spawn_blocking(client).await.unwrap()
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Waits for the server to hang up, whether by closing or by resetting.
async fn assert_closed(mut stream: TcpStream) {
    let read = tokio::time::timeout(PATIENCE, stream.read(&mut [0; 1]))
        .await
        .expect("the server kept the connection open");

    assert!(matches!(read, Ok(0) | Err(_)));
}

#[tokio::test]
async fn activates_every_protocol_version() {
    let server = TestServer::start("127.0.0.1", PATIENCE, None);

    for protocol in [4, 5, 6] {
        let response = server.activate(protocol).await;

        assert_eq!(response.epid, EPID);
        assert_eq!(response.client_machine_id, CLIENT_ID);
        assert_eq!(response.hwid, (protocol == 6).then_some(HWID));
    }
}

#[tokio::test]
async fn wildcard_address_serves_ipv4_clients() {
    let server = TestServer::start("::", PATIENCE, None);

    assert_eq!(server.activate(6).await.epid, EPID);
}

#[tokio::test]
async fn serves_a_bind_that_arrives_byte_by_byte() {
    let server = TestServer::start("127.0.0.1", PATIENCE, None);
    let mut stream = server.connect().await;
    stream.set_nodelay(true).unwrap();

    for byte in rpc::bind_request(1).unwrap() {
        stream.write_all(&[byte]).await.unwrap();
        tokio::task::yield_now().await;
    }

    let mut kind = [0; 3];
    stream.read_exact(&mut kind).await.unwrap();
    assert_eq!(kind[2], rpc::BIND_ACK);
}

#[tokio::test]
async fn drops_a_request_sent_before_binding() {
    let server = TestServer::start("127.0.0.1", PATIENCE, None);
    let mut stream = server.connect().await;

    let request = Request::new(1, b"payload").encode().unwrap();
    stream.write_all(&request).await.unwrap();

    assert_closed(stream).await;
}

#[tokio::test]
async fn silent_clients_time_out_and_free_their_slots() {
    let server = TestServer::start("127.0.0.1", Duration::from_millis(200), None);

    let mut silent = Vec::new();
    for _ in 0..4 {
        silent.push(server.connect().await);
    }

    assert_eq!(server.activate(6).await.epid, EPID);
    for stream in silent {
        assert_closed(stream).await;
    }
}

#[tokio::test]
async fn records_clients_in_the_ledger() {
    let path = TempFile::new("ledger");
    let store = Store::open(&path.0).unwrap();
    let server = TestServer::start("127.0.0.1", PATIENCE, Some(store));

    server.activate(6).await;
    server.activate(6).await;

    let clients = Store::open(&path.0).unwrap().clients().unwrap();
    assert_eq!(clients.len(), 1);
    assert_eq!(clients[0].request_count, 2);
    assert_eq!(clients[0].machine_id, CLIENT_ID.to_string());
    assert_eq!(clients[0].epid.as_deref(), Some(EPID));

    let localhost = IpAddr::V4(Ipv4Addr::LOCALHOST).to_string();
    assert_eq!(clients[0].last_address, Some(localhost));
}

#[tokio::test]
async fn one_address_cannot_take_every_slot() {
    let limits = Limits {
        max_per_address: 1,
        ..limits(PATIENCE)
    };
    let server = TestServer::launch("127.0.0.1", limits, &options(), None);

    let _first = server.connect().await;
    assert_closed(server.connect().await).await;
}

#[tokio::test]
async fn generated_identity_survives_a_restart() {
    let path = TempFile::new("identity");
    let generated = HostOptions {
        epid: None,
        hwid: None,
        ..options()
    };

    let mut answers = Vec::new();
    for _ in 0..2 {
        let store = Store::open(&path.0).unwrap();
        let limits = limits(PATIENCE);
        let server = TestServer::launch("127.0.0.1", limits, &generated, Some(store));
        answers.push(server.activate(6).await);
    }

    assert_eq!(answers[0].epid, answers[1].epid);
    assert_eq!(answers[0].hwid, answers[1].hwid);
}

struct TempFile(PathBuf);

impl TempFile {
    fn new(name: &str) -> Self {
        let file = format!("rust-kms-{name}-{}.db", std::process::id());
        Self(std::env::temp_dir().join(file))
    }
}

impl Drop for TempFile {
    /// Best effort: the server may still hold the file open on Windows.
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}
