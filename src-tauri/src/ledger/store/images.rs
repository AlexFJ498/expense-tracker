//! Bounded encrypted images for synthetic ledgers. No file-backed SQLite handles.
use super::{
    initialize, temporary_sibling, Account, AccountId, Movement, Result, Store, StoreError, Totals,
};
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM, NONCE_LEN};
use ring::rand::{SecureRandom, SystemRandom};
use rusqlite::{Connection, MAIN_DB};
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;
use tempfile::NamedTempFile;
use uuid::Uuid;
use zeroize::Zeroizing;

const VERSION: u8 = 1;
const MAX_IMAGE: usize = 8 * 1024 * 1024;
const HEADER: usize = 1 + NONCE_LEN;
const TAG: usize = 16;
const MAX_FILE: usize = HEADER + MAX_IMAGE + TAG;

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

    fn context(&self) -> Aad<Vec<u8>> {
        let mut data = b"expense-tracker/ledger-image".to_vec();
        data.push(VERSION);
        data.extend_from_slice(self.id.as_bytes());
        Aad::from(data)
    }

    fn load(&self, path: &Path) -> Result<Store> {
        let mut file = File::open(path).map_err(|_| StoreError::Invalid)?;
        let meta = file.metadata().map_err(|_| StoreError::Invalid)?;
        if !meta.is_file() || meta.len() > MAX_FILE as u64 || meta.len() <= (HEADER + TAG) as u64 {
            return Err(StoreError::Invalid);
        }
        let mut bytes = Zeroizing::new(vec![0; meta.len() as usize]);
        file.read_exact(&mut bytes).map_err(|_| StoreError::Invalid)?;
        if bytes[0] != VERSION || file.read(&mut [0]).map_err(|_| StoreError::Invalid)? != 0 {
            return Err(StoreError::Invalid);
        }
        let nonce = Nonce::try_assume_unique_for_key(&bytes[1..HEADER])
            .map_err(|_| StoreError::Invalid)?;
        let image = self
            .cipher
            .open_in_place(nonce, self.context(), &mut bytes[HEADER..])
            .map_err(|_| StoreError::Invalid)?;
        let mut db = Connection::open_in_memory()?;
        configure(&db)?;
        db.deserialize_read_exact(MAIN_DB, &image[..], image.len(), false)?;
        configure(&db)?;
        let copy = Store { db };
        copy.check_database()?;
        for account in copy.accounts()? {
            Totals::for_account(account.id, &copy.movements(account.id)?)
                .map_err(|_| StoreError::Invalid)?;
        }
        Ok(copy)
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

    /// The caller must supply the trusted identity separately from the file.
    pub fn open(path: &Path, id: Uuid, key: ImageKey) -> Result<Self> {
        let protection = Protection::new(id, key)?;
        let store = protection.load(path)?;
        Ok(Self { store, protection })
    }

    pub fn insert(&mut self, accounts: &[Account], rows: &[Movement]) -> Result<()> {
        self.store.insert(accounts, rows)
    }

    pub fn accounts(&self) -> Result<Vec<Account>> {
        self.store.accounts()
    }

    pub fn movements(&self, id: AccountId) -> Result<Vec<Movement>> {
        self.store.movements(id)
    }

    fn stage(&mut self, path: &Path) -> Result<NamedTempFile> {
        let db = &mut self.store.db;
        let pages: i64 = db.query_row("PRAGMA page_count", [], |row| row.get(0))?;
        let size: i64 = db.query_row("PRAGMA page_size", [], |row| row.get(0))?;
        if pages <= 0 || size <= 0 || pages.saturating_mul(size) > MAX_IMAGE as i64 {
            return Err(StoreError::Invalid);
        }
        let data = db.serialize(MAIN_DB)?;
        if data.len() > MAX_IMAGE {
            return Err(StoreError::Invalid);
        }
        let mut nonce = [0; NONCE_LEN];
        SystemRandom::new()
            .fill(&mut nonce)
            .map_err(|_| StoreError::Create)?;
        let mut body = Zeroizing::new(data.to_vec());
        drop(data);
        let tag = self
            .protection
            .cipher
            .seal_in_place_separate_tag(
                Nonce::assume_unique_for_key(nonce),
                self.protection.context(),
                &mut body,
            )
            .map_err(|_| StoreError::Create)?;
        let mut file = temporary_sibling(path)?;
        for part in [&[VERSION][..], &nonce, &body, tag.as_ref()] {
            file.write_all(part).map_err(|_| StoreError::Create)?;
        }
        file.as_file().sync_all().map_err(|_| StoreError::Create)?;
        Ok(file)
    }

    /// Primary and backup use the same format, always at fresh destinations.
    pub fn save(&mut self, destination: &Path) -> Result<()> {
        let file = self.stage(destination)?;
        let copy = self.protection.load(file.path())?;
        let accounts = self.accounts()?;
        if accounts != copy.accounts()? {
            return Err(StoreError::Invalid);
        }
        for account in accounts {
            if self.movements(account.id)? != copy.movements(account.id)? {
                return Err(StoreError::Invalid);
            }
        }
        file.persist_noclobber(destination)
            .map_err(|_| StoreError::Create)?;
        Ok(())
    }
}

fn configure(db: &Connection) -> Result<()> {
    db.pragma_update(None, "temp_store", "MEMORY")?;
    db.pragma_update(None, "trusted_schema", false)?;
    db.pragma_update(None, "foreign_keys", true)?;
    Ok(())
}

#[cfg(test)]
mod tests;
