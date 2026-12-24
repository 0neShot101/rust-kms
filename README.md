<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="./assets/logo-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="./assets/logo.png">
  <img alt="rust-kms logo: a key in front of a window, inside a gear" src="./assets/logo.png" width="160">
</picture>

<h1>rust-kms</h1>

<p>A small KMS server emulator that speaks protocol versions 4, 5 and 6.</p>

<p>
  <img alt="Rust 1.89 or newer" src="https://img.shields.io/badge/rust-1.89%2B-dd5021?style=flat-square">
  <img alt="KMS protocol v4, v5 and v6" src="https://img.shields.io/badge/KMS-v4%20%7C%20v5%20%7C%20v6-1b2431?style=flat-square">
  <img alt="Runs on Windows, Linux and Docker" src="https://img.shields.io/badge/runs%20on-Windows%20%7C%20Linux%20%7C%20Docker-1b2431?style=flat-square">
  <a href="./LICENSE"><img alt="Unlicense" src="https://img.shields.io/badge/license-Unlicense-lightgrey?style=flat-square"></a>
</p>

</div>

---

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./assets/web-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="./assets/web-light.png">
    <img alt="The web interface, listing machines with their product, license status and last request" src="./assets/web-light.png" width="900">
  </picture>
</p>

## Overview

