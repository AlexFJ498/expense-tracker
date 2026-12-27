//! Device custody is injected, never discovered or initialized on unlock.
use super::recovery::{LedgerKey, RecoverySecret};
use super::store::images::{ImageKey, ImageLedger};
use std::path::Path;
use uuid::Uuid;

#[derive(Debug, thiserror::Error)]
pub enum CustodyError {
    #[error("No device key is enrolled")]
    Missing,
    #[error("Device key storage is unavailable")]
    Unavailable,
    #[error("A device key is already enrolled")]
    AlreadyEnrolled,
    #[error("Ledger verification failed")]
    Invalid,
}

/// Scope entries to the trusted ledger identity. Never expose provider diagnostics.
pub trait DeviceKeys {
    /// Read only. Distinguish a missing key from a locked or unavailable service.
    fn load(&self, id: Uuid) -> Result<ImageKey, CustodyError>;

    /// Atomically create the entry or return an error without changing custody.
    /// A provider without exclusive creation must fail closed, not check then set.
    fn create_if_absent(&mut self, id: Uuid, key: &LedgerKey) -> Result<(), CustodyError>;
}

pub fn unlock(
    device: &impl DeviceKeys,
    path: &Path,
    id: Uuid,
) -> Result<ImageLedger, CustodyError> {
    if id.is_nil() {
        return Err(CustodyError::Invalid);
    }
    let key = device.load(id)?;
    ImageLedger::open(path, id, key).map_err(|_| CustodyError::Invalid)
}

/// Explicit enrollment on a new device. The caller retains the independent
/// recovery material for retry; only the verified ledger key reaches custody.
pub fn recover_and_enroll(
    device: &mut impl DeviceKeys,
    path: &Path,
    id: Uuid,
    envelope: &[u8],
    secret: &RecoverySecret,
) -> Result<ImageLedger, CustodyError> {
    let key = secret
        .recover(id, envelope)
        .map_err(|_| CustodyError::Invalid)?;
    let image = ImageLedger::open(path, id, ImageKey::new(*key.as_bytes()))
        .map_err(|_| CustodyError::Invalid)?;
    device.create_if_absent(id, &key)?;
    Ok(image)
}

#[cfg(test)]
mod tests;
