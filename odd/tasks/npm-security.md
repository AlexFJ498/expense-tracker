# Resolve npm audit findings

Locator: odd/tasks/npm-security.md
Branch: codex/npm-security. Base: main (41be12c). Authorized: verified commits, push and draft PR; no merge.
Goal: remove the baseline audit findings without changing product behavior. Exclude phase 0, private data, workbooks, real profiles, bank access, app launch and release builds.

- [x] S1 (delegated: dependency analysis and verification): reproduce with npm audit, update only affected npm dependencies and lock, then verify both audits, clean install, tests and build. No forced major upgrades.
- [ ] S2 (inline Git state, delegated verification): pass publication and security gates, record commit and open independent draft to main.

Strict TDD per AGENTS.md: audit as failing security regression, then zero findings and npm test, npm run build, cargo test from src-tauri (offline, temporary fixtures only). No UI changes.
Delivery: ask-on-risk, single coherent dependency change expected under 400 authored lines excluding generated lockfile. 0 committed. Review pending.
S1: npm audit 12 to 0; npm audit --omit=dev 0. npm 10 lock repair failed (edgesOut); npm 11.6.2 resolved it without force. jsdom ^27.4.0 permits patched parse5. npm ci, npm test (53), npm run build, offline cargo test (51) and git diff --check passed. Node 22.19.0. No release build or app launch. 2 manifest lines plus 846 generated lockfile lines.
S2 scope extension approved: remove only the unused opener:default grant (inline mechanical edit). No plugin or link behavior change intended. RED: capability check failed before removal. GREEN: capability check passed. Both audits zero; 53 UI and 51 Rust tests passed, web build and security scan passed. Desktop not launched. Next: review and publish. Keep PR-size policy in its own branch.
