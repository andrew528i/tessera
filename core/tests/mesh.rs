use std::path::PathBuf;

use pollster::block_on;
use tempfile::TempDir;
use tessera_core::crypto::KdfParams;
use tessera_core::id::Id;
use tessera_core::item::field;
use tessera_core::members::{Claim, DeviceKind};
use tessera_core::protocol::{Blob, Hello, Page, Welcome};
use tessera_core::sync::{self, Applied, Remote, Replica, Report};
use tessera_core::generated::Origin;
use tessera_core::vault::SILENT_MILLIS;
use tessera_core::webauthn::{self, Caller};
use tessera_core::{Change, Error, Header, Item, Kind, Result, Vault};

const PASSWORD: &[u8] = b"correct horse battery";

fn kdf() -> KdfParams {
    KdfParams::with_cost(KdfParams::MIN_MEMORY_KIB, KdfParams::MIN_ITERATIONS, 1).unwrap()
}

pub struct Device {
    _dir: TempDir,
    pub path: PathBuf,
    pub name: String,
    pub vault: Option<Vault>,
}

impl Device {
    pub fn founder(name: &str) -> Self {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("replica.db");
        let vault = Vault::create(&path, PASSWORD, kdf()).unwrap();
        Self { _dir: dir, path, name: fingerprint(name), vault: Some(vault) }
    }

    pub fn join(name: &str, from: &Device) -> Self {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("replica.db");
        let source = Replica::open(&from.path).unwrap();
        Replica::open(&path).unwrap().join(&source.header().unwrap().unwrap(), &source.statements().unwrap()).unwrap();
        Self { _dir: dir, path, name: fingerprint(name), vault: None }
    }

    pub fn unlock(&mut self, password: &[u8]) -> Result<()> {
        self.vault = Some(Vault::unlock(&self.path, password)?);
        Ok(())
    }

    pub fn lock(&mut self) {
        self.vault = None;
    }

    pub fn vault(&mut self) -> &mut Vault {
        self.vault.as_mut().expect("the device is unlocked")
    }

    pub fn snapshot(&mut self) -> Vec<Item> {
        let vault = self.vault();
        let mut items: Vec<Item> = vault.items().unwrap().cloned().collect();
        items.sort_by_key(|item| item.id);
        items
    }

    pub fn versions(&self) -> usize {
        Replica::open(&self.path).unwrap().version_count().unwrap()
    }
}

fn fingerprint(name: &str) -> String {
    format!("{name:-<43}")
}

struct Direct {
    server: Replica,
    client: String,
}

impl Direct {
    fn guard(&self) -> Result<()> {
        let members = self.server.members()?;
        if !members.devices.is_empty() && !members.contains(&self.client) {
            return Err(Error::Invalid("not a member".into()));
        }
        Ok(())
    }
}

impl Remote for Direct {
    async fn hello(&mut self, hello: Hello) -> Result<Welcome> {
        self.guard()?;
        self.server.welcome(&self.client, hello)
    }

    async fn statements(&mut self, header: Option<Header>, statements: Vec<Vec<u8>>) -> Result<()> {
        self.guard()?;
        if self.server.members()?.devices.is_empty() {
            self.server.adopt(header.as_ref(), &statements).map(drop)
        } else {
            self.server.accept_statements(&self.client, header.as_ref(), &statements).map(drop)
        }
    }

    async fn pull(&mut self, since: u64) -> Result<Page> {
        self.guard()?;
        self.server.serve_pull(&self.client, since)
    }

    async fn push(&mut self, log: Id, page: Page) -> Result<Applied> {
        self.guard()?;
        self.server.accept_push(&self.client, log, &page)
    }

    async fn blob(&mut self, id: Id) -> Result<Option<Blob>> {
        self.server.blob(id)
    }

    async fn put_blob(&mut self, blob: Blob) -> Result<()> {
        self.server.accept_blob(&blob).map(drop)
    }

    async fn missing(&mut self) -> Result<Vec<Id>> {
        self.server.missing()
    }
}

pub fn sync(client: &mut Device, server: &mut Device) -> Report {
    let mut replica = Replica::open(&client.path).unwrap();
    let mut remote = Direct { server: Replica::open(&server.path).unwrap(), client: client.name.clone() };
    let report = block_on(sync::sync(&mut replica, &server.name, &mut remote)).unwrap();
    for device in [client, server] {
        if let Some(vault) = device.vault.as_mut() {
            match vault.tidy() {
                Ok(()) | Err(Error::Rekeyed) => {}
                Err(error) => panic!("tidy failed: {error}"),
            }
        }
    }
    report
}

fn create(device: &mut Device, title: &str) -> Id {
    device.vault().create_item(Kind::Login, &[Change::set(field::TITLE, title)]).unwrap()
}

fn value(device: &mut Device, id: Id, name: &str) -> Option<String> {
    device.vault().item(id).unwrap().value(name).map(str::to_owned)
}

#[test]
#[cfg(target_os = "linux")]
fn a_released_replica_keeps_no_hold_on_the_vault_file() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("replica.db");
    let held = || std::fs::read_dir("/proc/self/fd").unwrap().filter_map(|entry| std::fs::read_link(entry.unwrap().path()).ok()).any(|target| target.starts_with(folder.path()));
    let mut replica = Replica::open(&path).unwrap();
    assert!(held());
    replica.release().unwrap();
    assert!(!held(), "Windows cannot delete a file that is still open");
    assert!(replica.header().unwrap().is_none());
}

