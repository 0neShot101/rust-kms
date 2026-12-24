//! `SQLite` ledger of KMS clients, compatible with the Py-KMS database schema.

mod error;
mod schema;

use std::net::IpAddr;
use std::path::Path;
use std::time::Duration;

use kms_core::Uuid;
use rusqlite::{Connection, OptionalExtension, Row, params};

pub use error::{Error, Result};

const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

/// Bounds the file even when a client floods the server with invented machine IDs.
const MAX_CLIENTS: u32 = 10_000;

const UPSERT_CLIENT: &str = "
    INSERT INTO clients (
        clientMachineId, machineName, applicationId, skuId, licenseStatus,
        lastRequestTime, kmsEpid, requestCount, lastRequestIP
    )
    VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 1, ?8)
    ON CONFLICT (clientMachineId, applicationId) DO UPDATE SET
        machineName = excluded.machineName,
        skuId = excluded.skuId,
        licenseStatus = excluded.licenseStatus,
        lastRequestTime = excluded.lastRequestTime,
        kmsEpid = excluded.kmsEpid,
        requestCount = requestCount + 1,
        lastRequestIP = excluded.lastRequestIP
";

const DELETE_EXPIRED: &str = "DELETE FROM clients WHERE lastRequestTime < ?1";

const DELETE_EXCESS: &str = "
    DELETE FROM clients WHERE rowid IN (
        SELECT rowid FROM clients ORDER BY lastRequestTime DESC LIMIT -1 OFFSET ?1
    )
";

const SELECT_CLIENTS: &str = "
    SELECT clientMachineId, machineName, applicationId, skuId, licenseStatus,
           datetime(lastRequestTime, 'unixepoch'), kmsEpid, requestCount, lastRequestIP
    FROM clients
    ORDER BY lastRequestTime DESC, clientMachineId
";

/// One answered activation request.
#[derive(Clone, Debug)]
pub struct Activation {
    pub client_machine_id: Uuid,
    pub machine_name: String,
    pub application: String,
    pub sku: String,
    pub license_status: String,
    pub epid: String,
    pub address: IpAddr,
    pub unix_seconds: i64,
}

/// A stored client row. Py-KMS leaves some columns empty, so those are optional.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Client {
    pub machine_id: String,
    pub machine_name: Option<String>,
    pub application: String,
    pub sku: Option<String>,
    pub license_status: Option<String>,
    /// UTC, as `YYYY-MM-DD HH:MM:SS`.
    pub last_request: Option<String>,
    pub epid: Option<String>,
    pub request_count: i64,
    pub last_address: Option<String>,
}

#[derive(Debug)]
pub struct Store {
    connection: Connection,
}

impl Store {
    /// Opens the database at `path`, creating or migrating it as needed.
    ///
    /// # Errors
    ///
    /// Fails when the file cannot be opened or its schema cannot be migrated.
    pub fn open(path: &Path) -> Result<Self> {
        let connection = Connection::open(path).map_err(|source| Error::Open {
            path: path.to_owned(),
            source,
        })?;

        Self::prepare(connection)
    }

    /// Opens a database that lives only as long as the returned store.
    ///
    /// # Errors
    ///
    /// Fails when `SQLite` cannot allocate the database.
    pub fn in_memory() -> Result<Self> {
        Self::prepare(Connection::open_in_memory()?)
    }

    fn prepare(mut connection: Connection) -> Result<Self> {
        connection.busy_timeout(BUSY_TIMEOUT)?;
        schema::migrate(&mut connection)?;

        Ok(Self { connection })
    }

    /// Records an activation, counting repeat requests from the same client.
    ///
    /// Also drops clients last seen more than `lifetime` earlier, and the oldest
    /// ones when there are too many.
    ///
    /// # Errors
    ///
    /// Fails when the ledger cannot be written.
    pub fn record(&mut self, activation: &Activation, lifetime: Duration) -> Result<()> {
        let lifetime = i64::try_from(lifetime.as_secs()).unwrap_or(i64::MAX);
        let oldest = activation.unix_seconds.saturating_sub(lifetime);

        let transaction = self.connection.transaction()?;
        transaction.prepare_cached(UPSERT_CLIENT)?.execute(params![
            activation.client_machine_id.to_string(),
            activation.machine_name,
            activation.application,
            activation.sku,
            activation.license_status,
            activation.unix_seconds,
            activation.epid,
            activation.address.to_string(),
        ])?;
        transaction
            .prepare_cached(DELETE_EXPIRED)?
            .execute([oldest])?;
        transaction
            .prepare_cached(DELETE_EXCESS)?
            .execute([MAX_CLIENTS])?;
        transaction.commit()?;

        Ok(())
    }

    /// Reads a value saved with [`Store::save_setting`].
    ///
    /// # Errors
    ///
    /// Fails when the table cannot be read.
    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        let value = self
            .connection
            .query_row("SELECT value FROM metadata WHERE key = ?1", [key], |row| {
                row.get(0)
            })
            .optional()?;

