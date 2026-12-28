//! Explicit, file-backed storage for the isolated EUR ledger.
pub mod images;

use super::{Account, AccountId, EuroCents, Movement, MovementId, MovementKind, Totals};
use rusqlite::backup::{Backup, StepResult};
use rusqlite::{params, Connection, OpenFlags};
use std::path::Path;
use tempfile::NamedTempFile;
use uuid::Uuid;

const APPLICATION_ID: i32 = i32::from_be_bytes(*b"ETLG");
const VERSION: i32 = 1;

// SQLite preserves these declarations in sqlite_schema. Freeze v1; future
// changes need a new version rather than an in-place edit to these strings.
const ACCOUNTS: &str = "CREATE TABLE accounts (
    id BLOB PRIMARY KEY CHECK(length(id) = 16),
    name TEXT NOT NULL
) STRICT";
const MOVEMENTS: &str = "CREATE TABLE movements (
    id BLOB PRIMARY KEY CHECK(length(id) = 16),
    account_id BLOB NOT NULL REFERENCES accounts(id),
    source_reference TEXT,
    booked_on TEXT NOT NULL,
    kind TEXT NOT NULL CHECK(kind IN ('income', 'expense')),
    cents INTEGER NOT NULL CHECK(cents >= 0),
    raw_description TEXT NOT NULL,
    category TEXT,
    necessary INTEGER CHECK(necessary IN (0, 1))
) STRICT";
const BY_ACCOUNT: &str = "CREATE INDEX by_account ON movements(account_id, booked_on, id)";

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("Could not create a new ledger file")]
    Create,
    #[error("Unrecognized ledger schema or version")]
    Unsupported,
    #[error("Invalid ledger record")]
    Invalid,
    #[error("Encrypted ledger exceeds its storage capacity")]
    Capacity,
    #[error("Ledger operation failed")]
    Database,
}

impl From<rusqlite::Error> for StoreError {
    fn from(_: rusqlite::Error) -> Self {
        Self::Database
    }
}

type Result<T> = std::result::Result<T, StoreError>;

pub struct Store {
    db: Connection,
}

impl Store {
    /// Save a verified copy without replacing any existing path.
    pub fn snapshot(&self, destination: &Path) -> Result<()> {
        self.copy_verified(destination)
    }

