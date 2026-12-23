use std::path::PathBuf;

use pollster::block_on;
use tempfile::TempDir;
use tessera_core::crypto::KdfParams;
use tessera_core::id::Id;
use tessera_core::item::field;
use tessera_core::journal;
use tessera_core::protocol::{Blob, Hello, MAX_RECORD, MAX_STATEMENT, PAGE, Page, Version, Welcome};
use tessera_core::sync::{self, Applied, Remote, Replica, Report};
use tessera_core::{Change, Error, Header, Item, Kind, Vault};

const PASSWORD: &[u8] = b"correct horse battery";

fn kdf() -> KdfParams {
    KdfParams::with_cost(KdfParams::MIN_MEMORY_KIB, KdfParams::MIN_ITERATIONS, 1).unwrap()
}

struct Device {
    _dir: TempDir,
    path: PathBuf,
    name: String,
    vault: Option<Vault>,
}

impl Device {
    fn founder(name: &str) -> Self {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("replica.db");
        let vault = Vault::create(&path, PASSWORD, kdf()).unwrap();
        Self { _dir: dir, path, name: format!("{name:-<43}"), vault: Some(vault) }
    }

    fn join(name: &str, from: &Device) -> Self {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("replica.db");
        let source = Replica::open(&from.path).unwrap();
        Replica::open(&path).unwrap().join(&source.header().unwrap().unwrap(), &source.statements().unwrap()).unwrap();
        Self { _dir: dir, path, name: format!("{name:-<43}"), vault: None }
    }

    fn unlock(&mut self) {
        self.vault = Some(Vault::unlock(&self.path, PASSWORD).unwrap());
    }

    fn vault(&mut self) -> &mut Vault {
        self.vault.as_mut().expect("the device is unlocked")
    }
}

struct Direct {
    server: Replica,
    client: String,
}

impl Remote for Direct {
    async fn hello(&mut self, hello: Hello) -> tessera_core::Result<Welcome> {
        self.server.welcome(&self.client, hello)
    }

    async fn statements(&mut self, header: Option<Header>, statements: Vec<Vec<u8>>) -> tessera_core::Result<()> {
        self.server.accept_statements(&self.client, header.as_ref(), &statements).map(drop)
    }

    async fn pull(&mut self, since: u64) -> tessera_core::Result<Page> {
        self.server.serve_pull(&self.client, since)
    }

    async fn push(&mut self, log: Id, page: Page) -> tessera_core::Result<Applied> {
        self.server.accept_push(&self.client, log, &page)
    }

    async fn blob(&mut self, id: Id) -> tessera_core::Result<Option<Blob>> {
        self.server.blob(id)
    }

    async fn put_blob(&mut self, blob: Blob) -> tessera_core::Result<()> {
        self.server.accept_blob(&blob).map(drop)
    }

    async fn missing(&mut self) -> tessera_core::Result<Vec<Id>> {
        self.server.missing()
    }
}

fn sync(client: &mut Device, server: &mut Device) -> Report {
    sync_files(client, server, true)
}

fn sync_files(client: &mut Device, server: &mut Device, files: bool) -> Report {
    let mut replica = Replica::open(&client.path).unwrap();
    let mut remote = Direct { server: Replica::open(&server.path).unwrap(), client: client.name.clone() };
    block_on(sync::sync_with(&mut replica, &server.name, &mut remote, files)).unwrap()
}

struct Future {
    id: Id,
    blob: Vec<u8>,
    statement: Vec<u8>,
}

fn future_data(desk: &mut Device) -> Future {
    let stamp = tessera_core::clock::Stamp { millis: 1, counter: 0, device: Id([7; 16]) };
    let id = Id([42; 16]);
    let mut item = Item::new(id, Kind::Login, stamp);
    item.set(field::TITLE, Some("From the future".into()), false, stamp);
    item.set(field::PASSWORD, Some("secret".into()), true, stamp);
    item.format = tessera_core::format::NEWEST_ITEM + 1;
    let blob = desk.vault().keys().seal_item(&item).unwrap();
    let epoch = desk.vault().keys().epoch();
    let device = desk.vault().device().unwrap();
    let mut replica = Replica::open(&desk.path).unwrap();
    let page = Page {
        versions: vec![Version { id, vector: [(device, 500)].into_iter().collect(), epoch, blob: blob.clone() }],
        blobs: Vec::new(),
        next: 1,
        more: false,
    };
    assert_eq!(replica.accept_push("setup", Id([9; 16]), &page).unwrap().versions, 1);

    let vault = desk.vault().header().unwrap().vault;
    let body = serde_json::json!({
        "format": tessera_core::format::CURRENT + 1,
        "claim": "add",
        "fingerprint": "f".repeat(43),
        "name": "Future phone",
        "kind": "mobile",
        "at": 123,
        "signer": "vault",
        "vault": vault.to_string(),
        "epoch": 1
    });
    let statement = serde_json::to_vec(&serde_json::json!({
        "body": base64_of(serde_json::to_vec(&body).unwrap().as_slice()),
        "signature": base64_of(b"future")
    }))
    .unwrap();
    assert_eq!(replica.accept_statements("setup", None, std::slice::from_ref(&statement)).unwrap(), 1);
    Future { id, blob, statement }
}

