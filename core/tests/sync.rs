use std::path::PathBuf;

use pollster::block_on;
use tempfile::TempDir;
use tessera_core::crypto::KdfParams;
use tessera_core::item::field;
use tessera_core::protocol::{Blob, Outcome, Pull, Record, Rekey, RekeyOutcome};
use tessera_core::sync::{self, Remote, Report};
use tessera_core::{Change, Error, Header, Hub, Id, Kind, Result, Vault};

fn kdf() -> KdfParams {
    KdfParams::with_cost(KdfParams::MIN_MEMORY_KIB, KdfParams::MIN_ITERATIONS, 1).unwrap()
}

struct Home {
    dir: TempDir,
    hub: Hub,
}

impl Home {
    fn new() -> Self {
        let dir = TempDir::new().unwrap();
        let hub = Hub::open(&dir.path().join("hub.db")).unwrap();
        Self { dir, hub }
    }

    fn path(&self, device: &str) -> PathBuf {
        self.dir.path().join(format!("{device}.db"))
    }

    fn create(&mut self, device: &str, password: &str) -> Vault {
        let mut vault = Vault::create(&self.path(device), password.as_bytes(), kdf()).unwrap();
        self.sync(&mut vault);
        vault
    }

    fn join(&mut self, device: &str, password: &str) -> Vault {
        block_on(sync::join(&self.path(device), &mut self.hub)).unwrap();
        let mut vault = Vault::unlock(&self.path(device), password.as_bytes()).unwrap();
        self.sync(&mut vault);
        vault
    }

    fn sync(&mut self, vault: &mut Vault) -> Report {
        block_on(sync::sync(vault, &mut self.hub)).unwrap()
    }
}

fn login(vault: &mut Vault, title: &str, password: &str) -> Id {
    vault
        .create_item(Kind::Login, &[Change::set(field::TITLE, title), Change::secret(field::PASSWORD, password)])
        .unwrap()
}

fn value(vault: &mut Vault, id: Id, name: &str) -> Option<String> {
    vault.item(id).unwrap().value(name).map(str::to_owned)
}

fn snapshot(vault: &mut Vault) -> Vec<String> {
    let mut items: Vec<String> = vault.items().unwrap().map(|item| serde_json::to_string(item).unwrap()).collect();
    items.sort();
    items
}

#[test]
fn offline_edits_of_different_fields_both_survive() {
    let mut home = Home::new();
    let mut laptop = home.create("laptop", "pw");
    let id = login(&mut laptop, "Mail", "one");
    home.sync(&mut laptop);
    let mut phone = home.join("phone", "pw");
    phone.update(id, &[Change::set(field::USERNAME, "me@example.com")]).unwrap();
    laptop.update(id, &[Change::secret(field::PASSWORD, "two")]).unwrap();
    home.sync(&mut laptop);
    let report = home.sync(&mut phone);
    assert_eq!(report.merged, 1);
    home.sync(&mut laptop);
    for vault in [&mut laptop, &mut phone] {
        assert_eq!(value(vault, id, field::USERNAME).as_deref(), Some("me@example.com"));
        assert_eq!(value(vault, id, field::PASSWORD).as_deref(), Some("two"));
    }
    assert_eq!(snapshot(&mut laptop), snapshot(&mut phone));
    assert_eq!(laptop.item(id).unwrap().history.len(), 2);
}

#[test]
fn the_later_edit_of_the_same_field_wins_everywhere() {
    let mut home = Home::new();
    let mut laptop = home.create("laptop", "pw");
    let id = login(&mut laptop, "Bank", "first");
    home.sync(&mut laptop);
    let mut phone = home.join("phone", "pw");
    laptop.update(id, &[Change::secret(field::PASSWORD, "laptop")]).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(5));
    phone.update(id, &[Change::secret(field::PASSWORD, "phone")]).unwrap();
    home.sync(&mut phone);
    home.sync(&mut laptop);
    home.sync(&mut phone);
    assert_eq!(value(&mut laptop, id, field::PASSWORD).as_deref(), Some("phone"));
    assert_eq!(snapshot(&mut laptop), snapshot(&mut phone));
}

