# Reversible encrypted ledger upgrade

## Intent and scope
- Prove a safe, explicit schema transition on small synthetic images. No app
  activation, user files, IPC, real key storage, bank connection or Excel access.
- Read and change only Rust ledger/store.rs, store/images.rs and upgrade tests.
  Keep the file-backed store on schema 1 and the encrypted container on format 1.

## Contract
- Authenticate a schema 1 image, then publish a verified independent encrypted
  recovery image before modifying the in-memory copy. Never replace any path.
- In one transaction add a nonunique partial index on account and non-null
  source reference, set schema 2 and validate its exact declarations.
- Compare all typed data against the recovery image. Verify and publish a new
  encrypted image. Opening an image never upgrades it or selects a live file.
- Roll back by opening the original or recovery image. Changes made after the
  upgrade are not replayed. A failed operation may leave the verified backup.
  Existing trusted-directory and 8 MiB image limits apply.

## Tests first
- Run cargo test upgrade, cargo test --locked --offline, npm test and npm run build.
- Cover repeated charges, exact totals and IDs, independent rollback, failure
  after DDL, invalid schema/version pairs, wrong keys and occupied paths.
- After simulated device loss, recover both images with one off-device secret.
  Only the latest schema 2 image should contain the post-upgrade charge.