fn base64_of(bytes: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

#[test]
fn a_newer_row_and_statement_are_kept_intact_and_reported_without_data_loss() {
    let mut desk = Device::founder("desk");
    let desk_entry = desk.vault().create_item(Kind::Login, &[Change::set(field::TITLE, "Mail"), Change::set(field::USERNAME, "me")]).unwrap();
    let future = future_data(&mut desk);
    let mut phone = Device::join("phone", &desk);
    phone.unlock();
    sync(&mut phone, &mut desk);

    assert!(phone.vault().newer_format().unwrap(), "a newer row and statement are both noticed");
    let titles: Vec<String> = phone.vault().entries().unwrap().iter().map(|item| item.value(field::TITLE).unwrap_or_default().to_owned()).collect();
    assert_eq!(titles, ["Mail"], "the known entry arrives and the newer one is not misread");
    assert!(phone.vault().item(desk_entry).is_ok());
    assert!(matches!(phone.vault().item(future.id), Err(Error::NotFound)));

    let phone_replica = Replica::open(&phone.path).unwrap();
    let page = phone_replica.serve_pull("stranger", 0).unwrap();
    let stored = page.versions.iter().find(|version| version.id == future.id).expect("the newer row is stored");
    assert_eq!(stored.blob, future.blob, "the newer row stays byte for byte");
    assert!(phone_replica.statements().unwrap().iter().any(|statement| statement == &future.statement), "the newer statement is kept unchanged");
    assert_eq!(
        phone_replica.version_count().unwrap(),
        Replica::open(&desk.path).unwrap().version_count().unwrap(),
        "every row arrives from the desk and nothing is invented"
    );

    let mut tablet = Device::join("tablet", &phone);
    tablet.unlock();
    sync(&mut tablet, &mut phone);
    assert!(tablet.vault().newer_format().unwrap());
    assert!(matches!(tablet.vault().item(future.id), Err(Error::NotFound)));
    assert!(tablet.vault().item(desk_entry).is_ok());
    let tablet_replica = Replica::open(&tablet.path).unwrap();
    assert_eq!(tablet_replica.version_count().unwrap(), phone_replica.version_count().unwrap(), "every row reaches the next device");
    let resent = tablet_replica.serve_pull("stranger", 0).unwrap();
    let stored = resent.versions.iter().find(|version| version.id == future.id).expect("the newer row survives another hop");
    assert_eq!(stored.blob, future.blob, "re-syncing changes nothing");
    assert!(tablet_replica.statements().unwrap().iter().any(|statement| statement == &future.statement));
}

#[test]
fn a_hostile_peer_sending_oversize_input_is_rejected_and_logged_while_sync_continues() {
    let mut desk = Device::founder("desk");
    desk.vault().create_item(Kind::Login, &[Change::set(field::TITLE, "Mail")]).unwrap();
    let mut phone = Device::join("phone", &desk);
    phone.unlock();
    let mut replica = Replica::open(&phone.path).unwrap();
    let log = Id([3; 16]);
    let huge = Version { id: Id([99; 16]), vector: [(Id([5; 16]), 1)].into_iter().collect(), epoch: 1, blob: vec![1; MAX_RECORD + 1] };
    let fine = Version { id: Id([98; 16]), vector: [(Id([5; 16]), 2)].into_iter().collect(), epoch: 1, blob: b"fine".to_vec() };
    let applied = replica.accept_push("hostile", log, &Page { versions: vec![huge, fine], blobs: Vec::new(), next: 1, more: false }).unwrap();
    assert_eq!((applied.versions, applied.rejected.len()), (1, 1));

    let many = Page {
        versions: (0..PAGE + 1).map(|index| Version { id: Id([10; 16]), vector: [(Id([6; 16]), index as u64 + 1)].into_iter().collect(), epoch: 1, blob: b"x".to_vec() }).collect(),
        blobs: Vec::new(),
        next: 2,
        more: false,
    };
    assert!(matches!(replica.accept_push("hostile", log, &many), Err(Error::Invalid(message)) if message.contains("batch")));
    let oversized = vec![b'x'; MAX_STATEMENT + 1];
    assert_eq!(replica.accept_statements("hostile", None, &[oversized]).unwrap(), 0);

    let logs = journal::Journal::new(phone.path.parent().unwrap().join("logs"), journal::LIMIT).records();
    assert!(logs.iter().any(|record| record.area == "sync" && record.message.contains("rejected a change from hostile")));
    assert!(logs.iter().any(|record| record.area == "sync" && record.message.contains("oversized sync batch")));
    assert!(logs.iter().any(|record| record.area == "sync" && record.message.contains("oversized statement")));

    sync(&mut phone, &mut desk);
    assert_eq!(phone.vault().entries().unwrap().len(), 1, "normal syncing goes on after the hostile input");
}

#[test]
fn local_edits_over_the_limits_fail_with_plain_errors() {
    let mut desk = Device::founder("desk");
    let vault = desk.vault();
    assert!(matches!(
        vault.create_item(Kind::Note, &[Change::set(field::TITLE, "Long"), Change::set(field::NOTES, "x".repeat(tessera_core::protocol::MAX_FIELD + 1))]),
        Err(Error::Invalid(message)) if message == "fields are limited to 64 KB"
    ));
    let mut crowded = vec![Change::set(field::TITLE, "Crowded")];
    for index in 0..20 {
        crowded.push(Change::set(&format!("custom.f{index}"), "x".repeat(tessera_core::protocol::MAX_FIELD - 512)));
    }
    assert!(matches!(vault.create_item(Kind::Note, &crowded), Err(Error::Invalid(message)) if message == "entries are limited to 1 MiB"));
    let id = vault.create_item(Kind::Note, &[Change::set(field::TITLE, "Small")]).unwrap();
    assert!(matches!(vault.attach(id, "big", &vec![0; tessera_core::protocol::MAX_ATTACHMENT + 1]), Err(Error::Invalid(message)) if message.contains("MiB")));
    assert_eq!(vault.entries().unwrap().len(), 1);
}

#[test]
fn files_wait_for_a_sync_that_allows_them_while_metadata_comes_through() {
    let mut desk = Device::founder("desk");
    let id = desk.vault().create_item(Kind::Login, &[Change::set(field::TITLE, "Mail")]).unwrap();
    let file = desk.vault().attach(id, "codes.txt", b"4f2a-91bc").unwrap();
    let mut phone = Device::join("phone", &desk);
    phone.unlock();

    let report = sync_files(&mut phone, &mut desk, false);
    assert!(report.received >= 2, "the entry and the file record arrive");
    assert_eq!(report.files, 0, "the file itself stays behind");
    let titles: Vec<String> = phone.vault().entries().unwrap().iter().map(|item| item.value(field::TITLE).unwrap_or_default().to_owned()).collect();
    assert_eq!(titles, ["Mail"]);
    assert!(matches!(phone.vault().attachment(id, file), Err(Error::Invalid(message)) if message.contains("not downloaded yet")));

    let report = sync_files(&mut phone, &mut desk, true);
    assert_eq!(report.files, 1);
    assert_eq!(phone.vault().attachment(id, file).unwrap().as_slice(), b"4f2a-91bc");
}

#[test]
fn a_file_added_while_files_wait_is_uploaded_on_the_next_sync_that_allows_them() {
    let mut desk = Device::founder("desk");
    let mut phone = Device::join("phone", &desk);
    phone.unlock();
    let id = phone.vault().create_item(Kind::Login, &[Change::set(field::TITLE, "Mail")]).unwrap();
    let file = phone.vault().attach(id, "codes.txt", b"4f2a-91bc").unwrap();

    let report = sync_files(&mut phone, &mut desk, false);
    assert!(report.sent >= 2, "the entry and the file record are sent");
    assert_eq!(report.files, 0, "the file itself stays on the phone");
    assert!(matches!(desk.vault().attachment(id, file), Err(Error::Invalid(message)) if message.contains("not downloaded yet")));

    let report = sync_files(&mut phone, &mut desk, true);
    assert_eq!(report.files, 1);
    assert_eq!(desk.vault().attachment(id, file).unwrap().as_slice(), b"4f2a-91bc");
}

#[test]
fn opening_one_file_fetches_only_that_file() {
    let mut desk = Device::founder("desk");
    let id = desk.vault().create_item(Kind::Login, &[Change::set(field::TITLE, "Mail")]).unwrap();
    let first = desk.vault().attach(id, "first.txt", b"4f2a-91bc").unwrap();
    let second = desk.vault().attach(id, "second.txt", b"5e3b-a2cd").unwrap();
    let mut phone = Device::join("phone", &desk);
    phone.unlock();

    let report = sync_files(&mut phone, &mut desk, false);
    assert_eq!(report.files, 0);
    assert!(matches!(phone.vault().attachment(id, first), Err(Error::Invalid(message)) if message.contains("not downloaded yet")));

    let mut replica = Replica::open(&phone.path).unwrap();
    let mut remote = Direct { server: Replica::open(&desk.path).unwrap(), client: phone.name.clone() };
    let report = block_on(sync::sync_file(&mut replica, &desk.name, &mut remote, first)).unwrap();
    assert_eq!(report.files, 1);
    assert_eq!(phone.vault().attachment(id, first).unwrap().as_slice(), b"4f2a-91bc");
    assert!(matches!(phone.vault().attachment(id, second), Err(Error::Invalid(message)) if message.contains("not downloaded yet")));
}