#[test]
fn concurrent_edits_merge_field_by_field_and_settle_without_ping_pong() {
    let mut desk = Device::founder("desk");
    let mut phone = Device::join("phone", &desk);
    phone.unlock(PASSWORD).unwrap();
    let id = create(&mut desk, "Mail");
    assert!(sync(&mut phone, &mut desk).received >= 2, "the new device receives the entry and the vault rows");
    assert_eq!(phone.vault().entries().unwrap().len(), 1, "the new device sees the entry, not the opaque rows");
    desk.vault().update(id, &[Change::secret(field::PASSWORD, "from desk")]).unwrap();
    phone.vault().update(id, &[Change::set(field::USERNAME, "me@phone")]).unwrap();
    phone.vault().update(id, &[Change::set(field::TITLE, "Mail on phone")]).unwrap();
    sync(&mut phone, &mut desk);
    sync(&mut phone, &mut desk);
    assert_eq!(desk.snapshot(), phone.snapshot());
    assert_eq!(value(&mut desk, id, field::PASSWORD).as_deref(), Some("from desk"));
    assert_eq!(value(&mut desk, id, field::USERNAME).as_deref(), Some("me@phone"));
    assert_eq!(value(&mut desk, id, field::TITLE).as_deref(), Some("Mail on phone"));
    assert_eq!(
        (desk.vault().entries().unwrap().len(), phone.vault().entries().unwrap().len()),
        (1, 1),
        "concurrent versions settle into one entry"
    );
    let quiet = sync(&mut phone, &mut desk);
    assert_eq!(quiet, Report::default(), "nothing bounces back and forth");
    let quiet = sync(&mut desk, &mut phone);
    assert_eq!(quiet, Report::default());
}

fn group_names(device: &mut Device) -> Vec<String> {
    device.vault().groups().unwrap().into_iter().map(|group| group.name).collect()
}

fn group_id(device: &mut Device, name: &str) -> Id {
    device.vault().groups().unwrap().into_iter().find(|group| group.name == name).unwrap().id
}

#[test]
fn the_group_order_syncs_and_concurrent_moves_converge() {
    let mut desk = Device::founder("desk");
    let mut phone = Device::join("phone", &desk);
    phone.unlock(PASSWORD).unwrap();
    for name in ["Bank", "Family", "Travel", "Work"] {
        desk.vault().create_group(name).unwrap();
    }
    sync(&mut phone, &mut desk);
    let work = group_id(&mut desk, "Work");
    desk.vault().move_group(work, 0).unwrap();
    sync(&mut phone, &mut desk);
    assert_eq!(group_names(&mut phone), ["Work", "Bank", "Family", "Travel"]);

    let travel = group_id(&mut desk, "Travel");
    let family = group_id(&mut phone, "Family");
    let bank = group_id(&mut phone, "Bank");
    desk.vault().move_group(travel, 0).unwrap();
    phone.vault().move_group(family, 0).unwrap();
    phone.vault().rename_group(bank, "Money").unwrap();
    sync(&mut phone, &mut desk);
    sync(&mut phone, &mut desk);
    assert_eq!(desk.snapshot(), phone.snapshot());
    assert_eq!(group_names(&mut desk), group_names(&mut phone));
    let names = group_names(&mut desk);
    assert_eq!(names[2..], ["Work", "Money"], "both moved groups go above the rest");
    assert!(names[..2].contains(&"Travel".to_owned()) && names[..2].contains(&"Family".to_owned()), "{names:?}");

    desk.vault().move_group(work, 3).unwrap();
    phone.vault().move_group(work, 0).unwrap();
    sync(&mut phone, &mut desk);
    sync(&mut phone, &mut desk);
    assert_eq!(group_names(&mut desk), group_names(&mut phone), "a group moved on both devices lands in one place everywhere");
    assert_eq!(sync(&mut phone, &mut desk), Report::default());
}

#[test]
fn the_same_entry_added_on_two_devices_is_kept_on_both() {
    let mut desk = Device::founder("desk");
    let mut phone = Device::join("phone", &desk);
    phone.unlock(PASSWORD).unwrap();
    let ours = create(&mut desk, "Mail");
    let theirs = create(&mut phone, " mail");
    sync(&mut phone, &mut desk);
    assert_eq!(desk.snapshot(), phone.snapshot());
    let ids: Vec<Id> = desk.vault().entries().unwrap().into_iter().map(|item| item.id).collect();
    assert!(ids.len() == 2 && ids.contains(&ours) && ids.contains(&theirs), "a duplicate from another device always applies");
    desk.vault().update(ours, &[Change::secret(field::PASSWORD, "still editable")]).unwrap();
    assert!(matches!(phone.vault().create_item(Kind::Login, &[Change::set(field::TITLE, "MAIL")]), Err(Error::Duplicate { .. })));
}

