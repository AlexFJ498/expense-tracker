use super::Store;
use crate::ledger::{Account, AccountId, EuroCents, Movement, MovementId, MovementKind, Totals};
use chrono::NaiveDate;
use rusqlite::Connection;
use std::fs;
use std::path::Path;
use tempfile::tempdir;
use uuid::Uuid;

pub(super) fn account(n: u128) -> Account {
    Account {
        id: AccountId(Uuid::from_u128(n)),
        name: format!("Synthetic {n}"),
    }
}

pub(super) fn movement(n: u128) -> Movement {
    Movement {
        id: MovementId(Uuid::from_u128(n)),
        account_id: account(1).id,
        source_reference: Some("synthetic-ref".into()),
        booked_on: NaiveDate::from_ymd_opt(2024, 2, 29).unwrap(),
        kind: MovementKind::Gasto,
        amount: EuroCents::try_from(101).unwrap(),
        raw_description: "  Café 'test'  ".into(),
        category: Some("Example".into()),
        necessary: None,
    }
}

fn seed(path: &Path) {
    Store::create(path)
        .unwrap()
        .insert(&[account(1)], &[movement(1)])
        .unwrap();
}

#[test]
fn restoration_is_an_independent_point_in_time_copy() {
    let dir = tempdir().unwrap();
    let active = dir.path().join("active");
    let backup = dir.path().join("backup");
    let restored = dir.path().join("restored");
    seed(&active);
    let mut store = Store::open(&active).unwrap();
    store.snapshot(&backup).unwrap();
    store.insert(&[], &[movement(2)]).unwrap();
    let original = fs::read(&backup).unwrap();
    assert!(store.snapshot(&backup).is_err());
    assert!(store.snapshot(&active).is_err());
    assert!(Store::restore(&backup, &active).is_err());
    assert!(Store::restore(&backup, &backup).is_err());
    Store::restore(&backup, &restored).unwrap();
    let mut copy = Store::open(&restored).unwrap();
    let id = account(1).id;
    assert_eq!(copy.movements(id).unwrap(), [movement(1)]);
    copy.insert(&[], &[movement(3)]).unwrap();
    assert!(Store::restore(&backup, &restored).is_err());
    assert_eq!(copy.movements(id).unwrap(), [movement(1), movement(3)]);
    assert_eq!(store.movements(id).unwrap(), [movement(1), movement(2)]);
    assert_eq!(fs::read(&backup).unwrap(), original);
}

#[test]
fn never_publish_over_sqlite_sidecars_or_with_stale_journals() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("active");
    seed(&path);
    let store = Store::open(&path).unwrap();
    for suffix in ["-wal", "-shm", "-journal"] {
        let reserved = dir.path().join(format!("active{suffix}"));
        assert!(store.snapshot(&reserved).is_err());
        assert!(!reserved.exists());
        let target = dir.path().join(format!("target{suffix}.db"));
        let stale = dir.path().join(format!("target{suffix}.db{suffix}"));
        fs::write(&stale, b"synthetic").unwrap();
        assert!(Store::restore(&path, &target).is_err());
        assert!(!target.exists());
        assert_eq!(fs::read(&stale).unwrap(), b"synthetic");
    }
}

#[test]
fn corrupt_restore_sources_never_publish_or_modify_files() {
    let dir = tempdir().unwrap();
    let target = dir.path().join("target");
    for sql in [
        "PRAGMA user_version = 99",
        "UPDATE movements SET booked_on = '2024-02-31'",
        "PRAGMA foreign_keys = OFF; DELETE FROM accounts",
        "",
    ] {
        let source = dir.path().join(Uuid::new_v4().to_string());
        seed(&source);
        if sql.is_empty() {
            fs::OpenOptions::new()
                .write(true)
                .open(&source)
                .unwrap()
                .set_len(512)
                .unwrap();
        } else {
            Connection::open(&source).unwrap().execute_batch(sql).unwrap();
        }
        let original = fs::read(&source).unwrap();
        assert!(Store::restore(&source, &target).is_err(), "{sql}");
        assert!(!target.exists());
        assert_eq!(fs::read(&source).unwrap(), original);
    }
}

