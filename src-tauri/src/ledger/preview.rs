//! Pure duplicate evidence for a normalized batch. No row is consumed or removed.
use super::{AccountId, Movement, MovementKind};
use chrono::NaiveDate;
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Copy)]
pub struct Input<'a> {
    pub movement: &'a Movement,
    /// Set only when the source guarantees unique, stable references per account.
    /// An ordinary statement reference does not qualify.
    pub stable_source: Option<&'a str>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    New,
    AlreadyRecorded,
    Review,
    Conflict,
}

/// Zero-based positions in the original, unchanged input slices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Candidate {
    History(usize),
    Batch(usize),
}

pub struct Finding {
    pub decision: Decision,
    pub examples: Vec<Candidate>,
    pub truncated: bool,
}

const LIMIT: usize = 8;

impl Finding {
    fn collect(decision: Decision, candidates: impl Iterator<Item = Candidate>) -> Self {
        let mut examples: Vec<_> = candidates.take(LIMIT + 1).collect();
        let truncated = examples.len() > LIMIT;
        examples.truncate(LIMIT);
        Self {
            decision,
            examples,
            truncated,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Facts<'a> {
    account: AccountId,
    date: NaiveDate,
    income: bool,
    cents: i64,
    description: &'a str,
}

type Identity<'a> = (AccountId, &'a str, &'a str);

impl<'a> Input<'a> {
    fn identity(self) -> Option<Identity<'a>> {
        let source = self.stable_source?;
        let reference = self.movement.source_reference.as_deref()?;
        if source.trim().is_empty() || reference.trim().is_empty() {
            return None;
        }
        Some((self.movement.account_id, source, reference))
    }

    fn facts(self) -> Facts<'a> {
        Facts {
            account: self.movement.account_id,
            date: self.movement.booked_on,
            income: matches!(self.movement.kind, MovementKind::Ingreso),
            cents: self.movement.amount.value(),
            description: &self.movement.raw_description,
        }
    }
}

// One differing witness suffices: every member disagrees with either it or the first.
struct Group<'a> {
    first: Facts<'a>,
    mismatch: Option<Candidate>,
    members: Vec<Candidate>,
}

impl Group<'_> {
    fn classify(&self, current: Candidate, facts: Facts<'_>) -> Finding {
        let others = self.members.iter().copied().filter(|&item| item != current);
        if let Some(different) = self.mismatch {
            let witness = if self.first == facts {
                different
            } else {
                self.members[0]
            };
            return Finding::collect(
                Decision::Conflict,
                std::iter::once(witness).chain(others.filter(|&item| item != witness)),
            );
        }
        let unique = self.members.len() == 2 && matches!(self.members[0], Candidate::History(_));
        let decision = if unique {
            Decision::AlreadyRecorded
        } else {
            Decision::Review
        };
        Finding::collect(decision, others)
    }
}

/// One finding per incoming row, in batch order. Match on trusted identity first.
/// Only incomparable identities can generate weaker exact-fact suggestions.
pub fn preview(history: &[Input<'_>], batch: &[Input<'_>]) -> Vec<Finding> {
    let mut identities = HashMap::new();
    // Partitioning by source skips even very large groups of distinct stable IDs
    // without scanning them. None is the bucket for all unverified references.
    let mut evidence: HashMap<Facts, BTreeMap<Option<&str>, Vec<Candidate>>> = HashMap::new();
    let recorded = history
        .iter()
        .enumerate()
        .map(|(i, row)| (Candidate::History(i), row));
    let incoming = batch
        .iter()
        .enumerate()
        .map(|(i, row)| (Candidate::Batch(i), row));
    for (position, row) in recorded.chain(incoming) {
        let facts = row.facts();
        let identity = row.identity();
        if let Some(key) = identity {
            let group = identities.entry(key).or_insert_with(|| Group {
                first: facts,
                mismatch: None,
                members: Vec::new(),
            });
            if group.first != facts {
                group.mismatch.get_or_insert(position);
            }
            group.members.push(position);
        }
        let buckets = evidence.entry(facts).or_default();
        buckets.entry(identity.map(|key| key.1)).or_default().push(position);
    }

    let mut findings = Vec::with_capacity(batch.len());
    for (i, row) in batch.iter().enumerate() {
        let current = Candidate::Batch(i);
        let identity = row.identity();
        if let Some(key) = identity {
            let group = &identities[&key];
            if group.members.len() > 1 {
                findings.push(group.classify(current, row.facts()));
                continue;
            }
        }
        let source = identity.map(|key| key.1);
        let candidates = evidence[&row.facts()]
            .iter()
            .filter(|(other, _)| source.is_none() || **other != source)
            .flat_map(|(_, rows)| rows.iter().copied())
            .filter(|&item| item != current);
        let mut finding = Finding::collect(Decision::Review, candidates);
        if finding.examples.is_empty() {
            finding.decision = Decision::New;
        }
        findings.push(finding);
    }
    findings
}

#[cfg(test)]
mod tests;
