# Phase 3 — synthetic batch confirmation and reversal

## Scope and contract
- One Rust owner: store/images.rs, images/batches.rs and tests. Read preview,
  reconciliation and ledger types. No UI, IPC, existing importer or schema changes.
- Trusted disposable directory, one writer. Seed generation zero; each operation
  has one fixed, exclusive successor. Retain every generation. No automatic
  activation, durable receipt, directory tamper protection or crash recovery.
- Preview a single account. Keep normalized rows private; weak references require
  explicit review on equal facts. Skip only reviewed rows; reject conflicts.
- Bind to the entire encrypted base, not only the target account. Reconcile all
  affected rows in cents before publishing a verified encrypted successor.
  Opening balances are not stored yet; compare relative to zero.
- Undo requires the session receipt and unchanged previous and current images.
  Publish the prior state to a fresh slot. Never delete or overwrite files.

## Acceptance
- Test first: twins, repeat review, stale previews, changed receipts, collision,
  partial failure and exact recovery. Run cargo test batches, cargo test --locked
  --offline, npm test and npm run build. No app, real data or workbook access.
