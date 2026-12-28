# Phase 3 — restart-safe import receipts

## Contract
- Rust owner: ledger/store/images.rs and images/batches.rs with synthetic tests.
  Supersedes the session-only limitation in the batch spec for new confirmations.
- Read ordinary container v1 unchanged. Version 2 authenticates the version and
  ledger UUID and encrypts the receipt together with the unchanged SQLite image.
  Publish only after reopening and comparing both rows and receipt. Plain saves
  and reversals write v1 without inheriting an import receipt.
- Recover a receipt from a trusted generation and its immediate predecessor.
  Bind batch UUID, account, generation, counts and SHA-256 of the entire prior
  encrypted file. Derive all paths locally. Reject changes or a later tip on undo.
- One writer in a trusted, immutable directory. Keep all generations. No defense
  against deletion of the entire tail or replay of a complete alternate history.
  No auto-activation, UI, IPC, schema changes, real files or credential access.

## Tests first
- Exercise restart, independent predecessor verification, stale and repeated undo,
  copied slots, tampering, wrong keys and v1 compatibility with cargo test history.
- Run cargo test --locked --offline, npm test and npm run build. Older binaries
  cannot open v2; retain the v1 source when rolling back this slice.
