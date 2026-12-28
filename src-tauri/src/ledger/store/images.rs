//! Bounded encrypted images for synthetic ledgers. No file-backed SQLite handles.
pub mod batches;
use batches::Record;
use super::{
    initialize, temporary_sibling, Account, AccountId, Movement, Result, Store, StoreError, Totals,
};
use crate::ledger::reconciliation::{validate_snapshot, Snapshot};
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM, NONCE_LEN};
use ring::rand::{SecureRandom, SystemRandom};
use rusqlite::{Connection, MAIN_DB};
use std::collections::HashSet;
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;
use tempfile::NamedTempFile;
use uuid::Uuid;
use zeroize::Zeroizing;

const VERSION: u8 = 1; // Encrypted container, independent of SQLite user_version.
const IMPORT_VERSION: u8 = 2;
const SCHEMA_V2: i32 = 2;
const SCHEMA_V3: i32 = 3;
const OPENINGS: &str = "CREATE TABLE opening_balances (
    account_id BLOB PRIMARY KEY REFERENCES accounts(id),
    cents INTEGER NOT NULL
) STRICT";
const BY_REFERENCE: &str = "CREATE INDEX by_source_reference \
    ON movements(account_id, source_reference) WHERE source_reference IS NOT NULL";
const MAX_IMAGE: usize = 8 * 1024 * 1024;
const HEADER: usize = 1 + NONCE_LEN;
const TAG: usize = 16;
const MAX_FILE: usize = HEADER + Record::LEN + MAX_IMAGE + TAG;

pub type ImageKey = Zeroizing<[u8; 32]>;

/// Keep the inner store private: its ordinary snapshot API writes plaintext.
pub struct ImageLedger {
    store: Store,
    protection: Protection,
}

struct Protection {
    cipher: LessSafeKey,
    id: Uuid,
}

impl Protection {
    fn new(id: Uuid, key: ImageKey) -> Result<Self> {
        if id.is_nil() {
            return Err(StoreError::Invalid);
        }
        let cipher = UnboundKey::new(&AES_256_GCM, &key[..]).map_err(|_| StoreError::Invalid)?;
        Ok(Self {
            cipher: LessSafeKey::new(cipher),
            id,
        })
    }

    fn context(&self, version: u8) -> Aad<Vec<u8>> {
        let mut data = b"expense-tracker/ledger-image".to_vec();
        data.push(version);
        data.extend_from_slice(self.id.as_bytes());
        Aad::from(data)
    }

    fn load(&self, path: &Path) -> Result<(Store, Option<Record>)> {
        let mut file = File::open(path).map_err(|_| StoreError::Invalid)?;
        let meta = file.metadata().map_err(|_| StoreError::Invalid)?;
        if !meta.is_file() || meta.len() > MAX_FILE as u64 || meta.len() <= (HEADER + TAG) as u64 {
            return Err(StoreError::Invalid);
        }
        let mut bytes = Zeroizing::new(vec![0; meta.len() as usize]);
        file.read_exact(&mut bytes).map_err(|_| StoreError::Invalid)?;
        let version = bytes[0];
        if !matches!(version, VERSION | IMPORT_VERSION)
            || file.read(&mut [0]).map_err(|_| StoreError::Invalid)? != 0
        {
            return Err(StoreError::Invalid);
        }
        let nonce = Nonce::try_assume_unique_for_key(&bytes[1..HEADER])
            .map_err(|_| StoreError::Invalid)?;
        let payload = self
            .cipher
            .open_in_place(nonce, self.context(version), &mut bytes[HEADER..])
            .map_err(|_| StoreError::Invalid)?;
        let mut image = &payload[..];
        let record = if version == IMPORT_VERSION {
            Some(Record::decode(&mut image)?)
        } else {
            None
        };
        if image.is_empty() || image.len() > MAX_IMAGE {
            return Err(StoreError::Invalid);
        }
        let mut db = Connection::open_in_memory()?;
        configure(&db)?;
        db.deserialize_read_exact(MAIN_DB, image, image.len(), false)?;
        configure(&db)?;
        let copy = Store { db };
        let schema = super::schema_version(&copy.db)?;
        match schema {
            super::VERSION => super::validate_schema(&copy.db)?,
            SCHEMA_V2 => validate_v2(&copy.db)?,
            SCHEMA_V3 => validate_v3(&copy.db)?,
            _ => return Err(StoreError::Unsupported),
        }
        copy.check_integrity()?;
        for account in copy.accounts()? {
            if schema == SCHEMA_V3 {
                check_closes(&copy.db, account.id)?;
            } else {
                Totals::for_account(account.id, &copy.movements(account.id)?)
                    .map_err(|_| StoreError::Invalid)?;
            }
        }
        Ok((copy, record))
    }
}

