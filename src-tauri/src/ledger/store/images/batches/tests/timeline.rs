use super::*;
use std::fs;

impl Fixture {
    fn page(&self, start: Option<u64>, limit: usize) -> Result<Timeline> {
        Generation::timeline(&self.base.directory, self.base.id, self.key.clone(), start, limit)
    }

    fn first_import(&self) -> Receipt {
        self.plan(vec![movement(1)])
            .confirm(self.key.clone(), &[Import])
            .unwrap()
    }
}

#[test]
fn restart_discovers_two_imports_and_a_reversal_across_pages() {
    let f = Fixture::new();
    let (first_id, second_id) = {
        let first = f.first_import();
        let next = first
            .published()
            .preview(f.key.clone(), account(1).id, vec![movement(2), movement(3)])
            .unwrap();
        let second = next.confirm(f.key.clone(), &[Skip, KeepBoth]).unwrap();
        second.reverse(f.key.clone()).unwrap();
        (first.id(), second.id())
    };

    let page = f.page(None, 2).unwrap();
    assert_eq!(page.latest.number(), 3);
    assert_eq!(f.read(&page.latest), [movement(1)]);
    assert_eq!(page.entries[0].number, 3);
    assert!(page.entries[0].receipt.is_none());
    let second = page.entries[1].receipt.as_ref().unwrap();
    assert_eq!(second.id(), second_id);
    assert_eq!(second.counts(), (1, 1));
    assert_eq!(second.account(), account(1).id);
    assert!(second.reverse(f.key.clone()).is_err());
    assert_eq!(page.next, Some(1));

    let older = f.page(page.next, 20).unwrap();
    assert_eq!(older.latest.number(), 3);
    assert_eq!(older.entries.len(), 2);
    assert_eq!(older.entries[0].receipt.as_ref().unwrap().id(), first_id);
    assert_eq!(older.entries[1].number, 0);
    assert!(older.entries[1].receipt.is_none());
    assert_eq!(older.next, None);
    assert_eq!(fs::read_dir(&f.base.directory).unwrap().count(), 4);
}

#[test]
fn validates_bounds_and_scopes_names_to_one_ledger() {
    let f = Fixture::new();
    let dir = &f.base.directory;
    let id = f.base.id;
    fs::write(dir.join(format!("{}-99.image", Uuid::new_v4())), b"unrelated").unwrap();
    fs::write(dir.join(format!("{id}-1.image.tmp")), b"unpublished").unwrap();
    assert_eq!(f.page(None, 1).unwrap().latest.number(), 0);
    assert!(f.page(None, 0).is_err());
    assert!(f.page(None, 21).is_err());
    assert!(f.page(Some(1), 1).is_err());
    let wrong_key = LedgerKey::generate().unwrap().into_image_key();
    assert!(Generation::timeline(dir, id, wrong_key, None, 1).is_err());

    for suffix in ["01.image", "+1.image", "1.IMAGE", "18446744073709551615.image"] {
        let slot = dir.join(format!("{id}-{suffix}"));
        fs::copy(f.base.path(), &slot).unwrap();
        assert!(f.page(None, 1).is_err());
        fs::remove_file(slot).unwrap();
    }
    fs::create_dir(f.base.next().unwrap().path()).unwrap();
    assert!(f.page(None, 1).is_err());
}

#[test]
fn missing_genesis_or_intermediate_slot_blocks_discovery() {
    for missing in [0, 1] {
        let f = Fixture::new();
        f.first_import().reverse(f.key.clone()).unwrap();
        let slot = Generation::new(&f.base.directory, f.base.id, missing).unwrap();
        fs::remove_file(slot.path()).unwrap();
        assert!(f.page(None, 1).is_err());
    }
}

#[test]
fn older_page_still_authenticates_the_tip_and_its_import_link() {
    let f = Fixture::new();
    let import = f.first_import();
    let path = import.published().path();
    let bytes = fs::read(&path).unwrap();
    fs::write(&path, b"truncated").unwrap();
    assert!(f.page(Some(0), 1).is_err());
    fs::write(&path, bytes).unwrap();
    let mut baseline = f.base.open(f.key.clone()).unwrap();
    fs::remove_file(f.base.path()).unwrap();
    baseline.save(&f.base.path()).unwrap();
    assert!(f.page(Some(0), 1).is_err());
}

#[test]
fn unseen_old_payloads_are_not_opened_but_reject_their_own_page() {
    let f = Fixture::new();
    let first = f.first_import();
    first.reverse(f.key.clone()).unwrap();
    fs::write(first.published().path(), b"broken").unwrap();
    assert_eq!(f.page(None, 1).unwrap().latest.number(), 2);
    assert!(f.page(Some(1), 1).is_err());
}
