# Phase 3 — verified history discovery

## Contract
- Discover the newest retained generation from the trusted ledger UUID and
  directory. Require ordinary files with canonical names and no gaps from zero.
  Ignore other ledgers. Apply the same slot check before publishing a successor.
- Return 1–20 entries newest first, starting at an optional inclusive generation.
  Give the next cursor and the actual latest generation, even on older pages.
  Ordinary snapshots (including reversals) carry no import receipt.
- Authenticate the tip and each requested entry, including each import's direct
  predecessor. Fail the page on any verification error; never fall back.
- One writer, immutable generations. A page does not certify unseen history
  or detect removal of the entire tail. No activation, IPC, schema or file
  format changes, real credentials or workbook access.

## Verification
- One Rust owner: read the history spec and image batches, update batches
  and synthetic tests. Reverting this slice restores manual generation lookup.
- Test restart, multiple imports, reversal, paging, wrong keys, changed or
  missing files, noncanonical slots and unrelated files. No runtime launch.
- Run cargo test timeline, cargo test --locked --offline, npm test and npm run build.
