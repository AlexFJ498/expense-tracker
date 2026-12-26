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
