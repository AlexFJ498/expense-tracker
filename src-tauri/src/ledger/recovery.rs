//! Synthetic recovery rehearsal. No storage, password handling or IPC.
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM, NONCE_LEN};
use ring::rand::{SecureRandom, SystemRandom};
use uuid::Uuid;
use zeroize::Zeroizing;

const VERSION: u8 = 1;
const KEY_LEN: usize = 32;
const HEADER_LEN: usize = 1 + NONCE_LEN;
const TAG_OFFSET: usize = HEADER_LEN + KEY_LEN;
const ENVELOPE_LEN: usize = TAG_OFFSET + 16;

type KeyBytes = Zeroizing<[u8; KEY_LEN]>;

pub struct LedgerKey(KeyBytes);
pub struct RecoverySecret(KeyBytes);

#[derive(Debug, thiserror::Error)]
#[error("Key recovery failed")]
pub struct RecoveryError;

fn context(id: Uuid) -> Result<Aad<Vec<u8>>, RecoveryError> {
    if id.is_nil() {
        return Err(RecoveryError);
    }
    let mut bytes = b"expense-tracker/ledger-recovery".to_vec();
    bytes.push(VERSION);
    bytes.extend_from_slice(id.as_bytes());
    Ok(Aad::from(bytes))
}

fn random_key() -> Result<KeyBytes, RecoveryError> {
    let mut key = Zeroizing::new([0; KEY_LEN]);
    SystemRandom::new()
        .fill(&mut key[..])
        .map_err(|_| RecoveryError)?;
    Ok(key)
}

impl LedgerKey {
    pub fn generate() -> Result<Self, RecoveryError> {
        random_key().map(Self)
    }

    pub fn as_bytes(&self) -> &[u8; KEY_LEN] {
        &self.0
    }

    /// Transfer the owned zeroizing buffer directly to the image store.
    pub fn into_image_key(self) -> super::store::images::ImageKey {
        self.0
    }

    /// Keep the returned secret separate from the envelope. Each fresh secret
    /// is used for exactly one seal; callers cannot supply or reuse a nonce.
    pub fn seal(&self, id: Uuid) -> Result<([u8; ENVELOPE_LEN], RecoverySecret), RecoveryError> {
        let aad = context(id)?;
        let secret = RecoverySecret(random_key()?);
        let mut nonce = [0; NONCE_LEN];
        SystemRandom::new()
            .fill(&mut nonce)
            .map_err(|_| RecoveryError)?;

        let mut body = self.0.clone();
        let tag = secret
            .aead()?
            .seal_in_place_separate_tag(Nonce::assume_unique_for_key(nonce), aad, &mut body[..])
            .map_err(|_| RecoveryError)?;

        let mut envelope = [0; ENVELOPE_LEN];
        envelope[0] = VERSION;
        envelope[1..HEADER_LEN].copy_from_slice(&nonce);
        envelope[HEADER_LEN..TAG_OFFSET].copy_from_slice(&body[..]);
        envelope[TAG_OFFSET..].copy_from_slice(tag.as_ref());
        Ok((envelope, secret))
    }
}

impl RecoverySecret {
    /// Import only a previously generated recovery secret, not a password.
    pub fn from_bytes(bytes: KeyBytes) -> Self {
        Self(bytes)
    }

    pub fn into_bytes(self) -> KeyBytes {
        self.0
    }

    fn aead(&self) -> Result<LessSafeKey, RecoveryError> {
        UnboundKey::new(&AES_256_GCM, &self.0[..])
            .map(LessSafeKey::new)
            .map_err(|_| RecoveryError)
    }

    /// The expected identity must come from outside the untrusted envelope.
    pub fn recover(&self, id: Uuid, envelope: &[u8]) -> Result<LedgerKey, RecoveryError> {
        if envelope.len() != ENVELOPE_LEN || envelope[0] != VERSION {
            return Err(RecoveryError);
        }
        let aad = context(id)?;
        let nonce = Nonce::try_assume_unique_for_key(&envelope[1..HEADER_LEN])
            .map_err(|_| RecoveryError)?;
        let mut body = Zeroizing::new(envelope[HEADER_LEN..].to_vec());
        let plaintext = self
            .aead()?
            .open_in_place(nonce, aad, &mut body[..])
            .map_err(|_| RecoveryError)?;
        let mut key = Zeroizing::new([0; KEY_LEN]);
        key.copy_from_slice(plaintext);
        Ok(LedgerKey(key))
    }
}

#[cfg(test)]
mod tests;
