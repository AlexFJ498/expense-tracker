use super::{BatchError, Generation, ImageKey, Receipt, Result};
use std::path::Path;
use uuid::Uuid;

const MAX_PAGE: usize = 20;

pub struct Timeline {
    pub latest: Generation,
    pub entries: Vec<TimelineEntry>,
    /// Inclusive starting generation of the next older page.
    pub next: Option<u64>,
}

pub struct TimelineEntry {
    pub number: u64,
    /// None denotes an ordinary snapshot, which also includes reversals.
    pub receipt: Option<Receipt>,
}

impl Generation {
    pub fn number(&self) -> u64 {
        self.number
    }

    /// Read only the requested page, the tip, and their direct import links.
    /// Supply None to start at the newest retained generation.
    pub fn timeline(
        directory: &Path,
        id: Uuid,
        key: ImageKey,
        start: Option<u64>,
        limit: usize,
    ) -> Result<Timeline> {
        if !(1..=MAX_PAGE).contains(&limit) {
            return Err(BatchError::InvalidPage);
        }
        let mut latest = Self::new(directory, id, 0)?;
        latest.number = latest.latest_number()?;
        let first = start.unwrap_or(latest.number);
        if first > latest.number {
            return Err(BatchError::InvalidPage);
        }
        if first != latest.number {
            // Never serve older data as though the current tip were healthy.
            latest.receipt(key.clone())?;
        }

        let mut entries = Vec::with_capacity(limit);
        let mut next = Some(first);
        while let Some(number) = next {
            let slot = Self {
                number,
                ..latest.clone()
            };
            entries.push(TimelineEntry {
                number,
                receipt: slot.receipt(key.clone())?,
            });
            next = number.checked_sub(1);
            if entries.len() == limit {
                break;
            }
        }
        Ok(Timeline {
            latest,
            entries,
            next,
        })
    }

    pub(super) fn latest_number(&self) -> Result<u64> {
        let prefix = format!("{}-", self.id);
        let mut count = 0_u64;
        let mut highest = 0_u64;
        for entry in self.directory.read_dir().map_err(|_| BatchError::Stale)? {
            let entry = entry.map_err(|_| BatchError::Stale)?;
            let name = entry.file_name();
            let original = name.to_string_lossy();
            let lower = original.to_ascii_lowercase();
            let Some(slot) = lower
                .strip_prefix(&prefix)
                .and_then(|s| s.strip_suffix(".image"))
            else {
                continue;
            };
            let number = slot.parse::<u64>().map_err(|_| BatchError::Stale)?;
            if original != format!("{prefix}{number}.image")
                || !entry.file_type().map_err(|_| BatchError::Stale)?.is_file()
            {
                return Err(BatchError::Stale);
            }
            count = count.checked_add(1).ok_or(BatchError::Stale)?;
            highest = highest.max(number);
        }
        // Canonical names are unique in the immutable directory. Counting them
        // proves continuity from zero without iterating up to an untrusted ID.
        if count.checked_sub(1) != Some(highest) {
            return Err(BatchError::Stale);
        }
        Ok(highest)
    }
}
