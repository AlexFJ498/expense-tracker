# Encrypted SQLite image trial

## Intent and scope
- Test one small synthetic ledger across restart and independent backup recovery.
- Rust only: ledger/store.rs, its schema and tests, Cargo dependencies. No IPC,
  UI, application startup, real files, migration, key custody or changes to Excel.
- Keep the existing file-backed store separate. Never expose its plaintext
  snapshot method from the image interface.

## Contract
- Keep SQLite and its temporary storage in memory. Accept a separate random
  32-byte key and a trusted, non-nil ledger UUID. Never log inputs or secrets.
- Save a full image (up to 8 MiB) to a fresh path. Authenticate version and
  ledger identity with AES-256-GCM and a fresh random nonce for every image.
- Only write encrypted bytes to a temporary sibling. Reopen, authenticate and
  validate schema, integrity, typed records and totals before no-clobber publication.
- Reject malformed or oversized inputs before deserializing. No plaintext fallback.

## Tests first and acceptance
- Run cargo test images, cargo test --locked, npm test and npm run build.
- Check temporary bytes and final files, restart and backup independence,
  rejected inputs, exact IDs and totals, and preservation of existing files.
- This trial rewrites the entire database per save. Not intended for concurrent
  writers or large ledgers. Trusted test directories only. No claims about
  OS paging, crash dumps, rollback attacks, secure erasure or power-loss durability.
