//! Read-only web interface: a JSON API beside the embedded `SvelteKit` build.

use std::sync::Arc;

use axum::extract::State;
use axum::http::{HeaderName, StatusCode, Uri, header};
use axum::middleware::map_response;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use kms_core::Sku;
use kms_store::Client;
use rust_embed::RustEmbed;
use serde::Serialize;
use tokio::net::TcpListener;

use crate::error::Result;
use crate::service::KmsService;

/// `bun run build` produces this folder.
#[derive(RustEmbed)]
#[folder = "../../web/build"]
struct Assets;

/// The pages carry their own content policy; this adds what only a header can.
const PROTECTION: [(HeaderName, &str); 3] = [
    (header::CONTENT_SECURITY_POLICY, "frame-ancestors 'none'"),
    (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
    (header::REFERRER_POLICY, "no-referrer"),
];

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ClientView {
    id: String,
    machine: String,
    application: String,
    product: String,
    status: String,
    address: String,
    last_seen: String,
    epid: String,
    requests: i64,
}

impl From<Client> for ClientView {
    fn from(client: Client) -> Self {
        let last_seen = client
            .last_request
            .map(|time| format!("{}Z", time.replace(' ', "T")));

        Self {
            id: client.machine_id,
            machine: client.machine_name.unwrap_or_default(),
            application: client.application,
            product: client.sku.unwrap_or_default(),
            status: client.license_status.unwrap_or_default(),
            address: client.last_address.unwrap_or_default(),
            last_seen: last_seen.unwrap_or_default(),
            epid: client.epid.unwrap_or_default(),
            requests: client.request_count,
        }
    }
}

#[derive(Serialize)]
struct ProductView<'a> {
    name: &'a str,
    group: &'a str,
    protocol: u16,
    key: &'a str,
}

impl<'a> From<&'a Sku> for ProductView<'a> {
    fn from(sku: &'a Sku) -> Self {
        Self {
            name: &sku.name,
            group: &sku.group,
            protocol: sku.protocol,
            key: sku.setup_key.as_deref().unwrap_or_default(),
        }
    }
}

/// Serves the web interface until the listener fails.
///
/// # Errors
///
/// Fails when the listener does.
pub async fn serve(listener: TcpListener, service: Arc<KmsService>) -> Result<()> {
    let router = Router::new()
        .route("/api/clients", get(clients))
        .route("/api/products", get(products))
        .route("/livez", get(async || "OK"))
        .route("/readyz", get(ready))
        .fallback(get(asset))
        .layer(map_response(async |response: Response| {
            (PROTECTION, response)
        }))
        .with_state(service);

    axum::serve(listener, router).await?;
    Ok(())
}

async fn clients(State(service): State<Arc<KmsService>>) -> Response {
    match load_clients(service).await {
        Ok(clients) => {
            let clients: Vec<ClientView> = clients.into_iter().map(ClientView::from).collect();
            ([(header::CACHE_CONTROL, "no-store")], Json(clients)).into_response()
        }
        Err(error) => {
            log::error!("cannot list clients: {error}");
            let message = "The client database could not be read. See the server log.";
            (StatusCode::INTERNAL_SERVER_ERROR, message).into_response()
        }
    }
}

async fn products(State(service): State<Arc<KmsService>>) -> Response {
    let products: Vec<ProductView> = service
        .products()
        .skus()
        .iter()
        .map(ProductView::from)
        .collect();

    Json(products).into_response()
}

async fn ready(State(service): State<Arc<KmsService>>) -> (StatusCode, &'static str) {
    match load_clients(service).await {
        Ok(_) => (StatusCode::OK, "OK"),
        Err(_) => (StatusCode::SERVICE_UNAVAILABLE, "database unavailable"),
    }
}

async fn load_clients(service: Arc<KmsService>) -> Result<Vec<Client>> {
    tokio::task::spawn_blocking(move || service.clients()).await?
}

async fn asset(uri: Uri) -> Response {
    let path = match uri.path().trim_matches('/') {
        "" => "index.html",
        path => path,
    };

    let found = [path, &format!("{path}.html")]
        .into_iter()
        .find_map(Assets::get);
    let (status, file) = match found {
        Some(file) => (StatusCode::OK, Some(file)),
        None => (StatusCode::NOT_FOUND, Assets::get("404.html")),
    };

    let Some(file) = file else {
        return status.into_response();
    };

    // SvelteKit puts a content hash in the name of everything under this folder.
    let caching = if path.starts_with("_app/immutable/") {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    let headers = [
        (header::CONTENT_TYPE, file.metadata.mimetype().to_owned()),
        (header::CACHE_CONTROL, caching.to_owned()),
    ];

    (status, headers, file.data).into_response()
}
