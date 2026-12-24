use rusqlite::{Connection, OptionalExtension, Transaction};

use crate::error::{Error, Result};

const LATEST_VERSION: u32 = 1;

/// The version 0 layout, exactly as Py-KMS first shipped it.
const CREATE_TABLES: &str = "
    CREATE TABLE IF NOT EXISTS clients (
        clientMachineId TEXT,
        machineName TEXT,
        applicationId TEXT,
        skuId TEXT,
        licenseStatus TEXT,
        lastRequestTime INTEGER,
        kmsEpid TEXT,
        requestCount INTEGER,
        PRIMARY KEY (clientMachineId, applicationId)
    );
    CREATE TABLE IF NOT EXISTS metadata (key TEXT PRIMARY KEY, value TEXT);
";

const UPGRADE_TO_1: &str = "
    ALTER TABLE clients ADD COLUMN lastRequestIP TEXT;
    INSERT OR REPLACE INTO metadata (key, value) VALUES ('schema_version', '1');
";

/// Py-KMS ignores the index, so the file stays usable by both.
const CREATE_INDEX: &str =
    "CREATE INDEX IF NOT EXISTS clients_last_request ON clients (lastRequestTime)";

pub fn migrate(connection: &mut Connection) -> Result<()> {
    let transaction = connection.transaction()?;
    transaction.execute_batch(CREATE_TABLES)?;

    let version = read_version(&transaction)?;
    if version > LATEST_VERSION {
        return Err(Error::SchemaVersion(version.to_string()));
    }

    if version < 1 {
        transaction.execute_batch(UPGRADE_TO_1)?;
    }

    transaction.execute_batch(CREATE_INDEX)?;
    transaction.commit()?;
    Ok(())
}

fn read_version(transaction: &Transaction<'_>) -> Result<u32> {
    let stored: Option<String> = transaction
        .query_row(
            "SELECT value FROM metadata WHERE key = 'schema_version'",
            [],
            |row| row.get(0),
        )
        .optional()?;

    let Some(value) = stored else {
        return Ok(0);
    };

    value.parse().map_err(|_| Error::SchemaVersion(value))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEGACY_CLIENTS: &str = "
        CREATE TABLE clients(
            clientMachineId TEXT, machineName TEXT, applicationId TEXT, skuId TEXT,
            licenseStatus TEXT, lastRequestTime INTEGER, kmsEpid TEXT,
            requestCount INTEGER, PRIMARY KEY(clientMachineId, applicationId)
        );
        INSERT INTO clients VALUES ('id', 'OLD', 'Windows', 'sku', 'Activated', 1, '', 7);
    ";

    #[test]
    fn legacy_database_keeps_its_rows() {
        let mut connection = Connection::open_in_memory().unwrap();
        connection.execute_batch(LEGACY_CLIENTS).unwrap();

        migrate(&mut connection).unwrap();

        let row: (i64, Option<String>) = connection
            .query_row(
                "SELECT requestCount, lastRequestIP FROM clients",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(row, (7, None));
    }

    #[test]
    fn migration_runs_once() {
        let mut connection = Connection::open_in_memory().unwrap();

        migrate(&mut connection).unwrap();
        migrate(&mut connection).unwrap();
    }

    #[test]
    fn newer_schema_is_refused() {
        let mut connection = Connection::open_in_memory().unwrap();
        migrate(&mut connection).unwrap();
        connection
            .execute("UPDATE metadata SET value = '99'", [])
            .unwrap();

        let error = migrate(&mut connection).unwrap_err();
        assert!(matches!(error, Error::SchemaVersion(_)));
    }
}