rust-kms answers the activation requests that volume-licensed Windows and Office installations send to a Key Management Service host. It is a Rust rewrite of [Py-KMS](https://github.com/Py-KMS-Organization/py-kms) and ships two programs: **kms-server**, which answers requests, and **kms-client**, which sends one and verifies the reply.

Py-KMS needs a Python installation, starts an unbounded thread for each connection, and by default never times a client out. This rewrite is one self-contained executable with limits on message size, connection count and idle time. The Py-KMS web interface is here too, rebuilt with SvelteKit and served by the same executable.

This project is meant for test labs and for studying the protocol. It does not grant a license: you still need valid licenses for the products you activate.

## Features

- **All three protocol versions**: answers KMS v4, v5 and v6, and picks the version from each request.
- **One executable**: the product database and SQLite are compiled in, so there is nothing else to install.
- **IPv4 and IPv6 together**: the default address accepts both, and falls back to IPv4 where IPv6 is missing.
- **Bounded resources**: oversized messages are refused, idle connections are closed, and connections are capped both in total and for each address.
- **Stable identity**: with a database, the generated ePIDs and hardware ID survive restarts, as they would on a real KMS host.
- **Client ledger**: optionally records each client in SQLite, using the same schema as Py-KMS so existing databases keep working. It holds up to 10,000 clients and forgets those that stop calling.
- **Web interface**: optionally shows recorded clients and the product list with its setup keys, with search, filters and a dark theme.
- **Container friendly**: every main option has an environment variable, and SIGTERM stops the server cleanly.

## Table of Contents

- [Quick Start](#quick-start)
- [How It Works](#how-it-works)
- [Installation](#installation)
- [Usage](#usage)
- [Web Interface](#web-interface)
- [Configuration](#configuration)
- [Compatibility](#compatibility)
- [Project Structure](#project-structure)
- [Development](#development)
- [License](#license)

## Quick Start

You need Rust 1.89 or newer and a C compiler, which builds the bundled SQLite.

```bash
git clone https://github.com/0neShot101/rust-kms.git && cd rust-kms
cargo run --release -p kms-server
```

The server logs `listening on [::]:1688`. In a second terminal, send it a request:

```bash
cargo run --release -p kms-client
```

The client prints the server's ePID, hardware ID and client count once it has verified the reply.

## How It Works

KMS runs over DCE/RPC on TCP port 1688. A client binds to the KMS interface, sends one activation request, and receives a response that is tied to that request.

```mermaid
graph LR
    A[KMS client] -->|bind, then request| B[Session]
    B --> C[RPC framing]
    C --> D[KMS codec]
    D --> E[Product database]
    D --> F[Response]
    F --> A
    D -.->|optional| G[(SQLite ledger)]
    G -.-> H[Web interface]
```

The versions differ in how they protect a message:

| Version | Protection | Used by |
|---|---|---|
| v4 | Plain text with a hash built on a 160-bit AES variant | Windows Vista, Windows 7, Office 2010 |
| v5 | AES-128 in CBC mode | Windows 8, Office 2013 |
| v6 | AES-128 with altered rounds, plus HMAC-SHA256 | Windows 8.1 and newer, Office 2016 and newer |

A v5 response proves that the server read the request, but the protocol does not authenticate the rest of the response. Only v4 and v6 detect a change to any byte.

## Installation

### Windows and Linux

Install [Rust](https://rustup.rs) 1.89 or newer and a C compiler: the Visual Studio Build Tools on Windows, or `gcc` or `clang` on Linux.

```bash
git clone https://github.com/0neShot101/rust-kms.git && cd rust-kms
cargo build --release
```

That leaves out the web interface, which needs [Bun](https://bun.sh) while building, but not while running:

```bash
cd web && bun install && bun run build && cd ..
cargo build --release --features web
```

The programs are `target/release/kms-server` and `target/release/kms-client`, with an `.exe` suffix on Windows. Copy them wherever you like, since they read no other files.

### Docker

The image is built on Alpine, runs as an unprivileged user, and contains only the server with its web interface.

```bash
docker build -t rust-kms .
docker run -d --name rust-kms -p 1688:1688 rust-kms
```

To keep the client ledger and the server identity across restarts, name a database and mount a volume at `/data`:

```bash
docker run -d --name rust-kms -p 1688:1688 -v kms-data:/data -e KMS_SQLITE=clients.db rust-kms
docker exec rust-kms kms-server --list-clients
```

The second command prints the recorded clients. Docker may show every client under one address, in which case they share the `--max-per-address` limit.

## Usage

Listen on every interface and record clients:

```bash
kms-server --sqlite clients.db
```

Print the recorded clients, which also works while the server is running:

```bash
kms-server --sqlite clients.db --list-clients
```

Listen on two specific addresses:

```bash
kms-server 192.168.1.10 1688 --listen 10.0.0.10,1688
```

Test a server by asking for a specific product:

```bash
kms-client 192.168.1.10 1688 --product "Office LTSC Professional Plus 2024"
```

| Client option | Default | Purpose |
|---|---|---|
| `IP` | `127.0.0.1` | Address or hostname of the server |
| `PORT` | `1688` | TCP port of the server |
| `-p`, `--product` | `Windows 10/11 Enterprise` | Product to request, by full name or by a Py-KMS mode such as `Office2019` |
| `--list` | off | Prints every known product and exits |
| `-c`, `--cmid` | random | Client machine ID to report |
| `-n`, `--name` | `KMS-CLIENT` | Machine name to report, up to 63 characters |
| `-t`, `--timeout` | `10` | Seconds to wait for the server |

## Web Interface

The web interface shows which machines have asked for activation, their last reported license status, and every product with its KMS client setup key. It is off by default and needs a database:

```bash
kms-server --sqlite clients.db --web
```

Open `http://127.0.0.1:8080`. The client list refreshes itself every ten seconds.

The pages have no login and show the names and addresses of your machines, so they are served only to your own computer unless you choose another address. In Docker, publish the port to your own computer only:

```bash
docker run -d --name rust-kms -p 1688:1688 -p 127.0.0.1:8080:8080 -v kms-data:/data -e KMS_SQLITE=clients.db -e KMS_WEB=0.0.0.0:8080 rust-kms
```

| Path | Purpose |
|---|---|
| `/` | Recorded clients |
| `/products` | Products and their setup keys |
| `/license` | License of this project |
| `/api/clients` | Recorded clients as JSON |
| `/api/products` | Products as JSON |
| `/livez` | Answers `OK` while the server runs |
| `/readyz` | Answers `OK` while the database can be read |

## Configuration

Command-line options take precedence over environment variables.

| Option | Variable | Default | Purpose |
|---|---|---|---|
| `IP` | `KMS_IP` | `::` | Address or hostname to listen on |
| `PORT` | `KMS_PORT` | `1688` | TCP port to listen on |
| `-n`, `--listen` | none | none | Extra `IP,PORT` pair to listen on, repeatable |
| `-e`, `--epid` | `KMS_EPID` | generated | Fixed ePID to report instead of a generated one for each product |
| `-l`, `--lcid` | `KMS_LCID` | `1033` | Locale ID used in generated ePIDs |
| `-w`, `--hwid` | `KMS_HWID` | `RANDOM` | Hardware ID as 16 hex digits, or `RANDOM` to generate one |
| `-c`, `--client-count` | `KMS_CLIENT_COUNT` | twice the requirement | Client count to report, kept within what the product accepts |
| `-a`, `--activation-interval` | `KMS_ACTIVATION_INTERVAL` | `120` | Minutes a client waits before retrying a failed activation |
| `-r`, `--renewal-interval` | `KMS_RENEWAL_INTERVAL` | `10080` | Minutes between activation renewals |
| `-s`, `--sqlite` | `KMS_SQLITE` | off | Database file for the client ledger and the generated identity, `pykms_database.db` if no name is given |
| `--client-days` | `KMS_CLIENT_DAYS` | `30` | Days to remember clients that stop calling |
| `--list-clients` | none | off | Prints the recorded clients and exits |
| `--web` | `KMS_WEB` | off | Address of the web interface, `127.0.0.1:8080` if none is given. Only in builds with the `web` feature |
| `-t`, `--timeout` | `KMS_TIMEOUT` | `30` | Seconds a connection may stay idle |
| `--max-connections` | `KMS_MAX_CONNECTIONS` | `256` | Connections served at once |
| `--max-per-address` | `KMS_MAX_PER_ADDRESS` | `64` | Connections one address may hold at once, counting an IPv6 /64 network as one address |
| `-V`, `--log-level` | `KMS_LOG_LEVEL` | `info` | `off`, `error`, `warn`, `info`, `debug` or `trace`. The Py-KMS names also work |
| `-F`, `--log-file` | `KMS_LOG_FILE` | none | File that receives a copy of the log |
| `-S`, `--log-size` | `KMS_LOG_SIZE` | unlimited | Megabytes after which the log file starts over, keeping one old file |

Without a database, the generated ePIDs and hardware ID last until the server stops.

## Compatibility

The codec is tested against requests and responses captured from Py-KMS, and the v4 response matches byte for byte. Both programs have also been run against their live Py-KMS counterparts on v4, v5 and v6. The server has not yet been tested with genuine Windows or Office clients.

These Py-KMS features are not included:

- DNS discovery in the test client
- The modes of `-F`, such as `STDOUT`, since the log always goes to the terminal
- Asynchronous messages (`-y`)
- The `connect` subcommand, whose extra addresses are now set with `--listen`

## Project Structure

```text
rust-kms/
├── assets/              Logo for light and dark themes
├── crates/
│   ├── kms-core/        Protocol, cryptography and product data
│   ├── kms-store/       SQLite client ledger
│   ├── kms-server/      TCP server
│   └── kms-client/      Test client
├── data/
│   └── KmsDataBase.xml  Product database from Py-KMS
├── fuzz/                Fuzz target for the network parsers
├── web/                 SvelteKit web interface
├── DESIGN.md            Design rules for the web interface
└── Dockerfile           Alpine image for the server
```

## Development

| Command | Purpose |
|---|---|
| `cargo test --workspace` | Runs every test, including the ones over real sockets. Add `--all-features` to include the web interface |
| `bun run dev` | In `web/`, starts the interface with live reloading against a server on port 8080 |
| `bun run check` | In `web/`, checks the types |
| `cargo clippy --workspace --all-targets -- -D warnings` | Runs the strict lints |
| `cargo fmt --all` | Formats the code |
| `cargo run --release -p kms-core --example throughput` | Times one request and response for each protocol version |
| `cargo audit` | Checks dependencies for known vulnerabilities, using [cargo-audit](https://crates.io/crates/cargo-audit) |
| `cargo +nightly fuzz run parsers` | Fuzzes the network parsers, using [cargo-fuzz](https://crates.io/crates/cargo-fuzz) |

## License

[Unlicense](./LICENSE), the same as Py-KMS, which provided the product database and the protocol reference.
