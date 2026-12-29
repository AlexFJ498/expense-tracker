use super::*;
use crate::ledger::recovery::LedgerKey;
use crate::ledger::{Account, AccountId, EuroCents, Movement, MovementId, MovementKind};
use std::fs;
use tempfile::tempdir;

fn key() -> ImageKey {
    LedgerKey::generate().unwrap().into_image_key()
}

fn accounts() -> Vec<(Account, i64)> {
    [(1, "Debit", -400), (2, "Empty", 0)]
        .into_iter()
        .map(|(n, name, opening)| {
            let account = Account {
                id: AccountId(Uuid::from_u128(n)),
                name: name.into(),
            };
            (account, opening)
        })
        .collect()
}

fn twins() -> Vec<Movement> {
    let account_id = accounts()[0].0.id;
    [1, 2]
        .into_iter()
        .map(|n| Movement {
            id: MovementId(Uuid::from_u128(n)),
            account_id,
            booked_on: chrono::NaiveDate::from_ymd_opt(2024, 12, 31).unwrap(),
            kind: MovementKind::Gasto,
            amount: EuroCents::try_from(101).unwrap(),
            raw_description: "=Synthetic Café".into(),
            category: Some("Food".into()),
            necessary: None,
            source_reference: Some("shared".into()),
        })
        .collect()
}

fn ledger(accounts: &[(Account, i64)], rows: &[Movement]) -> ImageLedger {
    let mut image = ImageLedger::with_openings(Uuid::new_v4(), key(), accounts).unwrap();
    image.insert(&[], rows).unwrap();
    image
}

#[test]
fn publication_roundtrip_reopens_encrypted_twins_and_signed_balances() {
    let dir = tempdir().unwrap();
    let source = dir.path().join("export.xlsx");
    let destination = dir.path().join("import.image");
    let mut file = export(&ledger(&accounts(), &twins()), &source).unwrap();
    let before = fs::read(&source).unwrap();
    let id = Uuid::new_v4();
    let secret = key();
    let expected = ledger(&accounts(), &twins());
    file.import(&expected, &destination, id, secret.clone())
        .unwrap();
    drop(file);
    assert_eq!(fs::read(&source).unwrap(), before);
    assert!(ImageLedger::open(&destination, id, key()).is_err());
    let copy = ImageLedger::open(&destination, id, secret).unwrap();
    assert_eq!(copy.accounts().unwrap(), expected.accounts().unwrap());
    for (account, opening) in accounts() {
        assert_eq!(copy.opening_cents(account.id).unwrap(), Some(opening));
        let rows = copy.movements(account.id).unwrap();
        assert_eq!(rows, expected.movements(account.id).unwrap());
        let totals = crate::ledger::Totals::for_account(account.id, &rows).unwrap();
        assert_eq!(opening + totals.balance_cents(), if rows.is_empty() { 0 } else { -602 });
    }
}

#[test]
fn publication_rejects_discrepancies_without_creating_any_image() {
    let dir = tempdir().unwrap();
    let source = dir.path().join("export.xlsx");
    let destination = dir.path().join("import.image");
    let mut file = export(&ledger(&accounts(), &twins()), &source).unwrap();
    let before = fs::read(&source).unwrap();
    let mut reject = |expected: ImageLedger| {
        assert!(matches!(
            file.import(&expected, &destination, Uuid::new_v4(), key()),
            Err(PublicationError::Mismatch)
        ));
        assert!(!destination.exists());
    };
    let mut rows = twins();
    rows[0].amount = EuroCents::try_from(102).unwrap();
    reject(ledger(&accounts(), &rows));
    let mut rows = twins();
    rows[1].necessary = Some(false);
    reject(ledger(&accounts(), &rows));
    reject(ledger(&accounts(), &twins()[..1]));
    reject(ledger(&accounts()[..1], &twins()));
    let mut changed = accounts();
    changed[1].1 = 1;
    reject(ledger(&changed, &twins()));
    let mut changed = accounts();
    changed[1].0.name = "Renamed".into();
    reject(ledger(&changed, &twins()));
    let mut extra = accounts();
    let account = Account {
        id: AccountId(Uuid::new_v4()),
        name: "Extra".into(),
    };
    extra.push((account, 0));
    reject(ledger(&extra, &twins()));
    assert_eq!(fs::read(source).unwrap(), before);
    assert_eq!(dir.path().read_dir().unwrap().count(), 1);
}

#[test]
fn publication_never_replaces_existing_files_or_the_source() {
    let dir = tempdir().unwrap();
    let source = dir.path().join("export.xlsx");
    let occupied = dir.path().join("occupied");
    let expected = ledger(&accounts(), &twins());
    let mut file = export(&expected, &source).unwrap();
    let before = fs::read(&source).unwrap();
    fs::write(&occupied, b"preserve").unwrap();
    assert!(export(&expected, &occupied).is_err());
    for path in [&occupied, &source] {
        assert!(file.import(&expected, path, Uuid::new_v4(), key()).is_err());
    }
    assert_eq!(fs::read(source).unwrap(), before);
    assert_eq!(fs::read(occupied).unwrap(), b"preserve");
    assert_eq!(dir.path().read_dir().unwrap().count(), 2);
}

#[test]
fn publication_rejects_replaced_bytes_and_oversized_input() {
    let dir = tempdir().unwrap();
    let source = dir.path().join("export.xlsx");
    let destination = dir.path().join("import.image");
    let expected = ledger(&accounts(), &twins());
    let mut file = export(&expected, &source).unwrap();
    let changed = super::super::encode(&ledger(&accounts(), &[])).unwrap();
    fs::write(&source, &changed).unwrap();
    assert!(matches!(
        file.import(&ledger(&accounts(), &[]), &destination, Uuid::new_v4(), key()),
        Err(PublicationError::Invalid)
    ));
    assert_eq!(fs::read(&source).unwrap(), changed);
    fs::File::create(&source)
        .unwrap()
        .set_len(MAX_BYTES as u64 + 1)
        .unwrap();
    assert!(matches!(
        file.import(&expected, &destination, Uuid::new_v4(), key()),
        Err(PublicationError::Invalid)
    ));
    assert!(!destination.exists());
}
