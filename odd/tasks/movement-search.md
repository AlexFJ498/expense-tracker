# Phase 5 — find movements behind the summary
Locator: odd/tasks/movement-search.md
Users importing long periods need to trace a change without scanning every row.
Scope: read-only synthetic Spanish preview only. No official workbook, real data, app startup, IPC, financial persistence, edits or config changes.
Branch codex/movement-search from main 2f9122a. Auto-chain, stacked-to-main, M1 independent PR forecast 240–350 lines. Route delegated direct: multiple React, test and style files. Active spec before behavior.
- [x] M1 Search within the selected period or exact summary evidence IDs, combine accent/case-insensitive merchant search with category, count, clear and empty state. Preserve back context, privacy, display settings and keyboard access. No duplicate data source.
Strict TDD enabled by AGENTS.md: npm test -- src/preview RED then GREEN, npm test, npm run build, cargo test from src-tauri, npm audit and publication checks. No desktop launch or release build. M1: RED 3 failures, GREEN 11 preview tests; npm test 70 passed, build passed, cargo test --locked --offline 139 passed (2 skipped), audit clean. Visual check: 5 of 32 for Merc + Supermercado. Next: publication gate and CI.
