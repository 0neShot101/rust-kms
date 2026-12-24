use std::net::SocketAddr;
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;

use clap::Parser;
use kms_core::ProductDatabase;
use kms_server::cli::Args;
use kms_server::{Error, KmsService, Result, Server, logging};
use kms_store::Store;

#[tokio::main]
async fn main() -> ExitCode {
    let args = Args::parse();
    if let Err(error) = logging::start(args.log_level, args.log_file.as_deref(), args.log_limit()) {
        eprintln!("cannot open the log file: {error}");
        return ExitCode::FAILURE;
    }

    match run(&args).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            log::error!("{error}");
            ExitCode::FAILURE
        }
    }
}

async fn run(args: &Args) -> Result<()> {
    if let (true, Some(path)) = (args.list_clients, &args.sqlite) {
        return print_clients(path);
    }

    let store = args.sqlite.as_deref().map(Store::open).transpose()?;
    let service = KmsService::new(&args.host_options(), ProductDatabase::bundled()?, store)?;
    let service = Arc::new(service);

    let mut addresses = Vec::new();
    for (host, port) in args.endpoints() {
        addresses.push(resolve(host, port).await?);
    }

    let server = Server::bind(&addresses, Arc::clone(&service), args.limits())?;
    for address in server.local_addresses()? {
        log::info!("listening on {address}");
    }

    tokio::select! {
        result = server.run(shutdown_signal()) => result?,
        result = serve_web(args, service) => result?,
    }
    log::info!("stopped");
    Ok(())
}

#[cfg(feature = "web")]
async fn serve_web(args: &Args, service: Arc<KmsService>) -> Result<()> {
    let Some(address) = args.web else {
        return std::future::pending().await;
    };

    let listener = kms_server::listen(address)?;
    log::info!("web interface on http://{address}");
    kms_server::web::serve(listener, service).await
}

#[cfg(not(feature = "web"))]
async fn serve_web(_args: &Args, _service: Arc<KmsService>) -> Result<()> {
    std::future::pending().await
}

fn print_clients(path: &Path) -> Result<()> {
    // Opening would create a missing file, which would hide a mistyped name.
    std::fs::metadata(path)?;

    println!("LAST SEEN (UTC)      REQUESTS  ADDRESS          MACHINE           PRODUCT");
    for client in Store::open(path)?.clients()? {
        println!(
            "{:<19}  {:>8}  {:<15}  {:<16}  {}",
            client.last_request.as_deref().unwrap_or("-"),
            client.request_count,
            client.last_address.as_deref().unwrap_or("-"),
            printable(client.machine_name.as_deref()),
            printable(client.sku.as_deref()),
        );
    }

    Ok(())
}

/// Clients choose their names, which could otherwise carry terminal control codes.
fn printable(text: Option<&str>) -> String {
    text.unwrap_or("-").escape_debug().to_string()
}

async fn resolve(host: &str, port: u16) -> Result<SocketAddr> {
    let bind_error = |source| Error::Bind {
        address: format!("{host} port {port}"),
        source,
    };

    tokio::net::lookup_host((host, port))
        .await
        .map_err(bind_error)?
        .next()
        .ok_or_else(|| bind_error(std::io::ErrorKind::NotFound.into()))
}

/// Completes on Ctrl+C, or on SIGTERM, which is how containers are stopped.
async fn shutdown_signal() {
    let interrupt = async {
        if let Err(error) = tokio::signal::ctrl_c().await {
            log::error!("cannot listen for Ctrl+C: {error}");
            std::future::pending::<()>().await;
        }
    };

    tokio::select! {
        () = interrupt => {}
        () = terminate() => {}
    }
}

#[cfg(unix)]
async fn terminate() {
    use tokio::signal::unix::{SignalKind, signal};

    match signal(SignalKind::terminate()) {
        Ok(mut stream) => {
            stream.recv().await;
        }
        Err(error) => {
            log::error!("cannot listen for SIGTERM: {error}");
            std::future::pending::<()>().await;
        }
    }
}

#[cfg(not(unix))]
async fn terminate() {
    std::future::pending::<()>().await;
}
