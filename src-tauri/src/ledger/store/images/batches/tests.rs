use super::super::super::tests::{account, movement};
use super::*;
use crate::ledger::recovery::LedgerKey;
use crate::ledger::EuroCents;
use tempfile::{tempdir, TempDir};
use Choice::{Import, KeepBoth, Skip};

struct Fixture {
    _dir: TempDir,
    base: Generation,
    key: ImageKey,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempdir().unwrap();
        let base = Generation::new(dir.path(), Uuid::new_v4(), 0).unwrap();
        let key = LedgerKey::generate().unwrap().into_image_key();
        let mut ledger = ImageLedger::new(base.id, key.clone()).unwrap();
        ledger.insert(&[account(1), account(2)], &[]).unwrap();
        ledger.save(&base.path()).unwrap();
        Self { _dir: dir, base, key }
    }

    fn plan(&self, rows: Vec<Movement>) -> Plan {
        self.base.preview(self.key.clone(), account(1).id, rows).unwrap()
    }

    fn read(&self, at: &Generation) -> Vec<Movement> {
        at.open(self.key.clone()).unwrap().movements(account(1).id).unwrap()
    }
}

#[test]
fn twins_need_explicit_choices_and_reimport_cannot_silently_add_more() {
    let f = Fixture::new();
    let plan = f.plan(vec![movement(1), movement(2)]);
    assert_eq!(plan.findings()[0].decision, Decision::Review);
    assert!(plan.confirm(f.key.clone(), &[KeepBoth]).is_err());
    assert!(plan.confirm(f.key.clone(), &[Import, Import]).is_err());
    let receipt = plan.confirm(f.key.clone(), &[KeepBoth, KeepBoth]).unwrap();
    assert!(!receipt.id().is_nil());
    assert_eq!(receipt.counts(), (2, 0));
    assert_eq!(f.read(receipt.published()), [movement(1), movement(2)]);
    assert!(plan.confirm(f.key.clone(), &[KeepBoth, KeepBoth]).is_err());
    let replay = receipt.published().preview(
        f.key.clone(), account(1).id, vec![movement(3), movement(4)],
    ).unwrap();
    assert!(matches!(
        replay.confirm(f.key.clone(), &[Skip, Skip]),
        Err(BatchError::NoChanges)
    ));

    let mut next = movement(5);
    next.amount = EuroCents::try_from(102).unwrap();
    let repeat = receipt.published().preview(
        f.key.clone(), account(1).id, vec![movement(3), movement(4), next.clone()],
    ).unwrap();
    assert!(repeat.confirm(f.key.clone(), &[Import; 3]).is_err());
    let second = repeat.confirm(f.key.clone(), &[Skip, Skip, Import]).unwrap();
    assert_eq!(second.counts(), (1, 2));
    assert_eq!(f.read(second.published()), [movement(1), movement(2), next]);
    assert!(receipt.reverse(f.key.clone()).is_err());
    let restored = second.reverse(f.key.clone()).unwrap();
    assert_eq!(f.read(&restored), f.read(receipt.published()));
    assert_eq!(f.read(second.published()).len(), 3);
    assert!(second.reverse(f.key.clone()).is_err());
}

#[test]
fn stale_preview_cannot_drop_changes_in_another_account() {
    let f = Fixture::new();
    let plan = f.plan(vec![movement(1)]);
    let mut changed = f.base.open(f.key.clone()).unwrap();
    let mut row = movement(9);
    row.account_id = account(2).id;
    changed.insert(&[], &[row]).unwrap();
    std::fs::remove_file(f.base.path()).unwrap();
    changed.save(&f.base.path()).unwrap();
    assert!(plan.confirm(f.key.clone(), &[Import]).is_err());
    assert!(!f.base.next().unwrap().path().exists());
}

#[test]
fn reversal_rejects_one_cent_edit_or_changed_baseline() {
    for replace_base in [true, false] {
        let f = Fixture::new();
        let plan = f.plan(vec![movement(1)]);
        let receipt = plan.confirm(f.key.clone(), &[Import]).unwrap();
        let mut edited = f.base.open(f.key.clone()).unwrap();
        let mut row = movement(1);
        row.amount = EuroCents::try_from(102).unwrap();
        edited.insert(&[], &[row.clone()]).unwrap();
        let target = if replace_base { &f.base } else { receipt.published() };
        std::fs::remove_file(target.path()).unwrap();
        edited.save(&target.path()).unwrap();
        assert!(receipt.reverse(f.key.clone()).is_err());
        assert_eq!(f.read(target), [row]);
        assert!(!receipt.published().next().unwrap().path().exists());
    }
}

#[test]
fn missing_successor_does_not_hide_a_later_generation() {
    let f = Fixture::new();
    let plan = f.plan(vec![movement(1)]);
    let receipt = plan.confirm(f.key.clone(), &[Import]).unwrap();
    let next = receipt.published().next().unwrap();
    let later = next.next().unwrap();
    let mut image = receipt.published().open(f.key.clone()).unwrap();
    image.insert(&[], &[movement(2)]).unwrap();
    image.save(&later.path()).unwrap();
    assert!(matches!(receipt.reverse(f.key.clone()), Err(BatchError::Stale)));
    assert!(!next.path().exists());
}

#[test]
fn failed_confirmation_preserves_base_and_occupied_destination() {
    let f = Fixture::new();
    let bad = f.plan(vec![movement(1), movement(1)]);
    assert!(bad.confirm(f.key.clone(), &[KeepBoth, KeepBoth]).is_err());
    let target = f.base.next().unwrap().path();
    assert!(!target.exists());
    let plan = f.plan(vec![movement(1)]);
    std::fs::write(&target, b"occupied").unwrap();
    assert!(plan.confirm(f.key.clone(), &[Import]).is_err());
    assert_eq!(std::fs::read(target).unwrap(), b"occupied");
    assert!(f.read(&f.base).is_empty());
}
