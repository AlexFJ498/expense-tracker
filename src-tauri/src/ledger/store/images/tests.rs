use super::super::tests::{account, movement};
use super::*;
use crate::ledger::Totals;
use ring::rand::{SecureRandom, SystemRandom};
use std::fs;
use tempfile::tempdir;

fn random_key() -> ImageKey {
    let mut key = ImageKey::new([0; 32]);
    SystemRandom::new().fill(&mut key[..]).unwrap();
    key
}

fn assert_ciphertext(path: &Path) {
    let bytes = fs::read(path).unwrap();
    for marker in ["SQLite format 3", "Synthetic 1", "synthetic-ref"] {
        assert!(!bytes
            .windows(marker.len())
            .any(|part| part == marker.as_bytes()));
    }
}

#[test]
fn roundtrip_recovers_an_independent_backup_after_device_loss() {
    use crate::ledger::recovery::{LedgerKey, RecoverySecret};
    use crate::ledger::{EuroCents, MovementKind};

    let id = Uuid::new_v4();
    let archive = tempdir().unwrap();
    let backup = archive.path().join("backup");
    let envelope = archive.path().join("envelope");
    let mut income = movement(2);
    income.kind = MovementKind::Ingreso;
    income.amount = EuroCents::try_from(10_000).unwrap();
    let expected = [movement(1), income];

    let offline_secret = {
        let device = tempdir().unwrap();
        let key = LedgerKey::generate().unwrap();
        let (sealed, secret) = key.seal(id).unwrap();
        fs::write(&envelope, sealed).unwrap();
        let mut db = ImageLedger::new(id, key.into_image_key()).unwrap();
        db.insert(&[account(1)], &expected).unwrap();
        db.save(&device.path().join("primary")).unwrap();
        db.save(&backup).unwrap();
        drop(db);
        device.close().unwrap();
        secret.into_bytes()
    };

    assert_ciphertext(&backup);
    let original = fs::read(&backup).unwrap();
    let unrelated = LedgerKey::generate().unwrap();
    assert!(ImageLedger::open(&backup, id, unrelated.into_image_key()).is_err());
    assert_eq!(fs::read(&backup).unwrap(), original);

    let recovered = RecoverySecret::from_bytes(offline_secret)
        .recover(id, &fs::read(envelope).unwrap())
        .unwrap();
    let db = ImageLedger::open(&backup, id, recovered.into_image_key()).unwrap();
    assert_eq!(db.accounts().unwrap(), [account(1)]);
    let rows = db.movements(account(1).id).unwrap();
    assert_eq!(rows, expected);
    let totals = Totals::for_account(account(1).id, &rows).unwrap();
    assert_eq!(totals.income_cents(), 10_000);
    assert_eq!(totals.expense_cents(), 101);
    assert_eq!(totals.balance_cents(), 9_899);
}

#[test]
fn primary_and_backup_reopen_independently_with_exact_typed_data() {
    let dir = tempdir().unwrap();
    let primary = dir.path().join("primary");
    let backup = dir.path().join("backup");
    let id = Uuid::new_v4();
    let key = random_key();
    let mut db = ImageLedger::new(id, key.clone()).unwrap();
    db.insert(&[account(1)], &[movement(1)]).unwrap();
    let staged = db.stage(&primary, None).unwrap();
    assert_ciphertext(staged.path());
    assert!(!primary.exists());
    drop(staged);
    db.save(&primary).unwrap();
    db.save(&backup).unwrap();
    drop(db);

    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    assert_ne!(
        &fs::read(&primary).unwrap()[1..HEADER],
        &fs::read(&backup).unwrap()[1..HEADER]
    );
    for path in [&primary, &backup] {
        assert_ciphertext(path);
        let mut copy = ImageLedger::open(path, id, key.clone()).unwrap();
        let storage: i32 = copy
            .store
            .db
            .query_row("PRAGMA temp_store", [], |row| row.get(0))
            .unwrap();
        assert_eq!(storage, 2);
        assert_eq!(copy.accounts().unwrap(), [account(1)]);
        let rows = copy.movements(account(1).id).unwrap();
        assert_eq!(rows, [movement(1)]);
        let totals = Totals::for_account(account(1).id, &rows).unwrap();
        assert_eq!(totals.balance_cents(), -101);
        assert!(copy.insert(&[], &[movement(1)]).is_err());
        copy.insert(&[], &[movement(2)]).unwrap();
        let original = fs::read(path).unwrap();
        assert!(copy.save(path).is_err());
        assert_eq!(fs::read(path).unwrap(), original);
        fs::remove_file(path).unwrap();
    }
}

