use super::super::tests::{account, movement};
use super::batches::{Choice, Generation};
use super::*;
use crate::ledger::recovery::LedgerKey;
use crate::ledger::{EuroCents, MovementKind};
use tempfile::tempdir;

fn key() -> ImageKey {
    LedgerKey::generate().unwrap().into_image_key()
}

#[test]
fn opening_survives_batch_restart_and_reversal_including_empty_accounts() {
    let dir = tempdir().unwrap();
    let id = Uuid::new_v4();
    let key = key();
    let initial = Generation::new(dir.path(), id, 0).unwrap();
    let accounts = [(account(1), -509), (account(2), 0), (account(3), i64::MAX)];
    let mut image = ImageLedger::with_openings(id, key.clone(), &accounts).unwrap();
    image.save(&initial.path()).unwrap();
    drop(image);
    let plan = initial
        .preview(key.clone(), account(1).id, vec![movement(1)])
        .unwrap();
    let receipt = plan.confirm(key.clone(), &[Choice::Import]).unwrap();
    drop(receipt);

    let latest = Generation::new(dir.path(), id, 1).unwrap();
    let imported = latest.open(key.clone()).unwrap();
    assert_eq!(imported.movements(account(1).id).unwrap(), [movement(1)]);
    let receipt = latest.receipt(key.clone()).unwrap().unwrap();
    let restored = receipt.reverse(key.clone()).unwrap().open(key).unwrap();
    assert!(restored.movements(account(1).id).unwrap().is_empty());
    for db in [imported, restored] {
        assert_eq!(db.schema_version().unwrap(), 3);
        assert!(db.movements(account(2).id).unwrap().is_empty());
        for (a, cents) in &accounts {
            assert_eq!(db.opening_cents(a.id).unwrap(), Some(*cents));
        }
    }
}

#[test]
fn opening_unknown_is_not_a_confirmed_zero() {
    let mut image = ImageLedger::new(Uuid::new_v4(), key()).unwrap();
    image.insert(&[account(1)], &[]).unwrap();
    assert_eq!(image.opening_cents(account(1).id).unwrap(), None);
    migrate(&mut image.store.db).unwrap();
    assert_eq!(image.opening_cents(account(1).id).unwrap(), None);
}

#[test]
fn opening_requires_one_known_balance_per_valid_account() {
    let id = Uuid::new_v4();
    assert!(ImageLedger::with_openings(id, key(), &[(account(0), 0)]).is_err());
    let repeated = [(account(1), 1), (account(1), 2)];
    assert!(ImageLedger::with_openings(id, key(), &repeated).is_err());
    let mut image = ImageLedger::with_openings(id, key(), &[(account(1), 0)]).unwrap();
    assert!(image.insert(&[account(2)], &[movement(1)]).is_err());
    assert!(image.movements(account(1).id).unwrap().is_empty());
    assert_eq!(image.accounts().unwrap(), [account(1)]);

    let dir = tempdir().unwrap();
    let path = dir.path().join("invalid");
    image
        .store
        .db
        .execute("DELETE FROM opening_balances", [])
        .unwrap();
    assert!(image.opening_cents(account(1).id).is_err());
    assert!(image.save(&path).is_err());
    assert!(!path.exists());
}

#[test]
fn opening_checks_period_closes_before_commit_and_on_reload() {
    let id = Uuid::new_v4();
    let mut image =
        ImageLedger::with_openings(id, key(), &[(account(1), i64::MIN)]).unwrap();
    let mut later = movement(2);
    later.kind = MovementKind::Ingreso;
    later.booked_on += chrono::Duration::days(1);
    // February would underflow even though the year and final balances fit.
    let rows = [later, movement(1)];
    assert!(image.insert(&[], &rows).is_err());
    assert!(image.movements(account(1).id).unwrap().is_empty());
    image.insert(&[], &rows[..1]).unwrap();
    image.store.insert(&[], &rows[1..]).unwrap();
    let dir = tempdir().unwrap();
    assert!(image.save(&dir.path().join("invalid")).is_err());

    let mut high =
        ImageLedger::with_openings(id, key(), &[(account(1), i64::MAX)]).unwrap();
    let mut income = movement(1);
    income.amount = EuroCents::try_from(1).unwrap();
    income.kind = MovementKind::Ingreso;
    assert!(high.insert(&[], &[income]).is_err());
    assert!(high.movements(account(1).id).unwrap().is_empty());
}
