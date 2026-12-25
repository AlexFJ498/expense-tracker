use crate::models::{
    Analytics, CategoryBreakdownItem, MonthlySeriesPoint, Movement, MovementFilter, MovementKind,
    NecessarySplit, Summary, YearComparisonPoint,
};
use chrono::{Datelike, NaiveDate};
use std::collections::{BTreeMap, HashMap};

const MESES: [&str; 12] = [
    "Enero",
    "Febrero",
    "Marzo",
    "Abril",
    "Mayo",
    "Junio",
    "Julio",
    "Agosto",
    "Septiembre",
    "Octubre",
    "Noviembre",
    "Diciembre",
];

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn report(dates: &[&str], filter: Value) -> Value {
        let rows: Vec<Movement> = dates
            .iter()
            .map(|date| Movement {
                id: "synthetic".into(),
                row: 1,
                date: date.to_string(),
                category: "TEST".into(),
                kind: MovementKind::Gasto,
                amount: 90.0,
                necessary: None,
                description: String::new(),
                total: None,
                raw_date: None,
                dirty: false,
            })
            .collect();
        let filter = serde_json::from_value(filter).unwrap();
        serde_json::to_value(compute(&rows, &filter)).unwrap()
    }

    #[test]
    fn averages_require_confirmed_dates_and_count_days_without_transactions() {
        let mut filter = json!({"date_from": "2026-04-01", "date_to": "2026-04-30"});
        let dates = ["2026-04-15"];
        assert!(report(&dates, filter.clone())["summary"]["avg_daily_expense"].is_null());
        filter["coverage_confirmed"] = json!(true);
        let result = report(&dates, filter.clone());
        assert_eq!(result["summary"]["avg_daily_expense"], 3.0);
        assert_eq!(result["summary"]["avg_daily_balance"], -3.0);
        assert_eq!(result["summary"]["avg_monthly_balance"], -90.0);
        assert_eq!(report(&[], filter)["summary"]["avg_daily_expense"], 0.0);
    }

    #[test]
    fn search_excludes_spend_without_shortening_confirmed_period() {
        let filter = json!({"coverage_confirmed": true, "date_from": "2026-04-01",
            "date_to": "2026-04-30", "search": "other"});
        let result = report(&["2026-04-15"], filter);
        assert_eq!(result["summary"]["avg_daily_expense"], 0.0);
    }

    #[test]
    fn selected_empty_months_count_but_partial_months_suppress_monthly_means() {
        let mut filter = json!({"coverage_confirmed": true, "date_from": "2025-01-01",
            "date_to": "2026-06-30", "years": [2026], "months": [4, 6]});
        let dates = ["2026-04-15", "2026-05-01", "2025-04-12"];
        let result = report(&dates, filter.clone());
        assert_eq!(result["summary"]["avg_daily_expense"], 1.5);
        assert_eq!(result["summary"]["avg_monthly_expense"], 45.0);
        filter["date_to"] = json!("2026-06-15");
        let partial = report(&dates, filter.clone());
        assert_eq!(partial["summary"]["avg_daily_expense"], 2.0);
        assert!(partial["summary"]["avg_monthly_expense"].is_null());
        filter["date_to"] = json!("2025-12-01");
        assert!(report(&dates, filter)["summary"]["avg_daily_expense"].is_null());
    }
}

pub fn compute(movs: &[Movement], filter: &MovementFilter) -> Analytics {
    let filtered: Vec<&Movement> = movs.iter().filter(|m| matches_filter(m, filter)).collect();

    let summary = compute_summary(&filtered, filter);
    let monthly = compute_monthly(&filtered);
    let categories = compute_categories(&filtered);
    let year_comparison = compute_year_comparison(&filtered);
    let necessary_split = compute_necessary_split(&filtered);

    let mut years_set: Vec<i32> = movs
        .iter()
        .filter_map(|m| NaiveDate::parse_from_str(&m.date, "%Y-%m-%d").ok())
        .map(|d| d.year())
        .collect();
    let invalid_date_count = movs.len() - years_set.len();
    years_set.sort_unstable();
    years_set.dedup();

    Analytics {
        summary,
        monthly,
        categories,
        year_comparison,
        necessary_split,
        invalid_date_count,
        years: years_set,
    }
}

