# Phase 3 — synthetic XLSX interchange v1

## Intent and scope
- Transfer an explicit-opening EUR ledger through generated XLSX bytes and into
  a fresh in-memory encrypted-ledger session. Never use the legacy workbook.
- One Rust owner: ledger/interchange.rs, its tests and module declaration.
  Read ledger types, image storage and reconciliation. No UI, IPC or file paths.
- Trusted synthetic inputs only. The size checks are not a hostile archive
  sandbox. XLSX bytes are unencrypted. File publication is a separate slice.

## Contract
- Accounts and Movements sheets in order, versioned headers, text cells only.
  Use canonical UUIDs, ISO dates, decimal integer cents, income/expense and
  true/false/unknown. Encode free text as JSON strings and absent fields as
  null to preserve empty strings, whitespace and formula-like text.
- Verify every encoded cell by rereading. Reject unsupported shapes, formulas,
  duplicate identities, invalid references, missing openings or lossy values.
  Import all rows or return an error without exposing a partial ledger.

## Acceptance
- Test first: exact twins, large amounts, empty accounts, malformed inputs and
  literal text. Run cargo test interchange, cargo test --locked --offline,
  npm test and npm run build. Roll back by removing this isolated module.
