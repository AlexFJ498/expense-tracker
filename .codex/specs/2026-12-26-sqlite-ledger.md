# Phase 2 — isolated local ledger

Keep the current application on its existing storage. Build a separate Rust ledger
for synthetic data only. Do not start the app, discover workbooks or profiles, or
connect to a bank. No migration of user files, IPC, or UI changes are in scope.

## Contract and verification

| Slice | Required evidence |
| --- | --- |
| L1 · Domain | Nonnegative EUR cents and explicit income/expense kind. Account-scoped totals are exact, reject overflow and return zero for empty input. |
| L2 · Persistence | A versioned SQLite store preserves IDs and original values after reopening. Invalid references and failed batches cannot change committed totals. Reject unrelated and newer databases. |
| L3 · Recovery | Validate snapshots independently before use. Corrupt candidates cannot replace the original; preserve rollback data. |

Use temporary test fixtures only. From `src-tauri`, run `cargo test ledger` before
and after each change, then `cargo test`. Follow the publication checklist before
delivery. Do not activate real storage without separate protection and recovery review.

## Decisions

- 2026-12-26: One Rust owner for `src-tauri/src/ledger` and its module registration.
  Keep the existing movement kinds from `src-tauri/src/models.rs`, not legacy row
  IDs or floating-point values. The workbook, dirty flag and save path are unchanged.
- Callers assign distinct typed UUIDs once. A source reference is metadata, not
  identity. Keep raw text and the booking date separate from editable category
  and necessity (`None` means unclassified). Use one EUR-only unit, not mixed currencies.
- No production call site in this phase. The ledger module and tests can be removed
  together without changing existing commands.
- L2: Create schema v1 in one transaction on a new path only. Before opening
  for writes, check the application ID, version and exact schema read-only.
  Refuse unknown versions instead of guessing at upgrades.
- Store UUIDs as blobs and cents as integers in strict tables. Enforce account
  references on every write and commit each batch as a unit. Errors must not
  echo paths, descriptions, account names or SQL values.

## Recovery rehearsal (synthetic data only)

1. Call `Store::snapshot` with a fresh path. Keep the original open if needed.
2. Call `Store::restore` with the snapshot as read-only input and another new
   path. Inspect the result with `Store::open`; no automatic activation occurs.
3. Keep both prior files. Never overwrite either, even on validation failure.

Both operations copy a consistent read transaction through SQLite's backup API.
Reopen the temporary copy independently and check schema v1, integrity, foreign
keys, typed records and exact account totals before publishing without replacement.
A busy copy fails without a retry loop. This is a local rollback mechanism, not
encryption, authentication, tamper detection or protection against disk loss.
Only use trusted, isolated test directories. No user-data rollout or upgrades.