fn matches_filter(m: &Movement, f: &MovementFilter) -> bool {
    let Ok(d) = NaiveDate::parse_from_str(&m.date, "%Y-%m-%d") else {
        return false;
    };
    if !selected_month(d, f) {
        return false;
    }
    if let Some(ref from) = f.date_from {
        if let Ok(from_d) = NaiveDate::parse_from_str(from, "%Y-%m-%d") {
            if d < from_d {
                return false;
            }
        }
    }
    if let Some(ref to) = f.date_to {
        if let Ok(to_d) = NaiveDate::parse_from_str(to, "%Y-%m-%d") {
            if d > to_d {
                return false;
            }
        }
    }
    if !f.categories.is_empty()
        && !f
            .categories
            .iter()
            .any(|category| m.category.eq_ignore_ascii_case(category))
    {
        return false;
    }
    if !f.kinds.is_empty() && !f.kinds.contains(&m.kind) {
        return false;
    }
    if !f.necessary.is_empty() && !f.necessary.iter().any(|n| n == &m.necessary) {
        return false;
    }
    f.matches_search(m)
}

fn selected_month(date: NaiveDate, filter: &MovementFilter) -> bool {
    (filter.years.is_empty() || filter.years.contains(&date.year()))
        && (filter.months.is_empty() || filter.months.contains(&date.month()))
}

// Count selected calendar days even in months with no transactions. A partial
// month cannot contribute its expenses to a full-month average.
fn covered_spans(filter: &MovementFilter) -> Option<(f64, Option<f64>)> {
    if !filter.coverage_confirmed {
        return None;
    }
    let from = NaiveDate::parse_from_str(filter.date_from.as_ref()?, "%Y-%m-%d").ok()?;
    let to = NaiveDate::parse_from_str(filter.date_to.as_ref()?, "%Y-%m-%d").ok()?;
    let mut start = from.with_day(1)?;
    let mut days = 0;
    let mut months = 0;
    let mut complete = true;
    while start <= to {
        let next = start.checked_add_months(chrono::Months::new(1))?;
        if selected_month(start, filter) {
            let end = next.pred_opt()?;
            days += (end.min(to) - start.max(from)).num_days() + 1;
            months += 1;
            complete &= from <= start && end <= to;
        }
        start = next;
    }
    (days > 0).then_some((days as f64, complete.then_some(months as f64)))
}

fn compute_summary(movs: &[&Movement], filter: &MovementFilter) -> Summary {
    let mut income_total = 0.0;
    let mut expense_total = 0.0;
    let mut necessary_total = 0.0;
    let mut max_expense = 0.0;
    let mut max_expense_cat: Option<String> = None;

    for m in movs {
        match m.kind {
            MovementKind::Ingreso => income_total += m.amount,
            MovementKind::Gasto => {
                expense_total += m.amount;
                if m.necessary.unwrap_or(false) {
                    necessary_total += m.amount;
                }
                if m.amount > max_expense {
                    max_expense = m.amount;
                    max_expense_cat = Some(m.category.clone());
                }
            }
        }
    }

    let balance = income_total - expense_total;
    let coverage = covered_spans(filter);
    let days = coverage.map(|(days, _)| days);
    let months = coverage.and_then(|(_, months)| months);
    let necessary_ratio = if expense_total > 0.0 {
        necessary_total / expense_total
    } else {
        0.0
    };

    Summary {
        income_total,
        expense_total,
        balance,
        count: movs.len(),
        avg_daily_expense: days.map(|n| expense_total / n),
        avg_daily_balance: days.map(|n| balance / n),
        avg_monthly_expense: months.map(|n| expense_total / n),
        avg_monthly_balance: months.map(|n| balance / n),
        max_expense,
        max_expense_category: max_expense_cat,
        necessary_ratio,
    }
}

