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

## S2: offline monthly preview
- Serve only /summary-preview.html in development. Mount the Spanish preview
  under src/preview directly, without app bootstrap, preferences, IPC or live files.
- Use the approved compact dark reference. Respect the fixture's selected month,
  dates and signed totals. Show incomplete coverage without future points.
- Test keyboard-accessible daily values, privacy, month changes, category filters
  and the three highlighted IDs separately. Run npm test and npm run build.

## S3: display preferences
- Only the isolated preview reads and writes `expense-tracker:summary-demo:display:v1`.
  Validate each field; use in-memory state when storage is unavailable.
- Default to dark, compact and 100%. Offer light or system, comfortable rows
  and independent 50–200% zoom in ten-point steps. Keep OS theme changes live.
- Label the settings trigger in the folded sidebar. Escape returns focus.
  Support Ctrl/Cmd +/- and 0 outside text entry; reflow at high zoom.
- Test settings, shortcuts, privacy and storage failures with npm test -- src/preview.
  Run npm test and npm run build. Leave the production entry unchanged.
