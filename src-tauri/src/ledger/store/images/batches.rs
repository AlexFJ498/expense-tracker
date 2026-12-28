//! Recoverable batches in a trusted, single-writer directory of immutable images.
use super::{ImageKey, ImageLedger, StoreError, MAX_FILE};
use crate::ledger::preview::{preview, Decision, Finding, Input};
use crate::ledger::reconciliation::{reconcile, Snapshot};
use crate::ledger::{AccountId, Movement};
use ring::digest::{digest, SHA256};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use uuid::Uuid;

mod timeline;
pub use timeline::{Timeline, TimelineEntry};

#[derive(Debug, thiserror::Error)]
pub enum BatchError {
    #[error("The ledger version is no longer current")]
    Stale,
    #[error("Invalid history page")]
    InvalidPage,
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
        if self.latest_number()? != self.number {
            return Err(BatchError::Stale);
        }
        self.next()
    }

    pub fn open(&self, key: ImageKey) -> Result<ImageLedger> {
        Ok(self.load(key)?.0)
    }

    fn load(&self, key: ImageKey) -> Result<(ImageLedger, Option<Record>)> {
        let (ledger, record) = ImageLedger::open_with_record(&self.path(), self.id, key)?;
        if record.as_ref().is_some_and(|r| r.generation != self.number) {
            return Err(BatchError::Stale);
        }
        Ok((ledger, record))
    }

    /// Older imports remain inspectable; only the unchanged tip may be reversed.
    /// Ordinary images (including reversals) carry no import receipt.
    pub fn receipt(&self, key: ImageKey) -> Result<Option<Receipt>> {
        let (_, Some(record)) = self.load(key.clone())? else {
            return Ok(None);
        };
        let previous = Self {
            number: self.number.checked_sub(1).ok_or(BatchError::Stale)?,
            ..self.clone()
        };
        let before = Version { slot: previous, hash: record.previous };
        before.check()?;
        before.slot.open(key)?;
        let after = Version { slot: self.clone(), hash: fingerprint(&self.path())? };
        Ok(Some(Receipt { record, before, after }))
    }

    pub fn preview(&self, key: ImageKey, account: AccountId, rows: Vec<Movement>) -> Result<Plan> {
        let ledger = self.open(key)?;
        if account.0.is_nil() || !ledger.accounts()?.iter().any(|a| a.id == account)
            || rows.iter().any(|row| row.account_id != account || row.id.0.is_nil())
        {
            return Err(BatchError::Review);
        }
        let history = ledger.movements(account)?;
        let opening = ledger.opening_cents(account)?;
        // Stored references have no trusted provider namespace.
        let findings = preview(&inputs(&history), &inputs(&rows));
        let base = Version {
            slot: self.clone(),
            hash: fingerprint(&self.path())?,
        };
        Ok(Plan {
            base,
            account,
            opening,
            rows,
            history,
            findings,
        })
    }
}

fn inputs(rows: &[Movement]) -> Vec<Input<'_>> {
    rows.iter().map(|movement| Input { movement, stable_source: None }).collect()
}

// Pin the complete encrypted image, including changes outside the selected account.
fn fingerprint(path: &Path) -> Result<[u8; 32]> {
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|file| file.take(MAX_FILE as u64 + 1).read_to_end(&mut bytes))
        .map_err(|_| BatchError::Stale)?;
    if bytes.len() > MAX_FILE {
        return Err(BatchError::Stale);
    }
    digest(&SHA256, &bytes).as_ref().try_into().map_err(|_| BatchError::Stale)
}

#[derive(Clone)]
struct Version {
    slot: Generation,
    hash: [u8; 32],
}

impl Version {
    fn check(&self) -> Result<()> {
        if fingerprint(&self.slot.path())? != self.hash {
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
    opening: Option<i64>,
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
        let actual_opening = ledger.opening_cents(account)?;
        if actual_opening != self.opening {
            return Err(BatchError::Mismatch);
        }
        // Legacy images have no absolute opening: compare relative flows only.
        let report = reconcile(
            Snapshot {
                account,
                opening_cents: self.opening.unwrap_or(0),
                rows: &expected,
            },
            Snapshot {
                account,
                opening_cents: actual_opening.unwrap_or(0),
                rows: &actual,
            },
        )
        .map_err(|_| BatchError::Mismatch)?;
        if !report.matches() {
            return Err(BatchError::Mismatch);
        }

        // Capture the verified successor before publishing: no fallible read after commit.
        let path = slot.path();
        let record = Record {
            id: Uuid::new_v4(),
            account,
            generation: slot.number,
            counts: (accepted.len(), choices.len() - accepted.len()),
            previous: self.base.hash,
        };
        let file = ledger.verified_stage(&path, Some(&record))?;
        let hash = fingerprint(file.path())?;
        let receipt = Receipt {
            record,
            before: self.base.clone(),
            after: Version { slot, hash },
        };
        file.persist_noclobber(path).map_err(|_| BatchError::Stale)?;
        Ok(receipt)
    }
}

/// Fixed-width encrypted prefix. UUID bytes and big-endian unsigned integers.
#[derive(PartialEq, Eq)]
pub(super) struct Record {
    id: Uuid,
    account: AccountId,
    generation: u64,
    counts: (usize, usize),
    previous: [u8; 32],
}

impl Record {
    pub(super) const LEN: usize = 16 + 16 + 8 + 8 + 8 + 32;

    pub(super) fn encode(&self, body: &mut Vec<u8>) {
        body.extend_from_slice(self.id.as_bytes());
        body.extend_from_slice(self.account.0.as_bytes());
        body.extend_from_slice(&self.generation.to_be_bytes());
        body.extend_from_slice(&(self.counts.0 as u64).to_be_bytes());
        body.extend_from_slice(&(self.counts.1 as u64).to_be_bytes());
        body.extend_from_slice(&self.previous);
    }

    pub(super) fn decode(bytes: &mut &[u8]) -> super::Result<Self> {
        fn take<const N: usize>(bytes: &mut &[u8]) -> super::Result<[u8; N]> {
            let mut field = [0; N];
            bytes.read_exact(&mut field).map_err(|_| StoreError::Invalid)?;
            Ok(field)
        }
        let id = Uuid::from_bytes(take(bytes)?);
        let account = AccountId(Uuid::from_bytes(take(bytes)?));
        let generation = u64::from_be_bytes(take(bytes)?);
        let imported = usize::try_from(u64::from_be_bytes(take(bytes)?))
            .map_err(|_| StoreError::Invalid)?;
        let skipped = usize::try_from(u64::from_be_bytes(take(bytes)?))
            .map_err(|_| StoreError::Invalid)?;
        if id.is_nil() || account.0.is_nil() || generation == 0 || imported == 0
            || imported.checked_add(skipped).is_none()
        {
            return Err(StoreError::Invalid);
        }
        Ok(Self {
            id,
            account,
            generation,
            counts: (imported, skipped),
            previous: take(bytes)?,
        })
    }
}

pub struct Receipt {
    record: Record,
    before: Version,
    after: Version,
}

impl Receipt {
    pub fn id(&self) -> Uuid {
        self.record.id
    }

    pub fn account(&self) -> AccountId {
        self.record.account
    }

    /// Imported and skipped row counts, respectively.
    pub fn counts(&self) -> (usize, usize) {
        self.record.counts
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