#[test]
fn a_locked_device_relays_entries_and_files_it_cannot_read() {
    let mut desk = Device::founder("desk");
    let mut laptop = Device::join("laptop", &desk);
    let mut phone = Device::join("phone", &desk);
    laptop.unlock(PASSWORD).unwrap();
    let id = create(&mut desk, "Bank");
    let file = desk.vault().attach(id, "card.png", b"picture bytes").unwrap();
    sync(&mut phone, &mut desk);
    assert!(Replica::open(&phone.path).unwrap().missing().unwrap().is_empty(), "the locked phone fetched the file too");
    let report = sync(&mut laptop, &mut phone);
    assert_eq!(report.files, 1);
    assert_eq!(laptop.vault().attachment(id, file).unwrap().as_slice(), b"picture bytes");
    laptop.vault().update(id, &[Change::set(field::NOTES, "via the phone")]).unwrap();
    sync(&mut laptop, &mut phone);
    sync(&mut desk, &mut phone);
    assert_eq!(value(&mut desk, id, field::NOTES).as_deref(), Some("via the phone"));
    desk.vault().detach(id, file).unwrap();
    sync(&mut phone, &mut desk);
    sync(&mut laptop, &mut phone);
    assert!(laptop.vault().attachment(id, file).is_err());
    assert_eq!(desk.snapshot(), laptop.snapshot());
}

#[test]
fn using_an_entry_on_one_device_lifts_it_on_the_others_without_touching_the_entry() {
    let mut desk = Device::founder("desk");
    let mut phone = Device::join("phone", &desk);
    phone.unlock(PASSWORD).unwrap();
    let mail = create(&mut desk, "Mail");
    let bank = create(&mut desk, "Bank");
    sync(&mut phone, &mut desk);
    let entries = phone.snapshot();

    phone.vault().mark_used(bank).unwrap();
    let first = phone.vault().used().unwrap()[&bank];
    phone.vault().mark_used(bank).unwrap();
    assert_eq!(phone.vault().used().unwrap()[&bank], first, "a second use within a minute writes nothing");
    assert_eq!(phone.snapshot(), entries, "the entries stay as they were and the usage record is not one of them");
    assert_eq!(phone.vault().entries().unwrap().len(), 2);

    sync(&mut phone, &mut desk);
    assert_eq!(desk.vault().used().unwrap().keys().collect::<Vec<_>>(), [&bank]);
    desk.vault().mark_used(mail).unwrap();
    sync(&mut phone, &mut desk);
    let used = phone.vault().used().unwrap();
    assert!(used[&mail] >= used[&bank], "the latest use from any device counts");
    assert_eq!(
        (desk.vault().used().unwrap().len(), phone.vault().used().unwrap().len()),
        (2, 2),
        "each device keeps one usage record, no concurrent versions"
    );

    let later = phone.vault().used().unwrap()[&mail] + SILENT_MILLIS;
    assert_eq!(phone.vault().forget_silent_usage(later).unwrap(), 1, "the desk has been silent too long");
    assert_eq!(phone.vault().used().unwrap().keys().collect::<Vec<_>>(), [&bank], "only the phone's own record is left");
    sync(&mut phone, &mut desk);
    desk.vault().mark_used(mail).unwrap();
    sync(&mut phone, &mut desk);
    assert!(phone.vault().used().unwrap().contains_key(&mail), "a device that comes back starts a new record");

    desk.vault().trash_item(mail).unwrap();
    assert!(matches!(desk.vault().mark_used(mail), Err(Error::NotFound)));
    desk.vault().change_password(b"brand new", kdf()).unwrap();
    assert!(desk.vault().used().unwrap().contains_key(&bank), "usage survives a new master password");
    sync(&mut phone, &mut desk);
    phone.unlock(b"brand new").unwrap();
    assert!(phone.vault().used().unwrap().contains_key(&bank));
}

#[test]
fn a_password_generated_on_one_device_can_be_found_on_the_others_until_a_login_takes_it() {
    let mut desk = Device::founder("desk");
    let mut phone = Device::join("phone", &desk);
    phone.unlock(PASSWORD).unwrap();
    let now = tessera_core::clock::now_millis();
    let origin = Origin { domain: Some("shop.example.com".into()), ..Origin::default() };
    phone.vault().keep_generated("made-on-the-phone", &origin, now).unwrap();
    sync(&mut phone, &mut desk);
    let kept = desk.vault().generated(now).unwrap();
    assert_eq!(kept.iter().map(|kept| kept.password.as_str()).collect::<Vec<_>>(), ["made-on-the-phone"]);
    assert_eq!(kept[0].origin.domain.as_deref(), Some("shop.example.com"));
    assert!(desk.vault().entries().unwrap().is_empty());

    desk.vault().create_item(Kind::Login, &[Change::set(field::TITLE, "Shop"), Change::secret(field::PASSWORD, "made-on-the-phone")]).unwrap();
    sync(&mut phone, &mut desk);
    assert!(phone.vault().generated(now).unwrap().is_empty(), "a login that took the password clears it everywhere");
}

#[test]
fn a_new_password_reaches_every_device_and_old_sessions_must_unlock_again() {
    let mut desk = Device::founder("desk");
    let mut phone = Device::join("phone", &desk);
    phone.unlock(PASSWORD).unwrap();
    let id = create(&mut desk, "Mail");
    let file = desk.vault().attach(id, "a.txt", b"attached").unwrap();
    sync(&mut phone, &mut desk);
    desk.vault().change_password(b"brand new", kdf()).unwrap();
    sync(&mut phone, &mut desk);
    assert!(matches!(phone.vault().items().map(drop), Err(Error::Rekeyed)));
    assert!(matches!(phone.unlock(PASSWORD), Err(Error::WrongPassword)));
    phone.unlock(b"brand new").unwrap();
    assert_eq!(value(&mut phone, id, field::TITLE).as_deref(), Some("Mail"));
    sync(&mut phone, &mut desk);
    assert_eq!(phone.vault().attachment(id, file).unwrap().as_slice(), b"attached");
    assert!(Vault::unlock(&desk.path, PASSWORD).is_err());
}