#[test]
fn trash_restore_and_purge_travel_and_purge_beats_offline_edits() {
    let mut home = Home::new();
    let mut laptop = home.create("laptop", "pw");
    let kept = login(&mut laptop, "Kept", "a");
    let gone = login(&mut laptop, "Gone", "b");
    home.sync(&mut laptop);
    let mut phone = home.join("phone", "pw");
    laptop.trash_item(kept).unwrap();
    laptop.purge_item(gone).unwrap();
    phone.update(gone, &[Change::set(field::NOTES, "edited offline")]).unwrap();
    home.sync(&mut laptop);
    home.sync(&mut phone);
    assert!(matches!(phone.item(gone), Err(Error::NotFound)));
    assert_eq!(phone.trashed().unwrap().len(), 1);
    assert!(phone.entries().unwrap().is_empty());
    phone.restore_item(kept).unwrap();
    home.sync(&mut phone);
    home.sync(&mut laptop);
    assert_eq!(laptop.entries().unwrap().len(), 1);
    assert_eq!(snapshot(&mut laptop), snapshot(&mut phone));
}

#[test]
fn attachments_travel_and_detached_files_leave_the_hub() {
    let mut home = Home::new();
    let mut laptop = home.create("laptop", "pw");
    let id = login(&mut laptop, "Server", "x");
    let file = laptop.attach(id, "key.pem", b"-----BEGIN-----").unwrap();
    home.sync(&mut laptop);
    assert!(home.hub.blob(file).unwrap().is_some());
    let mut phone = home.join("phone", "pw");
    assert_eq!(phone.attachment(id, file).unwrap().as_slice(), b"-----BEGIN-----");
    phone.detach(id, file).unwrap();
    home.sync(&mut phone);
    assert!(home.hub.blob(file).unwrap().is_none());
    home.sync(&mut laptop);
    assert!(matches!(laptop.attachment(id, file), Err(Error::NotFound)));
    let too_big = vec![0u8; tessera_core::protocol::MAX_ATTACHMENT + 1];
    assert!(matches!(laptop.attach(id, "big.bin", &too_big), Err(Error::Invalid(_))));
}

#[test]
fn files_missing_offline_say_so_and_arrive_at_home() {
    let mut home = Home::new();
    let mut laptop = home.create("laptop", "pw");
    let id = login(&mut laptop, "Server", "x");
    home.sync(&mut laptop);
    let mut phone = home.join("phone", "pw");
    let file = laptop.attach(id, "notes.txt", b"hello").unwrap();
    home.sync(&mut laptop);
    let mut flaky = Flaky { hub: &mut home.hub, calls: 0, fail_at: 2 };
    assert!(matches!(block_on(sync::sync(&mut phone, &mut flaky)), Err(Error::Network(_))));
    assert_eq!(phone.item(id).unwrap().live_attachments().count(), 1);
    assert!(matches!(phone.attachment(id, file), Err(Error::Invalid(_))));
    home.sync(&mut phone);
    assert_eq!(phone.attachment(id, file).unwrap().as_slice(), b"hello");
}

#[test]
fn groups_are_optional_flat_and_duplicates_merge() {
    let mut home = Home::new();
    let mut laptop = home.create("laptop", "pw");
    let mail = login(&mut laptop, "Mail", "a");
    home.sync(&mut laptop);
    let mut phone = home.join("phone", "pw");
    let work_laptop = laptop.create_group("Work").unwrap();
    laptop.move_to(mail, Some(work_laptop)).unwrap();
    let work_phone = phone.create_group(" work ").unwrap();
    let vpn = login(&mut phone, "VPN", "b");
    phone.move_to(vpn, Some(work_phone)).unwrap();
    assert!(matches!(laptop.create_group("WORK"), Err(Error::Invalid(_))));
    assert!(matches!(laptop.create_group("Work/Due"), Err(Error::Invalid(_))));
    assert!(matches!(laptop.create_group("  "), Err(Error::Invalid(_))));
    home.sync(&mut laptop);
    home.sync(&mut phone);
    home.sync(&mut laptop);
    for vault in [&mut laptop, &mut phone] {
        let groups = vault.groups().unwrap();
        assert_eq!(groups.len(), 1, "{groups:?}");
        assert_eq!(groups[0].count, 2);
        assert_eq!(vault.item(mail).unwrap().group(), Some(groups[0].id));
        assert_eq!(vault.item(vpn).unwrap().group(), Some(groups[0].id));
    }
    let group = laptop.groups().unwrap()[0].id;
    laptop.delete_group(group).unwrap();
    home.sync(&mut laptop);
    home.sync(&mut phone);
    assert!(phone.groups().unwrap().is_empty());
    assert_eq!(phone.item(mail).unwrap().group(), None);
    assert_eq!(phone.entries().unwrap().len(), 2);
}

