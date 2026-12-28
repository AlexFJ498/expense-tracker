//! Session-only batches in a trusted, single-writer directory of immutable images.
use super::{ImageKey, ImageLedger, StoreError, MAX_FILE};
use crate::ledger::preview::{preview, Decision, Finding, Input};
use crate::ledger::reconciliation::{reconcile, Snapshot};
use crate::ledger::{AccountId, Movement};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use uuid::Uuid;

#[derive(Debug, thiserror::Error)]
pub enum BatchError {
    #[error("The ledger version is no longer current")]
    Stale,
    #[error("Invalid or incomplete import decisions")]
    Review,
    #[error("No movements selected")]
    NoChanges,
    #[error("Import reconciliation failed")]
    Mismatch,
    #[error(transparent)]
    Store(#[from] StoreError),
}

type Result<T> = std::result::Result<T, BatchError>;

#[derive(Clone)]
pub struct Generation {
    directory: PathBuf,
    id: Uuid,
    number: u64,
}

impl Generation {
    pub fn new(directory: &Path, id: Uuid, number: u64) -> Result<Self> {
        let directory = directory.canonicalize().map_err(|_| BatchError::Stale)?;
        if id.is_nil() || !directory.is_dir() {
            return Err(BatchError::Stale);
        }
        Ok(Self { directory, id, number })
    }

    pub fn path(&self) -> PathBuf {
        self.directory.join(format!("{}-{}.image", self.id, self.number))
    }

    fn next(&self) -> Result<Self> {
        let number = self.number.checked_add(1).ok_or(BatchError::Stale)?;
        Ok(Self { number, ..self.clone() })
    }

    // An empty next slot is not enough if intermediate files went missing.
    fn successor(&self) -> Result<Self> {
        let prefix = format!("{}-", self.id);
        for entry in self.directory.read_dir().map_err(|_| BatchError::Stale)? {
            let name = entry.map_err(|_| BatchError::Stale)?.file_name();
            let name = name.to_string_lossy();
            let slot = name.strip_prefix(&prefix).and_then(|s| s.strip_suffix(".image"));
            if let Some(number) = slot {
                if number.parse::<u64>().map_err(|_| BatchError::Stale)? > self.number {
                    return Err(BatchError::Stale);
                }
            }
        }
        self.next()
    }

    pub fn open(&self, key: ImageKey) -> Result<ImageLedger> {
        Ok(ImageLedger::open(&self.path(), self.id, key)?)
    }

    pub fn preview(&self, key: ImageKey, account: AccountId, rows: Vec<Movement>) -> Result<Plan> {
        let ledger = self.open(key)?;
        if account.0.is_nil() || !ledger.accounts()?.iter().any(|a| a.id == account)
            || rows.iter().any(|row| row.account_id != account || row.id.0.is_nil())
        {
            return Err(BatchError::Review);
        }
        let history = ledger.movements(account)?;
        // Stored references have no trusted provider namespace.
        let findings = preview(&inputs(&history), &inputs(&rows));
        let base = Version {
            slot: self.clone(),
            ciphertext: bounded_read(&self.path())?,
        };
        Ok(Plan { base, account, rows, history, findings })
    }
}

fn inputs(rows: &[Movement]) -> Vec<Input<'_>> {
    rows.iter().map(|movement| Input { movement, stable_source: None }).collect()
}

// Pin the complete encrypted image, including changes outside the selected account.
fn bounded_read(path: &Path) -> Result<Arc<Vec<u8>>> {
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|file| file.take(MAX_FILE as u64 + 1).read_to_end(&mut bytes))
        .map_err(|_| BatchError::Stale)?;
    if bytes.len() > MAX_FILE {
        return Err(BatchError::Stale);
    }
    Ok(Arc::new(bytes))
}

#[derive(Clone)]
struct Version {
    slot: Generation,
    ciphertext: Arc<Vec<u8>>,
}

impl Version {
    fn check(&self) -> Result<()> {
        if bounded_read(&self.slot.path())? != self.ciphertext {
            return Err(BatchError::Stale);
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
pub enum Choice {
    Import,
    KeepBoth,
    Skip,
}

pub struct Plan {
    base: Version,
    account: AccountId,
    rows: Vec<Movement>,
    history: Vec<Movement>,
    findings: Vec<Finding>,
}

impl Plan {
    pub fn findings(&self) -> &[Finding] {
        &self.findings
    }

    pub fn history(&self) -> &[Movement] {
        &self.history
    }

    pub fn rows(&self) -> &[Movement] {
        &self.rows
    }

    pub fn confirm(&self, key: ImageKey, choices: &[Choice]) -> Result<Receipt> {
        if choices.len() != self.rows.len() {
            return Err(BatchError::Review);
        }
        let mut accepted = Vec::new();
        for ((row, finding), choice) in self.rows.iter().zip(&self.findings).zip(choices) {
            match (finding.decision, choice) {
                (Decision::New, Choice::Import) | (Decision::Review, Choice::KeepBoth) => {
                    accepted.push(row.clone());
                }
                (Decision::Review | Decision::AlreadyRecorded, Choice::Skip) => {}
                _ => return Err(BatchError::Review),
            }
        }
        if accepted.is_empty() {
            return Err(BatchError::NoChanges);
        }
        self.base.check()?;
        let slot = self.base.slot.successor()?;
        let mut ledger = self.base.slot.open(key)?;
        ledger.insert(&[], &accepted)?;
        let mut expected = self.history.clone();
        expected.extend_from_slice(&accepted);
        let actual = ledger.movements(self.account)?;
        let account = self.account;
        let report = reconcile(
            Snapshot { account, opening_cents: 0, rows: &expected },
            Snapshot { account, opening_cents: 0, rows: &actual },
        ).map_err(|_| BatchError::Mismatch)?;
        if !report.matches() {
            return Err(BatchError::Mismatch);
        }

        // Capture the verified successor before publishing: no fallible read after commit.
        let path = slot.path();
        let file = ledger.verified_stage(&path)?;
        let ciphertext = bounded_read(file.path())?;
        let receipt = Receipt {
            id: Uuid::new_v4(),
            counts: (accepted.len(), choices.len() - accepted.len()),
            before: self.base.clone(),
            after: Version { slot, ciphertext },
        };
        file.persist_noclobber(path).map_err(|_| BatchError::Stale)?;
        Ok(receipt)
    }
}

pub struct Receipt {
    id: Uuid,
    counts: (usize, usize),
    before: Version,
    after: Version,
}

impl Receipt {
    pub fn id(&self) -> Uuid {
        self.id
    }

    /// Imported and skipped row counts, respectively.
    pub fn counts(&self) -> (usize, usize) {
        self.counts
    }

    pub fn published(&self) -> &Generation {
        &self.after.slot
    }

    pub fn reverse(&self, key: ImageKey) -> Result<Generation> {
        self.before.check()?;
        self.after.check()?;
        let restored = self.after.slot.successor()?;
        self.before.slot.open(key)?.save(&restored.path())?;
        Ok(restored)
    }
}

#[cfg(test)]
mod tests;
