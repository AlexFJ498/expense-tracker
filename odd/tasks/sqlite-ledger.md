# Phase 2 — isolated local persistence
Locator: odd/tasks/sqlite-ledger.md
Branch: codex/sqlite-ledger from main 51d37b8. Purpose: preserve exact amounts and identities through restarts, failed writes and recovery. No cutover.

Never locate, open, copy or alter the official workbook. Never launch the app, read user settings, use bank data, connect to a provider, import, migrate a user file or change existing storage. Only synthetic temporary test paths; no live storage until protection and key recovery are separately validated.
Strict TDD per AGENTS.md: cargo test ledger (RED, GREEN, refactor), cargo test from src-tauri. Gate before delivery: npm test, npm run build, npm audit and security checks. One writer, delegated direct (multiple new Rust files and tests). English artifacts.

- [x] L1 — Define stable account and movement identity, explicit movement kind, signed impact from nonnegative EUR cents, unknown necessity, checked totals and synthetic tests. Keep legacy models unchanged.
- [ ] L2 — Add isolated SQLite store and versioned schema. Test exact round trips after restart, invalid references, a forced mid-batch failure and safe refusal of unrelated/newer databases.
- [ ] L3 — Validate independent snapshots and restore candidates; prove corrupt input cannot overwrite existing data. Verify complete suite and record limitations before draft PR.

Delivery: ask-on-risk, target 500–750 authored lines plus generated lock changes. Prefer one cohesive storage unit under project policy; split at independent boundaries if needed. No merge authorization. 0 committed. Review pending.
L1: cargo test ledger failed 3 then passed 3; offline cargo test passed 68. git diff --check clean. Next: L2; driver not present in local Cargo cache. No real data accessed.
