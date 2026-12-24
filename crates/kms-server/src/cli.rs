use std::path::PathBuf;
use std::time::Duration;

use clap::Parser;
use log::LevelFilter;

use crate::identity;
use crate::logging::parse_level;
use crate::server::Limits;
use crate::service::HostOptions;

const RANDOM_HWID: &str = "RANDOM";
const SECONDS_PER_DAY: u64 = 86_400;
const BYTES_PER_MEGABYTE: u64 = 1_000_000;

/// The protocol stores the ePID in 64 UTF-16 units, terminator included.
const MAX_EPID_UNITS: usize = 63;

/// KMS server emulator for protocol versions 4, 5 and 6.
#[derive(Debug, Parser)]
#[command(name = "kms-server", version, disable_version_flag = true)]
pub struct Args {
    /// Print the version and exit.
    #[arg(long, action = clap::ArgAction::Version)]
    version: Option<bool>,

    /// Address or hostname to listen on. The default accepts IPv4 and IPv6.
    #[arg(default_value = "::", env = "KMS_IP")]
    pub ip: String,

    /// TCP port to listen on.
    #[arg(default_value_t = 1688, env = "KMS_PORT")]
    pub port: u16,

    /// Additional address to listen on, repeatable.
    #[arg(short = 'n', long = "listen", value_name = "IP,PORT", value_parser = parse_endpoint)]
    pub listen: Vec<(String, u16)>,

    /// Fixed ePID to report. Generated once per product when omitted.
    #[arg(short, long, env = "KMS_EPID", value_parser = parse_epid)]
    pub epid: Option<String>,

    /// Locale ID used in generated ePIDs.
    #[arg(short, long, default_value_t = 1033, env = "KMS_LCID")]
    pub lcid: u16,

    /// Hardware ID as 16 hex digits, or RANDOM to generate one.
    #[arg(short = 'w', long, default_value = RANDOM_HWID, env = "KMS_HWID", value_parser = parse_hwid)]
    pub hwid: Hwid,

    /// Client count to report. Defaults to twice what the product requires.
    #[arg(short, long, env = "KMS_CLIENT_COUNT")]
    pub client_count: Option<u32>,

    /// Minutes a client waits before retrying a failed activation.
    #[arg(
        short,
        long,
        value_name = "MINUTES",
        default_value_t = 120,
        env = "KMS_ACTIVATION_INTERVAL"
    )]
    pub activation_interval: u32,

    /// Minutes between activation renewals.
    #[arg(
        short,
        long,
        value_name = "MINUTES",
        default_value_t = 10_080,
        env = "KMS_RENEWAL_INTERVAL"
    )]
    pub renewal_interval: u32,

    /// Record clients, and keep the generated identity, in this database file.
    #[arg(
        short,
        long,
        value_name = "FILE",
        num_args = 0..=1,
        default_missing_value = "pykms_database.db",
        env = "KMS_SQLITE"
    )]
    pub sqlite: Option<PathBuf>,

    /// Days to remember clients that stop calling.
    #[arg(
        long,
        value_name = "DAYS",
        default_value_t = 30,
        value_parser = clap::value_parser!(u32).range(1..),
        env = "KMS_CLIENT_DAYS"
    )]
    pub client_days: u32,

    /// Print the recorded clients and exit.
    #[arg(long, requires = "sqlite")]
    pub list_clients: bool,

    /// Serve the web interface, on 127.0.0.1:8080 unless given another address.
    #[cfg(feature = "web")]
    #[arg(
        long,
        value_name = "IP:PORT",
        num_args = 0..=1,
        default_missing_value = "127.0.0.1:8080",
        env = "KMS_WEB",
        requires = "sqlite"
    )]
    pub web: Option<std::net::SocketAddr>,

    /// Seconds a connection may stay idle before it is closed.
    #[arg(
        short = 't',
        long,
        value_name = "SECONDS",
        default_value_t = 30,
        value_parser = clap::value_parser!(u64).range(1..),
        env = "KMS_TIMEOUT"
    )]
    pub timeout: u64,

    /// Connections served at once. Further clients wait in the backlog.
    #[arg(long, default_value_t = 256, value_parser = clap::value_parser!(u16).range(1..), env = "KMS_MAX_CONNECTIONS")]
    pub max_connections: u16,

    /// Connections one address may hold at once.
    #[arg(long, default_value_t = 64, value_parser = clap::value_parser!(u16).range(1..), env = "KMS_MAX_PER_ADDRESS")]
    pub max_per_address: u16,

    /// Log level: off, error, warn, info, debug or trace.
    #[arg(
        short = 'V',
        long,
        alias = "loglevel",
        default_value = "info",
        value_parser = parse_level,
        env = "KMS_LOG_LEVEL"
    )]
    pub log_level: LevelFilter,

    /// Also write the log to this file.
    #[arg(
        short = 'F',
        long,
        alias = "logfile",
        value_name = "FILE",
        env = "KMS_LOG_FILE"
    )]
    pub log_file: Option<PathBuf>,

    /// Megabytes after which the log file starts over, keeping one old file.
    #[arg(
        short = 'S',
        long,
        alias = "logsize",
        value_name = "MB",
        value_parser = clap::value_parser!(u32).range(1..),
        requires = "log_file",
        env = "KMS_LOG_SIZE"
    )]
    pub log_size: Option<u32>,
}

