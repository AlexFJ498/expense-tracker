//! Text-only XLSX v1 for trusted synthetic EUR snapshots, not arbitrary bank files.
pub mod publication;

use super::store::images::{ImageKey, ImageLedger};
use super::{Account, AccountId, EuroCents, Movement, MovementId, MovementKind};
use calamine::{Data, Reader, Xlsx};
use chrono::NaiveDate;
use std::io::Cursor;
use std::str::FromStr;
use umya_spreadsheet as us;
use uuid::Uuid;

const SHEETS: [&str; 2] = ["Accounts", "Movements"];
const HEADERS: [&[&str]; 2] = [
    &["v1:account_id", "name", "opening_cents"],
    &[
        "v1:movement_id", "account_id", "booked_on", "kind", "amount_cents",
        "description", "category", "necessary", "source_reference",
    ],
];
const MAX_BYTES: usize = 16 * 1024 * 1024;
const MAX_ROWS: usize = 50_000;

type Tables = [Vec<Vec<String>>; 2];

#[derive(Debug, thiserror::Error)]
#[error("Invalid or unsupported ledger interchange")]
pub struct Invalid;

type Result<T> = std::result::Result<T, Invalid>;

fn text(value: Option<&str>) -> Result<String> {
    serde_json::to_string(&value).map_err(|_| Invalid)
}

fn tables(ledger: &ImageLedger) -> Result<Tables> {
    if ledger.schema_version().map_err(|_| Invalid)? != 3 {
        return Err(Invalid);
    }
    let [mut accounts, mut movements] = HEADERS.map(|fields| {
        vec![fields.iter().map(|name| name.to_string()).collect()]
    });
    for account in ledger.accounts().map_err(|_| Invalid)? {
        let opening = ledger.opening_cents(account.id).map_err(|_| Invalid)?.ok_or(Invalid)?;
        accounts.push(vec![
            account.id.0.to_string(),
            text(Some(&account.name))?,
            opening.to_string(),
        ]);
        for row in ledger.movements(account.id).map_err(|_| Invalid)? {
            let kind = match row.kind {
                MovementKind::Ingreso => "income",
                MovementKind::Gasto => "expense",
            };
            movements.push(vec![
                row.id.0.to_string(),
                account.id.0.to_string(),
                row.booked_on.to_string(),
                kind.into(),
                row.amount.value().to_string(),
                text(Some(&row.raw_description))?,
                text(row.category.as_deref())?,
                row.necessary.map_or_else(|| "unknown".into(), |v| v.to_string()),
                text(row.source_reference.as_deref())?,
            ]);
        }
    }
    Ok([accounts, movements])
}

fn workbook(tables: &Tables) -> Result<us::Spreadsheet> {
    let mut book = us::new_file_empty_worksheet();
    for (name, rows) in SHEETS.into_iter().zip(tables) {
        if rows.len() > MAX_ROWS + 1 {
            return Err(Invalid);
        }
        let sheet = book.new_sheet(name).map_err(|_| Invalid)?;
        for (r, row) in rows.iter().enumerate() {
            for (c, value) in row.iter().enumerate() {
                if value.encode_utf16().count() > 32_767 {
                    return Err(Invalid);
                }
                sheet.get_cell_mut((c as u32 + 1, r as u32 + 1)).set_value_string(value);
            }
        }
    }
    Ok(book)
}

fn write(book: &us::Spreadsheet) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    us::writer::xlsx::write_writer(book, &mut bytes).map_err(|_| Invalid)?;
    Ok(bytes)
}

/// Unencrypted bytes. Never return output if the reader observes a changed cell.
pub fn encode(ledger: &ImageLedger) -> Result<Vec<u8>> {
    let expected = tables(ledger)?;
    let bytes = write(&workbook(&expected)?)?;
    if read(&bytes)? != expected {
        return Err(Invalid);
    }
    Ok(bytes)
}

fn read(bytes: &[u8]) -> Result<Tables> {
    if bytes.len() > MAX_BYTES {
        return Err(Invalid);
    }
    let mut book = Xlsx::new(Cursor::new(bytes)).map_err(|_| Invalid)?;
    if book.sheet_names() != SHEETS {
        return Err(Invalid);
    }
    let mut tables = Tables::default();
    for (i, name) in SHEETS.into_iter().enumerate() {
        if !book.worksheet_formula(name).map_err(|_| Invalid)?.is_empty() {
            return Err(Invalid);
        }
        let cells = book.worksheet_range(name).map_err(|_| Invalid)?;
        if cells.start() != Some((0, 0)) || cells.width() != HEADERS[i].len()
            || cells.height() > MAX_ROWS + 1
        {
            return Err(Invalid);
        }
        for row in cells.rows() {
            let mut fields = Vec::with_capacity(row.len());
            for cell in row {
                match cell {
                    Data::String(s) if s.encode_utf16().count() <= 32_767 => fields.push(s.clone()),
                    _ => return Err(Invalid),
                }
            }
            tables[i].push(fields);
        }
        if tables[i][0] != HEADERS[i] {
            return Err(Invalid);
        }
    }
    Ok(tables)
}

fn canonical<T: FromStr + ToString>(s: &str) -> Result<T> {
    let value = s.parse::<T>().map_err(|_| Invalid)?;
    if value.to_string() != s {
        return Err(Invalid);
    }
    Ok(value)
}

fn string(s: &str) -> Result<Option<String>> {
    serde_json::from_str(s).map_err(|_| Invalid)
}

/// Rebuild a fresh v3 ledger. All writes are in memory until the caller publishes.
pub fn decode(bytes: &[u8], id: Uuid, key: ImageKey) -> Result<ImageLedger> {
    let [accounts, movements] = read(bytes)?;
    let mut openings = Vec::new();
    for row in accounts.iter().skip(1) {
        let account = Account {
            id: AccountId(canonical(&row[0])?),
            name: string(&row[1])?.ok_or(Invalid)?,
        };
        openings.push((account, canonical(&row[2])?));
    }
    let mut rows = Vec::new();
    for row in movements.iter().skip(1) {
        rows.push(Movement {
            id: MovementId(canonical(&row[0])?),
            account_id: AccountId(canonical(&row[1])?),
            booked_on: canonical::<NaiveDate>(&row[2])?,
            kind: match row[3].as_str() {
                "income" => MovementKind::Ingreso,
                "expense" => MovementKind::Gasto,
                _ => return Err(Invalid),
            },
            amount: EuroCents::try_from(canonical::<i64>(&row[4])?).map_err(|_| Invalid)?,
            raw_description: string(&row[5])?.ok_or(Invalid)?,
            category: string(&row[6])?,
            necessary: match row[7].as_str() {
                "true" => Some(true),
                "false" => Some(false),
                "unknown" => None,
                _ => return Err(Invalid),
            },
            source_reference: string(&row[8])?,
        });
    }
    let mut ledger = ImageLedger::with_openings(id, key, &openings).map_err(|_| Invalid)?;
    ledger.insert(&[], &rows).map_err(|_| Invalid)?;
    Ok(ledger)
}

#[cfg(test)]
mod tests;