#[test]
fn password_change_rotates_keys_and_keeps_offline_work() {
    let mut home = Home::new();
    let mut laptop = home.create("laptop", "old");
    let id = login(&mut laptop, "Mail", "a");
    let file = laptop.attach(id, "a.txt", b"attached").unwrap();
    home.sync(&mut laptop);
    let mut phone = home.join("phone", "old");
    let offline = login(&mut phone, "Made offline", "c");
    block_on(sync::change_password(&mut laptop, &mut home.hub, b"new", kdf())).unwrap();
    assert_eq!(home.hub.header().unwrap().unwrap().epoch, 2);
    assert!(matches!(block_on(sync::sync(&mut phone, &mut home.hub)), Err(Error::Rekeyed)));
    assert!(matches!(phone.entries(), Err(Error::Rekeyed)));
    drop(phone);
    assert!(matches!(Vault::unlock(&home.path("phone"), b"old"), Err(Error::WrongPassword)));
    let mut phone = Vault::unlock(&home.path("phone"), b"new").unwrap();
    home.sync(&mut phone);
    home.sync(&mut laptop);
    assert_eq!(value(&mut laptop, offline, field::TITLE).as_deref(), Some("Made offline"));
    assert_eq!(phone.attachment(id, file).unwrap().as_slice(), b"attached");
    assert_eq!(snapshot(&mut laptop), snapshot(&mut phone));
    let pull = home.hub.pull(0).unwrap();
    assert!(pull.records.iter().all(|record| record.epoch == 2));
    assert!(matches!(pull.header.unwrap().unlock(b"old"), Err(Error::WrongPassword)));
}

#[test]
fn a_replaced_hub_gets_everything_back() {
    let mut home = Home::new();
    let mut laptop = home.create("laptop", "pw");
    let id = login(&mut laptop, "Mail", "a");
    let file = laptop.attach(id, "a.txt", b"data").unwrap();
    home.sync(&mut laptop);
    home.hub = Hub::open(&home.dir.path().join("fresh-hub.db")).unwrap();
    home.sync(&mut laptop);
    assert_eq!(home.hub.pull(0).unwrap().records.len(), 1);
    assert!(home.hub.blob(file).unwrap().is_some());
    let mut phone = home.join("phone", "pw");
    assert_eq!(value(&mut phone, id, field::TITLE).as_deref(), Some("Mail"));
}

#[test]
fn tampered_records_stop_the_sync() {
    let mut home = Home::new();
    let mut laptop = home.create("laptop", "pw");
    let id = login(&mut laptop, "Mail", "a");
    home.sync(&mut laptop);
    let mut phone = home.join("phone", "pw");
    let mut forged = home.hub.pull(0).unwrap().records.remove(0);
    let last = forged.blob.len() - 1;
    forged.blob[last] ^= 1;
    assert!(matches!(home.hub.push(1, &[forged]).unwrap()[0], Outcome::Accepted { rev: 2 }));
    assert!(matches!(block_on(sync::sync(&mut phone, &mut home.hub)), Err(Error::Corrupt)));
    assert_eq!(value(&mut phone, id, field::TITLE).as_deref(), Some("Mail"));
}

#[test]
fn a_locked_device_fetches_changes_that_apply_and_merge_on_unlock() {
    let mut home = Home::new();
    let mut laptop = home.create("laptop", "pw");
    let id = login(&mut laptop, "Mail", "one");
    home.sync(&mut laptop);
    let mut phone = home.join("phone", "pw");
    phone.update(id, &[Change::set(field::USERNAME, "me@example.com")]).unwrap();
    drop(phone);
    laptop.update(id, &[Change::secret(field::PASSWORD, "two")]).unwrap();
    let added = login(&mut laptop, "Bank", "three");
    let file = laptop.attach(added, "card.txt", b"attached").unwrap();
    home.sync(&mut laptop);

    assert_eq!(block_on(sync::fetch(&home.path("phone"), &mut home.hub)).unwrap(), 2);
    assert_eq!(block_on(sync::fetch(&home.path("phone"), &mut home.hub)).unwrap(), 0);
    let mut phone = Vault::unlock(&home.path("phone"), b"pw").unwrap();
    assert_eq!(value(&mut phone, id, field::PASSWORD).as_deref(), Some("two"));
    assert_eq!(value(&mut phone, id, field::USERNAME).as_deref(), Some("me@example.com"));
    assert_eq!(value(&mut phone, added, field::TITLE).as_deref(), Some("Bank"));
    assert!(matches!(phone.attachment(added, file), Err(Error::Invalid(_))));
    let report = home.sync(&mut phone);
    assert_eq!((report.received, report.sent), (0, 1));
    home.sync(&mut laptop);
    assert_eq!(value(&mut laptop, id, field::USERNAME).as_deref(), Some("me@example.com"));
    assert_eq!(phone.attachment(added, file).unwrap().as_slice(), b"attached");
    assert_eq!(snapshot(&mut laptop), snapshot(&mut phone));
}