impl Args {
    pub fn endpoints(&self) -> impl Iterator<Item = (&str, u16)> {
        let extra = self.listen.iter().map(|(ip, port)| (ip.as_str(), *port));

        std::iter::once((self.ip.as_str(), self.port)).chain(extra)
    }

    /// Size in bytes at which the log file starts over.
    pub fn log_limit(&self) -> Option<u64> {
        self.log_size
            .map(|megabytes| u64::from(megabytes) * BYTES_PER_MEGABYTE)
    }

    pub fn limits(&self) -> Limits {
        Limits {
            max_connections: usize::from(self.max_connections),
            max_per_address: usize::from(self.max_per_address),
            idle_timeout: Duration::from_secs(self.timeout),
        }
    }

    pub fn host_options(&self) -> HostOptions {
        let hwid = match self.hwid {
            Hwid::Random => None,
            Hwid::Fixed(bytes) => Some(bytes),
        };

        HostOptions {
            epid: self.epid.clone(),
            lcid: self.lcid,
            hwid,
            client_count: self.client_count,
            activation_interval_minutes: self.activation_interval,
            renewal_interval_minutes: self.renewal_interval,
            client_lifetime: Duration::from_secs(u64::from(self.client_days) * SECONDS_PER_DAY),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hwid {
    Random,
    Fixed([u8; 8]),
}

fn parse_hwid(value: &str) -> Result<Hwid, String> {
    if value.eq_ignore_ascii_case(RANDOM_HWID) {
        return Ok(Hwid::Random);
    }

    identity::parse_hwid(value)
        .map(Hwid::Fixed)
        .ok_or_else(|| "expected 16 hex digits or RANDOM".to_owned())
}

fn parse_epid(value: &str) -> Result<String, String> {
    let units = value.encode_utf16().count();
    if units == 0 || units > MAX_EPID_UNITS {
        return Err(format!("expected 1 to {MAX_EPID_UNITS} characters"));
    }

    Ok(value.to_owned())
}

fn parse_endpoint(value: &str) -> Result<(String, u16), String> {
    let (ip, port) = value
        .rsplit_once(',')
        .ok_or_else(|| "expected IP,PORT".to_owned())?;
    let port = port
        .parse()
        .map_err(|_| format!("invalid port number: {port}"))?;

    Ok((ip.to_owned(), port))
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    use super::*;

    #[test]
    fn command_definition_is_consistent() {
        Args::command().debug_assert();
    }

    #[test]
    fn listing_clients_needs_a_database() {
        let without = Args::try_parse_from(["kms-server", "--list-clients"]);
        assert!(without.is_err());

        let with = Args::try_parse_from(["kms-server", "--list-clients", "-s", "a.db"]);
        assert!(with.unwrap().list_clients);
    }

    #[test]
    fn oversized_epids_are_refused_at_startup() {
        assert!(parse_epid(&"0".repeat(63)).is_ok());
        assert!(parse_epid(&"0".repeat(64)).is_err());
        assert!(parse_epid("").is_err());
    }

    #[test]
    fn endpoints_keep_ipv6_addresses_whole() {
        assert_eq!(
            parse_endpoint("2001:db8::7,1699"),
            Ok(("2001:db8::7".to_owned(), 1699))
        );
        assert!(parse_endpoint("1.1.1.1").is_err());
        assert!(parse_endpoint("1.1.1.1,70000").is_err());
    }
}
