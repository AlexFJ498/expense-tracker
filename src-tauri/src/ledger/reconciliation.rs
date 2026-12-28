//! Compare normalized snapshots, not bank references or row positions.
use super::{AccountId, Movement, MovementId, MovementKind, Totals};
use chrono::Datelike;
use std::collections::BTreeMap;
use uuid::Uuid;

#[derive(Clone, Copy)]
pub struct Snapshot<'a> {
    pub account: AccountId,
    pub opening_cents: i64,
    pub rows: &'a [Movement],
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum ReconcileError {
    #[error("Invalid or inconsistent account")]
    Account,
    #[error("Missing or repeated movement identity")]
    Identity,
    #[error("Account totals or closing balance out of range")]
    Overflow,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Period {
    pub count: usize,
    pub income_cents: i64,
    pub expense_cents: i64,
    pub closing_cents: i64,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Summary {
    pub opening_cents: i64,
    pub total: Period,
    /// Only periods with recorded movements. Absence does not imply coverage.
    pub months: BTreeMap<(i32, u32), Period>,
    pub years: BTreeMap<i32, Period>,
}

pub struct Report {
    pub account: AccountId,
    pub expected: Summary,
    pub actual: Summary,
    pub missing: Vec<MovementId>,
    pub extra: Vec<MovementId>,
    pub changed: Vec<MovementId>,
}

impl Report {
    /// Equality of the supplied snapshots only, not authorization to activate one.
    pub fn matches(&self) -> bool {
        self.missing.is_empty()
            && self.extra.is_empty()
            && self.changed.is_empty()
            && self.expected == self.actual
    }
}

type Index<'a> = BTreeMap<Uuid, &'a Movement>;

/// IDs must be assigned once before migration and carried through the reload.
/// Differences are ordered by movement ID regardless of input order.
pub fn reconcile(
    expected: Snapshot<'_>,
    actual: Snapshot<'_>,
) -> Result<Report, ReconcileError> {
    let account = expected.account;
    if account.0.is_nil() || account != actual.account {
        return Err(ReconcileError::Account);
    }
    let (expected, source) = summarize(expected)?;
    let (actual, mut remaining) = summarize(actual)?;
    let mut missing = Vec::new();
    let mut changed = Vec::new();
    for (id, row) in source {
        match remaining.remove(&id) {
            None => missing.push(row.id),
            Some(candidate) if candidate != row => changed.push(row.id),
            Some(_) => {}
        }
    }
    Ok(Report {
        account,
        expected,
        actual,
        missing,
        extra: remaining.into_values().map(|row| row.id).collect(),
        changed,
    })
}

/// Validate the same identities and calendar closes used by reconciliation.
pub(super) fn validate_snapshot(snapshot: Snapshot<'_>) -> Result<(), ReconcileError> {
    if snapshot.account.0.is_nil() {
        return Err(ReconcileError::Account);
    }
    summarize(snapshot).map(|_| ())
}

fn summarize(snapshot: Snapshot<'_>) -> Result<(Summary, Index<'_>), ReconcileError> {
    let mut index = Index::new();
    let mut months = BTreeMap::<_, Period>::new();
    let mut years = BTreeMap::<_, Period>::new();
    // Global checked sums bound every nonnegative income/expense subset below.
    let totals = Totals::for_account(snapshot.account, snapshot.rows)
        .map_err(|_| ReconcileError::Overflow)?;
    for row in snapshot.rows {
        if row.account_id != snapshot.account {
            return Err(ReconcileError::Account);
        }
        if row.id.0.is_nil() || index.insert(row.id.0, row).is_some() {
            return Err(ReconcileError::Identity);
        }
        let year = row.booked_on.year();
        let month = row.booked_on.month();
        for period in [
            months.entry((year, month)).or_default(),
            years.entry(year).or_default(),
        ] {
            period.count += 1;
            match row.kind {
                MovementKind::Ingreso => period.income_cents += row.amount.value(),
                MovementKind::Gasto => period.expense_cents += row.amount.value(),
            }
        }
    }
    let opening_cents = snapshot.opening_cents;
    let total = Period {
        count: snapshot.rows.len(),
        income_cents: totals.income_cents(),
        expense_cents: totals.expense_cents(),
        closing_cents: opening_cents
            .checked_add(totals.balance_cents())
            .ok_or(ReconcileError::Overflow)?,
    };
    close_periods(opening_cents, months.values_mut())?;
    close_periods(opening_cents, years.values_mut())?;
    let summary = Summary {
        opening_cents,
        total,
        months,
        years,
    };
    Ok((summary, index))
}

fn close_periods<'a>(
    mut balance: i64,
    periods: impl Iterator<Item = &'a mut Period>,
) -> Result<(), ReconcileError> {
    for period in periods {
        let net = period.income_cents - period.expense_cents;
        balance = balance.checked_add(net).ok_or(ReconcileError::Overflow)?;
        period.closing_cents = balance;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