impl ImageLedger {
    pub fn new(id: Uuid, key: ImageKey) -> Result<Self> {
        let protection = Protection::new(id, key)?;
        let mut db = Connection::open_in_memory()?;
        configure(&db)?;
        initialize(&mut db)?;
        Ok(Self {
            store: Store { db },
            protection,
        })
    }

    /// Create a fresh interchange ledger. Each account carries its own signed
    /// opening in cents; no movements or income are generated for these values.
    pub fn with_openings(
        id: Uuid,
        key: ImageKey,
        accounts: &[(Account, i64)],
    ) -> Result<Self> {
        let mut image = Self::new(id, key)?;
        let tx = image.store.db.transaction()?;
        tx.execute(BY_REFERENCE, [])?;
        tx.execute(OPENINGS, [])?;
        tx.pragma_update(None, "user_version", SCHEMA_V3)?;
        for (account, cents) in accounts {
            if account.id.0.is_nil() {
                return Err(StoreError::Invalid);
            }
            Store::insert_in(&tx, std::slice::from_ref(account), &[])?;
            tx.execute(
                "INSERT INTO opening_balances (account_id, cents) VALUES (?, ?)",
                rusqlite::params![account.id.0.as_bytes(), cents],
            )?;
        }
        check_capacity(&tx)?;
        validate_v3(&tx)?;
        tx.commit()?;
        Ok(image)
    }

    /// None means this schema predates opening balances. A missing v3 entry
    /// is an error, never an implicit zero.
    pub fn opening_cents(&self, account: AccountId) -> Result<Option<i64>> {
        match self.schema_version()? {
            super::VERSION | SCHEMA_V2 => Ok(None),
            SCHEMA_V3 => read_opening(&self.store.db, account).map(Some),
            _ => Err(StoreError::Unsupported),
        }
    }

    /// The caller must supply the trusted identity separately from the file.
    pub fn open(path: &Path, id: Uuid, key: ImageKey) -> Result<Self> {
        Ok(Self::open_with_record(path, id, key)?.0)
    }

    fn open_with_record(path: &Path, id: Uuid, key: ImageKey) -> Result<(Self, Option<Record>)> {
        let protection = Protection::new(id, key)?;
        let (store, record) = protection.load(path)?;
        Ok((Self { store, protection }, record))
    }