#[test]
fn changes_made_under_a_losing_password_are_recovered() {
    let mut left = Device::founder("left");
    let mut right = Device::join("right", &left);
    right.unlock(PASSWORD).unwrap();
    let id = create(&mut left, "Shared");
    sync(&mut right, &mut left);
    left.vault().change_password(b"left password", kdf()).unwrap();
    right.vault().change_password(b"right password", kdf()).unwrap();
    left.vault().update(id, &[Change::set(field::NOTES, "left notes")]).unwrap();
    right.vault().update(id, &[Change::set(field::USERNAME, "right user")]).unwrap();
    sync(&mut right, &mut left);
    let left_wins = Replica::open(&left.path).unwrap().header().unwrap() == Replica::open(&right.path).unwrap().header().unwrap()
        && Vault::unlock(&left.path, b"left password").is_ok();
    let (winner_password, loser_password, loser) =
        if left_wins { (&b"left password"[..], &b"right password"[..], &mut right) } else { (&b"right password"[..], &b"left password"[..], &mut left) };
    loser.unlock(winner_password).unwrap();
    assert!(loser.vault().needs_recovery().unwrap());
    assert!(loser.vault().update(id, &[Change::set(field::TITLE, "blocked")]).is_err(), "half-readable entries stay read-only");
    assert!(matches!(loser.vault().recover(b"wrong"), Err(Error::WrongPassword)));
    assert_eq!(loser.vault().recover(loser_password).unwrap(), 1);
    assert!(!loser.vault().needs_recovery().unwrap());
    sync(&mut right, &mut left);
    left.unlock(winner_password).unwrap();
    right.unlock(winner_password).unwrap();
    sync(&mut right, &mut left);
    for device in [&mut left, &mut right] {
        assert_eq!(value(device, id, field::NOTES).as_deref(), Some("left notes"));
        assert_eq!(value(device, id, field::USERNAME).as_deref(), Some("right user"));
    }
    assert_eq!(left.snapshot(), right.snapshot());
}

#[test]
fn device_statements_spread_and_removals_win() {
    let mut desk = Device::founder("desk");
    let mut phone = Device::join("phone", &desk);
    let add = |device: &str, kind| Claim::Add { fingerprint: fingerprint(device), name: device.to_owned(), kind };
    let statement = desk.vault().sign_claim(add("desk", DeviceKind::Desktop)).unwrap();
    let phone_statement = desk.vault().sign_claim(add("phone", DeviceKind::Mobile)).unwrap();
    desk.vault().add_statements(&[statement, phone_statement]).unwrap();
    sync(&mut phone, &mut desk);
    let members = Replica::open(&phone.path).unwrap().members().unwrap();
    assert!(members.contains(&fingerprint("phone")) && members.contains(&fingerprint("desk")));
    phone.unlock(PASSWORD).unwrap();
    let removal = phone.vault().sign_claim(Claim::Remove { fingerprint: fingerprint("desk") }).unwrap();
    phone.vault().add_statements(&[removal]).unwrap();
    sync(&mut phone, &mut desk);
    let members = Replica::open(&desk.path).unwrap().members().unwrap();
    assert!(!members.contains(&fingerprint("desk")));
    assert!(members.contains(&fingerprint("phone")));
    assert_eq!(Replica::open(&desk.path).unwrap().statements().unwrap().len(), 3, "only what still matters is kept");

    desk.vault().change_password(b"rotated", kdf()).unwrap();
    sync(&mut phone, &mut desk);
    let members = Replica::open(&phone.path).unwrap().members().unwrap();
    assert!(members.contains(&fingerprint("phone")), "statements are re-signed with the new vault key");
    assert!(!members.contains(&fingerprint("desk")));
}

#[test]
fn a_password_changed_on_a_client_keeps_the_mesh_together() {
    let mut desk = Device::founder("desk");
    let mut laptop = Device::join("laptop", &desk);
    let mut phone = Device::join("phone", &desk);
    let claims: Vec<Vec<u8>> = [("desk", DeviceKind::Desktop), ("laptop", DeviceKind::Desktop), ("phone", DeviceKind::Mobile)]
        .into_iter()
        .map(|(name, kind)| desk.vault().sign_claim(Claim::Add { fingerprint: fingerprint(name), name: name.to_owned(), kind }).unwrap())
        .collect();
    desk.vault().add_statements(&claims).unwrap();
    sync(&mut laptop, &mut desk);
    sync(&mut phone, &mut desk);
    phone.unlock(PASSWORD).unwrap();
    laptop.unlock(PASSWORD).unwrap();

    laptop.vault().change_password(b"rotated", kdf()).unwrap();
    let removal = phone.vault().sign_claim(Claim::Remove { fingerprint: fingerprint("desk") }).unwrap();
    phone.vault().add_statements(&[removal]).unwrap();
    sync(&mut laptop, &mut desk);
    let members = Replica::open(&desk.path).unwrap().members().unwrap();
    assert!(["desk", "laptop", "phone"].iter().all(|name| members.contains(&fingerprint(name))), "the server took the new header with its devices");
    sync(&mut phone, &mut desk);
    phone.unlock(b"rotated").unwrap();
    phone.vault().tidy().unwrap();
    sync(&mut phone, &mut laptop);
    let members = Replica::open(&laptop.path).unwrap().members().unwrap();
    assert!(!members.contains(&fingerprint("desk")), "a removal signed under the old password survives the change");
    assert!(members.contains(&fingerprint("phone")) && members.contains(&fingerprint("laptop")));
}

