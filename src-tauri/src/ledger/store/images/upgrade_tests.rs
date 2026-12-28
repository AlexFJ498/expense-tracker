use super::super::tests::{account, movement};
use super::*;
use crate::ledger::recovery::{LedgerKey, RecoverySecret};
use std::fs;
use tempfile::tempdir;

fn key() -> ImageKey {
    ImageKey::new(*LedgerKey::generate().unwrap().as_bytes())
}

fn seed(path: &Path, id: Uuid, key: ImageKey) {
    let mut image = ImageLedger::new(id, key).unwrap();
    image
        .insert(&[account(1)], &[movement(1), movement(2)])
        .unwrap();
    image.save(path).unwrap();
}

fn check_rows(path: &Path, id: Uuid, key: ImageKey, version: i32) {
    let bytes = fs::read(path).unwrap();
    assert_eq!(bytes[0], 1); // Envelope version, not schema version.
    let marker = b"synthetic-ref";
    assert!(!bytes.windows(marker.len()).any(|s| s == marker));
    let image = ImageLedger::open(path, id, key).unwrap();
    assert_eq!(image.schema_version().unwrap(), version);
    assert_eq!(image.accounts().unwrap(), [account(1)]);
    let rows = image.movements(account(1).id).unwrap();
    assert_eq!(rows, [movement(1), movement(2)]);
    let totals = Totals::for_account(account(1).id, &rows).unwrap();
    assert_eq!(totals.balance_cents(), -202);
}

#[test]
fn upgrade_preserves_duplicate_charges_and_a_standalone_recovery_image() {
    let dir = tempdir().unwrap();
    let source = dir.path().join("source");
    let backup = dir.path().join("backup");
    let target = dir.path().join("target");
    let id = Uuid::new_v4();
    let key = key();
    seed(&source, id, key.clone());
    let original = fs::read(&source).unwrap();

    ImageLedger::upgrade(&source, &backup, &target, id, key.clone()).unwrap();
    assert_eq!(fs::read(&source).unwrap(), original);
    assert_ne!(fs::read(&backup).unwrap(), original);
    check_rows(&target, id, key.clone(), 2);
    let mut v2 = ImageLedger::open(&target, id, key.clone()).unwrap();
    assert!(super::super::validate_schema(&v2.store.db).is_err());
    v2.insert(&[], &[movement(3)]).unwrap();
    let next = dir.path().join("next");
    assert!(ImageLedger::upgrade(&target, &next, &source, id, key.clone()).is_err());
    assert!(!next.exists());

    fs::remove_file(source).unwrap();
    fs::remove_file(target).unwrap();
    check_rows(&backup, id, key, 1);
}

#[test]
fn upgrade_recovers_distinct_snapshots_after_device_loss() {
    let id = Uuid::new_v4();
    let archive = tempdir().unwrap();
    let backup = archive.path().join("before");
    let latest = archive.path().join("latest");
    let envelope = archive.path().join("envelope");

    let offline_secret = {
        let device = tempdir().unwrap();
        let source = device.path().join("source");
        let target = device.path().join("upgraded");
        let ledger_key = LedgerKey::generate().unwrap();
        let (sealed, secret) = ledger_key.seal(id).unwrap();
        fs::write(&envelope, sealed).unwrap();
        let key = ImageKey::new(*ledger_key.as_bytes());
        seed(&source, id, key.clone());
        ImageLedger::upgrade(&source, &backup, &target, id, key.clone()).unwrap();
        let mut v2 = ImageLedger::open(&target, id, key).unwrap();
        v2.insert(&[], &[movement(3)]).unwrap();
        v2.save(&latest).unwrap();
        drop(v2);
        device.close().unwrap();
        secret.into_bytes()
    };

    let sealed = fs::read(envelope).unwrap();
    let unrelated = RecoverySecret::from_bytes(key());
    assert!(unrelated.recover(id, &sealed).is_err());
    let recovered = RecoverySecret::from_bytes(offline_secret)
        .recover(id, &sealed)
        .unwrap();
    let key = ImageKey::new(*recovered.as_bytes());
    check_rows(&backup, id, key.clone(), 1);
    let v2 = ImageLedger::open(&latest, id, key).unwrap();
    assert_eq!(v2.schema_version().unwrap(), 2);
    assert_eq!(v2.accounts().unwrap(), [account(1)]);
    let rows = v2.movements(account(1).id).unwrap();
    assert_eq!(rows, [movement(1), movement(2), movement(3)]);
    let totals = Totals::for_account(account(1).id, &rows).unwrap();
    assert_eq!(totals.balance_cents(), -303);
}

#[test]
fn upgrade_refuses_wrong_key_and_never_clobbers_any_destination() {
    let dir = tempdir().unwrap();
    let source = dir.path().join("source");
    let backup = dir.path().join("backup");
    let target = dir.path().join("target");
    let id = Uuid::new_v4();
    let secret = key();
    seed(&source, id, secret.clone());
    let original = fs::read(&source).unwrap();
    assert!(ImageLedger::upgrade(&source, &backup, &target, id, key()).is_err());
    assert!(!backup.exists() && !target.exists());
    assert!(ImageLedger::upgrade(&source, &source, &target, id, secret.clone()).is_err());
    assert!(!target.exists());

    fs::write(&target, b"occupied").unwrap();
    assert!(ImageLedger::upgrade(&source, &backup, &target, id, secret.clone()).is_err());
    assert_eq!(fs::read(&source).unwrap(), original);
    assert_eq!(fs::read(&target).unwrap(), b"occupied");
    check_rows(&backup, id, secret, 1);
}

#[test]
fn upgrade_rolls_back_both_index_and_version_if_schema_validation_fails() {
    let mut image = ImageLedger::new(Uuid::new_v4(), key()).unwrap();
    let db = &mut image.store.db;
    // Force the final schema check to fail after both writes in the transaction.
    db.execute("CREATE TABLE unexpected (id INTEGER)", [])
        .unwrap();
    assert!(matches!(migrate(db), Err(StoreError::Unsupported)));
    db.execute("DROP TABLE unexpected", []).unwrap();
    super::super::validate_schema(db).unwrap();
}

#[test]
fn upgrade_rejects_authenticated_but_inconsistent_and_future_schemas() {
    let dir = tempdir().unwrap();
    let id = Uuid::new_v4();
    let key = key();
    let mut image = ImageLedger::new(id, key.clone()).unwrap();
    for version in [2, 3, 4] {
        image
            .store
            .db
            .pragma_update(None, "user_version", version)
            .unwrap();
        let file = image.stage(&dir.path().join("invalid"), None).unwrap();
        assert!(matches!(
            ImageLedger::open(file.path(), id, key.clone()),
            Err(StoreError::Unsupported)
        ));
    }
}
