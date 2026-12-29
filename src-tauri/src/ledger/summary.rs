//! Single-account calendar review. Coverage is explicit and starts on day one.
use super::{AccountId, Movement, MovementKind};
use chrono::{Datelike, NaiveDate};
use serde::Serialize;
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashSet};

#[derive(Debug, thiserror::Error)]
#[error("Invalid monthly coverage, movement identity or numeric range")]
pub struct Invalid;

#[derive(Serialize)]
pub struct Review {
    pub selected: String,
    pub months: Vec<Month>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Month {
    pub month: String,
    pub through: NaiveDate,
    pub complete: bool,
    pub income: i64,
    pub expense: i64,
    pub savings: i64,
    pub rate_tenths: Option<i64>,
    pub delta: Option<i64>,
    pub cumulative: Vec<i64>,
    pub categories: Vec<Category>,
    pub rows: Vec<Row>,
}

#[derive(Serialize)]
pub struct Category {
    pub code: String,
    pub cents: i64,
    pub delta: Option<i64>,
}

#[derive(Serialize)]
pub struct Row {
    pub id: String,
    pub date: NaiveDate,
    pub merchant: String,
    pub category: String,
    pub cents: i64,
}

/// One confirmed inclusive end per month. No extrapolation or silent exclusions.
pub fn review(
    account: AccountId,
    rows: &[Movement],
    through: &[NaiveDate],
) -> Result<Review, Invalid> {
    let mut ranges = BTreeMap::new();
    for &end in through {
        let start = end.with_day(1).ok_or(Invalid)?;
        if ranges.insert(start, (end, Vec::new())).is_some() {
            return Err(Invalid);
        }
    }
    let mut ids = HashSet::new();
    for row in rows {
        let start = row.booked_on.with_day(1).ok_or(Invalid)?;
        let (end, entries) = ranges.get_mut(&start).ok_or(Invalid)?;
        if row.account_id != account || row.id.0.is_nil() || !ids.insert(row.id)
            || row.booked_on > *end
        {
            return Err(Invalid);
        }
        entries.push(row);
    }
    if account.0.is_nil() || ranges.is_empty() {
        return Err(Invalid);
    }

    let mut months = Vec::new();
    for (start, (end, entries)) in ranges {
        let complete = end.succ_opt().ok_or(Invalid)?.day() == 1;
        let previous = months.last().filter(|m: &&Month| {
            complete && m.complete && m.through.succ_opt() == Some(start)
        });
        months.push(summarize(end, complete, entries, previous)?);
    }
    let latest = months.iter().rfind(|month| month.complete)
        .or_else(|| months.last()).ok_or(Invalid)?;
    Ok(Review { selected: latest.month.clone(), months })
}

fn safe(value: i128) -> Result<i64, Invalid> {
    if value.abs() > (1_i128 << 53) - 1 {
        return Err(Invalid);
    }
    Ok(value as i64)
}

fn summarize(
    through: NaiveDate,
    complete: bool,
    entries: Vec<&Movement>,
    previous: Option<&Month>,
) -> Result<Month, Invalid> {
    let mut income = 0;
    let mut cumulative = vec![0; through.day() as usize];
    let mut categories = BTreeMap::new();
    if let Some(prior) = previous {
        for item in &prior.categories {
            if item.cents > 0 {
                categories.insert(item.code.clone(), (0, item.cents));
            }
        }
    }
    let mut rows = Vec::new();
    for entry in entries {
        let cents = safe(i128::from(entry.amount.value()))?;
        let category = entry.category.clone().unwrap_or_else(|| "unknown".into());
        let signed = match entry.kind {
            MovementKind::Ingreso => {
                income = safe(i128::from(income) + i128::from(cents))?;
                cents
            }
            MovementKind::Gasto => {
                let day = &mut cumulative[entry.booked_on.day0() as usize];
                *day = safe(i128::from(*day) + i128::from(cents))?;
                let (total, _) = categories.entry(category.clone()).or_default();
                *total = safe(i128::from(*total) + i128::from(cents))?;
                -cents
            }
        };
        rows.push(Row {
            id: entry.id.0.to_string(),
            date: entry.booked_on,
            merchant: entry.raw_description.clone(),
            category,
            cents: signed,
        });
    }
    rows.sort_by_key(|row| Reverse(row.date));
    let mut expense = 0;
    for day in &mut cumulative {
        expense = safe(i128::from(expense) + i128::from(*day))?;
        *day = expense;
    }
    let savings = income - expense;
    let rate_tenths = if income == 0 {
        None
    } else {
        let scaled = i128::from(savings) * 1000;
        let divisor = i128::from(income);
        Some(safe((scaled + scaled.signum() * (divisor / 2)) / divisor)?)
    };
    let mut categories: Vec<_> = categories.into_iter().map(|(code, (cents, before))| {
        Category { code, cents, delta: previous.map(|_| cents - before) }
    }).collect();
    categories.sort_by_key(|item| Reverse(item.delta.unwrap_or(item.cents).abs()));
    Ok(Month {
        month: through.format("%Y-%m").to_string(),
        through,
        complete,
        income,
        expense,
        savings,
        rate_tenths,
        delta: previous.map(|prior| expense - prior.expense),
        cumulative,
        categories,
        rows,
    })
}

#[cfg(test)]
mod tests;