#[test]
fn a_new_header_is_refused_from_a_device_it_leaves_out() {
    let mut desk = Device::founder("desk");
    let mut laptop = Device::join("laptop", &desk);
    let claims: Vec<Vec<u8>> = ["desk", "laptop"]
        .into_iter()
        .map(|name| desk.vault().sign_claim(Claim::Add { fingerprint: fingerprint(name), name: name.to_owned(), kind: DeviceKind::Desktop }).unwrap())
        .collect();
    desk.vault().add_statements(&claims).unwrap();
    sync(&mut laptop, &mut desk);
    laptop.unlock(PASSWORD).unwrap();
    laptop.vault().change_password(b"rotated", kdf()).unwrap();
    let leaving = laptop.vault().sign_claim(Claim::Remove { fingerprint: fingerprint("laptop") }).unwrap();
    laptop.vault().add_statements(&[leaving]).unwrap();
    let before = Replica::open(&desk.path).unwrap().header().unwrap();
    let mut replica = Replica::open(&laptop.path).unwrap();
    let mut remote = Direct { server: Replica::open(&desk.path).unwrap(), client: laptop.name.clone() };
    assert!(block_on(sync::sync(&mut replica, &desk.name, &mut remote)).is_err());
    assert_eq!(Replica::open(&desk.path).unwrap().header().unwrap(), before, "the desk keeps its header and its devices");
    assert!(Replica::open(&desk.path).unwrap().members().unwrap().contains(&fingerprint("laptop")));
}

#[test]
fn a_header_without_a_signed_lineage_is_refused() {
    let mut desk = Device::founder("desk");
    let mut phone = Device::join("phone", &desk);
    let stranger = Device::founder("stranger");
    let mut forged = Replica::open(&stranger.path).unwrap().header().unwrap().unwrap();
    forged.vault = Replica::open(&desk.path).unwrap().header().unwrap().unwrap().vault;
    forged.epoch = 7;
    let mut replica = Replica::open(&phone.path).unwrap();
    assert!(replica.adopt(Some(&forged), &[]).is_err());
    assert_eq!(replica.header().unwrap(), Replica::open(&desk.path).unwrap().header().unwrap());
    sync(&mut phone, &mut desk);
}

#[test]
fn different_vaults_never_mix() {
    let mut first = Device::founder("first");
    let mut second = Device::founder("second");
    let mut replica = Replica::open(&first.path).unwrap();
    let mut remote = Direct { server: Replica::open(&second.path).unwrap(), client: first.name.clone() };
    assert!(block_on(sync::sync(&mut replica, &second.name, &mut remote)).is_err());
    create(&mut first, "only mine");
    assert!(second.snapshot().is_empty());
}

mod convergence {
    use proptest::prelude::*;

    use super::*;

    const DEVICES: usize = 3;
    const FIELDS: [&str; 3] = [field::TITLE, field::USERNAME, field::NOTES];

    #[derive(Clone, Debug)]
    enum Op {
        Create(usize),
        Edit { device: usize, item: usize, field: usize, value: u8 },
        Trash { device: usize, item: usize },
        Purge { device: usize, item: usize },
        Group { device: usize, name: u8 },
        MoveGroup { device: usize, group: usize, index: usize },
        Sync { client: usize, server: usize },
        Lock(usize),
    }

    fn op() -> impl Strategy<Value = Op> {
        prop_oneof![
            2 => (0..DEVICES).prop_map(Op::Create),
            5 => (0..DEVICES, any::<usize>(), 0..FIELDS.len(), any::<u8>()).prop_map(|(device, item, field, value)| Op::Edit { device, item, field, value }),
            1 => (0..DEVICES, any::<usize>()).prop_map(|(device, item)| Op::Trash { device, item }),
            1 => (0..DEVICES, any::<usize>()).prop_map(|(device, item)| Op::Purge { device, item }),
            1 => (0..DEVICES, 0u8..3).prop_map(|(device, name)| Op::Group { device, name }),
            2 => (0..DEVICES, 0usize..3, 0usize..3).prop_map(|(device, group, index)| Op::MoveGroup { device, group, index }),
            4 => (0..DEVICES, 0..DEVICES).prop_filter("two devices", |(a, b)| a != b).prop_map(|(client, server)| Op::Sync { client, server }),
            1 => (0..DEVICES).prop_map(Op::Lock),
        ]
    }

    fn pair(devices: &mut [Device], a: usize, b: usize) -> (&mut Device, &mut Device) {
        if a < b {
            let (left, right) = devices.split_at_mut(b);
            (&mut left[a], &mut right[0])
        } else {
            let (left, right) = devices.split_at_mut(a);
            (&mut right[0], &mut left[b])
        }
    }

