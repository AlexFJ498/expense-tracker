# Opening balances for synthetic interchange

## Contract
- Create a fresh encrypted schema v3 ledger with one signed integer opening
  per account. An opening is not a movement, income or expense.
- Keep the v2 index and add a strict foreign-keyed opening table. Validate
  ownership, completeness and exact balances when opening and saving.
- Hold the initial account set fixed. Reject inserts that overflow any
  account's monthly, annual or final close before committing the batch.
- Include opening cents in preview reconciliation. Existing v1/v2 images
  report unknown and reconcile relative changes only; no automatic migration.

## Scope and verification
- Rust owner: ledger store, encrypted images, batches and reconciliation.
  No IPC, UI, live files, workbook access or conventional schema change.
- Fail first on missing opening support. Test negative and confirmed zero,
  empty accounts, restart, malformed input, rollback, undo and legacy reads.
- Run cargo test opening and cargo test --locked --offline in src-tauri.
  Reverting this feature removes v3 support; keep synthetic v3 images isolated.
