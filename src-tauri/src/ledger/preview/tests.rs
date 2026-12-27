use super::*;
use super::super::{EuroCents, MovementId};
use Candidate::{Batch, History};
use Decision::{AlreadyRecorded, Conflict, New, Review};
use uuid::Uuid;

fn charge(reference: &str) -> Movement {
    Movement {
        id: MovementId(Uuid::new_v4()),
        account_id: AccountId(Uuid::from_u128(1)),
        source_reference: Some(reference.into()),
        booked_on: NaiveDate::from_ymd_opt(2026, 6, 29).unwrap(),
        kind: MovementKind::Gasto,
        amount: EuroCents::try_from(101).unwrap(),
        raw_description: "Synthetic bakery".into(),
        category: None,
        necessary: None,
    }
}

fn stable(row: &Movement) -> Input<'_> {
    Input { movement: row, stable_source: Some("synthetic") }
}

#[test]
fn overlapping_reimport_ignores_local_ids_and_reclassification_but_keeps_twins() {
    let a = charge("A");
    let b = charge("B");
    let mut previous = charge("A");
    previous.category = Some("Groceries".into());
    previous.necessary = Some(true);
    let incoming = [stable(&b), stable(&a)];
    let first = preview(&[], &incoming);
    assert_eq!([first[0].decision, first[1].decision], [New, New]);
    let overlap = preview(&[stable(&previous)], &incoming);
    assert_eq!(overlap[0].decision, New);
    assert_eq!(overlap[1].decision, AlreadyRecorded);
    assert_eq!(overlap[1].examples, [History(0)]);
    let repeat = preview(&[stable(&previous), stable(&b)], &incoming);
    assert!(repeat.iter().all(|item| item.decision == AlreadyRecorded));
}

#[test]
fn matching_raw_references_without_guarantees_are_only_suggestions() {
    let a = charge("A");
    let mut missing = charge("A");
    missing.source_reference = None;
    let blank = charge("  ");
    for weak in [
        Input { movement: &a, stable_source: None },
        Input { movement: &a, stable_source: Some(" ") },
        Input { movement: &a, stable_source: Some("other") },
        stable(&missing),
        stable(&blank),
    ] {
        let result = preview(&[stable(&a)], &[weak]);
        assert_eq!(result[0].decision, Review);
        assert_eq!(result[0].examples, [History(0)]);
        assert_eq!(preview(&[weak], &[stable(&a)])[0].decision, Review);
    }
    let raw = Input { movement: &a, stable_source: None };
    let result = preview(&[raw], &[raw, raw]);
    assert_eq!(result[0].examples, [History(0), Batch(1)]);
    assert_eq!(result[1].examples, [History(0), Batch(0)]);
    assert!(!result[0].truncated);
}

#[test]
fn stable_identity_is_account_scoped_and_checks_every_fact() {
    let a = charge("A");
    let mut changed = vec![a.clone(); 5];
    changed[0].amount = EuroCents::try_from(102).unwrap();
    changed[1].kind = MovementKind::Ingreso;
    changed[2].booked_on = a.booked_on.succ_opt().unwrap();
    changed[3].raw_description.push(' ');
    changed[4].account_id = AccountId(Uuid::from_u128(2));
    for (index, row) in changed.iter().enumerate() {
        let expected = if index == 4 { New } else { Conflict };
        assert_eq!(preview(&[stable(&a)], &[stable(row)])[0].decision, expected);
        let weak = Input { movement: row, stable_source: None };
        assert_eq!(preview(&[stable(&a)], &[weak])[0].decision, New);
    }
}

#[test]
fn repeated_id_never_consumes_the_same_record_twice() {
    let a = charge("A");
    let row = stable(&a);
    for result in [preview(&[row, row], &[row]), preview(&[row], &[row, row])] {
        assert!(result.iter().all(|item| item.decision == Review));
    }
    let mut other = a.clone();
    other.amount = EuroCents::try_from(100).unwrap();
    let conflict = preview(&[], &[row, stable(&other)]);
    assert_eq!(conflict[0].decision, Conflict);
    assert_eq!(conflict[0].examples, [Batch(1)]);
    assert_eq!(conflict[1].examples, [Batch(0)]);
}

#[test]
fn late_conflict_survives_the_example_limit() {
    let a = charge("A");
    let mut changed = a.clone();
    changed.amount = EuroCents::try_from(102).unwrap();
    let mut history = vec![stable(&a); 1_000];
    history.push(stable(&changed));
    let item = &preview(&history, &[stable(&a)])[0];
    assert_eq!(item.decision, Conflict);
    assert!(item.truncated);
    assert_eq!(item.examples.len(), LIMIT);
    assert!(item.examples.contains(&History(1_000)));
}

#[test]
fn large_weak_batch_has_bounded_deterministic_evidence() {
    let a = charge("A");
    let rows = vec![Input { movement: &a, stable_source: None }; 10_000];
    let result = preview(&[], &rows);
    assert_eq!(result.len(), rows.len());
    assert_eq!(result[0].examples[0], Batch(1));
    for item in result {
        assert_eq!(item.decision, Review);
        assert!(item.truncated);
        assert_eq!(item.examples.len(), LIMIT);
    }
}