#[test]
fn fetching_stops_at_a_new_vault_key_and_a_bad_record_is_pulled_again() {
    let mut home = Home::new();
    let mut laptop = home.create("laptop", "pw");
    let id = login(&mut laptop, "Mail", "a");
    home.sync(&mut laptop);
    drop(home.join("phone", "pw"));
    let mut forged = home.hub.pull(0).unwrap().records.remove(0);
    let last = forged.blob.len() - 1;
    forged.blob[last] ^= 1;
    assert!(matches!(home.hub.push(1, &[forged]).unwrap()[0], Outcome::Accepted { rev: 2 }));
    assert_eq!(block_on(sync::fetch(&home.path("phone"), &mut home.hub)).unwrap(), 1);
    let mut phone = Vault::unlock(&home.path("phone"), b"pw").unwrap();
    assert_eq!(value(&mut phone, id, field::TITLE).as_deref(), Some("Mail"));
    assert!(matches!(block_on(sync::sync(&mut phone, &mut home.hub)), Err(Error::Corrupt)));
    drop(phone);

    let mut home = Home::new();
    let mut laptop = home.create("laptop", "pw");
    login(&mut laptop, "Mail", "a");
    home.sync(&mut laptop);
    drop(home.join("phone", "pw"));
    block_on(sync::change_password(&mut laptop, &mut home.hub, b"new", kdf())).unwrap();
    login(&mut laptop, "After the change", "b");
    home.sync(&mut laptop);
    assert_eq!(block_on(sync::fetch(&home.path("phone"), &mut home.hub)).unwrap(), 0);
    let mut phone = Vault::unlock(&home.path("phone"), b"pw").unwrap();
    assert!(matches!(block_on(sync::sync(&mut phone, &mut home.hub)), Err(Error::Rekeyed)));
    drop(phone);
    let mut phone = Vault::unlock(&home.path("phone"), b"new").unwrap();
    home.sync(&mut phone);
    assert_eq!(snapshot(&mut laptop), snapshot(&mut phone));
}

#[test]
fn the_hub_refuses_a_second_vault_and_wrong_epochs() {
    let mut home = Home::new();
    home.create("laptop", "pw");
    let mut other = Vault::create(&home.path("other"), b"pw", kdf()).unwrap();
    assert!(matches!(block_on(sync::sync(&mut other, &mut home.hub)), Err(Error::Invalid(_))));
    let record = Record { id: Id::random().unwrap(), rev: 0, epoch: 2, blob: vec![1] };
    assert!(matches!(home.hub.push(2, &[record]), Err(Error::StaleEpoch)));
}

#[test]
fn pulls_are_paged() {
    let mut home = Home::new();
    let mut laptop = home.create("laptop", "pw");
    for index in 0..1203 {
        laptop.create_item(Kind::Note, &[Change::set(field::TITLE, format!("note {index}"))]).unwrap();
    }
    home.sync(&mut laptop);
    let first = home.hub.pull(0).unwrap();
    assert_eq!(first.records.len(), tessera_core::protocol::PAGE as usize);
    assert!(first.more);
    let mut phone = home.join("phone", "pw");
    assert_eq!(phone.entries().unwrap().len(), 1203);
}

#[test]
fn pulls_and_pushes_stay_within_the_message_budget() {
    let mut home = Home::new();
    let mut laptop = home.create("laptop", "pw");
    let note = "x".repeat(1024 * 1024);
    for index in 0..20 {
        laptop.create_item(Kind::Note, &[Change::set(field::TITLE, format!("{index}")), Change::set(field::NOTES, note.clone())]).unwrap();
    }
    home.sync(&mut laptop);
    let mut since = 0;
    let mut pages = 0;
    loop {
        let pull = home.hub.pull(since).unwrap();
        let bytes: usize = pull.records.iter().map(|record| record.blob.len()).sum();
        assert!(bytes <= tessera_core::protocol::PAGE_BYTES);
        pages += 1;
        since = pull.next;
        if !pull.more {
            break;
        }
    }
    assert!(pages >= 3, "{pages}");
    let mut phone = home.join("phone", "pw");
    assert_eq!(phone.entries().unwrap().len(), 20);
}