    pub fn insert(&mut self, accounts: &[Account], rows: &[Movement]) -> Result<()> {
        let has_openings = self.schema_version()? == SCHEMA_V3;
        if has_openings && !accounts.is_empty() {
            return Err(StoreError::Invalid);
        }
        let tx = self.store.db.transaction()?;
        Store::insert_in(&tx, accounts, rows)?;
        check_capacity(&tx)?;
        if has_openings {
            for account in rows.iter().map(|row| row.account_id).collect::<HashSet<_>>() {
                check_closes(&tx, account)?;
            }
        } else {
            check_totals(&tx, rows)?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn schema_version(&self) -> Result<i32> {
        super::schema_version(&self.store.db)
    }

    /// Create a verified rollback point, then publish a separate v2 image.
    /// On failure the original and any completed backup remain independently usable.
    pub fn upgrade(
        source: &Path,
        backup: &Path,
        destination: &Path,
        id: Uuid,
        key: ImageKey,
    ) -> Result<()> {
        let mut image = Self::open(source, id, key)?;
        if image.schema_version()? != super::VERSION {
            return Err(StoreError::Unsupported);
        }
        image.save(backup)?;
        let (baseline, _) = image.protection.load(backup)?;
        migrate(&mut image.store.db)?;
        image.compare_rows(&baseline)?;
        image.save(destination)
    }

    pub fn accounts(&self) -> Result<Vec<Account>> {
        self.store.accounts()
    }

    pub fn movements(&self, id: AccountId) -> Result<Vec<Movement>> {
        self.store.movements(id)
    }

    fn stage(&mut self, path: &Path, record: Option<&Record>) -> Result<NamedTempFile> {
        let db = &mut self.store.db;
        check_capacity(db)?;
        let data = db.serialize(MAIN_DB)?;
        if data.len() > MAX_IMAGE {
            return Err(StoreError::Capacity);
        }
        let mut nonce = [0; NONCE_LEN];
        SystemRandom::new()
            .fill(&mut nonce)
            .map_err(|_| StoreError::Create)?;
        let mut body = Zeroizing::new(Vec::with_capacity(data.len() + Record::LEN));
        let version = if let Some(record) = record {
            record.encode(&mut body);
            IMPORT_VERSION
        } else {
            VERSION
        };
        body.extend_from_slice(&data);
        drop(data);
        let tag = self
            .protection
            .cipher
            .seal_in_place_separate_tag(
                Nonce::assume_unique_for_key(nonce),
                self.protection.context(version),
                &mut body,
            )
            .map_err(|_| StoreError::Create)?;
        let mut file = temporary_sibling(path)?;
        for part in [&[version][..], &nonce, &body, tag.as_ref()] {
            file.write_all(part).map_err(|_| StoreError::Create)?;
        }
        file.as_file().sync_all().map_err(|_| StoreError::Create)?;
        Ok(file)
    }

    /// Primary and backup use the same format, always at fresh destinations.
    pub fn save(&mut self, destination: &Path) -> Result<()> {
        let file = self.verified_stage(destination, None)?;
        file.persist_noclobber(destination)
            .map_err(|_| StoreError::Create)?;
        Ok(())
    }

    fn verified_stage(
        &mut self,
        destination: &Path,
        record: Option<&Record>,
    ) -> Result<NamedTempFile> {
        let file = self.stage(destination, record)?;
        let (copy, stored) = self.protection.load(file.path())?;
        if stored.as_ref() != record || self.schema_version()? != super::schema_version(&copy.db)? {
            return Err(StoreError::Invalid);
        }
        self.compare_rows(&copy)?;
        Ok(file)
    }

    fn compare_rows(&self, copy: &Store) -> Result<()> {
        let accounts = self.accounts()?;
        if accounts != copy.accounts()? {
            return Err(StoreError::Invalid);
        }
        for account in accounts {
            if let Some(expected) = self.opening_cents(account.id)? {
                if read_opening(&copy.db, account.id)? != expected {
                    return Err(StoreError::Invalid);
                }
            }
            if self.movements(account.id)? != copy.movements(account.id)? {
                return Err(StoreError::Invalid);
            }
        }
        Ok(())
    }
}

fn check_capacity(db: &Connection) -> Result<()> {
    let pages: i64 = db.query_row("PRAGMA page_count", [], |row| row.get(0))?;
    let size: i64 = db.query_row("PRAGMA page_size", [], |row| row.get(0))?;
    if pages <= 0 || size <= 0 || pages.saturating_mul(size) > MAX_IMAGE as i64 {
        return Err(StoreError::Capacity);
    }
    Ok(())
}

fn check_totals(db: &Connection, rows: &[Movement]) -> Result<()> {
    // Read each touched account once via by_account. Never net opposite kinds:
    // a valid balance can hide overflow in one of the two totals.
    let mut query = db.prepare("SELECT kind, cents FROM movements WHERE account_id = ?")?;
    let accounts: HashSet<_> = rows.iter().map(|row| row.account_id).collect();
    for id in accounts {
        let mut entries = query.query([id.0.as_bytes()])?;
        let (mut income, mut expenses) = (0_i64, 0_i64);
        while let Some(row) = entries.next()? {
            let bucket = match row.get_ref(0)?.as_str().map_err(|_| StoreError::Invalid)? {
                "income" => &mut income,
                "expense" => &mut expenses,
                _ => return Err(StoreError::Invalid),
            };
            *bucket = bucket.checked_add(row.get(1)?).ok_or(StoreError::Invalid)?;
        }
    }
    Ok(())
}

fn read_opening(db: &Connection, id: AccountId) -> Result<i64> {
    db.query_row(
        "SELECT cents FROM opening_balances WHERE account_id = ?",
        [id.0.as_bytes()],
        |row| row.get(0),
    )
    .map_err(|_| StoreError::Invalid)
}

fn check_closes(db: &Connection, account: AccountId) -> Result<()> {
    validate_snapshot(Snapshot {
        account,
        opening_cents: read_opening(db, account)?,
        rows: &Store::movements_in(db, account)?,
    })
    .map_err(|_| StoreError::Invalid)
}

fn validate_v3(db: &Connection) -> Result<()> {
    super::validate_declarations(
        db,
        &[
            super::ACCOUNTS,
            super::BY_ACCOUNT,
            BY_REFERENCE,
            super::MOVEMENTS,
            OPENINGS,
        ],
    )
}

fn validate_v2(db: &Connection) -> Result<()> {
    if super::schema_version(db)? != SCHEMA_V2 {
        return Err(StoreError::Unsupported);
    }
    super::validate_declarations(
        db,
        &[
            super::ACCOUNTS,
            super::BY_ACCOUNT,
            BY_REFERENCE,
            super::MOVEMENTS,
        ],
    )
}

fn migrate(db: &mut Connection) -> Result<()> {
    let tx = db.transaction()?;
    tx.execute(BY_REFERENCE, [])?;
    tx.pragma_update(None, "user_version", SCHEMA_V2)?;
    check_capacity(&tx)?;
    validate_v2(&tx)?;
    tx.commit()?;
    Ok(())
}

fn configure(db: &Connection) -> Result<()> {
    db.pragma_update(None, "temp_store", "MEMORY")?;
    db.pragma_update(None, "trusted_schema", false)?;
    db.pragma_update(None, "foreign_keys", true)?;
    Ok(())
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod upgrade_tests;

#[cfg(test)]
mod opening_tests;