#[test]
fn wrong_identity_or_key_and_malformed_files_never_open() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("image");
    let id = Uuid::new_v4();
    let key = random_key();
    assert!(ImageLedger::new(Uuid::nil(), key.clone()).is_err());
    ImageLedger::new(id, key.clone())
        .unwrap()
        .save(&path)
        .unwrap();
    let original = fs::read(&path).unwrap();
    assert!(ImageLedger::open(&path, id, random_key()).is_err());
    assert!(ImageLedger::open(&path, Uuid::new_v4(), key.clone()).is_err());
    assert_eq!(fs::read(&path).unwrap(), original);
    for index in [0, 1, original.len() / 2, original.len() - 1] {
        let mut changed = original.clone();
        changed[index] ^= 1;
        fs::write(&path, &changed).unwrap();
        assert!(ImageLedger::open(&path, id, key.clone()).is_err());
        assert_eq!(fs::read(&path).unwrap(), changed);
    }
    for len in [0, 1, original.len() - 1] {
        fs::write(&path, &original[..len]).unwrap();
        assert!(ImageLedger::open(&path, id, key.clone()).is_err());
    }
    fs::File::create(&path)
        .unwrap()
        .set_len(MAX_FILE as u64 + 1)
        .unwrap();
    assert!(ImageLedger::open(&path, id, key).is_err());
}

#[test]
fn oversized_or_inconsistent_ledgers_cannot_publish() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("invalid");
    let mut db = ImageLedger::new(Uuid::new_v4(), random_key()).unwrap();
    let mut row = movement(1);
    row.amount = crate::ledger::EuroCents::try_from(i64::MAX).unwrap();
    // Bypass the image insert checks to exercise independent save defenses.
    db.store.insert(&[account(1)], &[row, movement(2)]).unwrap();
    assert!(db.save(&path).is_err());
    let mut large = ImageLedger::new(Uuid::new_v4(), random_key()).unwrap();
    let mut row = movement(1);
    row.raw_description = "A".repeat(MAX_IMAGE);
    large.store.insert(&[account(1)], &[row]).unwrap();
    assert!(large.save(&path).is_err());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn capacity_rejects_an_entire_oversized_batch_and_allows_retry() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("retry");
    let id = Uuid::new_v4();
    let key = random_key();
    let mut image = ImageLedger::new(id, key.clone()).unwrap();
    image.insert(&[account(1)], &[movement(1)]).unwrap();
    let mut large = movement(3);
    large.account_id = account(2).id;
    large.raw_description = "A".repeat(MAX_IMAGE);
    assert!(matches!(
        image.insert(&[account(2)], &[movement(2), large]),
        Err(StoreError::Capacity)
    ));
    assert_eq!(image.accounts().unwrap(), [account(1)]);
    assert_eq!(image.movements(account(1).id).unwrap(), [movement(1)]);
    image.insert(&[account(2)], &[movement(2)]).unwrap();
    image.save(&path).unwrap();
    let reopened = ImageLedger::open(&path, id, key).unwrap();
    assert_eq!(reopened.accounts().unwrap(), [account(1), account(2)]);
    assert_eq!(
        reopened.movements(account(1).id).unwrap(),
        [movement(1), movement(2)]
    );
}

