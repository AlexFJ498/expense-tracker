//! Offline design experiment. No production modules, provider traffic or disk state.
use std::collections::BTreeMap;

const CALLBACK: &str = "https://example.invalid/return";
const MAX_PAGES: usize = 4; // local test budget, not a provider limit

#[derive(Debug, PartialEq)]
enum Stop {
    NoKey,
    InvalidCallback,
    NoConsent,
    Expired,
    Offline,
    PageLimit,
    Gap,
    Review,
}

#[derive(Default)]
struct MockVault {
    handle_available: bool,
}

#[derive(Default)]
struct ReadAccess {
    expected_state: Option<u32>,
    valid_until: Option<u32>,
    vault: MockVault,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Booking {
    day: u32,
    signed_cents: i64,
    merchant: &'static str,
}

type Reference = &'static str;
type Cursor = Option<u32>;

struct Page {
    rows: Vec<(Reference, Booking)>,
    continuation_key: Cursor,
    received_at: u32,
}

#[derive(Clone, Default, Debug, PartialEq)]
struct Ledger {
    covered_through: u32,
    booked: BTreeMap<Reference, Booking>,
    manual: Vec<Booking>,
}

const COFFEE: Booking = Booking {
    day: 34,
    signed_cents: -325,
    merchant: "Example Cafe",
};

impl ReadAccess {
    fn begin(&mut self, state: u32) -> Result<(), Stop> {
        self.revoke();
        if !self.vault.handle_available {
            return Err(Stop::NoKey);
        }
        self.expected_state = Some(state);
        Ok(())
    }

    fn callback(&mut self, url: &str, state: u32, until: Option<u32>) -> Result<(), Stop> {
        if self.expected_state.take() != Some(state) || url != CALLBACK {
            return Err(Stop::InvalidCallback);
        }
        self.valid_until = Some(until.ok_or(Stop::NoConsent)?);
        Ok(())
    }

    fn check(&self, now: u32) -> Result<(), Stop> {
        if !self.vault.handle_available {
            return Err(Stop::NoKey);
        }
        if now >= self.valid_until.ok_or(Stop::NoConsent)? {
            return Err(Stop::Expired);
        }
        Ok(())
    }