    fn tolerate(result: Result<()>) {
        match result {
            Ok(()) | Err(Error::NotFound) | Err(Error::Invalid(_)) | Err(Error::Duplicate { .. }) => {}
            Err(error) => panic!("unexpected error: {error}"),
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 24, ..ProptestConfig::default() })]

        #[test]
        fn every_device_ends_with_the_same_vault(ops in prop::collection::vec(op(), 1..40)) {
            let founder = Device::founder("d0");
            let mut devices = vec![founder];
            for index in 1..DEVICES {
                let device = Device::join(&format!("d{index}"), &devices[0]);
                devices.push(device);
            }
            for device in &mut devices[1..] {
                device.unlock(PASSWORD).unwrap();
            }
            for op in &ops {
                match op {
                    Op::Sync { client, server } => {
                        let (client, server) = pair(&mut devices, *client, *server);
                        sync(client, server);
                    }
                    Op::Lock(device) => devices[*device].lock(),
                    Op::Create(device) | Op::Edit { device, .. } | Op::Trash { device, .. } | Op::Purge { device, .. } | Op::Group { device, .. } | Op::MoveGroup { device, .. } => {
                        let device = &mut devices[*device];
                        if device.vault.is_none() {
                            device.unlock(PASSWORD).unwrap();
                        }
                        let vault = device.vault();
                        let items: Vec<Id> = vault.entries().unwrap().into_iter().map(|item| item.id).collect();
                        let pick = |index: usize| items.get(index % items.len().max(1)).copied();
                        match op {
                            Op::Create(seed) => tolerate(vault.create_item(Kind::Login, &[Change::set(field::TITLE, format!("item {seed}"))]).map(drop)),
                            Op::Edit { item, field, value, .. } => if let Some(id) = pick(*item) {
                                tolerate(vault.update(id, &[Change::set(FIELDS[*field], format!("v{value}"))]));
                            },
                            Op::Trash { item, .. } => if let Some(id) = pick(*item) { tolerate(vault.trash_item(id)) },
                            Op::Purge { item, .. } => if let Some(id) = pick(*item) { tolerate(vault.purge_item(id)) },
                            Op::Group { name, .. } => tolerate(vault.create_group(&format!("Group {name}")).map(drop)),
                            Op::MoveGroup { group, index, .. } => {
                                let groups: Vec<Id> = vault.groups().unwrap().into_iter().map(|group| group.id).collect();
                                if let Some(id) = groups.get(group % groups.len().max(1)) {
                                    tolerate(vault.move_group(*id, *index));
                                }
                            }
                            _ => unreachable!(),
                        }
                    }
                }
            }
            for device in &mut devices {
                if device.vault.is_none() {
                    device.unlock(PASSWORD).unwrap();
                }
            }
            for _ in 0..3 {
                for client in 0..DEVICES {
                    for server in 0..DEVICES {
                        if client != server {
                            let (client, server) = pair(&mut devices, client, server);
                            sync(client, server);
                        }
                    }
                }
            }
            let reference = devices[0].snapshot();
            let order = group_names(&mut devices[0]);
            for device in &mut devices[1..] {
                prop_assert_eq!(&device.snapshot(), &reference);
                prop_assert_eq!(&group_names(device), &order);
            }
            let rows = devices[0].versions();
            for device in &devices[1..] {
                prop_assert_eq!(device.versions(), rows);
            }
            for client in 0..DEVICES {
                for server in 0..DEVICES {
                    if client != server {
                        let (client, server) = pair(&mut devices, client, server);
                        prop_assert_eq!(sync(client, server), Report::default());
                    }
                }
            }
        }
    }
}

#[test]
fn an_import_and_its_undo_reach_another_device() {
    use tessera_core::import::{Draft, Format as ImportFormat, Parsed};
    use tessera_core::vault::Placement;
    let mut desk = Device::founder("desk");
    let mut phone = Device::join("phone", &desk);
    phone.unlock(PASSWORD).unwrap();
    let changes = vec![Change::set(field::TITLE, "Git"), Change::set(field::USERNAME, "me"), Change::secret(field::PASSWORD, "pass")];
    let parsed = Parsed {
        format: ImportFormat::KeePassXml,
        drafts: vec![Draft { key: "mesh:login".into(), kind: Kind::Login, group: Some("Work".into()), changes, recycle: false, expired: false, warnings: Vec::new() }],
        skipped: Vec::new(),
        warnings: Vec::new(),
        backup: None,
    };
    let report = desk.vault().import_drafts(&parsed, &Placement::KeepFolders, "desk", 1000).unwrap();
    assert_eq!(report.added, 1);
    sync(&mut phone, &mut desk);
    assert_eq!(group_names(&mut phone), ["Work"]);
    assert_eq!(phone.vault().entries().unwrap().len(), 1);
    let seen = phone.vault().activity().unwrap();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].id, report.activity);
    assert_eq!(seen[0].device, "desk");
    assert!(matches!(seen[0].action, tessera_core::Action::Import));
    assert_eq!(desk.vault().undo_import(report.activity).unwrap(), 1);
    sync(&mut phone, &mut desk);
    assert!(phone.vault().entries().unwrap().is_empty());
    assert_eq!(phone.vault().trashed().unwrap().len(), 1);
    assert!(phone.vault().groups().unwrap().is_empty());
    let seen = phone.vault().activity().unwrap();
    assert!(seen[0].undone.is_some());
    assert_eq!(seen[0].edited, Some(0));
}