#[test]
fn capacity_checks_each_kind_and_account_across_batches_in_v2() {
    use crate::ledger::{EuroCents, MovementKind};

    let dir = tempdir().unwrap();
    let path = dir.path().join("balanced");
    let id = Uuid::new_v4();
    let key = random_key();
    let mut image = ImageLedger::new(id, key.clone()).unwrap();
    migrate(&mut image.store.db).unwrap();
    let mut expense = movement(1);
    expense.amount = EuroCents::try_from(i64::MAX).unwrap();
    let mut income = movement(2);
    income.amount = expense.amount;
    income.kind = MovementKind::Ingreso;
    let mut other = movement(3);
    other.account_id = account(2).id;
    let original = [expense, income, other];
    image.insert(&[account(1), account(2)], &original).unwrap();
    for kind in [MovementKind::Ingreso, MovementKind::Gasto] {
        let mut extra = movement(4);
        extra.kind = kind;
        assert!(matches!(
            image.insert(&[account(3)], &[extra]),
            Err(StoreError::Invalid)
        ));
        assert_eq!(image.accounts().unwrap(), [account(1), account(2)]);
    }
    image.save(&path).unwrap();
    let reopened = ImageLedger::open(&path, id, key).unwrap();
    assert_eq!(reopened.movements(account(1).id).unwrap(), original[..2]);
    assert_eq!(reopened.movements(account(2).id).unwrap(), original[2..]);
}

#[test]
fn capacity_rolls_back_index_growth_before_migration_commit() {
    let mut image = ImageLedger::new(Uuid::new_v4(), random_key()).unwrap();
    let mut row = movement(1);
    row.source_reference = Some("x".repeat(MAX_IMAGE / 2));
    image.insert(&[account(1)], &[row]).unwrap();
    assert!(matches!(
        migrate(&mut image.store.db),
        Err(StoreError::Capacity)
    ));
    image.store.check_database().unwrap();
    assert_eq!(image.schema_version().unwrap(), 1);
}

#[test]
#[ignore = "synthetic size and timing trial, not a performance assertion"]
fn capacity_trial() {
    use std::time::Instant;

    fn charge(n: u128) -> Movement {
        // A fixed odd multiplier spreads unique IDs over the UUID index.
        let mut row = movement(n.wrapping_mul(0x9e3779b97f4a7c15_d1b54a32d192ed03));
        row.booked_on += chrono::Duration::days((n % 3650) as i64);
        row.source_reference = Some(format!("SYNTH-REF-{n:012}"));
        row.raw_description = format!("Synthetic shop {:04} / debit purchase {n:06}", n % 250);
        row
    }

    let dir = tempdir().unwrap();
    let id = Uuid::new_v4();
    let key = random_key();
    let mut image = ImageLedger::new(id, key.clone()).unwrap();
    migrate(&mut image.store.db).unwrap();
    image.insert(&[account(1)], &[]).unwrap();
    let mut accepted = 0;
    for target in [10_000, 20_000, 30_000] {
        let rows: Vec<_> = (accepted + 1..=target).map(charge).collect();
        let start = Instant::now();
        let result = image.insert(&[], &rows);
        let insert = start.elapsed();
        let refused = matches!(result, Err(StoreError::Capacity));
        if !refused {
            result.unwrap();
            accepted = target;
        }

        // Even after a refusal the previous state must save and reopen.
        let path = dir.path().join(target.to_string());
        let start = Instant::now();
        image.save(&path).unwrap();
        let save = start.elapsed();
        let bytes = fs::metadata(&path).unwrap().len();
        let start = Instant::now();
        let reopened = ImageLedger::open(&path, id, key.clone()).unwrap();
        let open = start.elapsed();
        assert_eq!(reopened.schema_version().unwrap(), 2);
        let actual = reopened.movements(account(1).id).unwrap();
        let mut expected: Vec<_> = (1..=accepted).map(charge).collect();
        expected.sort_by_key(|row| (row.booked_on, row.id.0));
        assert!(actual == expected, "reopened data mismatch at {target} rows");
        println!(
            "target={target} accepted={accepted} bytes={bytes} insert={insert:?} save={save:?} open={open:?}"
        );
        if refused {
            break;
        }
    }
}