    /// Rehearse recovery into a new file, never into the current ledger.
    pub fn restore(source: &Path, destination: &Path) -> Result<()> {
        let db = connect(source, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        Self { db }.copy_verified(destination)
    }

    fn copy_verified(&self, destination: &Path) -> Result<()> {
        let file = temporary_sibling(destination)?;
        let read = self.db.unchecked_transaction()?;
        self.check_database()?;
        {
            let mut output = connect(file.path(), OpenFlags::SQLITE_OPEN_READ_WRITE)?;
            // Copy all pages in one step. Busy or locked is a failure, not a spin loop.
            let backup = Backup::new(&self.db, &mut output)?;
            if !matches!(backup.step(-1)?, StepResult::Done) {
                return Err(StoreError::Database);
            }
        }
        {
            let db = connect(file.path(), OpenFlags::SQLITE_OPEN_READ_ONLY)?;
            let copy = Self { db };
            copy.check_database()?;
            let accounts = self.accounts()?;
            if accounts != copy.accounts()? {
                return Err(StoreError::Invalid);
            }
            for account in accounts {
                let expected = self.movements(account.id)?;
                Totals::for_account(account.id, &expected).map_err(|_| StoreError::Invalid)?;
                if expected != copy.movements(account.id)? {
                    return Err(StoreError::Invalid);
                }
            }
        }
        read.commit()?;
        file.persist_noclobber(destination)
            .map_err(|_| StoreError::Create)?;
        Ok(())
    }

    fn check_database(&self) -> Result<()> {
        validate_schema(&self.db)?;
        self.check_integrity()
    }

    fn check_integrity(&self) -> Result<()> {
        let status: String = self
            .db
            .query_row("PRAGMA integrity_check", [], |row| row.get(0))?;
        if status != "ok" || self.db.prepare("PRAGMA foreign_key_check")?.exists([])? {
            return Err(StoreError::Invalid);
        }
        Ok(())
    }

    /// Publish only a fully initialized database. Never reuse an existing file.
    pub fn create(path: &Path) -> Result<Self> {
        let file = temporary_sibling(path)?;
        {
            let mut db = connect(file.path(), OpenFlags::SQLITE_OPEN_READ_WRITE)?;
            initialize(&mut db)?;
        }
        file.persist_noclobber(path).map_err(|_| StoreError::Create)?;
        Self::open(path)
    }

    /// Check before requesting write access; also verify the actual writer handle.
    pub fn open(path: &Path) -> Result<Self> {
        validate_schema(&connect(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?)?;
        let db = connect(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        validate_schema(&db)?;
        Ok(Self { db })
    }

    pub fn insert(&mut self, accounts: &[Account], movements: &[Movement]) -> Result<()> {
        let tx = self.db.transaction()?;
        Self::insert_in(&tx, accounts, movements)?;
        tx.commit()?;
        Ok(())
    }

    fn insert_in(
        tx: &rusqlite::Transaction<'_>,
        accounts: &[Account],
        movements: &[Movement],
    ) -> Result<()> {
        for account in accounts {
            tx.execute(
                "INSERT INTO accounts (id, name) VALUES (?, ?)",
                params![account.id.0.as_bytes(), account.name],
            )?;
        }
        {
            let mut insert = tx.prepare(
                "INSERT INTO movements (id, account_id, source_reference, booked_on,
                 kind, cents, raw_description, category, necessary)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
            )?;
            for row in movements {
                let kind = match row.kind {
                    MovementKind::Ingreso => "income",
                    MovementKind::Gasto => "expense",
                };
                insert.execute(params![
                    row.id.0.as_bytes(),
                    row.account_id.0.as_bytes(),
                    row.source_reference,
                    row.booked_on,
                    kind,
                    row.amount.value(),
                    row.raw_description,
                    row.category,
                    row.necessary,
                ])?;
            }
        }
        Ok(())
    }

    pub fn accounts(&self) -> Result<Vec<Account>> {
        let mut query = self.db.prepare("SELECT id, name FROM accounts ORDER BY id")?;
        let rows = query.query_map([], |row| {
            Ok(Account {
                id: AccountId(Uuid::from_bytes(row.get(0)?)),
                name: row.get(1)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn movements(&self, account_id: AccountId) -> Result<Vec<Movement>> {
        Self::movements_in(&self.db, account_id)
    }

    fn movements_in(db: &Connection, account_id: AccountId) -> Result<Vec<Movement>> {
        let mut query = db.prepare(
            "SELECT id, source_reference, booked_on, kind, cents, raw_description,
             category, necessary FROM movements WHERE account_id = ? ORDER BY booked_on, id",
        )?;
        let mut rows = query.query([account_id.0.as_bytes()])?;
        let mut results = Vec::new();
        while let Some(row) = rows.next()? {
            let kind = match row.get::<_, String>(3)?.as_str() {
                "income" => MovementKind::Ingreso,
                "expense" => MovementKind::Gasto,
                _ => return Err(StoreError::Invalid),
            };
            let necessary = match row.get::<_, Option<i64>>(7)? {
                None => None,
                Some(0) => Some(false),
                Some(1) => Some(true),
                _ => return Err(StoreError::Invalid),
            };
            results.push(Movement {
                id: MovementId(Uuid::from_bytes(row.get(0)?)),
                account_id,
                source_reference: row.get(1)?,
                booked_on: row.get(2)?,
                kind,
                amount: EuroCents::try_from(row.get::<_, i64>(4)?)
                    .map_err(|_| StoreError::Invalid)?,
                raw_description: row.get(5)?,
                category: row.get(6)?,
                necessary,
            });
        }
        Ok(results)
    }
}

fn initialize(db: &mut Connection) -> Result<()> {
    let tx = db.transaction()?;
    for sql in [ACCOUNTS, MOVEMENTS, BY_ACCOUNT] {
        tx.execute(sql, [])?;
    }
    tx.pragma_update(None, "application_id", APPLICATION_ID)?;
    tx.pragma_update(None, "user_version", VERSION)?;
    tx.commit()?;
    Ok(())
}

fn temporary_sibling(path: &Path) -> Result<NamedTempFile> {
    let parent = path.parent().ok_or(StoreError::Create)?;
    let name = path
        .file_name()
        .ok_or(StoreError::Create)?
        .to_string_lossy()
        .trim_end_matches(['.', ' '])
        .to_ascii_lowercase();
    // A missing database is not a fresh destination if an old journal survives.
    for suffix in ["-wal", "-shm", "-journal"] {
        let mut sidecar = path.as_os_str().to_owned();
        sidecar.push(suffix);
        let absent = matches!(
            std::fs::symlink_metadata(sidecar),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound
        );
        if name.ends_with(suffix) || !absent {
            return Err(StoreError::Create);
        }
    }
    NamedTempFile::new_in(parent).map_err(|_| StoreError::Create)
}

fn connect(path: &Path, flags: OpenFlags) -> Result<Connection> {
    let db = Connection::open_with_flags(path, flags | OpenFlags::SQLITE_OPEN_NOFOLLOW)?;
    db.pragma_update(None, "trusted_schema", false)?;
    db.pragma_update(None, "foreign_keys", true)?;
    Ok(db)
}

fn validate_schema(db: &Connection) -> Result<()> {
    if schema_version(db)? != VERSION {
        return Err(StoreError::Unsupported);
    }
    validate_declarations(db, &[ACCOUNTS, BY_ACCOUNT, MOVEMENTS])
}

fn schema_version(db: &Connection) -> Result<i32> {
    let app: i32 = db.query_row("PRAGMA application_id", [], |row| row.get(0))?;
    if app != APPLICATION_ID {
        return Err(StoreError::Unsupported);
    }
    Ok(db.query_row("PRAGMA user_version", [], |row| row.get(0))?)
}

fn validate_declarations(db: &Connection, declarations: &[&str]) -> Result<()> {
    let mut query = db.prepare(
        "SELECT sql FROM sqlite_schema WHERE sql IS NOT NULL ORDER BY name",
    )?;
    let mut rows = query.query([])?;
    for &expected in declarations {
        let row = rows.next()?.ok_or(StoreError::Unsupported)?;
        if row.get::<_, String>(0)? != expected {
            return Err(StoreError::Unsupported);
        }
    }
    if rows.next()?.is_some() {
        return Err(StoreError::Unsupported);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
