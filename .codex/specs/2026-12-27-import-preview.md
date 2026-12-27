# Synthetic import preview

## Intent and scope
- Classify each normalized incoming ledger movement without writing or filtering it.
- Read ledger/mod.rs and MovementKind; add only ledger/preview.rs, its tests and module declaration.
- No app, file parsing, bank, IPC, persistence, coverage, reconciliation or classification edits.

## Decisions
- Stable references require a caller's explicit uniqueness guarantee for a nonblank source
  and nonblank reference within an account. Compare opaque identifiers exactly.
- Stable identity takes precedence. Changed date, direction, cents or raw description
  is a conflict, even among repeated IDs. Only one historical match and one incoming
  row can imply already recorded. Repeated IDs otherwise require review.
- Equal facts without comparable IDs suggest review, not removal. Different IDs from
  one guaranteed source identify distinct purchases. Ignore local IDs and editable labels.
- Output follows batch order. Candidates are zero-based input positions. Show at most
  eight examples per row, flag omissions and include a conflicting witness when present.
  No decision authorizes a write. Revert by removing this module and its declaration.

## Acceptance
- RED then GREEN: cargo test preview. Test overlapping periods, genuine twins,
  weak references, ambiguous repeats, conflicting cents and account isolation.
- Run cargo test --locked --offline, npm test and npm run build. No desktop launch.
