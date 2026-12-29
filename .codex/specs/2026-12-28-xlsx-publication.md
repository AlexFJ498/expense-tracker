# Phase 3 — verified synthetic file publication

## Scope and contract
- One Rust owner: ledger/interchange.rs and its publication submodule and tests.
  Read the XLSX codec, reconciliation and encrypted image store. No Tauri or UI.
- Export v3 data only. Stage unencrypted XLSX in the destination directory,
  sync, reread within the codec limit and compare every byte before publishing
  without replacement. Keep the published file handle, not a path to reopen.
- Import only through that session handle. Reject changed or oversized bytes
  before decoding. Compare the candidate with a separate expected ledger by
  account identity, name, signed opening, complete rows and calendar balances.
- Save the encrypted candidate to a fresh destination only after all checks.
  The image writer reopens and verifies its staged copy before publication.
- Trusted disposable directories and synthetic inputs only. No user files,
  bank statements, remembered paths, migration, activation or credential access.

## Tests first
- Reopen a generated multi-account ledger with twins and negative openings.
  Reject one-cent, classification, account, row and source changes. Preserve
  existing files and fail on aliases. No application launch.
- Run cargo test publication, cargo test --locked --offline, npm test and
  npm run build. Rollback removes the publication module and its declaration.
