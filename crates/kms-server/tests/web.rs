//! Requests the web interface over HTTP.

#![cfg(feature = "web")]

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use kms_core::{ProductDatabase, Uuid};
use kms_server::{HostOptions, KmsService, listen, web};
use kms_store::{Activation, Store};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

const HOSTILE_NAME: &str = "</script><img src=x onerror=alert(1)>";
const LIFETIME: Duration = Duration::from_secs(3_600);

/// Serves one recorded client on a free port.
fn start() -> SocketAddr {
    let mut store = Store::in_memory().unwrap();
    let activation = Activation {
        client_machine_id: Uuid::from_u128(1),
        machine_name: HOSTILE_NAME.to_owned(),
        application: "Windows".to_owned(),
        sku: "Windows Server 2022 Standard".to_owned(),
        license_status: "Grace Period".to_owned(),
        epid: "epid".to_owned(),
        address: IpAddr::V4(Ipv4Addr::LOCALHOST),
        unix_seconds: 1_700_000_000,
    };
    store.record(&activation, LIFETIME).unwrap();

    let options = HostOptions {
        epid: None,
        lcid: 1033,
        hwid: None,
        client_count: None,
        activation_interval_minutes: 120,
        renewal_interval_minutes: 10_080,
        client_lifetime: LIFETIME,
    };
    let products = ProductDatabase::bundled().unwrap();
    let service = KmsService::new(&options, products, Some(store)).unwrap();

    let listener = listen((Ipv4Addr::LOCALHOST, 0).into()).unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(web::serve(listener, Arc::new(service)));
    address
}

async fn get(address: SocketAddr, path: &str) -> String {
    let mut stream = TcpStream::connect(address).await.unwrap();
    let request = format!("GET {path} HTTP/1.1\r\nHost: test\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).await.unwrap();

    let mut response = Vec::new();
    stream.read_to_end(&mut response).await.unwrap();
    String::from_utf8_lossy(&response).into_owned()
}

#[tokio::test]
async fn clients_are_listed_as_json() {
    let response = get(start(), "/api/clients").await;

    assert!(response.starts_with("HTTP/1.1 200"), "{response}");
    assert!(response.contains("content-type: application/json"));
    assert!(response.contains("cache-control: no-store"));
    assert!(response.contains("x-content-type-options: nosniff"));
    assert!(response.contains(HOSTILE_NAME));
    assert!(response.contains(r#""lastSeen":"2023-11-14T22:13:20Z""#));
}

#[tokio::test]
async fn products_carry_their_setup_keys() {
    let response = get(start(), "/api/products").await;

    assert!(response.starts_with("HTTP/1.1 200"));
    assert!(response.contains(r#""name":"Windows Server 2022 Standard""#));
    assert!(response.contains(r#""group":"Windows Server 2022""#));
}

#[tokio::test]
async fn pages_forbid_foreign_and_inline_code() {
    let address = start();

    for path in ["/", "/products", "/license", "/license/"] {
        let response = get(address, path).await;

        assert!(response.starts_with("HTTP/1.1 200"), "{path}");
        assert!(response.contains("content-type: text/html"), "{path}");
        assert!(response.contains("frame-ancestors 'none'"), "{path}");
        assert!(response.contains("default-src 'none'"), "{path}");
        assert!(!response.contains("unsafe-inline"), "{path}");
    }
}

#[tokio::test]
async fn unknown_paths_are_not_found() {
    let address = start();

    for path in ["/missing", "/../Cargo.toml", "/%2e%2e/Cargo.toml"] {
        let response = get(address, path).await;

        assert!(response.starts_with("HTTP/1.1 404"), "{path}");
        assert!(!response.contains("[package]"), "{path}");
    }
}

#[tokio::test]
async fn health_checks_answer() {
    let address = start();

    for path in ["/livez", "/readyz"] {
        assert!(get(address, path).await.ends_with("OK"), "{path}");
    }
}
