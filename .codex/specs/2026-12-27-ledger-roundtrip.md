# Recovery of an encrypted backup after device loss

## Intent and contract
- Combine the recovery and image trials without a new storage format. Move
  the owned, zeroizing ledger key into the image interface without cloning
  or exporting plaintext key bytes. Keep SQLite serialization enabled.
- Rust only. One owner for ledger/recovery.rs and store/images/tests.rs.
  No IPC, desktop activation, workbook access, migration or real key custody.

## Tests first and acceptance
- Use synthetic data and separate temporary locations. Keep the recovery
  secret in memory apart from the sealed envelope and encrypted backup.
- Lose the device directory and original key. An unrelated key must fail
  without altering the backup. Recover using the independently known ledger
  UUID, envelope and secret. Compare accounts, rows, IDs and cent totals.
- Run cargo test roundtrip, cargo test --locked --offline, npm test and
  npm run build. Rollback removes the handoff and this combined test only.
