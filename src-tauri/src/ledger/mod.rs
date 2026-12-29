//! Isolated EUR ledger. Booking amounts are unsigned in meaning; kind determines sign.
pub mod custody;
pub mod interchange;
pub mod preview;
pub mod recovery;
pub mod store;
pub mod reconciliation;
pub mod summary;

pub use crate::models::MovementKind;
use chrono::NaiveDate;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AccountId(pub Uuid);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    pub id: AccountId,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MovementId(pub Uuid);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EuroCents(i64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum AmountError {
    #[error("Movement amounts cannot be negative")]
    Negative,
    #[error("Total exceeds the supported range in cents")]
    Overflow,
}

impl TryFrom<i64> for EuroCents {
    type Error = AmountError;

    fn try_from(value: i64) -> Result<Self, Self::Error> {
        if value < 0 {
            return Err(AmountError::Negative);
        }
        Ok(Self(value))
    }
}

impl EuroCents {
    pub fn value(self) -> i64 {
        self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Movement {
    pub id: MovementId,
    pub account_id: AccountId,
    pub source_reference: Option<String>,
    pub booked_on: NaiveDate,
    pub kind: MovementKind,
    pub amount: EuroCents,
    pub raw_description: String,
    pub category: Option<String>,
    pub necessary: Option<bool>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Totals {
    income: i64,
    expenses: i64,
}

impl Totals {
    pub fn for_account(id: AccountId, rows: &[Movement]) -> Result<Self, AmountError> {
        let mut totals = Self::default();
        for row in rows.iter().filter(|row| row.account_id == id) {
            let bucket = match row.kind {
                MovementKind::Ingreso => &mut totals.income,
                MovementKind::Gasto => &mut totals.expenses,
            };
            *bucket = bucket
                .checked_add(row.amount.value())
                .ok_or(AmountError::Overflow)?;
        }
        Ok(totals)
    }

    pub fn income_cents(self) -> i64 {
        self.income
    }

    pub fn expense_cents(self) -> i64 {
        self.expenses
    }

    pub fn balance_cents(self) -> i64 {
        // Both totals are nonnegative i64 values, so their difference always fits.
        self.income - self.expenses
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ACCOUNT: AccountId = AccountId(Uuid::from_u128(1));

    fn row(id: u128, kind: MovementKind, cents: i64) -> Movement {
        Movement {
            id: MovementId(Uuid::from_u128(id)),
            account_id: ACCOUNT,
            source_reference: None,
            booked_on: NaiveDate::from_ymd_opt(2024, 2, 29).unwrap(),
            kind,
            amount: EuroCents::try_from(cents).unwrap(),
            raw_description: "Synthetic purchase".into(),
            category: None,
            necessary: None,
        }
    }

    #[test]
    fn rejects_negative_amounts_before_applying_kind() {
        assert_eq!(EuroCents::try_from(-1), Err(AmountError::Negative));
        assert_eq!(EuroCents::try_from(0), Ok(EuroCents(0)));
    }

    #[test]
    fn totals_count_distinct_purchases_without_mixing_accounts() {
        let other = AccountId(Uuid::from_u128(2));
        let rows = [
            row(10, MovementKind::Ingreso, 29),
            row(11, MovementKind::Gasto, 15),
            row(12, MovementKind::Gasto, 15),
            Movement {
                account_id: other,
                ..row(13, MovementKind::Ingreso, 500)
            },
        ];
        let totals = Totals::for_account(ACCOUNT, &rows).unwrap();
        assert_eq!(totals.income_cents(), 29);
        assert_eq!(totals.expense_cents(), 30);
        assert_eq!(totals.balance_cents(), -1);
        assert_eq!(Totals::for_account(other, &rows).unwrap().balance_cents(), 500);
        assert_eq!(Totals::for_account(ACCOUNT, &[]).unwrap(), Totals::default());
    }

    #[test]
    fn each_total_must_fit_even_if_the_balance_would_fit() {
        for kind in [MovementKind::Ingreso, MovementKind::Gasto] {
            let rows = [
                row(10, MovementKind::Ingreso, i64::MAX),
                row(11, MovementKind::Gasto, i64::MAX),
                row(12, kind, 1),
            ];
            assert_eq!(Totals::for_account(ACCOUNT, &rows), Err(AmountError::Overflow));
        }
    }
}