    fn revoke(&mut self) {
        self.expected_state = None;
        self.valid_until = None;
    }
}

impl Ledger {
    fn sync(
        &mut self,
        access: &ReadAccess,
        now: u32,
        start: Option<u32>,
        end: u32,
        mut fetch: impl FnMut(Cursor) -> Result<Page, Stop>,
    ) -> Result<(), Stop> {
        let start = start.ok_or(Stop::Gap)?;
        if start > self.covered_through.saturating_add(1) || start > end {
            return Err(Stop::Gap);
        }
        let mut staged = self.booked.clone();
        let mut visited = Vec::new();
        let mut cursor = None;
        for _ in 0..MAX_PAGES {
            access.check(now)?;
            if visited.contains(&cursor) {
                return Err(Stop::PageLimit);
            }
            visited.push(cursor);
            let page = fetch(cursor)?;
            access.check(page.received_at)?;
            for (reference, booking) in page.rows {
                if reference.trim().is_empty() || !(start..=end).contains(&booking.day) {
                    return Err(Stop::Review);
                }
                if staged.insert(reference, booking).is_some_and(|prior| prior != booking) {
                    return Err(Stop::Review);
                }
            }
            cursor = page.continuation_key;
            if cursor.is_none() {
                self.booked = staged;
                self.covered_through = self.covered_through.max(end);
                return Ok(());
            }
        }
        Err(Stop::PageLimit)
    }
}

#[test]
fn session_expiring_during_download_cannot_publish() {
    let mut ledger = existing();
    let result = ledger.sync(&granted(), 50, Some(31), 60, |cursor| {
        let mut page = feed(cursor)?;
        if cursor.is_some() {
            page.received_at = 100;
        }
        Ok(page)
    });
    assert_eq!(result, Err(Stop::Expired));
    assert_eq!(ledger, existing());
}

fn granted() -> ReadAccess {
    let mut access = ReadAccess::default();
    access.vault.handle_available = true;
    access.begin(7).unwrap();
    access.callback(CALLBACK, 7, Some(100)).unwrap();
    access
}

fn existing() -> Ledger {
    Ledger {
        covered_through: 30,
        booked: BTreeMap::from([("previous", Booking { day: 27, ..COFFEE })]),
        ..Ledger::default()
    }
}

fn feed(cursor: Cursor) -> Result<Page, Stop> {
    match cursor {
        None => Ok(Page {
            rows: vec![("a", COFFEE)],
            continuation_key: Some(19),
            received_at: 55,
        }),
        Some(19) => Ok(Page {
            rows: vec![("a", COFFEE), ("b", COFFEE)],
            continuation_key: None,
            received_at: 55,
        }),
        _ => Err(Stop::Offline),
    }
}

#[test]
fn only_a_matching_single_use_callback_can_grant_access() {
    let mut access = ReadAccess::default();
    assert_eq!(access.begin(7), Err(Stop::NoKey));
    access.vault.handle_available = true;
    for (url, state) in [("https://example.invalid/other", 7), (CALLBACK, 8)] {
        access.begin(7).unwrap();
        assert_eq!(access.callback(url, state, Some(100)), Err(Stop::InvalidCallback));
        assert_eq!(access.check(50), Err(Stop::NoConsent));
    }
    access.begin(9).unwrap();
    assert_eq!(access.callback(CALLBACK, 9, None), Err(Stop::NoConsent));
    assert_eq!(access.callback(CALLBACK, 9, Some(100)), Err(Stop::InvalidCallback));
    let mut active = granted();
    assert_eq!(active.callback(CALLBACK, 7, Some(200)), Err(Stop::InvalidCallback));
    assert_eq!(active.check(100), Err(Stop::Expired));
}

#[test]
fn losing_access_blocks_fetch_but_not_manual_entry() {
    let mut access = granted();
    let mut ledger = existing();
    let mut blocked = |access: &ReadAccess, expected| {
        let result = ledger.sync(access, 50, Some(28), 60, |_| panic!("unexpected fetch"));
        assert_eq!(result, Err(expected));
        assert_eq!(ledger, existing());
    };
    access.vault.handle_available = false;
    blocked(&access, Stop::NoKey);
    access.vault.handle_available = true;
    access.revoke();
    blocked(&access, Stop::NoConsent);
    ledger.manual.push(COFFEE);
    assert_eq!(ledger.manual.len(), 1);
}

#[test]
fn incomplete_download_is_atomic_and_retry_deduplicates_by_reference() {
    let mut ledger = existing();
    let access = granted();
    let result = ledger.sync(&access, 50, Some(28), 60, |cursor| {
        if cursor.is_some() {
            Err(Stop::Offline)
        } else {
            feed(cursor)
        }
    });
    assert_eq!(result, Err(Stop::Offline));
    assert_eq!(ledger, existing());
    for _ in 0..2 {
        ledger.sync(&access, 50, Some(28), 60, feed).unwrap();
        assert_eq!(ledger.covered_through, 60);
        assert_eq!(ledger.booked.len(), 3);
        assert_eq!(ledger.booked["a"].signed_cents + ledger.booked["b"].signed_cents, -650);
    }
}

#[test]
fn no_assumed_coverage_across_a_history_gap() {
    let mut ledger = existing();
    for start in [None, Some(32)] {
        assert_eq!(ledger.sync(&granted(), 50, start, 60, feed), Err(Stop::Gap));
        assert_eq!(ledger, existing());
    }
    ledger
        .sync(&granted(), 50, Some(31), 60, |_| {
            Ok(Page {
                rows: vec![],
                continuation_key: None,
                received_at: 55,
            })
        })
        .unwrap();
    assert_eq!(ledger.covered_through, 60);
}

#[test]
fn cursor_cycles_and_endless_unique_pages_are_bounded() {
    for repeat in [true, false] {
        let mut ledger = existing();
        let mut calls = 0;
        let result = ledger.sync(&granted(), 50, Some(31), 60, |_| {
            calls += 1;
            assert!(calls <= MAX_PAGES);
            Ok(Page {
                rows: vec![("a", COFFEE)],
                continuation_key: Some(if repeat { 1 } else { calls as u32 }),
                received_at: 55,
            })
        });
        assert_eq!(result, Err(Stop::PageLimit));
        assert_eq!(calls, if repeat { 2 } else { MAX_PAGES });
        assert_eq!(ledger, existing());
    }
}

#[test]
fn ambiguous_entries_require_review_without_overwriting_history() {
    for reference in ["", "previous"] {
        let mut ledger = existing();
        let result = ledger.sync(&granted(), 50, Some(28), 60, |_| {
            Ok(Page {
                rows: vec![(reference, COFFEE)],
                received_at: 55,
                continuation_key: None,
            })
        });
        assert_eq!(result, Err(Stop::Review));
        assert_eq!(ledger, existing());
    }
}
