//! Trusted synthetic interchange only. No path-based workbook import.
use super::{decode, encode, ImageKey, ImageLedger, MAX_BYTES};
use crate::ledger::reconciliation::{reconcile, Snapshot};
use crate::ledger::store::StoreError;
use ring::digest::{digest, Digest, SHA256};
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, Write};
use std::path::Path;
use tempfile::NamedTempFile;
use uuid::Uuid;

#[derive(Debug, thiserror::Error)]
pub enum PublicationError {
    #[error("Cannot read or publish the interchange file")]
    File,
    #[error("Invalid or changed interchange data")]
    Invalid,
    #[error("Interchange does not match the expected ledger")]
    Mismatch,
    #[error(transparent)]
    Store(#[from] StoreError),
}

type Result<T> = std::result::Result<T, PublicationError>;

/// Only a successful export can provide this session-bound handle.
pub struct Export {
    file: File,
    fingerprint: Digest,
}

fn reread(file: &mut File) -> Result<Vec<u8>> {
    file.rewind().map_err(|_| PublicationError::File)?;
    let mut bytes = Vec::new();
    file.take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| PublicationError::File)?;
    if bytes.len() > MAX_BYTES {
        return Err(PublicationError::Invalid);
    }
    Ok(bytes)
}

/// Publish an unencrypted workbook only at a new destination.
pub fn export(ledger: &ImageLedger, destination: &Path) -> Result<Export> {
    let bytes = encode(ledger).map_err(|_| PublicationError::Invalid)?;
    let parent = destination.parent().ok_or(PublicationError::File)?;
    let mut stage = NamedTempFile::new_in(parent).map_err(|_| PublicationError::File)?;
    stage.write_all(&bytes).map_err(|_| PublicationError::File)?;
    stage.as_file()
        .sync_all()
        .map_err(|_| PublicationError::File)?;
    if reread(stage.as_file_mut())? != bytes {
        return Err(PublicationError::Invalid);
    }
    let fingerprint = digest(&SHA256, &bytes);
    let file = stage
        .persist_noclobber(destination)
        .map_err(|_| PublicationError::File)?;
    Ok(Export { file, fingerprint })
}

impl Export {
    /// Compare to a separately supplied expectation before publishing an
    /// encrypted candidate. No replacement, activation or legacy workbook access.
    pub fn import(
        &mut self,
        expected: &ImageLedger,
        destination: &Path,
        id: Uuid,
        key: ImageKey,
    ) -> Result<()> {
        let bytes = reread(&mut self.file)?;
        if digest(&SHA256, &bytes).as_ref() != self.fingerprint.as_ref() {
            return Err(PublicationError::Invalid);
        }
        let mut candidate = decode(&bytes, id, key).map_err(|_| PublicationError::Invalid)?;
        verify(expected, &candidate)?;
        candidate.save(destination)?;
        Ok(())
    }
}

fn verify(expected: &ImageLedger, actual: &ImageLedger) -> Result<()> {
    if expected.schema_version()? != 3 {
        return Err(PublicationError::Mismatch);
    }
    let mut names: HashMap<_, _> = actual
        .accounts()?
        .into_iter()
        .map(|account| (account.id, account.name))
        .collect();
    for account in expected.accounts()? {
        let id = account.id;
        if names.remove(&id) != Some(account.name) {
            return Err(PublicationError::Mismatch);
        }
        let expected_rows = expected.movements(id)?;
        let actual_rows = actual.movements(id)?;
        let report = reconcile(
            Snapshot {
                account: id,
                opening_cents: expected.opening_cents(id)?.ok_or(PublicationError::Mismatch)?,
                rows: &expected_rows,
            },
            Snapshot {
                account: id,
                opening_cents: actual.opening_cents(id)?.ok_or(PublicationError::Mismatch)?,
                rows: &actual_rows,
            },
        )
        .map_err(|_| PublicationError::Mismatch)?;
        if !report.matches() {
            return Err(PublicationError::Mismatch);
        }
    }
    if !names.is_empty() {
        return Err(PublicationError::Mismatch);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
