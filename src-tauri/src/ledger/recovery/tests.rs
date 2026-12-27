use super::*;
use uuid::Uuid;
use zeroize::Zeroizing;

const ID: Uuid = Uuid::from_u128(17);

fn synthetic_key() -> LedgerKey {
    LedgerKey(Zeroizing::new([0xab; 32]))
}

#[test]
fn recovers_from_separate_bytes_after_device_loss() {
    let (envelope, offline_secret) = {
        let device = synthetic_key();
        let (sealed, secret) = device.seal(ID).unwrap();
        (sealed.to_vec(), secret.into_bytes())
    };

    let imported = RecoverySecret::from_bytes(offline_secret);
    let restored = imported.recover(ID, &envelope).unwrap();
    assert!(restored.as_bytes() == &[0xab; 32]);
}

#[test]
fn seals_use_independent_secrets_and_nonces() {
    let device = LedgerKey::generate().unwrap();
    let (first, original) = device.seal(ID).unwrap();
    let (second, other) = device.seal(ID).unwrap();
    assert!(original.0 != other.0);
    assert_ne!(&first[1..13], &second[1..13]);
    assert!(other.recover(ID, &first).is_err());
    assert!(original.recover(ID, &second).is_err());
}

#[test]
fn requires_an_independently_known_non_nil_ledger_id() {
    let device = synthetic_key();
    assert!(device.seal(Uuid::nil()).is_err());
    let (sealed, secret) = device.seal(ID).unwrap();
    assert!(secret.recover(Uuid::nil(), &sealed).is_err());
    assert!(secret.recover(Uuid::from_u128(18), &sealed).is_err());
}

#[test]
fn rejects_damage_and_unknown_versions_without_replacing_the_original() {
    let device = synthetic_key();
    let (sealed, secret) = device.seal(ID).unwrap();
    assert_eq!(sealed.len(), 61);
    assert_eq!(sealed[0], 1);
    for offset in 0..sealed.len() {
        let mut changed = sealed;
        changed[offset] ^= 0x80;
        let error = secret.recover(ID, &changed).err().unwrap();
        assert_eq!(error.to_string(), "Key recovery failed");
        assert_eq!(format!("{error:?}"), "RecoveryError");
        assert!(secret.recover(ID, &sealed[..offset]).is_err());
    }
    let mut extended = sealed.to_vec();
    extended.push(0);
    assert!(secret.recover(ID, &extended).is_err());
    let restored = secret.recover(ID, &sealed).unwrap();
    assert!(restored.as_bytes() == device.as_bytes());
}