        Ok(value)
    }

    /// Saves a value that must outlive the server process.
    ///
    /// # Errors
    ///
    /// Fails when the value cannot be written.
    pub fn save_setting(&self, key: &str, value: &str) -> Result<()> {
        self.connection.execute(
            "INSERT OR REPLACE INTO metadata (key, value) VALUES (?1, ?2)",
            [key, value],
        )?;

        Ok(())
    }

    /// Lists every known client, most recent first.
    ///
    /// # Errors
    ///
    /// Fails when the table cannot be read.
    pub fn clients(&self) -> Result<Vec<Client>> {
        let mut statement = self.connection.prepare_cached(SELECT_CLIENTS)?;
        let rows = statement.query_map([], read_client)?;

        rows.map(|row| row.map_err(Error::from)).collect()
    }
}

fn read_client(row: &Row<'_>) -> rusqlite::Result<Client> {
    Ok(Client {
        machine_id: row.get(0)?,
        machine_name: row.get(1)?,
        application: row.get(2)?,
        sku: row.get(3)?,
        license_status: row.get(4)?,
        last_request: row.get(5)?,
        epid: row.get(6)?,
        request_count: row.get(7)?,
        last_address: row.get(8)?,
    })
}

#[cfg(test)]
mod tests {
    use std::net::Ipv4Addr;

    use super::*;

    const LIFETIME: Duration = Duration::from_secs(1_000);

    fn activation() -> Activation {
        Activation {
            client_machine_id: Uuid::parse_str("11111111-2222-3333-4444-555555555555").unwrap(),
            machine_name: "TESTMACHINE".to_owned(),
            application: "Windows".to_owned(),
            sku: "Windows 10 Enterprise".to_owned(),
            license_status: "Grace Period".to_owned(),
            epid: "03612-00206-553-855809-03-1033-17763.0000-1402023".to_owned(),
            address: IpAddr::V4(Ipv4Addr::LOCALHOST),
            unix_seconds: 1_700_000_000,
        }
    }

    #[test]
    fn repeat_requests_update_one_row() {
        let mut store = Store::in_memory().unwrap();
        store.record(&activation(), LIFETIME).unwrap();

        let renewed = Activation {
            machine_name: "RENAMED".to_owned(),
            unix_seconds: 1_700_000_600,
            ..activation()
        };
        store.record(&renewed, LIFETIME).unwrap();

        let clients = store.clients().unwrap();
        assert_eq!(clients.len(), 1);
        assert_eq!(clients[0].request_count, 2);
        assert_eq!(clients[0].machine_name.as_deref(), Some("RENAMED"));
        assert_eq!(
            clients[0].last_request.as_deref(),
            Some("2023-11-14 22:23:20")
        );
    }

    #[test]
    fn applications_on_one_machine_stay_separate() {
        let mut store = Store::in_memory().unwrap();
        store.record(&activation(), LIFETIME).unwrap();

        let office = Activation {
            application: "Office 2013+".to_owned(),
            ..activation()
        };
        store.record(&office, LIFETIME).unwrap();

        assert_eq!(store.clients().unwrap().len(), 2);
    }

    #[test]
    fn hostile_machine_names_are_stored_as_text() {
        let mut store = Store::in_memory().unwrap();
        let name = "'); DROP TABLE clients; --";
        let hostile = Activation {
            machine_name: name.to_owned(),
            ..activation()
        };
        store.record(&hostile, LIFETIME).unwrap();

        let clients = store.clients().unwrap();
        assert_eq!(clients[0].machine_name.as_deref(), Some(name));
    }

    fn machine(number: u32, unix_seconds: i64) -> Activation {
        Activation {
            client_machine_id: Uuid::from_u128(number.into()),
            unix_seconds,
            ..activation()
        }
    }

    #[test]
    fn clients_expire_after_their_lifetime() {
        let mut store = Store::in_memory().unwrap();
        store.record(&machine(1, 5_000), LIFETIME).unwrap();
        store.record(&machine(2, 6_000), LIFETIME).unwrap();
        assert_eq!(store.clients().unwrap().len(), 2);

        store.record(&machine(3, 6_001), LIFETIME).unwrap();
        let clients = store.clients().unwrap();
        assert_eq!(clients.len(), 2);
        assert_eq!(clients[1].machine_id, Uuid::from_u128(2).to_string());
    }

    #[test]
    fn a_flood_of_machines_cannot_outgrow_the_cap() {
        let mut store = Store::in_memory().unwrap();
        store
            .connection
            .execute_batch(
                "WITH RECURSIVE ids(id) AS (
                    SELECT 1 UNION ALL SELECT id + 1 FROM ids WHERE id < 10050
                )
                INSERT INTO clients (clientMachineId, applicationId, lastRequestTime, requestCount)
                SELECT id, 'Windows', 6000, 1 FROM ids",
            )
            .unwrap();

        store.record(&machine(1, 6_001), LIFETIME).unwrap();

        let clients = store.clients().unwrap();
        assert_eq!(clients.len(), 10_000);
        assert_eq!(clients[0].machine_id, Uuid::from_u128(1).to_string());
    }

    #[test]
    fn settings_are_kept_and_replaced() {
        let store = Store::in_memory().unwrap();
        assert_eq!(store.setting("hwid").unwrap(), None);

        store.save_setting("hwid", "old").unwrap();
        store.save_setting("hwid", "new").unwrap();
        assert_eq!(store.setting("hwid").unwrap().as_deref(), Some("new"));
    }
}