#[test]
fn refuses_to_publish_a_snapshot_with_overflowing_totals() {
    let dir = tempdir().unwrap();
    let active = dir.path().join("active");
    let backup = dir.path().join("backup");
    seed(&active);
    let mut store = Store::open(&active).unwrap();
    let extra = Movement {
        amount: EuroCents::try_from(i64::MAX).unwrap(),
        ..movement(2)
    };
    store.insert(&[], &[extra]).unwrap();
    assert!(store.snapshot(&backup).is_err());
    assert!(!backup.exists());
}

#[test]
fn reopens_with_exact_account_scoped_values() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("ledger");
    let accounts = [account(1), account(2)];
    let rows = [
        movement(1),
        Movement {
            source_reference: None,
            category: None,
            necessary: Some(false),
            kind: MovementKind::Ingreso,
            amount: EuroCents::try_from(i64::MAX).unwrap(),
            ..movement(2)
        },
        Movement {
            necessary: Some(true),
            ..movement(3)
        },
        Movement {
            account_id: accounts[1].id,
            ..movement(4)
        },
    ];
    Store::create(&path).unwrap().insert(&accounts, &rows).unwrap();
    assert!(Store::create(&path).is_err());
    let store = Store::open(&path).unwrap();
    assert_eq!(store.accounts().unwrap(), accounts);
    assert_eq!(store.movements(accounts[0].id).unwrap(), rows[..3]);
    assert_eq!(store.movements(accounts[1].id).unwrap(), rows[3..]);
}

#[test]
fn invalid_reference_and_late_duplicate_roll_back_every_insert() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("ledger");
    seed(&path);
    let mut store = Store::open(&path).unwrap();
    let orphan = Movement {
        account_id: account(3).id,
        ..movement(4)
    };
    assert!(store.insert(&[], &[orphan]).is_err());
    assert!(store
        .insert(&[account(2)], &[movement(2), movement(1)])
        .is_err());
    drop(store);

    let store = Store::open(&path).unwrap();
    assert_eq!(store.accounts().unwrap(), [account(1)]);
    let id = account(1).id;
    let rows = store.movements(id).unwrap();
    assert_eq!(rows, [movement(1)]);
    assert_eq!(Totals::for_account(id, &rows).unwrap().balance_cents(), -101);
}

#[test]
fn open_never_creates_or_adopts_an_unknown_database() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("missing");
    assert!(Store::open(&path).is_err());
    assert!(!path.exists());
    for sql in [
        "PRAGMA application_id = 0",
        "PRAGMA user_version = 2",
        "DROP TABLE movements",
        "CREATE TABLE unrelated (id INTEGER)",
    ] {
        let path = dir.path().join(Uuid::new_v4().to_string());
        Store::create(&path).unwrap();
        Connection::open(&path).unwrap().execute_batch(sql).unwrap();
        let before = fs::read(&path).unwrap();
        assert!(Store::open(&path).is_err(), "{sql}");
        assert_eq!(fs::read(&path).unwrap(), before);
    }
}

#[test]
fn malformed_values_are_not_silently_coerced() {
    for assignment in [
        "kind = 'other'",
        "necessary = 2",
        "cents = -1",
        "booked_on = 'invalid'",
    ] {
        let dir = tempdir().unwrap();
        let path = dir.path().join("ledger");
        seed(&path);
        let db = Connection::open(&path).unwrap();
        db.execute_batch("PRAGMA ignore_check_constraints = ON")
            .unwrap();
        db.execute(&format!("UPDATE movements SET {assignment}"), [])
            .unwrap();
        drop(db);
        assert!(Store::open(&path)
            .and_then(|s| s.movements(account(1).id))
            .is_err());
    }
}
