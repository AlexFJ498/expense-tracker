# Device key custody boundary

## Intent and scope
- Unlock an existing encrypted ledger by trusted UUID. Missing or unavailable
  device custody must never create a new key or replace an existing one.
- Rust only: read ledger recovery and encrypted images, expose custody in
  ledger/mod.rs. No dependency, IPC, application, workbook or format changes.
- Only a synthetic in-memory provider in tests. Real device storage, key
  rotation and provisioning a brand-new ledger remain outside this slice.

## Contract
- Normal unlock only loads the device key. Reject nil identities before I/O.
- Explicit enrollment authenticates the recovery envelope and opens the actual
  encrypted image before submitting the recovered ledger key. The provider
  must atomically create an absent entry or fail without changing custody.
- Never pass recovery secrets to the provider. Report only fixed errors;
  leave the caller's independent recovery material available for retries.

## Tests first
- Run `cargo test custody` and `cargo test --locked --offline` in src-tauri.
  Cover restart after device loss, wrong key/identity, damaged material,
  unrelated valid image, locked service, collision and enrollment retry.
- Rollback: remove the custody module, tests and module declaration. No runtime
  activation or real credential service is involved.