fn compute_monthly(movs: &[&Movement]) -> Vec<MonthlySeriesPoint> {
    let mut map: BTreeMap<(i32, u32), (f64, f64)> = BTreeMap::new();
    for m in movs {
        let Ok(d) = NaiveDate::parse_from_str(&m.date, "%Y-%m-%d") else {
            continue;
        };
        let entry = map.entry((d.year(), d.month())).or_insert((0.0, 0.0));
        match m.kind {
            MovementKind::Ingreso => entry.0 += m.amount,
            MovementKind::Gasto => entry.1 += m.amount,
        }
    }
    map.into_iter()
        .map(|((y, mo), (inc, exp))| MonthlySeriesPoint {
            year: y,
            month: mo,
            label: format!("{} {}", MESES[(mo - 1) as usize], y),
            income: inc,
            expense: exp,
            balance: inc - exp,
        })
        .collect()
}

fn compute_categories(movs: &[&Movement]) -> Vec<CategoryBreakdownItem> {
    let mut map: HashMap<String, (f64, f64, usize)> = HashMap::new();
    for m in movs {
        let entry = map.entry(m.category.clone()).or_insert((0.0, 0.0, 0));
        match m.kind {
            MovementKind::Ingreso => entry.0 += m.amount,
            MovementKind::Gasto => entry.1 += m.amount,
        }
        entry.2 += 1;
    }
    let mut out: Vec<_> = map
        .into_iter()
        .map(|(cat, (inc, exp, count))| CategoryBreakdownItem {
            category: cat,
            income: inc,
            expense: exp,
            count,
        })
        .collect();
    out.sort_by(|a, b| {
        b.expense
            .partial_cmp(&a.expense)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    out
}

fn compute_year_comparison(movs: &[&Movement]) -> Vec<YearComparisonPoint> {
    let mut map: BTreeMap<u32, BTreeMap<String, f64>> = BTreeMap::new();
    for m in movs {
        let Ok(d) = NaiveDate::parse_from_str(&m.date, "%Y-%m-%d") else {
            continue;
        };
        if matches!(m.kind, MovementKind::Gasto) {
            let year_key = d.year().to_string();
            let entry = map.entry(d.month()).or_default();
            *entry.entry(year_key).or_insert(0.0) += m.amount;
        }
    }
    (1u32..=12)
        .map(|mo| YearComparisonPoint {
            month: mo,
            label: MESES[(mo - 1) as usize].to_string(),
            values: map.get(&mo).cloned().unwrap_or_default(),
        })
        .collect()
}

fn compute_necessary_split(movs: &[&Movement]) -> NecessarySplit {
    let mut necessary = 0.0;
    let mut discretionary = 0.0;
    let mut unknown = 0.0;
    for m in movs {
        if matches!(m.kind, MovementKind::Gasto) {
            match m.necessary {
                Some(true) => necessary += m.amount,
                Some(false) => discretionary += m.amount,
                None => unknown += m.amount,
            }
        }
    }
    NecessarySplit {
        necessary,
        discretionary,
        unknown,
    }
}

#[cfg(test)]
mod quality_tests {
    use super::*;
    use serde_json::{json, Value};

    fn report(dates: &[&str], filter: Value) -> Value {
        let rows: Vec<Movement> = dates
            .iter()
            .map(|date| Movement {
                id: "synthetic".into(),
                row: 1,
                date: date.to_string(),
                category: "TEST".into(),
                kind: MovementKind::Gasto,
                amount: 90.0,
                necessary: None,
                description: String::new(),
                total: None,
                raw_date: None,
                dirty: false,
            })
            .collect();
        let filter = serde_json::from_value(filter).unwrap();
        serde_json::to_value(compute(&rows, &filter)).unwrap()
    }

    #[test]
    fn unknown_expenses_and_invalid_dates_are_explicit() {
        let result = report(&["2026-04-15", "bad", "2026-05-01"], json!({"months": [4]}));
        assert_eq!(result["necessary_split"]["discretionary"], 0.0);
        assert_eq!(result["necessary_split"]["unknown"], 90.0);
        assert_eq!(result["invalid_date_count"], 1);
        assert_eq!(result["summary"]["count"], 1);
    }
}