#[test]
fn app_names_and_icons_sync_to_the_other_devices_without_becoming_entries() {
    let mut desk = Device::founder("desk");
    let mut phone = Device::join("phone", &desk);
    phone.unlock(PASSWORD).unwrap();
    let mut encoded = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(64, 64, image::Rgba([88, 204, 2, 255]))
        .write_to(&mut encoded, image::ImageFormat::Png)
        .unwrap();
    let icon = encoded.into_inner();
    assert!(phone.vault().remember_app("com.slack", "Slack", Some(&icon)).unwrap());
    sync(&mut phone, &mut desk);
    let stored = desk.vault().app("com.slack").unwrap().unwrap();
    assert_eq!(stored.name, "Slack");
    let tile = stored.icon.unwrap();
    assert_eq!((u32::from_be_bytes(tile[16..20].try_into().unwrap()), u32::from_be_bytes(tile[20..24].try_into().unwrap())), (192, 192));
    assert!(desk.vault().entries().unwrap().is_empty() && phone.vault().entries().unwrap().is_empty());
    assert_eq!(sync(&mut phone, &mut desk), Report::default(), "app data settles");

    desk.vault().remember_app("com.slack", "Slack Workspace", None).unwrap();
    desk.vault().remember_app("org.mozilla.firefox", "Firefox", None).unwrap();
    phone.vault().remember_app("org.mozilla.firefox", "Firefox Browser", None).unwrap();
    sync(&mut desk, &mut phone);
    sync(&mut desk, &mut phone);
    let name = |device: &mut Device, package: &str| device.vault().app(package).unwrap().unwrap().name;
    assert_eq!(name(&mut phone, "com.slack"), "Slack Workspace");
    assert_eq!(name(&mut phone, "org.mozilla.firefox"), name(&mut desk, "org.mozilla.firefox"));
    assert_eq!(desk.vault().apps().unwrap().len(), 2, "one record per package");
    assert_eq!(sync(&mut desk, &mut phone), Report::default());
}

#[test]
fn a_good_website_icon_is_shared_with_the_other_device() {
    let mut desk = Device::founder("desk");
    let mut phone = Device::join("phone", &desk);
    phone.unlock(PASSWORD).unwrap();
    let mut png = Vec::new();
    image::RgbaImage::from_pixel(192, 192, image::Rgba([230, 40, 40, 255]))
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    let high = tessera_icons::Quality { source: tessera_icons::SourceKind::AppleTouch, pixels: 192, opaque: true, vector: false, unverified: false, flat: false };
    assert!(desk.vault().remember_website_icon("rutracker.org", &png, &high).unwrap());
    sync(&mut phone, &mut desk);
    let shared = phone.vault().website_icon("rutracker.org").unwrap().expect("the icon arrived from the other device");
    assert_eq!(shared.icon, png);
    assert_eq!(shared.quality, high);
    assert!(phone.vault().entries().unwrap().is_empty(), "the shared icon is not an entry on the receiving device");
    phone.vault().remember_website_icon("rutracker.org", &png, &tessera_icons::Quality { source: tessera_icons::SourceKind::Icon, pixels: 16, opaque: false, vector: false, unverified: false, flat: false }).unwrap();
    assert_eq!(phone.vault().website_icon("rutracker.org").unwrap().unwrap().quality, high, "a poor icon never replaces a shared good one");
}

fn passkey_options(user: &str, discoverable: bool) -> String {
    serde_json::json!({
        "rp": { "id": "example.com", "name": "Example" },
        "user": { "id": if discoverable { "dXNlcg" } else { "c2Vjb25k" }, "name": user, "displayName": user },
        "challenge": "Y3JlYXRl",
        "pubKeyCredParams": [{ "type": "public-key", "alg": -7 }],
        "authenticatorSelection": { "residentKey": if discoverable { "required" } else { "discouraged" } },
    })
    .to_string()
}

fn add_passkey(device: &mut Device, discoverable: bool) -> Vec<u8> {
    let created = device.vault().create_passkey(&passkey_options("jane", discoverable), &Caller::web("https://example.com")).unwrap();
    let credential: serde_json::Value = serde_json::from_str(&created.json).unwrap();
    webauthn::decode(credential["id"].as_str().unwrap()).unwrap()
}

fn keys(device: &mut Device) -> Vec<(Vec<u8>, String)> {
    let mut keys: Vec<(Vec<u8>, String)> = device.vault().passkeys().unwrap().into_iter().map(|stored| (stored.credential_id, stored.label)).collect();
    keys.sort();
    keys
}

fn paired() -> (Device, Device) {
    let desk = Device::founder("desk");
    let mut phone = Device::join("phone", &desk);
    phone.unlock(PASSWORD).unwrap();
    (desk, phone)
}

fn settle(phone: &mut Device, desk: &mut Device) {
    sync(phone, desk);
    sync(phone, desk);
    assert_eq!(desk.snapshot(), phone.snapshot());
}

#[test]
fn a_removed_passkey_stays_removed_after_a_device_that_missed_it_syncs() {
    let (mut desk, mut phone) = paired();
    let first = add_passkey(&mut desk, false);
    let second = add_passkey(&mut desk, true);
    settle(&mut phone, &mut desk);
    let id = desk.vault().passkeys().unwrap()[0].id;
    desk.vault().remove_passkey(id, &second).unwrap();
    phone.vault().update(id, &[Change::set(field::TITLE, "Example on phone")]).unwrap();
    phone.vault().name_passkey(id, &first, "2FA").unwrap();
    settle(&mut phone, &mut desk);
    assert_eq!(keys(&mut phone), vec![(first.clone(), "2FA".to_owned())], "the removal wins and the other edits stay");
    assert_eq!(value(&mut desk, id, field::TITLE).as_deref(), Some("Example on phone"));
    desk.vault().remove_passkey(id, &first).unwrap();
    phone.vault().name_passkey(id, &first, "renamed after the removal").unwrap();
    settle(&mut phone, &mut desk);
    assert!(keys(&mut desk).is_empty(), "a name given on a device that missed the removal brings no key back");
}

