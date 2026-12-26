# Phase 1 — offline banking feasibility
Locator: odd/tasks/banking-feasibility.md
Base: main 27ff76a. Branch: codex/banking-feasibility.

Can a read-only feed support irregular debit-account imports without risking existing history? Use an isolated Rust test target and an English decision record. No product wiring, actual data, workbook discovery, remembered profiles, banking traffic, sandbox, credentials, signing, or app launch. Leave manual imports independent.

- [x] F1 — Model consent, callback validation, protected-key availability, expiry, pagination, overlap, gaps and interrupted imports. Require deterministic tests showing no partial publication and safe retry. Document a decision and unverified assumptions. Delegated direct: spec and multiple test scenarios.
- [ ] F2 — Verify and publish a standalone draft to main. Delegated checks; inline Git state. No merge authorization for this new phase.

Strict TDD per AGENTS.md: cargo test --test banking_feasibility from src-tauri must fail before implementation, then pass; run offline cargo test, npm test, npm run build, npm audit and publication gate. No release build.
Delivery: ask-on-risk, one focused work unit forecast 300–380 authored lines, 0 committed. Review pending.
F1: test-only model; offline design feasible, live provider not approved. Six RED tests then GREEN; one more RED then GREEN for expiry at final page receipt. cargo test --test banking_feasibility: 7 passed; cargo test: 65 passed. rustfmt unavailable; manually formatted. Next: F2 publication gate.
