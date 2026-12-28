use super::*;
use crate::ledger::{recovery::LedgerKey, store::images::ImageLedger, Account, EuroCents};
use chrono::NaiveDate;
use uuid::Uuid;

const ACCOUNT: AccountId = AccountId(Uuid::from_u128(1));

fn charge(id: u128, cents: i64) -> Movement {
    Movement {
        id: MovementId(Uuid::from_u128(id)),
        account_id: ACCOUNT,
        source_reference: Some("repeated".into()),
        booked_on: NaiveDate::from_ymd_opt(2024, 12, 31).unwrap(),
        kind: MovementKind::Gasto,
        amount: EuroCents::try_from(cents).unwrap(),
        raw_description: "  Synthetic café  ".into(),
        category: Some("Food".into()),
        necessary: None,
    }
}

fn snapshot(opening_cents: i64, rows: &[Movement]) -> Snapshot<'_> {
    Snapshot {
        account: ACCOUNT,
        opening_cents,
        rows,
    }
}

#[test]
fn encrypted_roundtrip_preserves_twins_and_calendar_closes_regardless_of_order() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("candidate");
    let id = Uuid::new_v4();
    let key = LedgerKey::generate().unwrap().into_image_key();
    let mut image = ImageLedger::new(id, key.clone()).unwrap();
    let account = Account {
        id: ACCOUNT,
        name: "Synthetic".into(),
    };
    let mut income = charge(3, 500);
    income.kind = MovementKind::Ingreso;
    income.booked_on = NaiveDate::from_ymd_opt(2025, 1, 1).unwrap();
    let rows = [income, charge(2, 101), charge(1, 101)];
    image.insert(&[account], &rows).unwrap();
    image.save(&path).unwrap();
    drop(image);
    let reopened = ImageLedger::open(&path, id, key).unwrap();
    let actual = reopened.movements(ACCOUNT).unwrap();
    let report = reconcile(snapshot(-100, &rows), snapshot(-100, &actual)).unwrap();
    assert!(report.matches());
    assert_eq!(report.actual.total.count, 3);
    assert_eq!(report.actual.total.closing_cents, 198);
    let first = &report.actual.months[&(2024, 12)];
    assert_eq!(first.count, 2);
    assert_eq!(first.expense_cents, 202);
    assert_eq!(first.closing_cents, -302);
    assert_eq!(report.actual.years[&2024], *first);
    let next = &report.actual.months[&(2025, 1)];
    assert_eq!(next.income_cents, 500);
    assert_eq!(next.closing_cents, 198);
    assert_eq!(report.actual.years[&2025], *next);
}

#[test]
fn same_totals_cannot_hide_missing_twins_extras_or_compensating_cents() {
    let rows = [charge(1, 100), charge(2, 100), charge(3, 100)];
    let actual = [charge(4, 100), charge(3, 101), charge(1, 99)];
    let report = reconcile(snapshot(0, &rows), snapshot(0, &actual)).unwrap();
    assert_eq!(report.expected, report.actual);
    assert!(!report.matches());
    assert_eq!(report.missing, [rows[1].id]);
    assert_eq!(report.extra, [actual[0].id]);
    assert_eq!(report.changed, [rows[0].id, rows[2].id]);
}

#[test]
fn one_cent_or_one_nonfinancial_field_blocks_a_match() {
    let rows = [charge(1, 100)];
    let mut variants = vec![rows[0].clone(); 5];
    variants[0].amount = EuroCents::try_from(101).unwrap();
    variants[1].category = None;
    variants[2].necessary = Some(false);
    variants[3].source_reference = None;
    variants[4].raw_description = "Synthetic café".into();
    for row in variants {
        let report = reconcile(snapshot(0, &rows), snapshot(0, &[row])).unwrap();
        assert!(!report.matches());
        assert_eq!(report.changed, [rows[0].id]);
    }
    assert!(!reconcile(snapshot(0, &[]), snapshot(-1, &[])).unwrap().matches());
}

#[test]
fn a_moved_charge_changes_monthly_closes_even_if_the_year_matches() {
    let rows = [charge(1, 100), charge(2, 100)];
    let mut shifted = rows.clone();
    shifted[0].booked_on = NaiveDate::from_ymd_opt(2024, 11, 30).unwrap();
    let report = reconcile(snapshot(0, &rows), snapshot(0, &shifted)).unwrap();
    assert!(!report.matches());
    assert_eq!(report.expected.years, report.actual.years);
    assert_eq!(report.actual.months[&(2024, 11)].closing_cents, -100);
    assert_eq!(report.actual.months[&(2024, 12)].closing_cents, -200);
    assert!(!report.expected.months.contains_key(&(2024, 11)));
}

#[test]
fn invalid_or_ambiguous_identities_fail_on_either_side() {
    let empty = snapshot(0, &[]);
    for id in [Uuid::nil(), Uuid::from_u128(2)] {
        let other = Snapshot { account: AccountId(id), ..empty };
        assert!(reconcile(empty, other).is_err());
    }
    let nil = Snapshot { account: AccountId(Uuid::nil()), ..empty };
    assert!(reconcile(nil, nil).is_err());
    let mut foreign = charge(1, 100);
    foreign.account_id = AccountId(Uuid::from_u128(2));
    for rows in [
        vec![foreign],
        vec![charge(0, 100)],
        vec![charge(1, 100), charge(1, 101)],
    ] {
        assert!(reconcile(empty, snapshot(0, &rows)).is_err());
        assert!(reconcile(snapshot(0, &rows), empty).is_err());
    }
}

#[test]
fn reject_overflow_across_years_or_at_close_but_apply_period_net_once() {
    let mut later = charge(2, 1);
    later.booked_on = NaiveDate::from_ymd_opt(2025, 1, 1).unwrap();
    let rows = [charge(1, i64::MAX), later];
    assert!(reconcile(snapshot(0, &rows), snapshot(0, &rows)).is_err());
    let underflow = snapshot(i64::MIN, &rows[..1]);
    assert!(reconcile(underflow, underflow).is_err());
    let mut balanced = [charge(1, 1), charge(2, 1)];
    balanced[0].kind = MovementKind::Ingreso;
    let valid = snapshot(i64::MAX, &balanced);
    assert!(reconcile(valid, valid).unwrap().matches());
    // Same net, but income alone at the first calendar close cannot fit.
    balanced[1].booked_on = NaiveDate::from_ymd_opt(2025, 1, 1).unwrap();
    let invalid = snapshot(i64::MAX, &balanced);
    assert!(matches!(reconcile(invalid, invalid), Err(ReconcileError::Overflow)));
}