#[test]
fn passkeys_added_on_two_devices_at_once_are_both_kept() {
    let (mut desk, mut phone) = paired();
    let one = add_passkey(&mut desk, true);
    settle(&mut phone, &mut desk);
    let id = desk.vault().passkeys().unwrap()[0].id;
    let from_desk = add_passkey(&mut desk, false);
    let from_phone = add_passkey(&mut phone, false);
    settle(&mut phone, &mut desk);
    let mut expected = vec![(one, String::new()), (from_desk, String::new()), (from_phone, String::new())];
    expected.sort();
    assert_eq!(keys(&mut desk), expected);
    assert_eq!(desk.vault().entries().unwrap().len(), 1, "both join the same entry");
    assert!(desk.vault().passkeys().unwrap().iter().all(|stored| stored.id == id));
}

#[test]
fn concurrent_first_passkeys_on_a_new_login_are_both_kept() {
    let (mut desk, mut phone) = paired();
    let id = desk.vault().create_item(Kind::Login, &[Change::set(field::TITLE, "Example"), Change::set(field::USERNAME, "jane"), Change::set(field::URLS, "https://example.com")]).unwrap();
    settle(&mut phone, &mut desk);
    let from_desk = add_passkey(&mut desk, true);
    let from_phone = add_passkey(&mut phone, false);
    settle(&mut phone, &mut desk);
    let mut expected = vec![(from_desk, String::new()), (from_phone, String::new())];
    expected.sort();
    assert_eq!(keys(&mut desk), expected, "each key keeps its own fields, whichever wins the first slot");
    assert!(desk.vault().passkeys().unwrap().iter().all(|stored| stored.id == id));
}

#[test]
fn a_rename_on_one_device_and_a_sign_in_on_the_other_both_survive() {
    let (mut desk, mut phone) = paired();
    let key = add_passkey(&mut desk, true);
    let other = add_passkey(&mut desk, false);
    settle(&mut phone, &mut desk);
    let id = desk.vault().passkeys().unwrap()[0].id;
    desk.vault().name_passkey(id, &key, "Laptop").unwrap();
    let request = serde_json::json!({ "rpId": "example.com", "challenge": "c2lnbg" }).to_string();
    phone.vault().sign_passkey(id, Some(&key), &request, &Caller::web("https://example.com")).unwrap();
    phone.vault().mark_passkey_used(id, &key).unwrap();
    settle(&mut phone, &mut desk);
    let mut expected = vec![(key.clone(), "Laptop".to_owned()), (other.clone(), String::new())];
    expected.sort();
    assert_eq!(keys(&mut desk), expected);
    let used = desk.vault().passkeys_used().unwrap();
    assert!(used.contains_key(&(id, key)) && !used.contains_key(&(id, other)), "the desk learns which key the phone used");
    assert!(desk.vault().used().unwrap().contains_key(&id), "the entry itself reads as used for older clients");
}

#[test]
fn restoring_a_version_brings_back_its_own_set_of_passkeys() {
    let (mut desk, mut phone) = paired();
    let first = add_passkey(&mut desk, false);
    let id = desk.vault().passkeys().unwrap()[0].id;
    let second = add_passkey(&mut desk, true);
    let with_one = desk.vault().item(id).unwrap().history.last().unwrap().stamp;
    desk.vault().remove_passkey(id, &first).unwrap();
    assert_eq!(keys(&mut desk), vec![(second.clone(), String::new())]);
    desk.vault().restore_version(id, with_one).unwrap();
    assert_eq!(keys(&mut desk), vec![(first.clone(), String::new())], "the version held only the first key");
    let both = desk.vault().item(id).unwrap().history.iter().rev().find(|candidate| candidate.fields.keys().filter(|name| name.ends_with(".key")).count() == 3).unwrap().stamp;
    desk.vault().restore_version(id, both).unwrap();
    let mut expected = vec![(first, String::new()), (second, String::new())];
    expected.sort();
    assert_eq!(keys(&mut desk), expected, "a version with both keys brings both back");
    settle(&mut phone, &mut desk);
    assert_eq!(keys(&mut phone), expected);
}

#[test]
fn an_older_client_that_only_knows_the_first_passkey_cannot_lose_or_revive_keys() {
    let (mut desk, mut phone) = paired();
    let first = add_passkey(&mut desk, false);
    let second = add_passkey(&mut desk, true);
    settle(&mut phone, &mut desk);
    let id = desk.vault().passkeys().unwrap()[0].id;
    assert_eq!(value(&mut phone, id, field::PASSKEY_ID), Some(webauthn::encode(&first)), "1.3.1 reads the first key where it always did");
    phone.vault().update(id, &[Change::set(field::TITLE, "Renamed on 1.3.1")]).unwrap();
    settle(&mut phone, &mut desk);
    assert_eq!(keys(&mut desk).len(), 2, "editing the title on an older client keeps both keys");
    let old_removal: Vec<Change> = [field::PASSKEY_RP, field::PASSKEY_ID, field::PASSKEY_USER, field::PASSKEY_NAME, field::PASSKEY_KEY, field::PASSKEY_DISCOVERABLE]
        .into_iter()
        .filter(|name| phone.vault().item(id).unwrap().value(name).is_some())
        .map(Change::clear)
        .collect();
    phone.vault().update(id, &old_removal).unwrap();
    settle(&mut phone, &mut desk);
    assert_eq!(keys(&mut desk), vec![(second, String::new())], "the key 1.3.1 removed stays removed and the other one stays");
}
