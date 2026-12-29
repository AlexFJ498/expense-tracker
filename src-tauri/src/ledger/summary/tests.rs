use super::*;
use crate::ledger::{EuroCents, MovementId};
use uuid::Uuid;

const ACCOUNT: AccountId = AccountId(Uuid::from_u128(1));

fn date(month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, month, day).unwrap()
}

fn movement(id: u128, day: NaiveDate, merchant: &str, category: &str, cents: i64) -> Movement {
    Movement {
        id: MovementId(Uuid::from_u128(id)),
        account_id: ACCOUNT,
        source_reference: None,
        booked_on: day,
        kind: if cents < 0 { MovementKind::Gasto } else { MovementKind::Ingreso },
        amount: EuroCents::try_from(cents.abs()).unwrap(),
        raw_description: merchant.into(),
        category: Some(category.into()),
        necessary: None,
    }
}

fn demo() -> Review {
    let mut rows = Vec::new();
    for month in [10, 11] {
        let november = month == 11;
        for (day, merchant, code, cents) in [
            (1, "Nómina", "income", if november { 245000 } else { 230000 }),
            (1, "Electricidad", "other", -9000),
            (2, "Mercadona", "groceries", -4500),
            (3, "Metro", "transport", -3500),
            (4, "Café Río", "restaurants", -3000),
            (5, "Luz Óptica", "other", -4400),
            (6, "Mercado Central", "groceries", -3600),
            (7, "La Terraza", "restaurants", -2200),
            (8, "Seguro hogar", "other", -12000),
            (9, "Bus", "transport", -1800),
            (10, "Gimnasio", "other", -5700),
            (11, "Bar Alameda", "restaurants", -3500),
            (12, "Gasolinera", "transport", if november { -3000 } else { -6000 }),
            (13, "Muebles Sol", "other", -7650),
            (14, "Mercadona", "groceries", -5000),
            (15, "El Patio", "restaurants", -4800),
            (16, "Telefonía", "other", -6800),
            (17, "Taxi", "transport", -1200),
            (18, "Café Río", "restaurants", -2600),
            (19, "Teatro", "other", -4500),
            (20, "Taller", "other", -10300),
            (21, "La Terraza", "restaurants", -2900),
            (22, "Mercado Central", "groceries", -4080),
            (23, "Tienda Norte", "other", -7070),
            (23, "Tren", "transport", -4000),
            (26, "Farmacia Central", "other", -1640),
            (28, "Librería Luna", "other", -2490),
            (29, "Metro", "transport", -1000),
            (30, "Mercadona", "groceries", if november { -6820 } else { -4820 }),
        ] {
            rows.push(movement(rows.len() as u128 + 1, date(month, day), merchant, code, cents));
        }
    }
    for (month, day, merchant, code, cents) in [
        (11, 6, "Pizzería Olivo", "restaurants", -2200),
        (11, 17, "La Plaza", "restaurants", -3100),
        (11, 24, "Casa Norte", "restaurants", -4200),
        (12, 1, "Mercadona", "groceries", -3850),
        (12, 3, "Metro", "transport", -1000),
        (12, 5, "Café Río", "restaurants", -1800),
    ] {
        rows.push(movement(rows.len() as u128 + 1, date(month, day), merchant, code, cents));
    }
    review(ACCOUNT, &rows, &[date(12, 7), date(10, 31), date(11, 30)]).unwrap()
}

#[test]
fn latest_complete_month_explains_the_difference() {
    let data = demo();
    assert_eq!(data.selected, "2026-11");
    let [oct, nov, dec] = data.months.as_slice() else { panic!() };
    assert_eq!((oct.expense, oct.savings), (130050, 99950));
    assert_eq!((nov.income, nov.expense, nov.savings), (245000, 138550, 106450));
    assert_eq!((nov.rate_tenths, nov.delta), (Some(434), Some(8500)));
    for (code, delta) in [("restaurants", 9500), ("groceries", 2000), ("transport", -3000), ("other", 0)] {
        let group = nov.categories.iter().find(|c| c.code == code).unwrap();
        assert_eq!(group.delta, Some(delta));
    }
    for (month, count) in [(oct, 6), (nov, 9)] {
        assert_eq!(month.rows.iter().filter(|r| r.category == "restaurants").count(), count);
        assert_eq!(month.cumulative.last(), Some(&month.expense));
    }
    assert_eq!(nov.rows[0].merchant, "Mercadona");
    assert_eq!(nov.rows[4].merchant, "Casa Norte");
    assert!(!dec.complete);
    assert_eq!((dec.delta, dec.rate_tenths), (None, None));
    assert_eq!(dec.cumulative, [3850, 3850, 4850, 4850, 6650, 6650, 6650]);
}

#[test]
fn gaps_and_partial_coverage_do_not_create_comparisons() {
    let empty = review(ACCOUNT, &[], &[date(10, 31), date(12, 31)]).unwrap();
    assert!(empty.months.iter().all(|m| m.delta.is_none()));
    let data = review(ACCOUNT, &[], &[date(11, 20)]).unwrap();
    assert_eq!(data.selected, "2026-11");
    assert_eq!(data.months[0].cumulative, [0; 20]);
    assert!(review(ACCOUNT, &[], &[]).is_err());
    assert!(review(ACCOUNT, &[], &[date(11, 1), date(11, 3)]).is_err());
}

#[test]
fn reject_ambiguous_or_unsafe_data() {
    let ends = [date(11, 30)];
    let row = movement(1, date(11, 1), "Shop", "other", -1);
    assert!(review(ACCOUNT, &[row.clone(), row], &ends).is_err());
    for (day, cents) in [(date(12, 1), 1), (date(11, 2), i64::MAX)] {
        assert!(review(ACCOUNT, &[movement(1, day, "A", "other", cents)], &ends).is_err());
    }
}

const FILE: &str = "../src/preview/summary.json";

// Only this authored example identifies which visits were additional.
// Never infer a causal subset for ordinary account histories.
fn fixture() -> String {
    let data = demo();
    let visits: Vec<_> = data.months[1].rows.iter()
        .filter(|row| matches!(row.merchant.as_str(), "Casa Norte" | "La Plaza" | "Pizzería Olivo"))
        .collect();
    let cents = visits.iter().try_fold(0_i64, |sum, row| sum.checked_sub(row.cents)).unwrap();
    assert_eq!((visits.len(), cents), (3, 9500));
    let mut value = serde_json::to_value(&data).unwrap();
    value["highlight"] = serde_json::json!({
        "month": "2026-11",
        "ids": visits.iter().map(|row| &row.id).collect::<Vec<_>>(),
        "cents": cents,
    });
    value.to_string()
}

#[test]
fn fixture_matches_ledger() {
    let actual = std::fs::read_to_string(FILE).unwrap();
    assert_eq!(actual.trim(), fixture());
}

#[test]
#[ignore = "explicitly regenerate the synthetic UI fixture"]
fn regenerate_summary_fixture() {
    std::fs::create_dir_all("../src/preview").unwrap();
    std::fs::write(FILE, format!("{}\n", fixture())).unwrap();
}
