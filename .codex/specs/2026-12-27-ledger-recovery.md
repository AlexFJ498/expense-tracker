# Phase 2 — independent key recovery rehearsal

## Intent and scope
- Prove that loss of a simulated device vault does not prevent recovery of a
  synthetic ledger key. Keep all test material in memory.
- Read the isolated ledger spec and Rust ledger module. One Rust owner changes
  only the recovery module, its registration and Cargo dependencies.
- No application launch, real credentials, file access, IPC, Excel or migration.
  Neither SQLite nor its snapshots are encrypted by this experiment.

## Contract
- Wrap a 32-byte key with ring AES-256-GCM. Generate an independent 32-byte
  recovery secret and 12-byte nonce for every seal. Never accept a password.
- V1 envelope: version byte, nonce, 32 bytes of ciphertext, 16-byte tag.
  Authenticate the domain, version and caller's independently known non-nil
  ledger UUID. Keep the recovery secret separate from the envelope.
- Return a new key only after authentication. Use one opaque error; do not
  log secrets. Zeroize owned plaintext and secret buffers on drop.

## Tests first and rollback
- Run `cargo test recovery` before and after implementation, then
  `cargo test --locked` from `src-tauri`. Test lost-device recovery, fresh
  seals, ID and credential mismatch, malformed input and unchanged originals.
- No desktop harness: no runtime integration. Removing this module, registration
  and direct dependencies requires no data rollback.
- Still required: protected storage and snapshots, independent custody of the
  recovery secret and ledger ID, and a policy for rotation and stale envelopes.
