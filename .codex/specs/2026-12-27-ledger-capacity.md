# Encrypted image capacity

## Intent and contract
- Never acknowledge a batch that makes the encrypted ledger too large or its
  per-account income or expense totals unrepresentable in integer cents.
- Validate the SQLite page footprint and touched accounts inside the write
  transaction. Reject the entire batch, including new accounts, on failure.
- Apply the same 8 MiB boundary before committing the v2 index. Keep the
  independent publication checks and the conventional storage path unchanged.
- Read and change only Rust ledger storage and tests. No format, app, IPC,
  workbook or real-data changes. Reverting this slice restores save-only checks.

## Acceptance
- Start with failing Rust tests for oversized writes, overflowing totals and
  index growth. Verify rollback, successful retry and encrypted reopen.
- Run `cargo test capacity` and `cargo test --locked --offline` in src-tauri.
  Use the opt-in v2 synthetic trial for capacity, not as a timing assertion.

## Synthetic v2 trial
Run `cargo test --locked --offline capacity_trial -- --ignored --nocapture`
from src-tauri. One account, 10,000 charges per batch, distributed 16-byte IDs,
3,650 cycling dates, 22-byte references and 43-byte ASCII descriptions. Each
checkpoint writes a fresh encrypted file and compares every reopened row.

| Attempted rows | Retained rows | File bytes | Insert ms | Save ms | Open ms |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 10,000 | 10,000 | 2,838,557 | 45.6598 | 197.6184 | 93.676 |
| 20,000 | 20,000 | 5,619,741 | 54.146 | 385.8487 | 181.3164 |
| 30,000 | 20,000 | 5,619,741 | 44.4025 | 392.5353 | 180.6709 |

The third batch exceeded 8 MiB and rolled back. Its save/open timings measure
the preserved state. File sizes include 29 bytes of envelope overhead; the
limit applies to SQLite pages alone. One debug run is not a production latency
estimate or a universal row limit. Index layout and text lengths affect capacity.
This guard bounds committed images, not peak memory or available disk space.
