use std::error::Error;
use std::process::ExitCode;
use std::time::Duration;

use clap::Parser;
use kms_client::Connection;
use kms_core::{ProductDatabase, Uuid};

/// Sends one activation request to a KMS server and prints the verified answer.
#[derive(Debug, Parser)]
#[command(name = "kms-client", version)]
struct Args {
    /// Address or hostname of the KMS server.
    #[arg(default_value = "127.0.0.1")]
    ip: String,

    /// TCP port of the KMS server.
    #[arg(default_value_t = 1688)]
    port: u16,

    /// Product to request, as printed by --list, or a Py-KMS mode such as Office2019.
    #[arg(
        short,
        long,
        short_alias = 'm',
        alias = "mode",
        default_value = "Windows 10/11 Enterprise"
    )]
    product: String,

    /// Print every known product and exit.
    #[arg(long)]
    list: bool,

    /// Client machine ID. Random when omitted.
    #[arg(short, long)]
    cmid: Option<Uuid>,

    /// Machine name to report, up to 63 characters.
    #[arg(short, long, default_value = "KMS-CLIENT")]
    name: String,

    /// Seconds to wait for the server.
    #[arg(short, long, default_value_t = 10, value_parser = clap::value_parser!(u64).range(1..))]
    timeout: u64,
}

fn main() -> ExitCode {
    match run(&Args::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &Args) -> Result<(), Box<dyn Error>> {
    let products = ProductDatabase::bundled()?;

    if args.list {
        for sku in products.skus() {
            println!("v{}  {}", sku.protocol, sku.name);
        }
        return Ok(());
    }

    let sku = kms_client::find_product(&products, &args.product)
        .ok_or_else(|| format!("unknown product {:?}, see --list", args.product))?;
    let client_id = args
        .cmid
        .unwrap_or_else(|| Uuid::from_bytes(rand::random()));

    let request = kms_client::describe(sku, client_id, &args.name)?;

    println!("--> connecting to {} port {}", args.ip, args.port);
    let timeout = Duration::from_secs(args.timeout);
    let connection = Connection::open((args.ip.as_str(), args.port), timeout)?;
    println!("<-- connected, KMS interface accepted");

    println!("--> requesting activation of {}", sku.name);
    let response = connection.activate(request)?;
    println!("<-- answer received and verified\n");

    println!("product:             {} (KMS v{})", sku.name, sku.protocol);
    println!("client machine ID:   {client_id}");
    println!("server ePID:         {}", response.epid);
    if let Some(hwid) = response.hwid {
        println!("server HWID:         {:016X}", u64::from_be_bytes(hwid));
    }
    println!("client count:        {}", response.current_client_count);
    println!(
        "activation interval: {} minutes",
        response.activation_interval_minutes
    );
    println!(
        "renewal interval:    {} minutes",
        response.renewal_interval_minutes
    );

    Ok(())
}