struct Flaky<'a> {
    hub: &'a mut Hub,
    calls: usize,
    fail_at: usize,
}

impl Flaky<'_> {
    fn step(&mut self) -> Result<()> {
        self.calls += 1;
        if self.calls == self.fail_at { Err(Error::Network("connection lost".into())) } else { Ok(()) }
    }
}

impl Remote for Flaky<'_> {
    async fn pull(&mut self, since: u64) -> Result<Pull> {
        self.step()?;
        Hub::pull(self.hub, since)
    }

    async fn init(&mut self, header: Header) -> Result<()> {
        self.step()?;
        self.hub.init(&header)
    }

    async fn push(&mut self, epoch: u32, records: Vec<Record>) -> Result<Vec<Outcome>> {
        let outcomes = self.hub.push(epoch, &records)?;
        self.step()?;
        Ok(outcomes)
    }

    async fn put_blob(&mut self, blob: Blob) -> Result<()> {
        self.hub.put_blob(&blob)?;
        self.step()
    }

    async fn drop_blobs(&mut self, ids: Vec<Id>) -> Result<()> {
        self.hub.drop_blobs(&ids)?;
        self.step()
    }

    async fn blob(&mut self, id: Id) -> Result<Option<Blob>> {
        self.step()?;
        Hub::blob(self.hub, id)
    }

    async fn rekey(&mut self, rekey: Rekey) -> Result<RekeyOutcome> {
        let outcome = self.hub.rekey(&rekey)?;
        self.step()?;
        Ok(outcome)
    }
}

#[test]
fn a_connection_lost_at_any_step_heals_on_the_next_sync() {
    for fail_at in 1..16 {
        let mut home = Home::new();
        let mut laptop = home.create("laptop", "pw");
        let id = login(&mut laptop, "Mail", "a");
        home.sync(&mut laptop);
        let mut phone = home.join("phone", "pw");
        phone.update(id, &[Change::set(field::USERNAME, "phone")]).unwrap();
        let file = phone.attach(id, "f.txt", b"file").unwrap();
        laptop.update(id, &[Change::set(field::NOTES, "laptop")]).unwrap();
        home.sync(&mut laptop);
        let mut flaky = Flaky { hub: &mut home.hub, calls: 0, fail_at };
        let _ = block_on(sync::sync(&mut phone, &mut flaky));
        home.sync(&mut phone);
        home.sync(&mut laptop);
        assert_eq!(snapshot(&mut laptop), snapshot(&mut phone), "failure at call {fail_at}");
        assert_eq!(laptop.attachment(id, file).unwrap().as_slice(), b"file");
    }
}

#[test]
fn a_password_change_interrupted_after_the_hub_committed_recovers() {
    for fail_at in 1..12 {
        let mut home = Home::new();
        let mut laptop = home.create("laptop", "old");
        let id = login(&mut laptop, "Mail", "a");
        home.sync(&mut laptop);
        let mut flaky = Flaky { hub: &mut home.hub, calls: 0, fail_at };
        let changed = block_on(sync::change_password(&mut laptop, &mut flaky, b"new", kdf()));
        drop(laptop);
        let epoch = home.hub.header().unwrap().unwrap().epoch;
        assert!(changed.is_err() || epoch == 2, "failure at call {fail_at}");
        let path = home.path("laptop");
        let mut laptop = match Vault::unlock(&path, b"new") {
            Ok(vault) => vault,
            Err(Error::WrongPassword) => Vault::unlock(&path, b"old").unwrap(),
            Err(error) => panic!("{error}"),
        };
        match block_on(sync::sync(&mut laptop, &mut home.hub)) {
            Ok(_) => {}
            Err(Error::Rekeyed) => {
                drop(laptop);
                laptop = Vault::unlock(&path, b"new").unwrap();
                home.sync(&mut laptop);
            }
            Err(error) => panic!("{error}"),
        }
        assert_eq!(value(&mut laptop, id, field::TITLE).as_deref(), Some("Mail"));
        let password = if epoch == 2 { "new" } else { "old" };
        let mut phone = home.join("phone", password);
        assert_eq!(snapshot(&mut laptop), snapshot(&mut phone), "failure at call {fail_at}");
    }
}
