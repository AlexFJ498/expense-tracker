use super::*;
use crate::ledger::{Account, AccountId};
use std::collections::{hash_map::Entry, HashMap};
use tempfile::tempdir;

#[derive(Default)]
struct Device {
    keys: HashMap<Uuid, ImageKey>,
    locked: bool,
    attempts: usize,
}

impl DeviceKeys for Device {
    fn load(&self, id: Uuid) -> Result<ImageKey, CustodyError> {
        if self.locked {
            return Err(CustodyError::Unavailable);
        }
        self.keys.get(&id).cloned().ok_or(CustodyError::Missing)
    }

    fn create_if_absent(&mut self, id: Uuid, key: &LedgerKey) -> Result<(), CustodyError> {
        self.attempts += 1;
        if self.locked {
            return Err(CustodyError::Unavailable);
        }
        match self.keys.entry(id) {
            Entry::Occupied(_) => Err(CustodyError::AlreadyEnrolled),
            Entry::Vacant(slot) => {
                slot.insert(ImageKey::new(*key.as_bytes()));
                Ok(())
            }
        }
    }
}

fn save(path: &Path, id: Uuid, key: LedgerKey) -> Account {
    let account = Account {
        id: AccountId(Uuid::new_v4()),
        name: "Synthetic account".into(),
    };
    let mut image = ImageLedger::new(id, key.into_image_key()).unwrap();
    image.insert(std::slice::from_ref(&account), &[]).unwrap();
    image.save(path).unwrap();
    account
}

#[test]
fn normal_unlock_cannot_replace_missing_locked_or_wrong_keys() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("ledger");
    let id = Uuid::new_v4();
    save(&path, id, LedgerKey::generate().unwrap());
    let mut device = Device::default();
    assert!(matches!(
        unlock(&device, &path, id),
        Err(CustodyError::Missing)
    ));

    device.locked = true;
    assert!(matches!(
        unlock(&device, &path, id),
        Err(CustodyError::Unavailable)
    ));
    assert!(matches!(
        unlock(&device, &path, Uuid::nil()),
        Err(CustodyError::Invalid)
    ));

    device.locked = false;
    device
        .keys
        .insert(id, LedgerKey::generate().unwrap().into_image_key());
    assert!(matches!(
        unlock(&device, &path, id),
        Err(CustodyError::Invalid)
    ));
    assert_eq!(device.attempts, 0);
}

#[test]
fn recovery_rejects_bad_material_before_any_enrollment_attempt() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("ledger");
    let id = Uuid::new_v4();
    let key = LedgerKey::generate().unwrap();
    let (envelope, secret) = key.seal(id).unwrap();
    save(&path, id, key);
    let unrelated = dir.path().join("other");
    save(&unrelated, id, LedgerKey::generate().unwrap());
    let wrong = LedgerKey::generate().unwrap().seal(id).unwrap().1;
    let mut damaged = envelope;
    damaged[1] ^= 1;
    let mut device = Device::default();

    for (image, expected, material, credential) in [
        (&path, Uuid::nil(), &envelope, &secret),
        (&path, Uuid::new_v4(), &envelope, &secret),
        (&path, id, &damaged, &secret),
        (&path, id, &envelope, &wrong),
        (&unrelated, id, &envelope, &secret),
    ] {
        let result = recover_and_enroll(&mut device, image, expected, material, credential);
        assert!(matches!(result, Err(CustodyError::Invalid)));
    }
    assert_eq!(device.attempts, 0);
    assert!(device.keys.is_empty());
}

#[test]
fn lost_device_can_retry_enrollment_and_restart_without_recovery_material() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("backup");
    let id = Uuid::new_v4();
    let mut replacement = Device::default();
    let account = {
        let key = LedgerKey::generate().unwrap();
        let (envelope, secret) = key.seal(id).unwrap();
        let mut original = Device::default();
        original.create_if_absent(id, &key).unwrap();
        let account = save(&path, id, key);
        drop(unlock(&original, &path, id).unwrap());
        drop(original);

        replacement.locked = true;
        let result = recover_and_enroll(&mut replacement, &path, id, &envelope, &secret);
        assert!(matches!(result, Err(CustodyError::Unavailable)));
        assert!(replacement.keys.is_empty());

        replacement.locked = false;
        let image =
            recover_and_enroll(&mut replacement, &path, id, &envelope, &secret).unwrap();
        assert_eq!(image.accounts().unwrap(), std::slice::from_ref(&account));
        account
    };

    let reopened = unlock(&replacement, &path, id).unwrap();
    assert_eq!(reopened.accounts().unwrap(), [account]);
    assert_eq!(replacement.keys.len(), 1);
    assert_eq!(replacement.attempts, 2);
}

#[test]
fn existing_device_entry_wins_even_with_a_valid_different_recovery_key() {
    let dir = tempdir().unwrap();
    let id = Uuid::new_v4();
    let original = dir.path().join("original");
    let mut device = Device::default();
    let key = LedgerKey::generate().unwrap();
    device.create_if_absent(id, &key).unwrap();
    let expected = save(&original, id, key);

    let other = dir.path().join("other");
    let key = LedgerKey::generate().unwrap();
    let (envelope, secret) = key.seal(id).unwrap();
    save(&other, id, key);
    let result = recover_and_enroll(&mut device, &other, id, &envelope, &secret);
    assert!(matches!(result, Err(CustodyError::AlreadyEnrolled)));
    assert_eq!(device.attempts, 2);
    let image = unlock(&device, &original, id).unwrap();
    assert_eq!(image.accounts().unwrap(), [expected]);
}
