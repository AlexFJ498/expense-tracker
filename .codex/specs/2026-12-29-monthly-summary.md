# Phase 4 — monthly review for delayed imports

## S1: data contract
- One synthetic EUR account, normalized ledger movements and explicit coverage
  from day one through the confirmed inclusive end. No coverage inferred from rows.
- Rust owns checked cents, cumulative expenses, savings, tenths of a percent,
  and category comparisons. Use the latest complete month or the latest known
  range if none is complete. Compare only adjacent complete calendar months.
- Emit signed cents, dates, IDs and category codes for exact drill-downs. Reject
  ambiguous coverage, duplicate IDs and numbers unsafe for JavaScript.
- One generated fixture for the isolated preview, never live data. The generator
  and tests are the only writers of synthetic inputs. No IPC, workbook or startup
  changes. Roll back the summary module, its declaration and preview fixture together.
- Read ledger/mod.rs, existing models, types and API; no bridge changes needed.

## Acceptance
- Test first: October and November 2026 including all three additional restaurant
  visits; partial December; zero-spend days; no income; gaps and numeric bounds.
- Run cargo test summary and cargo test --locked --offline from src-tauri.
  Regenerate only with cargo test --offline regenerate_summary_fixture -- --ignored.
  Ordinary tests verify parity without writing. Run npm test and npm run build.
- The separate UI slice consumes src/preview/summary.json without recalculating money.
