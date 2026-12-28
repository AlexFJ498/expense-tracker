# Phase 3 — synthetic account reconciliation

## Intent and scope
- Compare a normalized source snapshot with its reloaded candidate without writes.
- Read ledger models and encrypted image API. One Rust owner for ledger/mod.rs,
  reconciliation.rs and reconciliation/tests.rs. No Excel, UI, IPC or activation.

## Contract
- Assign IDs once upstream and preserve them. Compare one explicit account, signed
  opening cents and all movement fields by ID, never by order or source reference.
- Report missing, extra and changed IDs. Invalid accounts, nil or duplicate IDs
  and arithmetic overflow fail closed. Even one cent blocks a match.
- Compare counts, income, expenses and cumulative closes for represented months
  and years. No inference of coverage. Opening balances are supplied externally;
  a match proves normalized fidelity only, not approval to import or activate.

## Acceptance
- Test first: encrypted synthetic round trip, twins, offsets, classification, signed
  openings, calendar boundaries and invalid inputs. Run cargo test reconciliation
  and cargo test --locked --offline in src-tauri. Desktop check N/A (pure Rust).
- Rollback: remove the module, tests and module declaration. No data migration.
