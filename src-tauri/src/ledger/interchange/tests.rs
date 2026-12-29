use super::*;
use crate::ledger::recovery::LedgerKey;

fn key() -> ImageKey {
    LedgerKey::generate().unwrap().into_image_key()
}

fn fixture() -> (ImageLedger, Account) {
    let a = Account {
        id: AccountId(Uuid::new_v4()),
        name: "  Café & 家 🪙  ".into(),
    };
    let empty = Account {
        id: AccountId(Uuid::new_v4()),
        name: "Empty".into(),
    };
    let ledger = ImageLedger::with_openings(
        Uuid::new_v4(),
        key(),
        &[(a.clone(), -9_007_199_254_740_993), (empty, 0)],
    ).unwrap();
    (ledger, a)
}

fn charge(account_id: AccountId) -> Movement {
    Movement {
        id: MovementId(Uuid::new_v4()),
        account_id,
        booked_on: NaiveDate::from_ymd_opt(2024, 2, 29).unwrap(),
        amount: EuroCents::try_from(9_007_199_254_740_993).unwrap(),
        kind: MovementKind::Gasto,
        raw_description: "=SUM(1,2)\n  Café & <Test>\t ".into(),
        category: Some(String::new()),
        necessary: None,
        source_reference: Some("shared".into()),
    }
}

#[test]
fn roundtrip_preserves_every_field_and_legitimate_twins() {
    let (mut original, a) = fixture();
    let mut income = charge(a.id);
    income.kind = MovementKind::Ingreso;
    income.raw_description.clear();
    income.category = None;
    income.source_reference = None;
    income.necessary = Some(false);
    original.insert(&[], &[charge(a.id), charge(a.id), income]).unwrap();
    let bytes = encode(&original).unwrap();
    let copy = decode(&bytes, Uuid::new_v4(), key()).unwrap();
    assert_eq!(copy.accounts().unwrap(), original.accounts().unwrap());
    for account in copy.accounts().unwrap() {
        let id = account.id;
        assert_eq!(copy.opening_cents(id).unwrap(), original.opening_cents(id).unwrap());
        assert_eq!(copy.movements(id).unwrap(), original.movements(id).unwrap());
    }
}

#[test]
fn empty_statement_preserves_openings_but_legacy_has_no_opening() {
    let (original, a) = fixture();
    let copy = decode(&encode(&original).unwrap(), Uuid::new_v4(), key()).unwrap();
    assert_eq!(copy.opening_cents(a.id).unwrap(), Some(-9_007_199_254_740_993));
    assert!(copy.movements(a.id).unwrap().is_empty());
    assert!(encode(&ImageLedger::new(Uuid::new_v4(), key()).unwrap()).is_err());
}

#[test]
fn invalid_bytes_or_invalid_cell_types_are_rejected() {
    assert!(decode(b"not an archive", Uuid::new_v4(), key()).is_err());
    let (mut ledger, a) = fixture();
    ledger.insert(&[], &[charge(a.id), charge(a.id)]).unwrap();
    let rows = tables(&ledger).unwrap();
    let first_id = &rows[1][1][0];
    for (cell, value) in [
        ("A1", "unknown version"), ("A3", first_id.as_str()), ("B2", "invalid"),
        ("C2", "2024-02-31"), ("D2", "other"), ("E2", "-1"), ("E2", "1.5"),
        ("E2", "01"), ("F2", "null"), ("G2", "false"), ("H2", "sometimes"),
    ] {
        let mut book = workbook(&rows).unwrap();
        book.get_sheet_by_name_mut("Movements").unwrap().get_cell_mut(cell)
            .set_value_string(value);
        assert!(decode(&write(&book).unwrap(), Uuid::new_v4(), key()).is_err(), "{cell}");
    }
    let mut book = workbook(&rows).unwrap();
    book.get_sheet_by_name_mut("Accounts").unwrap().get_cell_mut("C2").set_value_number(1);
    assert!(decode(&write(&book).unwrap(), Uuid::new_v4(), key()).is_err());
    let mut book = workbook(&rows).unwrap();
    book.get_sheet_by_name_mut("Movements").unwrap().get_cell_mut("F2").set_formula("1+2");
    assert!(decode(&write(&book).unwrap(), Uuid::new_v4(), key()).is_err());
}

#[test]
fn malformed_layouts_and_broken_account_links_never_create_a_partial_image() {
    let (mut original, a) = fixture();
    original.insert(&[], &[charge(a.id)]).unwrap();
    let mut rows = tables(&original).unwrap();
    let mut extra = workbook(&rows).unwrap();
    extra.new_sheet("Unexpected").unwrap();
    assert!(decode(&write(&extra).unwrap(), Uuid::new_v4(), key()).is_err());

    fn rejects(rows: &Tables) {
        let bytes = write(&workbook(rows).unwrap()).unwrap();
        assert!(decode(&bytes, Uuid::new_v4(), key()).is_err());
    }
    rows[1][1][1] = Uuid::new_v4().to_string();
    rejects(&rows);
    rows[1][1][1] = a.id.0.to_string();
    rows[0][2][0] = rows[0][1][0].clone();
    rejects(&rows);

    let mut long = charge(a.id);
    long.raw_description = "A".repeat(32_768);
    original.insert(&[], &[long]).unwrap();
    assert!(encode(&original).is_err());
}
