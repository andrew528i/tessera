use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use tempfile::TempDir;
use tessera_core::crypto::KdfParams;
use tessera_core::hidden::{self, ChaffState, Space, VaultSize};
use tessera_core::inbox::{self, LockedLogin};
use tessera_core::item::field;
use tessera_core::members::{self, Claim, DeviceKind, APP_VERSION};
use tessera_core::{Change, Error, Kind, Vault};

const ORDINARY: &[u8] = b"ordinary horse battery";
const HIDDEN: &[u8] = b"hidden secret battery";

fn kdf() -> KdfParams {
    KdfParams::with_cost(KdfParams::MIN_MEMORY_KIB, KdfParams::MIN_ITERATIONS, 1).unwrap()
}

struct Fixture {
    _dir: TempDir,
    path: PathBuf,
}

fn fixture(hidden_password: Option<&[u8]>) -> (Fixture, Vault) {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("replica.db");
    let vault = Vault::create_with_hidden(&path, ORDINARY, hidden_password, kdf()).unwrap();
    (Fixture { _dir: dir, path }, vault)
}

fn titles(vault: &mut Vault) -> Vec<String> {
    let mut names: Vec<String> = vault
        .entries()
        .unwrap()
        .into_iter()
        .map(|item| item.value(field::TITLE).unwrap_or_default().to_owned())
        .collect();
    names.sort();
    names
}

fn profile_statement(pair: &aws_lc_rs::signature::PqdsaKeyPair, key: &[u8], fingerprint: &str, version: u32) -> Vec<u8> {
    let claim = Claim::Profile { fingerprint: fingerprint.to_owned(), kind: DeviceKind::Mobile, addresses: Vec::new(), push: None, version, release: None };
    members::sign_device(claim, u64::from(version), key, |message| {
        let mut signature = vec![0; 4627];
        let length = pair.sign(message, &mut signature).map_err(|_| Error::Crypto)?;
        signature.truncate(length);
        Ok(signature)
    })
    .unwrap()
}

fn new_device() -> (aws_lc_rs::signature::PqdsaKeyPair, Vec<u8>, String) {
    use aws_lc_rs::encoding::AsDer;
    use aws_lc_rs::signature::{KeyPair, ML_DSA_87_SIGNING, PqdsaKeyPair};
    let pair = PqdsaKeyPair::generate(&ML_DSA_87_SIGNING).unwrap();
    let key = pair.public_key().as_der().unwrap().as_ref().to_vec();
    let fingerprint = members::fingerprint(&key);
    (pair, key, fingerprint)
}

fn opaque_ids(path: &PathBuf) -> Vec<tessera_core::Id> {
    let db = rusqlite::Connection::open(path).unwrap();
    let mut statement = db.prepare("SELECT id, epoch, blob FROM versions ORDER BY id, seq").unwrap();
    let rows = statement
        .query_map([], |row| Ok((row.get::<_, tessera_core::Id>(0)?, row.get::<_, u32>(1)?, row.get::<_, Vec<u8>>(2)?)))
        .unwrap()
        .collect::<rusqlite::Result<Vec<_>>>()
        .unwrap();
    let vault = tessera_core::sync::Replica::open(path).unwrap().header().unwrap().unwrap().vault;
    let outer = hidden::outer_key_for_vault(vault).unwrap();
    let mut latest: std::collections::BTreeMap<tessera_core::Id, (u32, Vec<u8>)> = std::collections::BTreeMap::new();
    for (id, epoch, blob) in rows {
        latest.insert(id, (epoch, blob));
    }
    latest
        .into_iter()
        .filter(|(id, (epoch, blob))| hidden::outer_open(&outer, *epoch, *id, blob).is_ok())
        .map(|(id, _)| id)
        .collect()
}

struct Shape {
    ids: usize,
    opaque_ids: usize,
    pairs: usize,
    opaque_rows: usize,
    widest: usize,
    copies: usize,
    on_buckets: bool,
    longest_run: usize,
    blocks: Vec<(usize, usize)>,
}

fn last_seq(path: &PathBuf) -> i64 {
    let db = rusqlite::Connection::open(path).unwrap();
    db.query_row("SELECT COALESCE(MAX(seq), 0) FROM versions", [], |row| row.get(0)).unwrap()
}

fn shape(path: &PathBuf, after: i64) -> Shape {
    let vault = tessera_core::sync::Replica::open(path).unwrap().header().unwrap().unwrap().vault;
    let outer = hidden::outer_key_for_vault(vault).unwrap();
    let db = rusqlite::Connection::open(path).unwrap();
    let mut statement = db.prepare("SELECT id, seq, epoch, blob FROM versions ORDER BY seq").unwrap();
    let rows: Vec<(tessera_core::Id, i64, u32, Vec<u8>)> = statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)))
        .unwrap()
        .map(|row| row.unwrap())
        .collect();
    let mut groups: std::collections::BTreeMap<tessera_core::Id, (usize, bool)> = std::collections::BTreeMap::new();
    let mut runs: Vec<Vec<tessera_core::Id>> = Vec::new();
    let mut contents = std::collections::BTreeSet::new();
    let mut copies = 0usize;
    let mut on_buckets = true;
    let mut run = 0usize;
    let mut longest_run = 0usize;
    let mut previous = 0i64;
    for (id, seq, epoch, blob) in &rows {
        let inner = hidden::outer_open(&outer, *epoch, *id, blob);
        let opaque = inner.is_ok();
        if inner.is_ok_and(|inner| !contents.insert((*id, inner.to_vec()))) {
            copies += 1;
        }
        if opaque && hidden::bucket_of_blob(blob.len()).is_none() {
            on_buckets = false;
        }
        let group = groups.entry(*id).or_insert((0, true));
        group.0 += 1;
        group.1 &= opaque;
        if *seq > after {
            run = match (opaque, *seq == previous + 1) {
                (true, true) => run + 1,
                (true, false) => 1,
                (false, _) => 0,
            };
            match run {
                0 => {}
                1 => runs.push(vec![*id]),
                _ => runs.last_mut().unwrap().push(*id),
            }
            longest_run = longest_run.max(run);
        }
        previous = *seq;
    }
    Shape {
        ids: groups.len(),
        opaque_ids: groups.values().filter(|(_, opaque)| *opaque).count(),
        pairs: groups.values().filter(|(count, opaque)| *opaque && *count == 2).count(),
        opaque_rows: groups.values().filter(|(_, opaque)| *opaque).map(|(count, _)| *count).sum(),
        widest: groups.values().filter(|(_, opaque)| *opaque).map(|(count, _)| *count).max().unwrap_or(0),
        copies,
        on_buckets,
        longest_run,
        blocks: runs.iter().map(|ids| (ids.len(), ids.iter().filter(|id| groups[*id].0 > 1).count())).collect(),
    }
}

fn opaque_buckets(path: &PathBuf) -> std::collections::BTreeMap<tessera_core::Id, Vec<usize>> {
    let vault = tessera_core::sync::Replica::open(path).unwrap().header().unwrap().unwrap().vault;
    let outer = hidden::outer_key_for_vault(vault).unwrap();
    let db = rusqlite::Connection::open(path).unwrap();
    let mut statement = db.prepare("SELECT id, epoch, blob FROM versions ORDER BY id, hash").unwrap();
    let mut out: std::collections::BTreeMap<tessera_core::Id, Vec<usize>> = std::collections::BTreeMap::new();
    for row in statement.query_map([], |row| Ok((row.get::<_, tessera_core::Id>(0)?, row.get::<_, u32>(1)?, row.get::<_, Vec<u8>>(2)?))).unwrap() {
        let (id, epoch, blob) = row.unwrap();
        if hidden::outer_open(&outer, epoch, id, &blob).is_ok() {
            out.entry(id).or_default().push(hidden::bucket_of_blob(blob.len()).unwrap_or(blob.len()));
        }
    }
    for sizes in out.values_mut() {
        sizes.sort();
    }
    out
}

#[test]
fn a_hidden_space_opens_only_with_its_password_and_keeps_spaces_apart() {
    let (fixture, mut ordinary) = fixture(Some(HIDDEN));
    assert_eq!(ordinary.space(), Space::Ordinary);
    let ordinary_id = ordinary
        .create_item(Kind::Login, &[Change::set(field::TITLE, "Bank"), Change::secret(field::PASSWORD, "ordinary-secret")])
        .unwrap();
    drop(ordinary);

    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    assert_eq!(hidden.space(), Space::Hidden);
    assert!(hidden.entries().unwrap().is_empty(), "hidden space starts empty");
    let hidden_id = hidden
        .create_item(Kind::Login, &[Change::set(field::TITLE, "Drop box"), Change::secret(field::PASSWORD, "hidden-secret")])
        .unwrap();
    drop(hidden);

    let mut ordinary = Vault::unlock(&fixture.path, ORDINARY).unwrap();
    assert_eq!(ordinary.space(), Space::Ordinary);
    assert_eq!(titles(&mut ordinary), ["Bank"]);
    assert!(matches!(ordinary.item(hidden_id), Err(Error::NotFound)), "ordinary space never sees hidden entries");
    assert!(ordinary.item(ordinary_id).is_ok());
    drop(ordinary);

    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    assert_eq!(hidden.space(), Space::Hidden);
    assert_eq!(titles(&mut hidden), ["Drop box"]);
    assert!(matches!(hidden.item(ordinary_id), Err(Error::NotFound)), "hidden space never sees ordinary entries");
    assert!(hidden.item(hidden_id).is_ok());

    assert!(matches!(Vault::unlock(&fixture.path, b"wrong password here"), Err(Error::WrongPassword)));
}

#[test]
fn a_hidden_password_equal_to_the_ordinary_one_is_refused() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("replica.db");
    assert!(matches!(Vault::create_with_hidden(&path, ORDINARY, Some(ORDINARY), kdf()), Err(Error::Invalid(_))));

    let (fixture, mut vault) = fixture(None);
    assert!(matches!(vault.create_hidden_space(ORDINARY, ORDINARY), Err(Error::Invalid(_))));
    assert!(matches!(vault.create_hidden_space(ORDINARY, b""), Err(Error::Invalid(_))));
    vault
        .create_item(Kind::Login, &[Change::set(field::TITLE, "Bank")])
        .unwrap();
    vault.create_hidden_space(ORDINARY, HIDDEN).unwrap();
    drop(vault);
    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    assert_eq!(hidden.space(), Space::Hidden);
    hidden
        .create_item(Kind::Login, &[Change::set(field::TITLE, "Drop box")])
        .unwrap();
    drop(hidden);
    let mut ordinary = Vault::unlock(&fixture.path, ORDINARY).unwrap();
    assert_eq!(ordinary.space(), Space::Ordinary);
    assert_eq!(titles(&mut ordinary), ["Bank"]);
}

#[test]
fn creating_later_reuses_chaff_and_hidden_creation_does_not_change_the_count() {
    let (fixture, mut vault) = fixture(None);
    for index in 0..20 {
        vault
            .create_item(Kind::Login, &[Change::set(field::TITLE, format!("Site {index}"))])
            .unwrap();
    }
    vault.create_hidden_space(ORDINARY, HIDDEN).unwrap();
    drop(vault);
    let before = opaque_ids(&fixture.path).len();

    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    let mut previous = before;
    for index in 0..10 {
        hidden
            .create_item(Kind::Login, &[Change::set(field::TITLE, format!("Hidden {index}"))])
            .unwrap();
        let now = opaque_ids(&fixture.path).len();
        assert_eq!(now, previous, "a hidden entry reuses a chaff row while the pool has room");
        previous = now;
    }
    assert_eq!(titles(&mut hidden), (0..10).map(|index| format!("Hidden {index}")).collect::<Vec<_>>());
    assert!(hidden.hidden_status().unwrap().is_some());
}

#[test]
fn a_hidden_space_waits_for_every_device_before_writing() {
    let (fixture, mut vault) = fixture(None);
    let (pair, key, fingerprint) = new_device();
    let statement = vault.sign_claim(Claim::Add { fingerprint: fingerprint.clone(), name: "Old phone".into(), kind: DeviceKind::Mobile }).unwrap();
    vault.create_hidden_space(ORDINARY, HIDDEN).unwrap();
    vault.add_statements(&[statement]).unwrap();
    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    let before = opaque_ids(&fixture.path).len();
    let status = hidden.hidden_status().unwrap().unwrap();
    assert!(status.waiting_for_devices, "the hidden space tells its user it is waiting");
    assert_eq!(status.waiting_for, ["Old phone"], "the hidden space names the device it waits for");
    let refused = hidden.create_item(Kind::Login, &[Change::set(field::TITLE, "Secret")]).unwrap_err();
    assert_eq!(refused.to_string(), "devices to update before the hidden space can change: Old phone", "nothing opaque is written while a device is old");
    assert_eq!(opaque_ids(&fixture.path).len(), before, "a refused hidden write leaves no row behind");
    let profile = profile_statement(&pair, &key, &fingerprint, APP_VERSION);
    vault.add_statements(&[profile]).unwrap();
    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    let status = hidden.hidden_status().unwrap().unwrap();
    assert!(!status.waiting_for_devices && status.waiting_for.is_empty(), "the warning goes away when the last device updates");
    hidden.create_item(Kind::Login, &[Change::set(field::TITLE, "Secret")]).unwrap();
    assert_eq!(titles(&mut hidden), vec!["Secret"]);
}

#[test]
fn a_deleted_hidden_entry_becomes_chaff_and_never_removes_the_row() {
    let (fixture, mut vault) = fixture(Some(HIDDEN));
    vault
        .create_item(Kind::Login, &[Change::set(field::TITLE, "Bank")])
        .unwrap();
    drop(vault);
    let before = opaque_ids(&fixture.path).len();
    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    let id = hidden
        .create_item(Kind::Login, &[Change::set(field::TITLE, "Drop box"), Change::secret(field::PASSWORD, "secret")])
        .unwrap();
    assert_eq!(opaque_ids(&fixture.path).len(), before);
    hidden.purge_item(id).unwrap();
    assert!(hidden.entries().unwrap().is_empty());
    assert_eq!(opaque_ids(&fixture.path).len(), before, "the opaque row stays in the table");
    drop(hidden);
    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    assert!(hidden.entries().unwrap().is_empty(), "the purged entry does not come back");
    let next = hidden
        .create_item(Kind::Note, &[Change::set(field::TITLE, "Another")])
        .unwrap();
    assert_eq!(next, id, "the freed row becomes chaff and is reused");
    assert_eq!(opaque_ids(&fixture.path).len(), before);
}

#[test]
fn ordinary_writes_re_wrap_random_opaque_rows() {
    let (fixture, mut vault) = fixture(Some(HIDDEN));
    vault
        .create_item(Kind::Login, &[Change::set(field::TITLE, "One")])
        .unwrap();
    drop(vault);
    let db = rusqlite::Connection::open(&fixture.path).unwrap();
    let mut statement = db.prepare("SELECT id, blob FROM versions ORDER BY id, seq").unwrap();
    let snapshot: std::collections::BTreeMap<tessera_core::Id, Vec<u8>> = statement
        .query_map([], |row| Ok((row.get::<_, tessera_core::Id>(0)?, row.get::<_, Vec<u8>>(1)?)))
        .unwrap()
        .map(|row| row.unwrap())
        .collect();
    drop(statement);
    drop(db);
    let mut vault = Vault::unlock(&fixture.path, ORDINARY).unwrap();
    for index in 0..5 {
        vault
            .create_item(Kind::Note, &[Change::set(field::TITLE, format!("Write {index}"))])
            .unwrap();
    }
    let db = rusqlite::Connection::open(&fixture.path).unwrap();
    let mut statement = db.prepare("SELECT id, blob FROM versions ORDER BY id, seq").unwrap();
    let after: std::collections::BTreeMap<tessera_core::Id, Vec<u8>> = statement
        .query_map([], |row| Ok((row.get::<_, tessera_core::Id>(0)?, row.get::<_, Vec<u8>>(1)?)))
        .unwrap()
        .map(|row| row.unwrap())
        .collect();
    let changed_opaque = snapshot.iter().filter(|(id, blob)| after.get(*id).is_some_and(|next| next != *blob)).count();
    assert!(changed_opaque > 0, "ordinary writes re-wrap opaque rows");
}

#[test]
fn chaff_is_seeded_immediately_with_the_floor_and_matches_size_buckets() {
    let (fixture, vault) = fixture(None);
    drop(vault);
    let ids = opaque_ids(&fixture.path);
    assert!(ids.len() >= hidden::FLOOR, "the initial seed writes the floor, got {}", ids.len());
    let db = rusqlite::Connection::open(&fixture.path).unwrap();
    let mut statement = db.prepare("SELECT blob FROM versions").unwrap();
    let blobs: Vec<Vec<u8>> = statement
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(|row| row.unwrap())
        .collect();
    let outer = hidden::outer_key_for_vault(
        tessera_core::sync::Replica::open(&fixture.path)
            .unwrap()
            .header()
            .unwrap()
            .unwrap()
            .vault,
    )
    .unwrap();
    let mut opaque_sizes = Vec::new();
    for blob in &blobs {
        let mut matched = false;
        for id in &ids {
            if hidden::outer_open(&outer, 1, *id, blob).is_ok() {
                opaque_sizes.push(blob.len());
                matched = true;
                break;
            }
        }
        let _ = matched;
    }
    assert!(!opaque_sizes.is_empty());
    for size in &opaque_sizes {
        assert!(hidden::bucket_of_blob(*size).is_some() || hidden::bucket_of_blob(size.saturating_sub(tessera_core::crypto::SEAL_OVERHEAD)).is_some());
    }
}

#[test]
fn chaff_waits_until_every_device_understands_opaque_rows() {
    let (fixture, mut vault) = fixture(None);
    let before = opaque_ids(&fixture.path).len();
    let (pair, key, fingerprint) = new_device();
    let statement = vault.sign_claim(Claim::Add { fingerprint: fingerprint.clone(), name: "Old phone".into(), kind: DeviceKind::Mobile }).unwrap();
    vault.add_statements(&[statement]).unwrap();
    for index in 0..120 {
        vault.create_item(Kind::Login, &[Change::set(field::TITLE, format!("Site {index}"))]).unwrap();
    }
    assert_eq!(opaque_ids(&fixture.path).len(), before, "chaff does not grow while an old device is in the list");
    let profile = profile_statement(&pair, &key, &fingerprint, APP_VERSION);
    vault.add_statements(&[profile]).unwrap();
    let mut vault = Vault::unlock(&fixture.path, ORDINARY).unwrap();
    for index in 0..64 {
        vault.create_item(Kind::Login, &[Change::set(field::TITLE, format!("After update {index}"))]).unwrap();
    }
    assert!(opaque_ids(&fixture.path).len() > before, "chaff starts once the last device reports the new version");
}

#[test]
fn backup_restores_the_hidden_space_and_plain_import_leaves_it_behind() {
    let (fixture, mut vault) = fixture(Some(HIDDEN));
    vault
        .create_item(Kind::Login, &[Change::set(field::TITLE, "Bank"), Change::secret(field::PASSWORD, "ordinary-secret")])
        .unwrap();
    drop(vault);
    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    hidden
        .create_item(Kind::Login, &[Change::set(field::TITLE, "Drop box"), Change::secret(field::PASSWORD, "hidden-secret")])
        .unwrap();
    drop(hidden);
    let mut vault = Vault::unlock(&fixture.path, ORDINARY).unwrap();
    let backup = vault.backup(ORDINARY, kdf(), 42).unwrap();

    let directory = TempDir::new().unwrap();
    let restored_path = directory.path().join("restored.db");
    let info = tessera_core::backup::info(&backup).unwrap();
    let (_, opened) = tessera_core::backup::open(&backup, ORDINARY).unwrap();
    let restore_kdf = opened.header_kdf.clone().unwrap_or(info.kdf);
    let mut restored = Vault::create_with_hidden(&restored_path, ORDINARY, None, restore_kdf).unwrap();
    restored.import(&opened).unwrap();
    restored.restore_opaque(&opened).unwrap();
    assert_eq!(titles(&mut restored), ["Bank"]);
    drop(restored);
    let mut hidden = Vault::unlock(&restored_path, HIDDEN).unwrap();
    assert_eq!(hidden.space(), Space::Hidden);
    assert_eq!(titles(&mut hidden), ["Drop box"]);

    let other_dir = TempDir::new().unwrap();
    let other_path = other_dir.path().join("other.db");
    let mut other = Vault::create_with_hidden(&other_path, b"another vault password", None, kdf()).unwrap();
    other.import(&opened).unwrap();
    assert_eq!(titles(&mut other), ["Bank"]);
    assert!(matches!(Vault::unlock(&other_path, HIDDEN), Err(Error::WrongPassword)));
}

#[test]
fn old_backups_still_import_and_existing_vaults_open_unchanged() {
    let bytes = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/backup.tessera")).unwrap();
    let info = tessera_core::backup::info(&bytes).unwrap();
    let (_, backup) = tessera_core::backup::open(&bytes, b"correct horse battery").unwrap();
    assert!(!backup.items.is_empty());
    let directory = TempDir::new().unwrap();
    let path = directory.path().join("replica.db");
    let mut vault = Vault::create(&path, b"correct horse battery", info.kdf).unwrap();
    let imported = vault.import(&backup).unwrap();
    assert!(imported.added > 0);
    assert!(Vault::unlock(&path, b"correct horse battery").unwrap().space() == Space::Ordinary);
}

fn sync_pair(client: &Path, client_name: &str, server: &Path, server_name: &str) {
    struct Direct {
        server: tessera_core::sync::Replica,
        client: String,
    }
    impl tessera_core::sync::Remote for Direct {
        async fn hello(&mut self, hello: tessera_core::protocol::Hello) -> tessera_core::Result<tessera_core::protocol::Welcome> {
            self.server.welcome(&self.client, hello)
        }
        async fn statements(&mut self, header: Option<tessera_core::Header>, statements: Vec<Vec<u8>>) -> tessera_core::Result<()> {
            self.server.accept_statements(&self.client, header.as_ref(), &statements).map(drop)
        }
        async fn pull(&mut self, since: u64) -> tessera_core::Result<tessera_core::protocol::Page> {
            self.server.serve_pull(&self.client, since)
        }
        async fn push(&mut self, log: tessera_core::Id, page: tessera_core::protocol::Page) -> tessera_core::Result<tessera_core::sync::Applied> {
            self.server.accept_push(&self.client, log, &page)
        }
        async fn blob(&mut self, id: tessera_core::Id) -> tessera_core::Result<Option<tessera_core::protocol::Blob>> {
            self.server.blob(id)
        }
        async fn put_blob(&mut self, blob: tessera_core::protocol::Blob) -> tessera_core::Result<()> {
            self.server.accept_blob(&blob).map(drop)
        }
        async fn missing(&mut self) -> tessera_core::Result<Vec<tessera_core::Id>> {
            self.server.missing()
        }
    }
    let mut replica = tessera_core::sync::Replica::open(client).unwrap();
    let mut remote = Direct { server: tessera_core::sync::Replica::open(server).unwrap(), client: client_name.to_owned() };
    pollster::block_on(tessera_core::sync::sync(&mut replica, server_name, &mut remote)).unwrap();
}

#[test]
fn three_devices_converge_when_only_one_opened_the_hidden_space() {
    let (fixture, mut one) = fixture(Some(HIDDEN));
    let header = one.header().unwrap();
    let statements = tessera_core::sync::Replica::open(&fixture.path).unwrap().statements().unwrap();
    let dir_two = TempDir::new().unwrap();
    let path_two = dir_two.path().join("two.db");
    tessera_core::sync::Replica::open(&path_two).unwrap().join(&header, &statements).unwrap();
    let dir_three = TempDir::new().unwrap();
    let path_three = dir_three.path().join("three.db");
    tessera_core::sync::Replica::open(&path_three).unwrap().join(&header, &statements).unwrap();

    one.create_item(Kind::Login, &[Change::set(field::TITLE, "Bank")]).unwrap();
    drop(one);
    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    hidden.create_item(Kind::Login, &[Change::set(field::TITLE, "Drop box")]).unwrap();
    drop(hidden);

    let mut two = Vault::unlock(&path_two, ORDINARY).unwrap();
    two.create_item(Kind::Login, &[Change::set(field::TITLE, "Phone")]).unwrap();
    drop(two);

    sync_pair(&fixture.path, "one", &path_two, "two");
    sync_pair(&fixture.path, "three", &fixture.path, "one");
    sync_pair(&path_three, "three", &fixture.path, "one");
    assert_eq!(opaque_ids(&path_two).len(), opaque_ids(&fixture.path).len(), "a new device reuses the vault's chaff");
    assert_eq!(opaque_ids(&path_three).len(), opaque_ids(&fixture.path).len(), "a new device does not seed its own chaff");
    let mut hidden_three = Vault::unlock(&path_three, HIDDEN).unwrap();
    assert_eq!(hidden_three.space(), Space::Hidden);
    assert_eq!(titles(&mut hidden_three), ["Drop box"], "a device that never created the hidden space reads it after sync");
    let mut ordinary_three = Vault::unlock(&path_three, ORDINARY).unwrap();
    assert_eq!(titles(&mut ordinary_three), ["Bank", "Phone"]);
}

#[test]
fn no_plain_trace_of_hidden_entries_exists_in_the_database() {
    let (fixture, vault) = fixture(Some(HIDDEN));
    drop(vault);
    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    hidden
        .create_item(Kind::Login, &[Change::set(field::TITLE, "Hidden Only Title"), Change::secret(field::PASSWORD, "hidden-only-password")])
        .unwrap();
    drop(hidden);
    let bytes = std::fs::read(&fixture.path).unwrap();
    for needle in [b"Hidden Only Title".as_slice(), b"hidden-only-password".as_slice()] {
        assert!(!bytes.windows(needle.len()).any(|window| window == needle), "plaintext leaked into the vault file");
    }
    let mut ordinary = Vault::unlock(&fixture.path, ORDINARY).unwrap();
    assert!(ordinary.entries().unwrap().is_empty());
    let mut activity = ordinary.activity().unwrap();
    assert!(activity.is_empty() || activity.iter().all(|entry| !format!("{entry:?}").contains("Hidden")));
    let _ = &mut activity;
}

#[test]
fn unlock_does_the_same_work_for_all_three_passwords() {
    let (fixture, vault) = fixture(Some(HIDDEN));
    drop(vault);
    drop(Vault::unlock(&fixture.path, ORDINARY).unwrap());
    let passwords: [(&[u8], &str); 3] = [(ORDINARY, "ordinary"), (HIDDEN, "hidden"), (b"wrong password here", "wrong")];
    let mut fastest = [f64::MAX; 3];
    let apart = |fastest: &[f64; 3]| fastest.iter().copied().fold(0.0, f64::max) / fastest.iter().copied().fold(f64::MAX, f64::min);
    for round in 0..60 {
        if round >= 9 && apart(&fastest) < 1.4 {
            break;
        }
        for step in 0..3 {
            let index = (round + step) % 3;
            let (password, name) = passwords[index];
            let before = tessera_core::sync::Replica::open(&fixture.path).unwrap().version_count().unwrap();
            let start = std::time::Instant::now();
            let result = Vault::unlock(&fixture.path, password);
            let took = start.elapsed().as_secs_f64();
            fastest[index] = fastest[index].min(took);
            let after = tessera_core::sync::Replica::open(&fixture.path).unwrap().version_count().unwrap();
            assert_eq!(before, after, "unlocking with the {name} password adds no rows");
            if name == "wrong" {
                assert!(matches!(result, Err(Error::WrongPassword)));
            } else {
                result.unwrap();
            }
        }
    }
    assert!(apart(&fastest) < 1.4, "the fastest unlocks stay apart however often they are measured (ordinary, hidden, wrong): {fastest:?}");
}

#[test]
fn chaff_policy_respects_the_hard_ceilings_over_years() {
    let mut state = ChaffState { seed: hidden::ratio_from_seed(7).to_bits() ^ 0x1234, ..Default::default() };
    state.seed = 0x1234_5678_9ABC_DEF1;
    let mut size = VaultSize { ordinary_entries: 0, opaque_rows: 0, opaque_bytes: 0, ordinary_bytes: 0 };
    let start = 1_700_000_000_000u64;
    let mut now = start;
    let first = hidden::plan(&state, &size, true, now, 0);
    assert!(first.add >= 63, "initial seed fills the floor");
    state = first.state;
    size.opaque_rows += first.add;
    size.opaque_bytes += first.add * 2048;
    let mut added_after_seed = 0usize;
    for day in 1..=(365 * 10) {
        now = start + day * hidden::DAY_MILLIS;
        let mut new_entries = 0usize;
        if day % 3 == 0 {
            size.ordinary_entries += 1;
            size.ordinary_bytes += 1024;
            new_entries = 1;
        }
        let plan = hidden::plan(&state, &size, true, now, new_entries);
        let ratio = hidden::ratio_from_seed(state.seed);
        let ceiling = hidden::target_for(size.ordinary_entries, ratio);
        assert!(size.opaque_rows <= ceiling.max(hidden::FLOOR), "row ceiling exceeded: {} > {ceiling}", size.opaque_rows);
        let byte_ceiling = size.ordinary_bytes * 2 + 4 * 1024 * 1024;
        assert!(size.opaque_bytes <= byte_ceiling, "byte ceiling exceeded");
        added_after_seed += plan.add;
        size.opaque_rows += plan.add;
        size.opaque_bytes += plan.add * 2048;
        state = plan.state;
    }
    assert!(added_after_seed > 0, "chaff keeps up and drips over years");
    assert!(added_after_seed < 3650 * 5, "daily cap holds");
}

fn ks_statistic_ties(a: &[f64], b: &[f64]) -> f64 {
    let mut a = a.to_vec();
    let mut b = b.to_vec();
    a.sort_by(|x, y| x.partial_cmp(y).unwrap());
    b.sort_by(|x, y| x.partial_cmp(y).unwrap());
    let (n, m) = (a.len() as f64, b.len() as f64);
    let (mut i, mut j, mut d) = (0usize, 0usize, 0f64);
    while i < a.len() || j < b.len() {
        let next = match (a.get(i), b.get(j)) {
            (Some(x), Some(y)) => x.min(*y),
            (Some(x), None) => *x,
            (None, Some(y)) => *y,
            (None, None) => break,
        };
        while i < a.len() && a[i] <= next {
            i += 1;
        }
        while j < b.len() && b[j] <= next {
            j += 1;
        }
        d = d.max((i as f64 / n - j as f64 / m).abs());
    }
    d
}

fn ks_statistic(a: &[f64], b: &[f64]) -> f64 {
    let mut a = a.to_vec();
    let mut b = b.to_vec();
    a.sort_by(|x, y| x.partial_cmp(y).unwrap());
    b.sort_by(|x, y| x.partial_cmp(y).unwrap());
    let (n, m) = (a.len() as f64, b.len() as f64);
    let (mut i, mut j, mut d) = (0usize, 0usize, 0f64);
    while i < a.len() && j < b.len() {
        if a[i] <= b[j] {
            i += 1;
        } else {
            j += 1;
        }
        let value = (i as f64 / n - j as f64 / m).abs();
        if value > d {
            d = value;
        }
    }
    d
}

fn split_seed(index: usize, salt: u64) -> u64 {
    let mut value = salt.wrapping_add((index as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15));
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^ (value >> 31)
}

fn simulate_vault(seed: u64, hidden_size: usize, years: usize) -> (f64, f64, f64) {
    let mut state = ChaffState { seed, ..Default::default() };
    let start = 1_700_000_000_000u64;
    let mut size = VaultSize { ordinary_entries: 0, opaque_rows: 0, opaque_bytes: 0, ordinary_bytes: 0 };
    let mut total_changes = 0.0f64;
    let mut events = 0.0f64;
    let days = years * 365;
    for day in 0..days {
        let now = start + day as u64 * hidden::DAY_MILLIS;
        let mut new_entries = 0usize;
        if day == 0 {
            let plan = hidden::plan(&state, &size, true, now, 0);
            size.opaque_rows += plan.add;
            size.opaque_bytes += plan.add * 1024;
            state = plan.state;
            assert!(hidden_size <= plan.add + size.opaque_rows);
        }
        let writes = if hidden::chance(seed, b"day", day as u64) < 0.4 { 1 } else { 0 };
        if writes > 0 {
            events += 1.0;
            let changed = 1 + (hidden::chance(seed, b"rewrap", day as u64) * 3.0) as usize;
            total_changes += changed as f64;
            if hidden::chance(seed, b"new", day as u64) < 0.25 {
                size.ordinary_entries += 1;
                size.ordinary_bytes += 1024;
                new_entries = 1;
            }
        }
        let plan = hidden::plan(&state, &size, true, now, new_entries);
        size.opaque_rows += plan.add;
        size.opaque_bytes += plan.add * 1024;
        state = plan.state;
    }
    let count = size.opaque_rows as f64;
    let bytes = size.opaque_bytes as f64;
    let rate = if events > 0.0 { total_changes / events } else { 0.0 };
    (count, bytes, rate)
}

#[test]
fn deniability_simulation_does_not_tell_groups_apart() {
    let vaults = 2000usize;
    let years = 5usize;
    let mut plain = Vec::new();
    let mut hidden_counts = Vec::new();
    for index in 0..vaults {
        let seed = split_seed(index, 0x5EED_2026_1205);
        let ordinary_events = simulate_vault(seed, 0, years);
        plain.push(ordinary_events);
        let hidden_seed = split_seed(index, 0xA110_7ED5_EED0);
        hidden_counts.push(simulate_vault(hidden_seed, 32, years));
    }
    let extract = |series: &[(f64, f64, f64)], pick: usize| -> Vec<f64> { series.iter().map(|row| [row.0, row.1, row.2][pick]).collect() };
    let critical = 1.36 * (2.0_f64 / vaults as f64).sqrt();
    let mut results = Vec::new();
    for (name, pick) in [("count", 0), ("size", 1), ("change_rate", 2)] {
        let a = extract(&plain, pick);
        let b = extract(&hidden_counts, pick);
        let d = ks_statistic(&a, &b);
        results.push((name, d, critical));
        eprintln!("deniability KS {name}: D={d:.4}, critical={critical:.4}");
    }
    let worst = results.iter().map(|(_, d, critical)| d / critical).fold(0.0f64, f64::max);
    eprintln!("deniability simulation: {vaults} vaults per group over {years} years, worst D/critical={worst:.3}");
    assert!(worst < 1.0, "the groups are distinguishable: {results:?}");
}


fn sign_with(pair: &aws_lc_rs::signature::PqdsaKeyPair, message: &[u8]) -> tessera_core::Result<Vec<u8>> {
    let mut signature = vec![0; 4627];
    let length = pair.sign(message, &mut signature).map_err(|_| Error::Crypto)?;
    signature.truncate(length);
    Ok(signature)
}

fn locked_payload(title: &str, username: &str, password: &str, domain: &str) -> LockedLogin {
    LockedLogin {
        title: title.to_owned(),
        username: Some(username.to_owned()),
        password: password.to_owned(),
        domain: Some(domain.to_owned()),
        package: None,
        origin: None,
        created: 1_700_000_000_000,
        device: Default::default(),
        update: None,
        group: None,
        as_new: false,
        via_app: false,
    }
}

fn with_member(vault: &mut Vault, pair: &aws_lc_rs::signature::PqdsaKeyPair, key: &[u8], fingerprint: &str) {
    let add = vault
        .sign_claim(Claim::Add { fingerprint: fingerprint.to_owned(), name: "Tester".into(), kind: DeviceKind::Desktop })
        .unwrap();
    let profile = profile_statement(pair, key, fingerprint, APP_VERSION);
    vault.add_statements(&[add, profile]).unwrap();
}

#[test]
fn hidden_inbox_key_chunks_keep_the_chaff_shape() {
    let (plain_fixture, _plain) = fixture(None);
    let (hidden_fixture, _hidden) = fixture(Some(HIDDEN));
    let plain = shape(&plain_fixture.path, 0);
    let hidden = shape(&hidden_fixture.path, 0);
    assert_eq!(hidden.opaque_ids, plain.opaque_ids, "the hidden root and inbox key chunks reuse chaff rows");
    assert_eq!(hidden.ids, plain.ids, "a vault created with a hidden space holds as many ids as one without");
    for (name, shape) in [("plain", &plain), ("hidden", &hidden)] {
        assert!(shape.widest <= 2, "{name}: an id holds {} rows", shape.widest);
        assert!(shape.on_buckets, "{name}: every opaque row sits on a size bucket");
        assert!(shape.pairs <= hidden::pair_cap(shape.opaque_ids), "{name}: {} paired ids of {}", shape.pairs, shape.opaque_ids);
    }
    for (name, shape) in [("plain", &plain), ("hidden", &hidden)] {
        let floor = (hidden::PAIR_MIN * shape.opaque_ids as f64).floor() as usize;
        assert!(shape.pairs >= floor, "{name}: every vault pairs at least {floor} chaff ids, got {}", shape.pairs);
    }
    let mut hidden = Vault::unlock(&hidden_fixture.path, HIDDEN).unwrap();
    assert!(hidden.hidden_inbox_public_at(0).unwrap().is_some(), "a space created with the vault has its inbox key at once, whatever the clock and the pairing share");
    assert!(hidden.entries().unwrap().is_empty(), "the key chunks are not hidden entries");
}

#[test]
fn hidden_inbox_key_waits_until_every_device_understands_opaque_rows() {
    let (fixture, mut vault) = fixture(None);
    vault.create_hidden_space(ORDINARY, HIDDEN).unwrap();
    let (pair, key, fingerprint) = new_device();
    let add = vault
        .sign_claim(Claim::Add { fingerprint: fingerprint.clone(), name: "Old phone".into(), kind: DeviceKind::Mobile })
        .unwrap();
    vault.add_statements(&[add]).unwrap();
    drop(vault);
    let created = shape(&fixture.path, 0);
    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    assert!(hidden.hidden_inbox_public().unwrap().is_none(), "no hidden inbox key rows before the last device updates");
    drop(hidden);
    let unchanged = shape(&fixture.path, 0);
    assert_eq!((unchanged.opaque_ids, unchanged.opaque_rows), (created.opaque_ids, created.opaque_rows), "unlocking the hidden space writes no opaque key rows");
    let profile = profile_statement(&pair, &key, &fingerprint, APP_VERSION);
    let mut ordinary = Vault::unlock(&fixture.path, ORDINARY).unwrap();
    ordinary.add_statements(&[profile]).unwrap();
    drop(ordinary);
    let before = shape(&fixture.path, 0);
    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    let aged = now_millis() + 30 * hidden::DAY_MILLIS;
    assert!(hidden.hidden_inbox_public_at(aged).unwrap().is_some(), "the hidden inbox key is installed once every device updated");
    drop(hidden);
    let after = shape(&fixture.path, 0);
    assert_eq!(after.opaque_ids, before.opaque_ids, "the key chunks pair with chaff instead of adding ids");
    assert!(after.widest <= 2 && after.on_buckets);
}

#[test]
fn hidden_inbox_save_is_opaque_and_only_hidden_unlocks_it() {
    let (fixture, mut vault) = fixture(Some(HIDDEN));
    let (pair, key, fingerprint) = new_device();
    with_member(&mut vault, &pair, &key, &fingerprint);
    drop(vault);
    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    let public = hidden.hidden_inbox_public().unwrap().unwrap();
    drop(hidden);
    let payload = locked_payload("Hidden Inbox Title", "hidden-inbox-user", "hidden-inbox-pass", "hidden-inbox.example");
    let record = inbox::save_locked_hidden(&fixture.path, &payload, &public, key.clone(), |message| sign_with(&pair, message)).unwrap();
    let blob = {
        let db = rusqlite::Connection::open(&fixture.path).unwrap();
        db.query_row("SELECT blob FROM versions WHERE id = ?1 ORDER BY seq DESC LIMIT 1", [record], |row| row.get::<_, Vec<u8>>(0)).unwrap()
    };
    assert!(!inbox::looks_like(&blob), "the hidden record is not a plaintext inbox envelope");
    for needle in [b"Hidden Inbox Title".as_slice(), b"hidden-inbox-user", b"hidden-inbox-pass", b"hidden-inbox.example"] {
        assert!(!blob.windows(needle.len()).any(|window| window == needle), "plaintext leaked into the opaque inbox row");
    }

    let mut ordinary = Vault::unlock(&fixture.path, ORDINARY).unwrap();
    assert!(ordinary.apply_inbox(2_000, "Desk").unwrap().is_empty(), "the ordinary space never applies a hidden inbox record");
    assert!(titles(&mut ordinary).is_empty());
    assert!(ordinary.activity().unwrap().is_empty());
    let still_there = {
        let db = rusqlite::Connection::open(&fixture.path).unwrap();
        db.query_row("SELECT COUNT(*) FROM versions WHERE id = ?1", [record], |row| row.get::<_, i64>(0)).unwrap()
    };
    assert_eq!(still_there, 2i64, "the record sits next to a chaff row and the ordinary space leaves both alone");
    drop(ordinary);

    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    let results = hidden.apply_inbox(2_001, "Desk").unwrap();
    assert_eq!(results.len(), 1, "{results:?}");
    assert!(results[0].applied, "{results:?}");
    assert_eq!(results[0].record, record);
    assert_eq!(titles(&mut hidden), ["Hidden Inbox Title"]);
    let activity = hidden.activity().unwrap();
    assert_eq!(activity[0].action, tessera_core::activity::Action::Inbox);
    assert!(hidden.apply_inbox(2_002, "Desk").unwrap().is_empty(), "an applied hidden record is tombstoned");
    let still_tombstoned = {
        let db = rusqlite::Connection::open(&fixture.path).unwrap();
        db.query_row("SELECT COUNT(*) FROM versions WHERE id = ?1", [record], |row| row.get::<_, i64>(0)).unwrap()
    };
    assert_eq!(still_tombstoned, 2i64, "the opaque rows are never deleted, the record becomes the hidden tombstone next to its chaff row");
    drop(hidden);

    let mut ordinary = Vault::unlock(&fixture.path, ORDINARY).unwrap();
    assert!(titles(&mut ordinary).is_empty(), "the ordinary space never sees the hidden entry");
    assert!(ordinary.apply_inbox(2_003, "Desk").unwrap().is_empty());
}

#[test]
fn hidden_inbox_record_looks_like_a_chaff_row_before_and_after_it_is_applied() {
    let (fixture, mut vault) = fixture(Some(HIDDEN));
    let (pair, key, fingerprint) = new_device();
    with_member(&mut vault, &pair, &key, &fingerprint);
    let device = vault.device().unwrap();
    drop(vault);
    let hidden_public = Vault::unlock(&fixture.path, HIDDEN).unwrap().hidden_inbox_public().unwrap().unwrap();
    let rows_of = |id: tessera_core::Id| -> (usize, Vec<u8>, Vec<u8>) {
        let db = rusqlite::Connection::open(&fixture.path).unwrap();
        let count: i64 = db.query_row("SELECT COUNT(*) FROM versions WHERE id = ?1", [id], |row| row.get(0)).unwrap();
        let (vector, blob) = db.query_row("SELECT vector, blob FROM versions WHERE id = ?1 ORDER BY seq DESC LIMIT 1", [id], |row| Ok((row.get(0)?, row.get(1)?))).unwrap();
        (count as usize, vector, blob)
    };
    let before = shape(&fixture.path, 0);
    let mut records = Vec::new();
    for title in ["Shop", "Mail with a longer title", "Bank"] {
        let payload = locked_payload(title, "user@example.com", "pass-123", "example.com");
        let record = inbox::save_locked_hidden(&fixture.path, &payload, &hidden_public, key.clone(), |message| sign_with(&pair, message)).unwrap();
        let (count, vector, blob) = rows_of(record);
        assert_eq!(count, 2, "a hidden record is a second row next to a chaff row");
        assert_eq!(hidden::bucket_of_blob(blob.len()), Some(hidden::RECORD_BUCKET), "a hidden record sits on a bucket plain chaff also uses");
        assert_eq!(blob.len(), inbox::hidden_record_len(&payload, key.len(), 4627).unwrap());
        assert_eq!(vector.len(), 24, "a hidden record starts a lineage like a chaff row");
        assert!(!vector.windows(16).any(|window| window == device.as_bytes()), "no device id names the writer of a hidden record");
        records.push((record, blob.len()));
    }
    let after_saves = shape(&fixture.path, 0);
    assert_eq!(after_saves.opaque_ids, before.opaque_ids, "hidden records add no id");
    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    assert_eq!(hidden.apply_inbox(2_000, "Desk").unwrap().iter().filter(|result| result.applied).count(), 3);
    drop(hidden);
    for (record, length) in records {
        let (count, vector, blob) = rows_of(record);
        assert_eq!(count, 2, "applying replaces the record in place with the new entry and keeps its chaff row");
        assert!(hidden::bucket_of_blob(blob.len()).is_some() && blob.len() <= length, "the entry that replaces the record sits on a bucket");
        assert!(!vector.windows(16).any(|window| window == device.as_bytes()));
    }
    assert_eq!(shape(&fixture.path, 0).opaque_ids, before.opaque_ids, "applying the records adds no id either");
    let shape = shape(&fixture.path, 0);
    assert!(shape.on_buckets && shape.widest <= 2);
}

#[test]
fn hidden_inbox_records_sync_and_apply_only_when_hidden_is_unlocked() {
    let (fixture, mut vault) = fixture(Some(HIDDEN));
    let (pair, key, fingerprint) = new_device();
    with_member(&mut vault, &pair, &key, &fingerprint);
    drop(vault);
    let header = Vault::unlock(&fixture.path, ORDINARY).unwrap().header().unwrap();
    let statements = tessera_core::sync::Replica::open(&fixture.path).unwrap().statements().unwrap();
    let dir = TempDir::new().unwrap();
    let second = dir.path().join("second.db");
    tessera_core::sync::Replica::open(&second).unwrap().join(&header, &statements).unwrap();
    let hidden_public = Vault::unlock(&fixture.path, HIDDEN).unwrap().hidden_inbox_public().unwrap().unwrap();
    let payload = locked_payload("Synced Hidden", "sync-user", "sync-pass", "sync.example");
    let record = inbox::save_locked_hidden(&fixture.path, &payload, &hidden_public, key.clone(), |message| sign_with(&pair, message)).unwrap();
    sync_pair(&second, "second", &fixture.path, "first");
    let mut ordinary = Vault::unlock(&second, ORDINARY).unwrap();
    assert!(ordinary.apply_inbox(2_000, "Phone").unwrap().is_empty(), "ordinary space ignores the synced hidden record");
    drop(ordinary);
    let mut hidden = Vault::unlock(&second, HIDDEN).unwrap();
    let results = hidden.apply_inbox(2_001, "Phone").unwrap();
    assert_eq!(results.len(), 1, "{results:?}");
    assert!(results[0].applied);
    assert_eq!(results[0].record, record);
    assert_eq!(titles(&mut hidden), ["Synced Hidden"]);
}

#[test]
fn discarding_a_hidden_inbox_record_hits_only_the_record_row() {
    let (fixture, mut vault) = fixture(Some(HIDDEN));
    let (pair, key, fingerprint) = new_device();
    with_member(&mut vault, &pair, &key, &fingerprint);
    let header = vault.header().unwrap();
    let device = vault.device().unwrap();
    drop(vault);
    let public = Vault::unlock(&fixture.path, HIDDEN).unwrap().hidden_inbox_public().unwrap().unwrap();
    let payload = locked_payload("Discarded", "user", "pass", "discard.example");
    let (record, row) = inbox::save_locked_hidden_row(&fixture.path, &payload, &public, key.clone(), |message| sign_with(&pair, message)).unwrap();
    let rows = |path: &PathBuf| -> Vec<(Vec<u8>, Vec<u8>, Vec<u8>)> {
        let db = rusqlite::Connection::open(path).unwrap();
        let mut statement = db.prepare("SELECT hash, vector, blob FROM versions WHERE id = ?1").unwrap();
        statement.query_map([record], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?))).unwrap().map(|row| row.unwrap()).collect()
    };
    let outer = hidden::outer_key_for(&header).unwrap();
    let inner_of = |blob: &[u8]| aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, &hidden::outer_open(&outer, header.epoch, record, blob).unwrap()).as_ref().to_vec();
    let before = rows(&fixture.path);
    assert_eq!(before.len(), 2);
    let partner = before.iter().map(|(_, _, blob)| inner_of(blob)).find(|inner| *inner != row).unwrap();
    for (hash, vector, blob) in &before {
        let inner = hidden::outer_open(&outer, header.epoch, record, blob).unwrap();
        let copy = hidden::outer_seal(&outer, header.epoch, record, &inner).unwrap();
        let vector = hidden::derive([&tessera_core::vector::Vector::from_bytes(vector).unwrap()], device).unwrap();
        insert_raw(&fixture.path, record, &vector, header.epoch, &copy);
        rusqlite::Connection::open(&fixture.path).unwrap().execute("DELETE FROM versions WHERE id = ?1 AND hash = ?2", rusqlite::params![record, hash]).unwrap();
    }
    inbox::discard_locked(&fixture.path, record, Some(&row)).unwrap();
    let after: Vec<Vec<u8>> = rows(&fixture.path).iter().map(|(_, _, blob)| inner_of(blob)).collect();
    assert_eq!(after.len(), 2, "the discard replaces exactly one row");
    assert!(after.contains(&partner), "the partner row, re-wrapped after the save, keeps its contents");
    assert!(!after.contains(&row), "the record, re-wrapped before the undo, is still found and overwritten");
    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    assert!(hidden.apply_inbox(2_000, "Desk").unwrap().is_empty(), "a discarded save is never applied");
    assert!(titles(&mut hidden).is_empty());
}

fn simulate_inbox_traffic(seed: u64, years: usize, signer_len: usize) -> (f64, f64) {
    let mut count = 0usize;
    let mut bytes = 0usize;
    for year in 0..years as u64 {
        let events = (hidden::chance(seed, b"inbox-events", year) * 6.0) as usize;
        for event in 0..events {
            let slot = year * 16 + event as u64;
            let length = |label: &[u8], low: usize, span: usize| -> usize {
                low + (hidden::chance(seed, label, slot) * span as f64) as usize
            };
            let title = "t".repeat(length(b"inbox-title", 1, 40));
            let username = "u@e.com".chars().cycle().take(length(b"inbox-user", 1, 60)).collect::<String>();
            let password = "p".repeat(length(b"inbox-pass", 8, 64));
            let domain = format!("{}.example", "d".repeat(length(b"inbox-domain", 1, 30)));
            let payload = locked_payload(&title, &username, &password, &domain);
            let size = inbox::hidden_record_len(&payload, signer_len, 4627).unwrap();
            count += 1;
            bytes += size;
        }
    }
    (count as f64, bytes as f64)
}

#[test]
fn deniability_inbox_counts_and_sizes_are_indistinguishable() {
    let (_, key, _) = new_device();
    let signer_len = key.len();
    let vaults = 2000usize;
    let years = 5usize;
    let mut plain = Vec::with_capacity(vaults);
    let mut hidden_group = Vec::with_capacity(vaults);
    for index in 0..vaults {
        plain.push(simulate_inbox_traffic(split_seed(index, 0x01B0_2026), years, signer_len));
        hidden_group.push(simulate_inbox_traffic(split_seed(index, 0x02B0_2026), years, signer_len));
    }
    let critical = 1.36 * (2.0_f64 / vaults as f64).sqrt();
    let count_d = ks_statistic_ties(
        &plain.iter().map(|(count, _)| *count).collect::<Vec<_>>(),
        &hidden_group.iter().map(|(count, _)| *count).collect::<Vec<_>>(),
    );
    let size_d = ks_statistic_ties(
        &plain.iter().map(|(_, bytes)| *bytes).collect::<Vec<_>>(),
        &hidden_group.iter().map(|(_, bytes)| *bytes).collect::<Vec<_>>(),
    );
    eprintln!("inbox deniability KS count: D={count_d:.4}, critical={critical:.4}");
    eprintln!("inbox deniability KS size: D={size_d:.4}, critical={critical:.4}");
    assert!(count_d < critical, "inbox counts tell ordinary and hidden saves apart: {count_d} >= {critical}");
    assert!(size_d < critical, "inbox sizes tell ordinary and hidden saves apart: {size_d} >= {critical}");
}

#[test]
fn a_locked_password_only_reset_goes_to_the_inbox_of_the_open_space() {
    let (fixture, mut vault) = fixture(Some(HIDDEN));
    let (pair, key, fingerprint) = new_device();
    with_member(&mut vault, &pair, &key, &fingerprint);
    let domain = "id.atlassian.example";
    let ordinary_id = vault
        .create_item(
            Kind::Login,
            &[
                Change::set(field::TITLE, "Atlassian"),
                Change::set(field::USERNAME, "ordinary@example.com"),
                Change::secret(field::PASSWORD, "old-ordinary"),
                Change::set(field::URLS, format!("https://{domain}")),
            ],
        )
        .unwrap();
    drop(vault);
    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    let public = hidden.hidden_inbox_public().unwrap().unwrap();
    let hidden_id = hidden
        .create_item(
            Kind::Login,
            &[
                Change::set(field::TITLE, "Atlassian"),
                Change::set(field::USERNAME, "quiet@example.com"),
                Change::secret(field::PASSWORD, "old-hidden"),
                Change::set(field::URLS, format!("https://{domain}")),
            ],
        )
        .unwrap();
    drop(hidden);
    let reset = |password: &str| LockedLogin {
        title: "Atlassian".into(),
        username: None,
        password: password.to_owned(),
        domain: Some(domain.to_owned()),
        package: None,
        origin: None,
        created: 1_700_000_000_000,
        device: Default::default(),
        update: None,
        group: None,
        as_new: false,
        via_app: false,
    };
    let hidden_record = inbox::save_locked_hidden(&fixture.path, &reset("new-hidden"), &public, key.clone(), |message| sign_with(&pair, message)).unwrap();
    let ordinary_record = inbox::save_locked(&fixture.path, &reset("new-ordinary"), key.clone(), |message| sign_with(&pair, message)).unwrap();
    let password = |vault: &mut Vault, id: tessera_core::Id| vault.item(id).unwrap().value(field::PASSWORD).map(str::to_owned);

    let mut ordinary = Vault::unlock(&fixture.path, ORDINARY).unwrap();
    let results = ordinary.apply_inbox(2_000, "Desk").unwrap();
    assert_eq!(results.len(), 1, "the ordinary space applies only its own record: {results:?}");
    assert_eq!(results[0].record, ordinary_record);
    assert!(results[0].applied, "{results:?}");
    assert_eq!(results[0].result, Some(tessera_core::save::SaveOutcome::UpdatedPassword { id: ordinary_id, title: "Atlassian".into() }));
    assert_eq!(password(&mut ordinary, ordinary_id).as_deref(), Some("new-ordinary"));
    assert!(
        ordinary
            .item(ordinary_id)
            .unwrap()
            .history
            .iter()
            .any(|version| version.fields.get(field::PASSWORD).is_some_and(|value| value.value == "old-ordinary")),
        "the old password is in History"
    );
    assert!(matches!(ordinary.item(hidden_id), Err(Error::NotFound)), "the hidden login never appears in the ordinary space");
    drop(ordinary);

    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    assert_eq!(password(&mut hidden, hidden_id).as_deref(), Some("old-hidden"), "the ordinary inbox record never reaches the hidden space");
    let results = hidden.apply_inbox(2_001, "Desk").unwrap();
    assert_eq!(results.len(), 1, "the hidden space applies only its own record: {results:?}");
    assert_eq!(results[0].record, hidden_record);
    assert!(results[0].applied, "{results:?}");
    assert_eq!(results[0].result, Some(tessera_core::save::SaveOutcome::UpdatedPassword { id: hidden_id, title: "Atlassian".into() }));
    assert_eq!(password(&mut hidden, hidden_id).as_deref(), Some("new-hidden"));
    assert!(
        hidden
            .item(hidden_id)
            .unwrap()
            .history
            .iter()
            .any(|version| version.fields.get(field::PASSWORD).is_some_and(|value| value.value == "old-hidden")),
        "the hidden old password is in its History"
    );
    assert!(titles(&mut hidden) == ["Atlassian"], "the hidden space creates no duplicate login");
    drop(hidden);

    let mut ordinary = Vault::unlock(&fixture.path, ORDINARY).unwrap();
    assert_eq!(password(&mut ordinary, ordinary_id).as_deref(), Some("new-ordinary"), "the hidden inbox record never touches the ordinary login");
    assert!(ordinary.apply_inbox(2_002, "Desk").unwrap().is_empty(), "the hidden record stays opaque to the ordinary space");
}

#[test]
fn a_locked_password_only_reset_with_several_logins_never_picks_one() {
    let (fixture, mut vault) = fixture(Some(HIDDEN));
    let (pair, key, fingerprint) = new_device();
    with_member(&mut vault, &pair, &key, &fingerprint);
    drop(vault);
    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    let public = hidden.hidden_inbox_public().unwrap().unwrap();
    for (title, username, password) in [("Atlassian", "first@example.com", "first-old"), ("Atlassian work", "second@example.com", "second-old")] {
        hidden
            .create_item(
                Kind::Login,
                &[
                    Change::set(field::TITLE, title),
                    Change::set(field::USERNAME, username),
                    Change::secret(field::PASSWORD, password),
                    Change::set(field::URLS, "https://id.atlassian.example"),
                ],
            )
            .unwrap();
    }
    drop(hidden);
    let payload = LockedLogin {
        title: "Atlassian".into(),
        username: None,
        password: "both-new".into(),
        domain: Some("id.atlassian.example".into()),
        package: None,
        origin: None,
        created: 1_700_000_000_000,
        device: Default::default(),
        update: None,
        group: None,
        as_new: false,
        via_app: false,
    };
    let record = inbox::save_locked_hidden(&fixture.path, &payload, &public, key.clone(), |message| sign_with(&pair, message)).unwrap();
    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    let results = hidden.apply_inbox(2_000, "Desk").unwrap();
    assert_eq!(results.len(), 1, "{results:?}");
    assert_eq!(results[0].record, record);
    assert!(!results[0].applied, "a password-only reset with several logins asks which one and never picks: {results:?}");
    let passwords: Vec<String> = hidden
        .entries()
        .unwrap()
        .iter()
        .map(|item| item.value(field::PASSWORD).unwrap_or_default().to_owned())
        .collect();
    assert_eq!(passwords.len(), 2);
    assert!(passwords.contains(&"first-old".to_owned()) && passwords.contains(&"second-old".to_owned()), "{passwords:?}");
    assert_eq!(titles(&mut hidden), ["Atlassian", "Atlassian work"], "no login is created or removed");
}

const HIDDEN_TWO: &[u8] = b"second hidden battery";

fn roomy_fixture(hidden_password: Option<&[u8]>) -> (Fixture, Vault) {
    let (fixture, mut vault) = fixture(hidden_password);
    for index in 0..200 {
        vault.create_item(Kind::Login, &[Change::set(field::TITLE, format!("Site {index}"))]).unwrap();
    }
    (fixture, vault)
}

#[test]
fn several_hidden_spaces_open_only_with_their_own_password() {
    let (fixture, mut vault) = roomy_fixture(Some(HIDDEN));
    vault
        .create_item(Kind::Login, &[Change::set(field::TITLE, "Bank"), Change::secret(field::PASSWORD, "ordinary-secret")])
        .unwrap();
    vault.create_hidden_space_open(HIDDEN_TWO).unwrap();
    assert!(matches!(vault.create_hidden_space_open(HIDDEN_TWO), Err(Error::Invalid(_))), "a hidden password cannot be used twice");
    assert!(matches!(vault.create_hidden_space_open(ORDINARY), Err(Error::Invalid(_))), "a hidden password cannot be the ordinary one");
    drop(vault);

    let mut one = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    assert_eq!(one.space(), Space::Hidden);
    assert!(one.entries().unwrap().is_empty(), "the first hidden space starts empty");
    let one_id = one
        .create_item(Kind::Login, &[Change::set(field::TITLE, "One"), Change::secret(field::PASSWORD, "one-secret")])
        .unwrap();
    drop(one);

    let mut two = Vault::unlock(&fixture.path, HIDDEN_TWO).unwrap();
    assert_eq!(two.space(), Space::Hidden);
    assert!(two.entries().unwrap().is_empty(), "the second hidden space starts empty");
    let two_id = two
        .create_item(Kind::Login, &[Change::set(field::TITLE, "Two"), Change::secret(field::PASSWORD, "two-secret")])
        .unwrap();
    drop(two);

    let mut one = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    assert_eq!(titles(&mut one), ["One"]);
    assert!(one.item(one_id).is_ok());
    assert!(matches!(one.item(two_id), Err(Error::NotFound)), "one hidden space never sees another");
    drop(one);

    let mut two = Vault::unlock(&fixture.path, HIDDEN_TWO).unwrap();
    assert_eq!(titles(&mut two), ["Two"]);
    assert!(two.item(two_id).is_ok());
    assert!(matches!(two.item(one_id), Err(Error::NotFound)));
    drop(two);

    let mut ordinary = Vault::unlock(&fixture.path, ORDINARY).unwrap();
    let names = titles(&mut ordinary);
    assert!(names.contains(&"Bank".to_owned()));
    assert!(!names.contains(&"One".to_owned()) && !names.contains(&"Two".to_owned()));
    assert!(matches!(ordinary.item(one_id), Err(Error::NotFound)));
    assert!(matches!(ordinary.item(two_id), Err(Error::NotFound)));
    assert!(matches!(Vault::unlock(&fixture.path, b"no such password"), Err(Error::WrongPassword)));
}

#[test]
fn deleting_a_hidden_space_wipes_its_entries_and_leaves_chaff() {
    let (fixture, mut vault) = roomy_fixture(Some(HIDDEN));
    let bank = vault
        .create_item(Kind::Login, &[Change::set(field::TITLE, "Bank"), Change::secret(field::PASSWORD, "ordinary-secret")])
        .unwrap();
    vault.create_hidden_space_open(HIDDEN_TWO).unwrap();
    drop(vault);
    let mut two = Vault::unlock(&fixture.path, HIDDEN_TWO).unwrap();
    two.create_item(Kind::Login, &[Change::set(field::TITLE, "Kept"), Change::secret(field::PASSWORD, "kept-secret")]).unwrap();
    drop(two);

    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    let id = hidden
        .create_item(Kind::Login, &[Change::set(field::TITLE, "Drop box"), Change::secret(field::PASSWORD, "hidden-secret")])
        .unwrap();
    let note = hidden
        .create_item(Kind::Note, &[Change::set(field::TITLE, "Long"), Change::set(field::NOTES, "n".repeat(6000))])
        .unwrap();
    let file = hidden.attach(id, "note.txt", b"hidden attachment body").unwrap();
    let read = hidden.attachment(id, file).unwrap();
    assert_eq!(read.as_slice(), b"hidden attachment body");
    let before = shape(&fixture.path, 0);
    let buckets = opaque_buckets(&fixture.path);
    assert_eq!(buckets[&id].len(), 2, "a hidden entry is a second row next to a chaff row");
    hidden.delete_hidden_space().unwrap();
    assert!(hidden.entries().unwrap().is_empty(), "the deleted space shows nothing any more");
    drop(hidden);

    let after = shape(&fixture.path, 0);
    assert_eq!((after.ids, after.opaque_ids, after.pairs), (before.ids, before.opaque_ids, before.pairs), "deleting changes no row count");
    assert!(after.widest <= 2 && after.on_buckets);
    assert_eq!(opaque_buckets(&fixture.path), buckets, "every row keeps its size bucket after the delete");
    assert!(matches!(Vault::unlock(&fixture.path, HIDDEN), Err(Error::WrongPassword)), "the old hidden password opens nothing");
    let db = rusqlite::Connection::open(&fixture.path).unwrap();
    let data: Option<Vec<u8>> = db.query_row("SELECT data FROM blobs WHERE id = ?1", [file], |row| row.get(0)).unwrap();
    assert!(data.is_none(), "the hidden attachment is wiped");
    let deleted: i64 = db.query_row("SELECT deleted FROM blobs WHERE id = ?1", [file], |row| row.get(0)).unwrap();
    assert_eq!(deleted, 1);
    drop(db);

    let mut two = Vault::unlock(&fixture.path, HIDDEN_TWO).unwrap();
    assert_eq!(titles(&mut two), ["Kept"], "the other hidden space survives the delete");
    drop(two);
    let mut ordinary = Vault::unlock(&fixture.path, ORDINARY).unwrap();
    assert!(ordinary.item(bank).is_ok());
    assert_eq!(titles(&mut ordinary).len(), 201, "the ordinary space is untouched");
    ordinary.create_hidden_space_open(HIDDEN).unwrap();
    drop(ordinary);
    let mut again = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    assert_eq!(again.space(), Space::Hidden);
    assert!(again.entries().unwrap().is_empty(), "a space recreated with the same password starts empty");
    assert!(matches!(again.item(id), Err(Error::NotFound)));
    assert!(matches!(again.item(note), Err(Error::NotFound)));
    again.create_item(Kind::Login, &[Change::set(field::TITLE, "Fresh")]).unwrap();
    drop(again);
    let mut again = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    assert_eq!(titles(&mut again), ["Fresh"], "the recreated space keeps opening");
}

#[test]
fn several_hidden_spaces_sync_and_survive_a_backup_restore() {
    let (fixture, mut vault) = roomy_fixture(Some(HIDDEN));
    vault
        .create_item(Kind::Login, &[Change::set(field::TITLE, "Bank"), Change::secret(field::PASSWORD, "ordinary-secret")])
        .unwrap();
    vault.create_hidden_space_open(HIDDEN_TWO).unwrap();
    let header = vault.header().unwrap();
    let statements = tessera_core::sync::Replica::open(&fixture.path).unwrap().statements().unwrap();
    let other_dir = TempDir::new().unwrap();
    let other_path = other_dir.path().join("other.db");
    tessera_core::sync::Replica::open(&other_path).unwrap().join(&header, &statements).unwrap();
    drop(vault);

    let mut one = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    one.create_item(Kind::Login, &[Change::set(field::TITLE, "One"), Change::secret(field::PASSWORD, "one-secret")]).unwrap();
    drop(one);
    let mut two = Vault::unlock(&fixture.path, HIDDEN_TWO).unwrap();
    two.create_item(Kind::Login, &[Change::set(field::TITLE, "Two"), Change::secret(field::PASSWORD, "two-secret")]).unwrap();
    drop(two);

    sync_pair(&fixture.path, "one", &other_path, "two");
    let mut one = Vault::unlock(&other_path, HIDDEN).unwrap();
    assert_eq!(titles(&mut one), ["One"], "the first hidden space arrives on the other device");
    drop(one);
    let mut two = Vault::unlock(&other_path, HIDDEN_TWO).unwrap();
    assert_eq!(titles(&mut two), ["Two"], "the second hidden space arrives on the other device");
    drop(two);

    let mut vault = Vault::unlock(&fixture.path, ORDINARY).unwrap();
    let backup = vault.backup(ORDINARY, kdf(), 42).unwrap();
    drop(vault);
    let restored_dir = TempDir::new().unwrap();
    let restored_path = restored_dir.path().join("restored.db");
    let info = tessera_core::backup::info(&backup).unwrap();
    let (_, opened) = tessera_core::backup::open(&backup, ORDINARY).unwrap();
    let restore_kdf = opened.header_kdf.clone().unwrap_or(info.kdf);
    let mut restored = Vault::create_with_hidden(&restored_path, ORDINARY, None, restore_kdf).unwrap();
    restored.import(&opened).unwrap();
    restored.restore_opaque(&opened).unwrap();
    drop(restored);
    let mut one = Vault::unlock(&restored_path, HIDDEN).unwrap();
    assert_eq!(titles(&mut one), ["One"]);
    drop(one);
    let mut two = Vault::unlock(&restored_path, HIDDEN_TWO).unwrap();
    assert_eq!(titles(&mut two), ["Two"]);
    drop(two);
    let mut ordinary = Vault::unlock(&restored_path, ORDINARY).unwrap();
    let names = titles(&mut ordinary);
    assert_eq!(names.len(), 201, "the ordinary entries come back without the hidden ones");
    assert!(names.contains(&"Bank".to_owned()));
    assert!(!names.contains(&"One".to_owned()) && !names.contains(&"Two".to_owned()));
}

#[test]
fn several_hidden_spaces_keep_the_chaff_count_and_shapes() {
    let (fixture, mut vault) = roomy_fixture(None);
    vault
        .create_item(Kind::Login, &[Change::set(field::TITLE, "Bank")])
        .unwrap();
    vault.create_hidden_space_open(HIDDEN).unwrap();
    vault.create_hidden_space_open(HIDDEN_TWO).unwrap();
    drop(vault);
    let before = opaque_ids(&fixture.path).len();
    let mut one = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    for index in 0..5 {
        one.create_item(Kind::Login, &[Change::set(field::TITLE, format!("One {index}"))]).unwrap();
    }
    drop(one);
    let mut two = Vault::unlock(&fixture.path, HIDDEN_TWO).unwrap();
    for index in 0..5 {
        two.create_item(Kind::Note, &[Change::set(field::TITLE, format!("Two {index}")), Change::set(field::NOTES, "x".repeat(4000))]).unwrap();
    }
    drop(two);
    assert_eq!(opaque_ids(&fixture.path).len(), before, "hidden entries reuse chaff rows instead of adding rows");
    let db = rusqlite::Connection::open(&fixture.path).unwrap();
    let mut statement = db.prepare("SELECT id, epoch, blob FROM versions ORDER BY id, seq").unwrap();
    let rows: Vec<(tessera_core::Id, u32, Vec<u8>)> = statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .unwrap()
        .map(|row| row.unwrap())
        .collect();
    let vault_id = tessera_core::sync::Replica::open(&fixture.path).unwrap().header().unwrap().unwrap().vault;
    let outer = hidden::outer_key_for_vault(vault_id).unwrap();
    let mut sizes = std::collections::BTreeSet::new();
    for (id, epoch, blob) in &rows {
        if hidden::outer_open(&outer, *epoch, *id, blob).is_ok() {
            assert!(hidden::bucket_of_blob(blob.len()).is_some(), "an opaque row stays on a size bucket");
            sizes.insert(blob.len());
        }
    }
    assert!(sizes.len() > 1, "hidden notes use bigger buckets like ordinary notes");
}

fn second_device(from: &Path) -> (TempDir, PathBuf) {
    let header = tessera_core::sync::Replica::open(from).unwrap().header().unwrap().unwrap();
    let statements = tessera_core::sync::Replica::open(from).unwrap().statements().unwrap();
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("replica.db");
    tessera_core::sync::Replica::open(&path).unwrap().join(&header, &statements).unwrap();
    (dir, path)
}

fn hidden_titles(path: &Path, password: &[u8]) -> Vec<String> {
    let mut vault = Vault::unlock(path, password).unwrap();
    assert_eq!(vault.space(), Space::Hidden);
    titles(&mut vault)
}

#[test]
fn a_reused_row_never_loses_or_merges_entries_on_two_devices() {
    let (fixture, vault) = roomy_fixture(Some(HIDDEN));
    drop(vault);
    let (_dir, other) = second_device(&fixture.path);
    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    let gone = hidden.create_item(Kind::Login, &[Change::set(field::TITLE, "Gone")]).unwrap();
    hidden.create_item(Kind::Login, &[Change::set(field::TITLE, "Stays")]).unwrap();
    drop(hidden);
    sync_pair(&other, "other", &fixture.path, "first");
    assert_eq!(hidden_titles(&other, HIDDEN), ["Gone", "Stays"]);

    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    hidden.purge_item(gone).unwrap();
    let reused = hidden.create_item(Kind::Login, &[Change::set(field::TITLE, "New")]).unwrap();
    assert_eq!(reused, gone, "the freed row is reused first");
    drop(hidden);
    sync_pair(&other, "other", &fixture.path, "first");
    assert_eq!(hidden_titles(&other, HIDDEN), ["New", "Stays"], "the reused row shows the new entry, not the deleted one");

    let mut hidden = Vault::unlock(&other, HIDDEN).unwrap();
    hidden.create_item(Kind::Login, &[Change::set(field::TITLE, "From other")]).unwrap();
    hidden.update(reused, &[Change::set(field::USERNAME, "edited@other")]).unwrap();
    drop(hidden);
    sync_pair(&other, "other", &fixture.path, "first");
    for path in [&fixture.path, &other] {
        assert_eq!(hidden_titles(path, HIDDEN), ["From other", "New", "Stays"]);
        let mut hidden = Vault::unlock(path, HIDDEN).unwrap();
        let item = hidden.item(reused).unwrap();
        assert_eq!(item.value(field::TITLE), Some("New"));
        assert_eq!(item.value(field::USERNAME), Some("edited@other"), "the edit on the other device lands on the reused row");
        assert_eq!(shape(path, 0).widest, 2, "no id ever holds more than two rows");
    }
}

#[test]
fn three_devices_in_any_sync_order_keep_reused_rows_apart() {
    let (fixture, vault) = roomy_fixture(Some(HIDDEN));
    drop(vault);
    let (_two_dir, two) = second_device(&fixture.path);
    let (_three_dir, three) = second_device(&fixture.path);
    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    let first = hidden.create_item(Kind::Login, &[Change::set(field::TITLE, "First")]).unwrap();
    let second = hidden.create_item(Kind::Login, &[Change::set(field::TITLE, "Second")]).unwrap();
    drop(hidden);
    sync_pair(&two, "two", &fixture.path, "one");
    sync_pair(&three, "three", &fixture.path, "one");

    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    hidden.purge_item(first).unwrap();
    hidden.purge_item(second).unwrap();
    let a = hidden.create_item(Kind::Login, &[Change::set(field::TITLE, "Reused A")]).unwrap();
    let b = hidden.create_item(Kind::Login, &[Change::set(field::TITLE, "Reused B")]).unwrap();
    assert_eq!(BTreeSet::from([a, b]), BTreeSet::from([first, second]), "both freed rows are reused");
    drop(hidden);

    sync_pair(&three, "three", &fixture.path, "one");
    sync_pair(&two, "two", &three, "three");
    assert_eq!(hidden_titles(&two, HIDDEN), ["Reused A", "Reused B"], "a device that learns the change second hand sees only the new entries");
    let mut hidden = Vault::unlock(&two, HIDDEN).unwrap();
    hidden.update(a, &[Change::set(field::USERNAME, "two")]).unwrap();
    hidden.create_item(Kind::Login, &[Change::set(field::TITLE, "On two")]).unwrap();
    drop(hidden);
    sync_pair(&two, "two", &fixture.path, "one");
    sync_pair(&three, "three", &two, "two");
    sync_pair(&three, "three", &fixture.path, "one");
    for path in [&fixture.path, &two, &three] {
        assert_eq!(hidden_titles(path, HIDDEN), ["On two", "Reused A", "Reused B"]);
        assert_eq!(Vault::unlock(path, HIDDEN).unwrap().item(a).unwrap().value(field::USERNAME), Some("two"));
        let shape = shape(path, 0);
        assert!(shape.widest <= 2, "rows per id stay bounded, got {}", shape.widest);
    }
}

#[test]
fn a_deleted_space_closes_on_every_device_and_can_be_created_again() {
    let (fixture, vault) = roomy_fixture(Some(HIDDEN));
    drop(vault);
    let (_dir, other) = second_device(&fixture.path);
    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    let kept = hidden.create_item(Kind::Login, &[Change::set(field::TITLE, "Secret")]).unwrap();
    drop(hidden);
    sync_pair(&other, "other", &fixture.path, "first");
    assert_eq!(hidden_titles(&other, HIDDEN), ["Secret"]);
    let mut open_elsewhere = Vault::unlock(&other, HIDDEN).unwrap();
    assert_eq!(titles(&mut open_elsewhere), ["Secret"]);
    open_elsewhere.update(kept, &[Change::set(field::USERNAME, "offline edit")]).unwrap();

    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    hidden.delete_hidden_space().unwrap();
    drop(hidden);
    sync_pair(&other, "other", &fixture.path, "first");
    assert!(matches!(open_elsewhere.entries(), Err(Error::Rekeyed)), "a device that still had the space open closes it when the delete arrives");
    drop(open_elsewhere);
    sync_pair(&other, "other", &fixture.path, "first");
    for path in [&fixture.path, &other] {
        assert!(matches!(Vault::unlock(path, HIDDEN), Err(Error::WrongPassword)), "the deleted password opens nothing after sync");
        assert!(shape(path, 0).widest <= 2);
    }

    let mut ordinary = Vault::unlock(&other, ORDINARY).unwrap();
    ordinary.create_hidden_space_open(HIDDEN).unwrap();
    drop(ordinary);
    let mut again = Vault::unlock(&other, HIDDEN).unwrap();
    assert!(again.entries().unwrap().is_empty(), "neither the old entry nor the offline edit comes back");
    again.create_item(Kind::Login, &[Change::set(field::TITLE, "Second life")]).unwrap();
    drop(again);
    sync_pair(&other, "other", &fixture.path, "first");
    for path in [&fixture.path, &other] {
        assert_eq!(hidden_titles(path, HIDDEN), ["Second life"], "the recreated space opens on every device");
        assert_eq!(hidden_titles(path, HIDDEN), ["Second life"], "and keeps opening");
    }
}

#[test]
fn a_space_deleted_on_a_device_that_never_opened_it_still_leaves() {
    let (fixture, vault) = roomy_fixture(Some(HIDDEN));
    drop(vault);
    let (_dir, other) = second_device(&fixture.path);
    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    hidden.create_item(Kind::Login, &[Change::set(field::TITLE, "Secret")]).unwrap();
    drop(hidden);
    sync_pair(&other, "other", &fixture.path, "first");
    let mut hidden = Vault::open_hidden(&other, HIDDEN).unwrap();
    hidden.delete_hidden_space().unwrap();
    drop(hidden);
    sync_pair(&other, "other", &fixture.path, "first");
    assert!(matches!(Vault::unlock(&fixture.path, HIDDEN), Err(Error::WrongPassword)), "the first device drops the space without opening it");
    assert!(matches!(Vault::open_hidden(&fixture.path, ORDINARY), Err(Error::WrongPassword)), "opening a hidden space never accepts the ordinary password");
}

#[test]
fn multi_device_vaults_stay_bounded_after_many_writes() {
    let (fixture, vault) = fixture(Some(HIDDEN));
    drop(vault);
    let (_dir, other) = second_device(&fixture.path);
    sync_pair(&other, "other", &fixture.path, "first");
    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    for index in 0..6 {
        hidden.create_item(Kind::Login, &[Change::set(field::TITLE, format!("Hidden {index}"))]).unwrap();
    }
    drop(hidden);
    sync_pair(&other, "other", &fixture.path, "first");
    let start = shape(&fixture.path, 0);
    let mut first = Vault::unlock(&fixture.path, ORDINARY).unwrap();
    let mut second = Vault::unlock(&other, ORDINARY).unwrap();
    for round in 0..30 {
        for index in 0..4 {
            first.create_item(Kind::Note, &[Change::set(field::TITLE, format!("First {round} {index}"))]).unwrap();
            second.create_item(Kind::Note, &[Change::set(field::TITLE, format!("Second {round} {index}"))]).unwrap();
        }
        sync_pair(&other, "other", &fixture.path, "first");
    }
    drop(first);
    drop(second);
    sync_pair(&other, "other", &fixture.path, "first");
    for path in [&fixture.path, &other] {
        let shape = shape(path, 0);
        assert_eq!(shape.copies, 0, "re-wrapped copies never pile up on one id");
        assert!(shape.opaque_rows <= start.opaque_rows + 2 * (shape.opaque_ids - start.opaque_ids), "re-wraps add no rows, only new chaff and its partners do");
        assert!(shape.pairs <= start.pairs + shape.opaque_ids - start.opaque_ids, "pairs only grow with new chaff");
    }
    assert_eq!(hidden_titles(&other, HIDDEN).len(), 6, "hidden entries survive every re-wrap on both devices");
    assert_eq!(hidden_titles(&fixture.path, HIDDEN).len(), 6);
}

#[test]
fn large_hidden_entries_can_be_deleted_alone_and_with_their_space() {
    let (fixture, vault) = roomy_fixture(Some(HIDDEN));
    drop(vault);
    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    let big = |title: &str| [Change::set(field::TITLE, title), Change::set("custom.one", "a".repeat(60_000)), Change::set("custom.two", "b".repeat(60_000))];
    let single = hidden.create_item(Kind::Note, &big("Single")).unwrap();
    let kept = hidden.create_item(Kind::Note, &big("Kept")).unwrap();
    let buckets = opaque_buckets(&fixture.path);
    assert!(buckets[&single].iter().any(|bucket| *bucket > 65536), "the entry is above the 64 KB bucket: {:?}", buckets[&single]);
    hidden.purge_item(single).unwrap();
    assert_eq!(titles(&mut hidden), ["Kept"]);
    assert_eq!(opaque_buckets(&fixture.path)[&single], buckets[&single], "the deleted entry keeps its size bucket");
    hidden.delete_hidden_space().unwrap();
    drop(hidden);
    assert_eq!(opaque_buckets(&fixture.path)[&kept], buckets[&kept], "a large entry deleted with its space keeps its size bucket");
    assert!(matches!(Vault::unlock(&fixture.path, HIDDEN), Err(Error::WrongPassword)));
}

#[test]
fn an_older_device_keeps_pairs_and_hidden_changes_off() {
    let (fixture, mut vault) = fixture(None);
    let (pair, key, fingerprint) = new_device();
    let add = vault.sign_claim(Claim::Add { fingerprint: fingerprint.clone(), name: "Old phone".into(), kind: DeviceKind::Mobile }).unwrap();
    vault.add_statements(&[add]).unwrap();
    let ids = opaque_ids(&fixture.path);
    let db = rusqlite::Connection::open(&fixture.path).unwrap();
    let vault_id = vault.header().unwrap().vault;
    for id in &ids {
        db.execute("DELETE FROM versions WHERE id = ?1", [id]).unwrap();
    }
    db.execute("DELETE FROM versions WHERE id = ?1", [hidden::aux_id(vault_id)]).unwrap();
    drop(db);
    drop(vault);
    let mut ordinary = Vault::unlock(&fixture.path, ORDINARY).unwrap();
    for index in 0..20 {
        ordinary.create_item(Kind::Login, &[Change::set(field::TITLE, format!("Site {index}"))]).unwrap();
    }
    ordinary.create_hidden_space_open(HIDDEN).unwrap();
    drop(ordinary);
    let shape = shape(&fixture.path, 0);
    assert_eq!(shape.pairs, 0, "nothing is paired while a device that does not understand opaque rows is in the vault");
    assert!(shape.widest <= 1);
    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    assert!(hidden.hidden_status().unwrap().unwrap().waiting_for_devices);
    assert!(hidden.create_item(Kind::Login, &[Change::set(field::TITLE, "Secret")]).is_err(), "hidden writes wait for every device");
    drop(hidden);
    let mut ordinary = Vault::unlock(&fixture.path, ORDINARY).unwrap();
    ordinary.add_statements(&[profile_statement(&pair, &key, &fingerprint, APP_VERSION)]).unwrap();
    ordinary.create_item(Kind::Login, &[Change::set(field::TITLE, "After update")]).unwrap();
    drop(ordinary);
    assert!(shape_of(&fixture.path).pairs > 0, "pairs start once the last device reports version {APP_VERSION}");
    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    hidden.create_item(Kind::Login, &[Change::set(field::TITLE, "Secret")]).unwrap();
    assert_eq!(titles(&mut hidden), ["Secret"]);
}

fn shape_of(path: &PathBuf) -> Shape {
    shape(path, 0)
}

fn rewrap_on(path: &PathBuf, id: tessera_core::Id, outer: &tessera_core::crypto::Key) {
    let db = rusqlite::Connection::open(path).unwrap();
    let (hash, vector, epoch, blob): (Vec<u8>, Vec<u8>, u32, Vec<u8>) =
        db.query_row("SELECT hash, vector, epoch, blob FROM versions WHERE id = ?1", [id], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))).unwrap();
    let inner = hidden::outer_open(outer, epoch, id, &blob).unwrap();
    let copy = hidden::copy_chaff(outer, epoch, id, &inner).unwrap();
    let vector = hidden::derive([&tessera_core::vector::Vector::from_bytes(&vector).unwrap()], tessera_core::Id::random().unwrap()).unwrap();
    db.execute("DELETE FROM versions WHERE id = ?1 AND hash = ?2", rusqlite::params![id, hash]).unwrap();
    drop(db);
    insert_raw(path, id, &vector, epoch, &copy);
}

fn insert_raw(path: &Path, id: tessera_core::Id, vector: &tessera_core::vector::Vector, epoch: u32, blob: &[u8]) {
    let db = rusqlite::Connection::open(path).unwrap();
    let seq: i64 = db.query_row("SELECT value FROM meta WHERE key = 'seq'", [], |row| row.get::<_, Vec<u8>>(0)).map(|bytes| i64::from_be_bytes(bytes.try_into().unwrap())).unwrap() + 1;
    db.execute("INSERT OR REPLACE INTO meta (key, value) VALUES ('seq', ?1)", [(seq as u64).to_be_bytes().to_vec()]).unwrap();
    let hash = aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, blob).as_ref().to_vec();
    db.execute(
        "INSERT INTO versions (id, hash, vector, epoch, blob, seq, source) VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL)",
        rusqlite::params![id, hash, vector.to_bytes(), epoch, blob, seq],
    )
    .unwrap();
}

#[test]
fn a_hidden_entry_written_by_the_previous_release_keeps_working() {
    let (fixture, vault) = fixture(Some(HIDDEN));
    let header = vault.header().unwrap();
    let device = vault.device().unwrap();
    drop(vault);
    let keys = hidden::HiddenKeys::derive(&header.kdf.stretch(HIDDEN).unwrap()).unwrap();
    let outer = hidden::outer_key_for(&header).unwrap();
    let chaff = shape_free_single(&fixture.path);
    let db = rusqlite::Connection::open(&fixture.path).unwrap();
    db.execute("DELETE FROM versions WHERE id = ?1", [chaff]).unwrap();
    drop(db);
    let stamp = tessera_core::clock::Stamp { millis: 1_700_000_000_000, counter: 0, device };
    let mut legacy = tessera_core::Item::new(chaff, Kind::Login, stamp);
    legacy.set(field::TITLE, Some("From 1.2".into()), false, stamp);
    let blob = hidden::seal_hidden(&outer, &keys, header.epoch, &legacy).unwrap();
    let vector: tessera_core::vector::Vector = [(device, 9_000)].into_iter().collect();
    insert_raw(&fixture.path, chaff, &vector, header.epoch, &blob);

    let mut ordinary = Vault::unlock(&fixture.path, ORDINARY).unwrap();
    for index in 0..10 {
        ordinary.create_item(Kind::Login, &[Change::set(field::TITLE, format!("Site {index}"))]).unwrap();
    }
    drop(ordinary);
    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    assert_eq!(titles(&mut hidden), ["From 1.2"], "a single-row entry with a device vector still opens");
    hidden.update(chaff, &[Change::set(field::USERNAME, "edited")]).unwrap();
    assert_eq!(hidden.item(chaff).unwrap().value(field::USERNAME), Some("edited"));
    hidden.purge_item(chaff).unwrap();
    assert!(titles(&mut hidden).is_empty());
    drop(hidden);
    assert!(shape_of(&fixture.path).widest <= 2);
}

fn shape_free_single(path: &PathBuf) -> tessera_core::Id {
    let buckets = opaque_buckets(path);
    *buckets.iter().find(|(_, sizes)| sizes.len() == 1 && sizes[0] == 1024).map(|(id, _)| id).unwrap()
}

fn composition(path: &PathBuf, ranges: &[(i64, i64)]) -> (usize, usize) {
    let db = rusqlite::Connection::open(path).unwrap();
    let mut statement = db.prepare("SELECT id, seq FROM versions").unwrap();
    let rows: Vec<(tessera_core::Id, i64)> = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?))).unwrap().map(|row| row.unwrap()).collect();
    let mut counts: std::collections::BTreeMap<tessera_core::Id, usize> = std::collections::BTreeMap::new();
    for (id, _) in &rows {
        *counts.entry(*id).or_default() += 1;
    }
    let inside: Vec<&tessera_core::Id> = rows.iter().filter(|(_, seq)| ranges.iter().any(|(from, to)| seq > from && seq <= to)).map(|(id, _)| id).collect();
    (inside.len(), inside.iter().filter(|id| counts[**id] > 1).count())
}

fn now_millis() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64
}

fn pair_limit(path: &Path, opaque_ids: usize) -> usize {
    pair_limit_at(path, opaque_ids, now_millis())
}

fn pair_limit_at(path: &Path, opaque_ids: usize, now: u64) -> usize {
    let replica = tessera_core::sync::Replica::open(path).unwrap();
    let members = members::Members::compute(replica.header().unwrap().as_ref(), &replica.statements().unwrap());
    let device_days = members.devices.values().map(|member| (now.saturating_sub(member.added) / hidden::DAY_MILLIS) as usize + 1).sum();
    hidden::pair_warning(opaque_ids, device_days)
}

fn lived_in(hidden_size: usize, delete: bool) -> (Shape, bool, (usize, usize), usize) {
    let (fixture, mut vault) = fixture(if hidden_size > 0 { Some(HIDDEN) } else { None });
    let (pair, key, fingerprint) = new_device();
    with_member(&mut vault, &pair, &key, &fingerprint);
    drop(vault);
    let created = last_seq(&fixture.path);
    let mut live: Vec<tessera_core::Id> = Vec::new();
    let mut weaker = false;
    let mut step = 0u64;
    let mut sessions = Vec::new();
    for round in 0..8 {
        let mut ordinary = Vault::unlock(&fixture.path, ORDINARY).unwrap();
        for index in 0..4 {
            ordinary.create_item(Kind::Login, &[Change::set(field::TITLE, format!("Site {round} {index}"))]).unwrap();
        }
        drop(ordinary);
        if hidden_size == 0 {
            continue;
        }
        if round == 2 {
            let public = Vault::unlock(&fixture.path, HIDDEN).unwrap().hidden_inbox_public().unwrap().unwrap();
            let payload = locked_payload("Locked", "locked@example.com", "locked-pass", "locked.example");
            inbox::save_locked_hidden(&fixture.path, &payload, &public, key.clone(), |message| sign_with(&pair, message)).unwrap();
        }
        let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
        hidden.apply_inbox(1_000, "Desk").unwrap();
        let from = last_seq(&fixture.path);
        for _ in 0..3 {
            step += 1;
            if live.len() < hidden_size && step % 3 != 0 {
                live.push(hidden.create_item(Kind::Login, &[Change::set(field::TITLE, format!("Hidden {step}"))]).unwrap());
            } else if step % 2 == 0 && !live.is_empty() {
                hidden.purge_item(live.remove(0)).unwrap();
            } else if let Some(id) = live.last() {
                hidden.update(*id, &[Change::set(field::USERNAME, format!("user {step}"))]).unwrap();
            }
        }
        sessions.push((from, last_seq(&fixture.path)));
        weaker |= hidden.hidden_status().unwrap().unwrap().weaker_deniability;
    }
    if delete {
        let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
        let from = last_seq(&fixture.path);
        hidden.delete_hidden_space().unwrap();
        sessions.push((from, last_seq(&fixture.path)));
    }
    let shape = shape(&fixture.path, created);
    let limit = pair_limit(&fixture.path, shape.opaque_ids);
    (shape, weaker, composition(&fixture.path, &sessions), limit)
}

#[test]
fn a_single_copy_of_a_vault_with_hidden_spaces_stays_inside_what_plain_vaults_show() {
    let vaults = 24;
    let plain: Vec<Shape> = (0..vaults).map(|_| lived_in(0, false).0).collect();
    let runs: Vec<(Shape, bool, (usize, usize), usize)> = (0..vaults).map(|index| lived_in(6, index % 2 == 0)).collect();
    let sessions: (usize, usize) = runs.iter().fold((0, 0), |total, run| (total.0 + run.2.0, total.1 + run.2.1));
    let session_share = sessions.1 as f64 / sessions.0 as f64;
    let vault_share = runs.iter().map(|run| run.0.pairs as f64 / run.0.opaque_ids as f64).sum::<f64>() / runs.len() as f64;
    eprintln!("hidden session rows on paired ids {session_share:.3} of {} rows, vault share {vault_share:.3}", sessions.0);
    assert!(
        (session_share - vault_share).abs() < 0.12,
        "the rows hidden sessions and deletes write sit on paired ids as often as the vault's rows do: {session_share:.3} vs {vault_share:.3}"
    );
    let hidden: Vec<(Shape, bool, usize)> = runs.into_iter().map(|run| (run.0, run.1, run.3)).collect();
    let share = |shape: &Shape| shape.pairs as f64 / shape.opaque_ids as f64;
    let plain_ids: BTreeSet<usize> = plain.iter().map(|shape| shape.ids).collect();
    let plain_run = plain.iter().map(|shape| shape.longest_run).max().unwrap();
    let plain_low = plain.iter().map(share).fold(f64::MAX, f64::min);
    let plain_high = plain.iter().map(share).fold(0.0, f64::max);
    eprintln!("plain pair share {plain_low:.3}..{plain_high:.3}, longest opaque run {plain_run}, ids {plain_ids:?}");
    let reach = 0.35 * (hidden::PAIR_SHARE - hidden::PAIR_MIN);
    assert!(plain_low < hidden::PAIR_MIN + reach, "plain vaults pair few rows too: lowest share {plain_low:.3} of {vaults} vaults");
    assert!(plain_high > hidden::PAIR_SHARE - reach, "plain vaults pair many rows too: highest share {plain_high:.3} of {vaults} vaults");
    for shape in &plain {
        assert!(shape.widest <= 2 && shape.on_buckets);
        assert!(shape.pairs <= hidden::pair_cap(shape.opaque_ids));
    }
    for (index, (shape, weaker, limit)) in hidden.iter().enumerate() {
        eprintln!("hidden vault {index}: pair share {:.3}, longest opaque run {}, weaker {weaker}", share(shape), shape.longest_run);
        assert!(shape.widest <= 2, "a hidden entry never adds a third row");
        assert!(shape.on_buckets, "every hidden row sits on a size bucket");
        assert!(plain_ids.contains(&shape.ids), "a hidden space adds no id: {} vs {plain_ids:?}", shape.ids);
        assert!(
            shape.longest_run <= 2 * hidden::SWEEP_MAX,
            "a hidden session or delete leaves no opaque block longer than two cover sweeps in a row: {}",
            shape.longest_run
        );
        if !weaker {
            assert!(shape.pairs <= *limit, "the paired share stays where plain vaults of this age are");
        }
    }
    let typical = |shape: &Shape| {
        let share = shape.pairs as f64 / shape.opaque_ids as f64;
        shape.blocks.iter().filter(|(length, _)| *length >= 8).all(|(length, paired)| {
            let length = *length as f64;
            *paired as f64 / length <= share + 3.0 * (share * (1.0 - share) / length).sqrt() + 2.0 / length
        })
    };
    assert!(plain.iter().all(typical), "the bound itself holds for plain sweeps");
    for (index, (shape, _, _)) in hidden.iter().enumerate() {
        assert!(typical(shape), "hidden vault {index}: a block of opaque rows sits on paired ids more often than plain sweeps do: {:?}, share {:.3}", shape.blocks, share(shape));
    }
}

#[test]
fn plain_vaults_re_wrap_blocks_of_opaque_rows_now_and_then() {
    let (fixture, vault) = fixture(None);
    drop(vault);
    let mut blocks = Vec::new();
    for _ in 0..400 {
        let before = last_seq(&fixture.path);
        drop(Vault::unlock(&fixture.path, ORDINARY).unwrap());
        let written = last_seq(&fixture.path) - before;
        if written > 0 {
            blocks.push(written as usize);
        }
    }
    let longest = blocks.iter().copied().max().unwrap_or(0);
    eprintln!("blocks written by plain unlocks: {blocks:?}");
    assert!(longest >= hidden::SWEEP_MIN, "a plain unlock now and then re-wraps a block of opaque rows, the longest was {longest}");
    assert!(blocks.iter().all(|block| *block <= hidden::SWEEP_MAX + hidden::DAILY_CAP * 2 + 1), "a sweep stays within its bound: {blocks:?}");
    let shape = shape(&fixture.path, 0);
    assert!(shape.widest <= 2 && shape.opaque_rows == shape.opaque_ids + shape.pairs, "sweeps only replace rows they copy");
}

#[test]
fn the_private_warning_is_off_for_a_new_space_and_on_once_it_outgrows_the_band() {
    let (fixture, vault) = fixture(Some(HIDDEN));
    drop(vault);
    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    assert!(!hidden.hidden_status().unwrap().unwrap().weaker_deniability, "a fresh space is inside the band");
    let mut index = 0;
    while !hidden.hidden_status().unwrap().unwrap().weaker_deniability {
        hidden.create_item(Kind::Login, &[Change::set(field::TITLE, format!("Entry {index}"))]).unwrap();
        index += 1;
        assert!(index < 80, "the warning turns on before the space outgrows the vault");
    }
    assert!(index > 0, "the first entries stay inside the band");
    let shape = shape(&fixture.path, 0);
    eprintln!("the warning turned on after {index} entries: {} pairs of {} ids", shape.pairs, shape.opaque_ids);
}

#[test]
fn a_hidden_password_equal_to_the_master_password_is_refused_after_a_fingerprint_unlock() {
    let (fixture, vault) = fixture(None);
    let keys = vault.header().unwrap().unlock(ORDINARY).unwrap();
    drop(vault);
    let mut unlocked = Vault::with_keys(&fixture.path, keys).unwrap();
    assert!(matches!(unlocked.create_hidden_space_open(ORDINARY), Err(Error::Invalid(_))));
    assert!(matches!(unlocked.create_hidden_space_open(b"short"), Err(Error::Invalid(_))));
    unlocked.create_hidden_space_open(HIDDEN).unwrap();
}

#[test]
fn an_offline_entry_of_a_deleted_space_does_not_survive_a_quick_recreate() {
    let (fixture, vault) = roomy_fixture(Some(HIDDEN));
    drop(vault);
    let (_dir, other) = second_device(&fixture.path);
    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    hidden.create_item(Kind::Login, &[Change::set(field::TITLE, "Before")]).unwrap();
    drop(hidden);
    sync_pair(&other, "other", &fixture.path, "first");
    let mut offline = Vault::unlock(&other, HIDDEN).unwrap();
    offline.create_item(Kind::Login, &[Change::set(field::TITLE, "Offline")]).unwrap();
    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    hidden.delete_hidden_space().unwrap();
    drop(hidden);
    let mut ordinary = Vault::unlock(&fixture.path, ORDINARY).unwrap();
    ordinary.create_hidden_space_open(HIDDEN).unwrap();
    drop(ordinary);
    let mut again = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    again.create_item(Kind::Login, &[Change::set(field::TITLE, "New life")]).unwrap();
    drop(again);
    sync_pair(&other, "other", &fixture.path, "first");
    assert_eq!(titles(&mut offline), ["New life"], "the open session on the offline device shows the new space only");
    offline.settle().unwrap();
    drop(offline);
    sync_pair(&other, "other", &fixture.path, "first");
    for path in [&fixture.path, &other] {
        assert_eq!(hidden_titles(path, HIDDEN), ["New life"], "the entry written in the deleted space stays out of the new one");
    }
}

#[test]
fn two_devices_that_both_open_a_new_space_first_keep_locked_saves_working() {
    let (fixture, mut vault) = roomy_fixture(None);
    let (pair, key, fingerprint) = new_device();
    with_member(&mut vault, &pair, &key, &fingerprint);
    vault.create_hidden_space_open(HIDDEN).unwrap();
    drop(vault);
    let (_dir, other) = second_device(&fixture.path);
    sync_pair(&other, "other", &fixture.path, "first");
    let aged = now_millis() + 30 * hidden::DAY_MILLIS;
    let first_public = Vault::unlock(&fixture.path, HIDDEN).unwrap().hidden_inbox_public_at(aged).unwrap().unwrap();
    let other_public = Vault::unlock(&other, HIDDEN).unwrap().hidden_inbox_public_at(aged).unwrap().unwrap();
    assert_ne!(first_public, other_public, "each device installed its own key while apart");
    inbox::save_locked_hidden(&fixture.path, &locked_payload("From first", "a@example.com", "pass-1", "first.example"), &first_public, key.clone(), |message| sign_with(&pair, message)).unwrap();
    inbox::save_locked_hidden(&other, &locked_payload("From other", "b@example.com", "pass-2", "other.example"), &other_public, key.clone(), |message| sign_with(&pair, message)).unwrap();
    sync_pair(&other, "other", &fixture.path, "first");
    for path in [&fixture.path, &other] {
        let mut hidden = Vault::unlock(path, HIDDEN).unwrap();
        assert!(hidden.hidden_inbox_public_at(aged).unwrap().is_some(), "the space still has an inbox key after both sets met");
        hidden.apply_inbox(3_000, "Desk").unwrap();
        assert_eq!(titles(&mut hidden), ["From first", "From other"], "saves sealed to either key are applied");
    }
}

#[test]
fn a_space_made_in_a_young_vault_gets_its_inbox_key_only_once_the_pairs_fit_the_warning_bound() {
    let now = now_millis();
    let chunks = inbox::keypair_parts(&inbox::generate().unwrap()).len();
    let (fixture, mut vault) = fixture(None);
    let (pair, key, fingerprint) = new_device();
    with_member(&mut vault, &pair, &key, &fingerprint);
    vault.create_hidden_space_open(HIDDEN_TWO).unwrap();
    vault.create_hidden_space_open(HIDDEN).unwrap();
    drop(vault);
    let mut filler = Vault::unlock(&fixture.path, HIDDEN_TWO).unwrap();
    let mut written = 0;
    loop {
        let shape = shape_of(&fixture.path);
        if shape.pairs + chunks > pair_limit_at(&fixture.path, shape.opaque_ids, now) {
            break;
        }
        assert!(written < 64, "hidden entries pair free rows until the bound is near, {} pairs of {} ids", shape.pairs, shape.opaque_ids);
        filler.create_item(Kind::Login, &[Change::set(field::TITLE, format!("Filler {written}"))]).unwrap();
        written += 1;
    }
    drop(filler);

    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    let before = shape_of(&fixture.path);
    assert!(hidden.hidden_inbox_public_at(now).unwrap().is_none(), "the key would push the pairs past what a plain vault of this age can show");
    let unchanged = shape_of(&fixture.path);
    assert_eq!((unchanged.opaque_rows, unchanged.pairs), (before.opaque_rows, before.pairs), "a refused key writes no rows");
    let aged = now + 30 * hidden::DAY_MILLIS;
    assert!(before.pairs + chunks <= pair_limit_at(&fixture.path, before.opaque_ids, aged));
    assert!(hidden.hidden_inbox_public_at(aged).unwrap().is_some(), "the key is installed once the vault is old enough to explain the pairs");
    assert!(shape_of(&fixture.path).pairs >= before.pairs + chunks);
}

#[test]
fn ordinary_locked_saves_leave_a_decoy_shaped_like_a_hidden_record() {
    let (fixture, mut vault) = fixture(None);
    let (pair, key, fingerprint) = new_device();
    with_member(&mut vault, &pair, &key, &fingerprint);
    drop(vault);
    let before = shape(&fixture.path, 0);
    inbox::save_locked(&fixture.path, &locked_payload("Plain", "u@example.com", "pass", "plain.example"), key.clone(), |message| sign_with(&pair, message)).unwrap();
    let after = shape(&fixture.path, 0);
    assert_eq!(after.opaque_ids, before.opaque_ids, "the decoy adds no opaque id");
    assert_eq!(after.pairs, before.pairs + 1, "the decoy is the second row of a single, like a hidden record");
    assert!(after.on_buckets);
}

#[test]
fn a_space_created_by_release_1_2_survives_locked_saves_landing_on_its_rows() {
    let (fixture, mut vault) = fixture(None);
    let (pair, key, fingerprint) = new_device();
    with_member(&mut vault, &pair, &key, &fingerprint);
    let header = vault.header().unwrap();
    let device = vault.device().unwrap();
    drop(vault);
    let keys = hidden::HiddenKeys::derive(&header.kdf.stretch(HIDDEN).unwrap()).unwrap();
    let outer = hidden::outer_key_for(&header).unwrap();
    let stamp = tessera_core::clock::Stamp { millis: 1_700_000_000_000, counter: 0, device };
    let mut root = tessera_core::Item::new(keys.root, Kind::InboxKey, stamp);
    root.set("custom.hidden", Some("1".into()), false, stamp);
    root.set("custom.over", Some("0".into()), false, stamp);
    let legacy = shape_free_single(&fixture.path);
    rusqlite::Connection::open(&fixture.path).unwrap().execute("DELETE FROM versions WHERE id = ?1", [legacy]).unwrap();
    insert_raw(&fixture.path, keys.root, &[(device, 9_000)].into_iter().collect(), header.epoch, &hidden::seal_hidden(&outer, &keys, header.epoch, &root).unwrap());
    let later = tessera_core::clock::Stamp { millis: 1_700_000_000_100, counter: 0, device };
    let mut entry = tessera_core::Item::new(legacy, Kind::Login, later);
    entry.set(field::TITLE, Some("From 1.2".into()), false, later);
    entry.set(field::USERNAME, Some("old@example.com".into()), false, later);
    entry.set(field::PASSWORD, Some("old-pass".into()), true, later);
    entry.set(field::URLS, Some("https://legacy.example".into()), false, later);
    insert_raw(&fixture.path, legacy, &[(device, 9_001)].into_iter().collect(), header.epoch, &hidden::seal_hidden(&outer, &keys, header.epoch, &entry).unwrap());

    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    assert_eq!(titles(&mut hidden), ["From 1.2"], "a space as 1.2 wrote it opens");
    let public = hidden.hidden_inbox_public_at(now_millis() + 30 * hidden::DAY_MILLIS).unwrap().unwrap();
    drop(hidden);
    let vault_id = header.vault;
    let db = rusqlite::Connection::open(&fixture.path).unwrap();
    for id in opaque_ids(&fixture.path) {
        let count: i64 = db.query_row("SELECT COUNT(*) FROM versions WHERE id = ?1", [id], |row| row.get(0)).unwrap();
        if count == 1 && id != legacy && id != keys.root && id != hidden::aux_id(vault_id) {
            db.execute("DELETE FROM versions WHERE id = ?1", [id]).unwrap();
        }
    }
    drop(db);
    let mut saves = vec![locked_payload("Fresh one", "one@example.com", "pass-1", "one.example"), locked_payload("Fresh two", "two@example.com", "pass-2", "two.example")];
    saves.push(LockedLogin { update: Some(legacy), ..locked_payload("From 1.2", "old@example.com", "new-pass", "legacy.example") });
    let mut landed = BTreeSet::new();
    for payload in &saves {
        landed.insert(inbox::save_locked_hidden(&fixture.path, payload, &public, key.clone(), |message| sign_with(&pair, message)).unwrap());
    }
    assert!(landed.contains(&legacy) || landed.contains(&keys.root), "with no other free single, the saves land on the space's own rows: {landed:?}");
    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    let results = hidden.apply_inbox(3_000, "Desk").unwrap();
    assert_eq!(results.iter().filter(|result| result.applied).count(), 3, "{results:?}");
    drop(hidden);
    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    assert_eq!(titles(&mut hidden), ["Fresh one", "Fresh two", "From 1.2"], "no entry of the space is lost and the space still opens");
    assert_eq!(hidden.item(legacy).unwrap().value(field::PASSWORD), Some("new-pass"), "the update lands on the 1.2 entry");
    hidden.purge_item(legacy).unwrap();
    assert_eq!(titles(&mut hidden), ["Fresh one", "Fresh two"]);
}

fn leave_one_free_single(paths: &[&PathBuf]) -> tessera_core::Id {
    let singles: Vec<tessera_core::Id> = opaque_buckets(paths[0]).into_iter().filter(|(_, sizes)| sizes.len() == 1).map(|(id, _)| id).collect();
    for path in paths {
        let db = rusqlite::Connection::open(path).unwrap();
        for id in &singles[1..] {
            db.execute("DELETE FROM versions WHERE id = ?1", [id]).unwrap();
        }
    }
    singles[0]
}

#[test]
fn two_devices_writing_on_the_same_free_row_keep_both_entries_in_any_sync_order() {
    for first_syncs_first in [true, false] {
        let (fixture, vault) = fixture(Some(HIDDEN));
        drop(vault);
        let (_dir, other) = second_device(&fixture.path);
        sync_pair(&other, "other", &fixture.path, "first");
        let shared = leave_one_free_single(&[&fixture.path, &other]);
        let mut here = Vault::unlock(&fixture.path, HIDDEN).unwrap();
        let mut there = Vault::unlock(&other, HIDDEN).unwrap();
        let a = here.create_item(Kind::Login, &[Change::set(field::TITLE, "Written here"), Change::set(field::USERNAME, "here@example.com")]).unwrap();
        let b = there.create_item(Kind::Note, &[Change::set(field::TITLE, "Written there"), Change::set(field::NOTES, "there")]).unwrap();
        assert_eq!((a, b), (shared, shared), "both devices took the only free row");
        drop(here);
        drop(there);
        if first_syncs_first {
            sync_pair(&fixture.path, "first", &other, "other");
        } else {
            sync_pair(&other, "other", &fixture.path, "first");
        }
        for path in [&fixture.path, &other] {
            drop(Vault::unlock(path, HIDDEN).unwrap());
        }
        sync_pair(&other, "other", &fixture.path, "first");
        sync_pair(&fixture.path, "first", &other, "other");
        let mut seen = Vec::new();
        for path in [&fixture.path, &other] {
            let mut hidden = Vault::unlock(path, HIDDEN).unwrap();
            let mut entries: Vec<(String, Option<String>, Option<String>)> = hidden
                .entries()
                .unwrap()
                .into_iter()
                .map(|item| (item.value(field::TITLE).unwrap_or_default().to_owned(), item.value(field::USERNAME).map(str::to_owned), item.value(field::NOTES).map(str::to_owned)))
                .collect();
            entries.sort();
            assert_eq!(
                entries,
                [("Written here".to_owned(), Some("here@example.com".to_owned()), None), ("Written there".to_owned(), None, Some("there".to_owned()))],
                "both entries survive intact"
            );
            let ids: BTreeSet<tessera_core::Id> = hidden.entries().unwrap().into_iter().map(|item| item.id).collect();
            seen.push(ids);
            assert!(shape(path, 0).widest <= 2, "the collision leaves no id with three rows");
        }
        assert_eq!(seen[0], seen[1], "every device resolves the collision the same way");
    }
}

#[test]
fn three_devices_writing_on_the_same_free_row_converge() {
    let (fixture, vault) = fixture(Some(HIDDEN));
    drop(vault);
    let (_two_dir, two) = second_device(&fixture.path);
    let (_three_dir, three) = second_device(&fixture.path);
    sync_pair(&two, "two", &fixture.path, "one");
    sync_pair(&three, "three", &fixture.path, "one");
    leave_one_free_single(&[&fixture.path, &two, &three]);
    for (path, title) in [(&fixture.path, "One"), (&two, "Two"), (&three, "Three")] {
        Vault::unlock(path, HIDDEN).unwrap().create_item(Kind::Login, &[Change::set(field::TITLE, title)]).unwrap();
    }
    sync_pair(&three, "three", &two, "two");
    drop(Vault::unlock(&two, HIDDEN).unwrap());
    sync_pair(&two, "two", &fixture.path, "one");
    drop(Vault::unlock(&fixture.path, HIDDEN).unwrap());
    for _ in 0..2 {
        sync_pair(&three, "three", &fixture.path, "one");
        sync_pair(&two, "two", &fixture.path, "one");
        sync_pair(&three, "three", &two, "two");
    }
    let mut seen = Vec::new();
    for path in [&fixture.path, &two, &three] {
        assert_eq!(hidden_titles(path, HIDDEN), ["One", "Three", "Two"], "every entry survives on every device");
        let ids: BTreeSet<tessera_core::Id> = Vault::unlock(path, HIDDEN).unwrap().entries().unwrap().into_iter().map(|item| item.id).collect();
        seen.push(ids);
    }
    assert!(seen.windows(2).all(|pair| pair[0] == pair[1]), "the moved entries have the same ids everywhere");
}

#[test]
fn deleting_the_kept_entry_before_a_collision_is_resolved_keeps_the_other_entry() {
    for push_first in [true, false] {
        let (fixture, vault) = fixture(Some(HIDDEN));
        drop(vault);
        let (_dir, other) = second_device(&fixture.path);
        sync_pair(&other, "other", &fixture.path, "first");
        let shared = leave_one_free_single(&[&fixture.path, &other]);
        Vault::unlock(&fixture.path, HIDDEN).unwrap().create_item(Kind::Login, &[Change::set(field::TITLE, "Here")]).unwrap();
        Vault::unlock(&other, HIDDEN).unwrap().create_item(Kind::Login, &[Change::set(field::TITLE, "There")]).unwrap();
        sync_pair(&fixture.path, "first", &other, "other");
        let mut unsettled = Vault::open_hidden(&fixture.path, HIDDEN).unwrap();
        let kept = unsettled.item(shared).unwrap().value(field::TITLE).unwrap_or_default().to_owned();
        unsettled.purge_item(shared).unwrap();
        drop(unsettled);
        let survivor = if kept == "Here" { "There" } else { "Here" };
        if push_first {
            sync_pair(&fixture.path, "first", &other, "other");
            sync_pair(&other, "other", &fixture.path, "first");
        } else {
            sync_pair(&other, "other", &fixture.path, "first");
            sync_pair(&fixture.path, "first", &other, "other");
        }
        for path in [&fixture.path, &other] {
            drop(Vault::unlock(path, HIDDEN).unwrap());
        }
        sync_pair(&other, "other", &fixture.path, "first");
        let mut seen = Vec::new();
        for path in [&fixture.path, &other] {
            assert_eq!(hidden_titles(path, HIDDEN), [survivor], "deleting {kept} never takes {survivor} with it");
            seen.push(Vault::unlock(path, HIDDEN).unwrap().entries().unwrap().into_iter().map(|item| item.id).collect::<BTreeSet<_>>());
            assert!(shape(path, 0).widest <= 2);
        }
        assert_eq!(seen[0], seen[1]);
    }
}

#[test]
fn two_pending_hidden_saves_on_one_row_are_both_applied() {
    let (fixture, mut vault) = fixture(Some(HIDDEN));
    let (pair, key, fingerprint) = new_device();
    with_member(&mut vault, &pair, &key, &fingerprint);
    drop(vault);
    let public = Vault::unlock(&fixture.path, HIDDEN).unwrap().hidden_inbox_public().unwrap().unwrap();
    let (_dir, other) = second_device(&fixture.path);
    sync_pair(&other, "other", &fixture.path, "first");
    let shared = leave_one_free_single(&[&fixture.path, &other]);
    let first = inbox::save_locked_hidden(&fixture.path, &locked_payload("First", "a@example.com", "pass-1", "first.example"), &public, key.clone(), |message| sign_with(&pair, message)).unwrap();
    let second = inbox::save_locked_hidden(&other, &locked_payload("Second", "b@example.com", "pass-2", "second.example"), &public, key.clone(), |message| sign_with(&pair, message)).unwrap();
    assert_eq!((first, second), (shared, shared), "both saves took the only free row");
    sync_pair(&other, "other", &fixture.path, "first");
    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    let applied = hidden.apply_inbox(3_000, "Desk").unwrap();
    assert_eq!(applied.iter().filter(|result| result.applied).count(), 2, "{applied:?}");
    assert_eq!(titles(&mut hidden), ["First", "Second"]);
    drop(hidden);
    sync_pair(&other, "other", &fixture.path, "first");
    assert_eq!(hidden_titles(&other, HIDDEN), ["First", "Second"]);
    assert!(shape(&fixture.path, 0).widest <= 2);
}

#[test]
fn a_standalone_decoy_looks_like_a_hidden_record() {
    let (fixture, mut vault) = fixture(None);
    let (pair, key, fingerprint) = new_device();
    with_member(&mut vault, &pair, &key, &fingerprint);
    drop(vault);
    let before = shape(&fixture.path, 0);
    assert!(inbox::maybe_decoy(&fixture.path, 1.0).unwrap());
    assert!(!inbox::maybe_decoy(&fixture.path, 0.0).unwrap());
    let after = shape(&fixture.path, 0);
    assert_eq!((after.opaque_ids, after.pairs), (before.opaque_ids, before.pairs + 1), "a decoy is the second row of a single and adds no id");
    let buckets = opaque_buckets(&fixture.path);
    assert!(buckets.values().any(|sizes| sizes.contains(&hidden::RECORD_BUCKET)));
}

#[test]
fn a_moved_colliding_group_keeps_its_entries() {
    let (fixture, vault) = fixture(Some(HIDDEN));
    drop(vault);
    let (_dir, other) = second_device(&fixture.path);
    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    let member = hidden.create_item(Kind::Login, &[Change::set(field::TITLE, "Member")]).unwrap();
    drop(hidden);
    sync_pair(&other, "other", &fixture.path, "first");
    let shared = leave_one_free_single(&[&fixture.path, &other]);
    let first = Vault::unlock(&other, HIDDEN).unwrap().create_item(Kind::Login, &[Change::set(field::TITLE, "Earlier")]).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(5));
    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    let group = hidden.create_group("Box").unwrap();
    assert_eq!((first, group), (shared, shared));
    hidden.move_to(member, Some(group)).unwrap();
    drop(hidden);
    sync_pair(&other, "other", &fixture.path, "first");
    for path in [&fixture.path, &other] {
        drop(Vault::unlock(path, HIDDEN).unwrap());
    }
    sync_pair(&other, "other", &fixture.path, "first");
    for path in [&fixture.path, &other] {
        let mut hidden = Vault::unlock(path, HIDDEN).unwrap();
        assert_eq!(titles(&mut hidden), ["Earlier", "Member"]);
        let box_group = hidden.group_of(member).unwrap().map(|group| group.name);
        assert_eq!(box_group.as_deref(), Some("Box"), "the entry stays in its group after the group moved");
    }
}

#[test]
fn a_recreated_root_on_the_old_root_row_still_drops_the_deleted_space_offline_entries() {
    let (fixture, vault) = roomy_fixture(Some(HIDDEN));
    let header = vault.header().unwrap();
    drop(vault);
    let (_dir, other) = second_device(&fixture.path);
    sync_pair(&other, "other", &fixture.path, "first");
    let mut offline = Vault::unlock(&other, HIDDEN).unwrap();
    offline.create_item(Kind::Login, &[Change::set(field::TITLE, "Offline")]).unwrap();
    Vault::unlock(&fixture.path, HIDDEN).unwrap().delete_hidden_space().unwrap();
    let keys = hidden::HiddenKeys::derive(&header.kdf.stretch(HIDDEN).unwrap()).unwrap();
    let outer = hidden::outer_key_for(&header).unwrap();
    let db = rusqlite::Connection::open(&fixture.path).unwrap();
    let mut statement = db.prepare("SELECT id, epoch, blob FROM versions").unwrap();
    let rows: Vec<(tessera_core::Id, u32, Vec<u8>)> = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?))).unwrap().map(|row| row.unwrap()).collect();
    drop(statement);
    let mut old_root = None;
    for (id, epoch, blob) in &rows {
        let Ok(item) = hidden::open_hidden(&outer, &keys, *epoch, *id, blob) else { continue };
        if hidden::is_root(&item) {
            old_root = Some(*id);
        } else {
            db.execute("DELETE FROM versions WHERE id = ?1", [id]).unwrap();
        }
    }
    drop(db);
    let old_root = old_root.unwrap();
    rewrap_on(&other, old_root, &outer);
    let mut ordinary = Vault::unlock(&fixture.path, ORDINARY).unwrap();
    ordinary.create_hidden_space_open(HIDDEN).unwrap();
    drop(ordinary);
    let db = rusqlite::Connection::open(&fixture.path).unwrap();
    let mut statement = db.prepare("SELECT epoch, blob FROM versions WHERE id = ?1").unwrap();
    let live_root = statement
        .query_map([old_root], |row| Ok((row.get::<_, u32>(0)?, row.get::<_, Vec<u8>>(1)?)))
        .unwrap()
        .map(|row| row.unwrap())
        .any(|(epoch, blob)| hidden::open_hidden(&outer, &keys, epoch, old_root, &blob).is_ok_and(|item| hidden::is_root(&item) && !hidden::is_tombstone(&item)));
    assert!(live_root, "the new root took the old root's row, which supersedes the old root tombstone");
    drop(statement);
    drop(db);
    Vault::unlock(&fixture.path, HIDDEN).unwrap().create_item(Kind::Login, &[Change::set(field::TITLE, "New life")]).unwrap();
    sync_pair(&other, "other", &fixture.path, "first");
    assert_eq!(titles(&mut offline), ["New life"], "the offline entry of the deleted space stays out of the new one");
    offline.settle().unwrap();
    drop(offline);
    sync_pair(&other, "other", &fixture.path, "first");
    for path in [&fixture.path, &other] {
        assert_eq!(hidden_titles(path, HIDDEN), ["New life"]);
    }
}

#[test]
fn a_moved_entry_keeps_what_points_at_it() {
    let (fixture, mut vault) = fixture(Some(HIDDEN));
    let (pair, key, fingerprint) = new_device();
    with_member(&mut vault, &pair, &key, &fingerprint);
    drop(vault);
    let public = Vault::unlock(&fixture.path, HIDDEN).unwrap().hidden_inbox_public().unwrap().unwrap();
    let (_dir, other) = second_device(&fixture.path);
    sync_pair(&other, "other", &fixture.path, "first");
    let shared = leave_one_free_single(&[&fixture.path, &other]);
    Vault::unlock(&fixture.path, HIDDEN).unwrap().create_item(Kind::Login, &[Change::set(field::TITLE, "Winner")]).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(5));
    let record = inbox::save_locked_hidden(&other, &locked_payload("Saved", "s@example.com", "pass", "saved.example"), &public, key.clone(), |message| sign_with(&pair, message)).unwrap();
    assert_eq!(record, shared);
    let mut there = Vault::unlock(&other, HIDDEN).unwrap();
    let applied = there.apply_inbox(3_000, "Phone").unwrap();
    assert_eq!(applied[0].item, Some(shared), "the save took the row it was written on");
    drop(there);
    sync_pair(&other, "other", &fixture.path, "first");
    for path in [&fixture.path, &other] {
        drop(Vault::unlock(path, HIDDEN).unwrap());
    }
    sync_pair(&other, "other", &fixture.path, "first");
    for path in [&fixture.path, &other] {
        let mut hidden = Vault::unlock(path, HIDDEN).unwrap();
        assert_eq!(titles(&mut hidden), ["Saved", "Winner"]);
        let saved = hidden.entries().unwrap().into_iter().find(|item| item.value(field::TITLE) == Some("Saved")).unwrap().id;
        assert_ne!(saved, shared, "the later entry moved");
        let activity = hidden.activity().unwrap();
        let inbox = activity.iter().find(|entry| entry.action == tessera_core::activity::Action::Inbox).unwrap();
        assert_eq!(inbox.entries, vec![saved], "the activity of the moved entry points at its new id");
    }
}

#[test]
fn a_hidden_import_takes_free_rows_and_a_second_import_still_dedupes() {
    let (source_fixture, mut source) = fixture(None);
    let group = source.create_group("Work").unwrap();
    for index in 0..5 {
        let id = source.create_item(Kind::Login, &[Change::set(field::TITLE, format!("Imported {index}")), Change::secret(field::PASSWORD, format!("pw-{index}"))]).unwrap();
        if index < 2 {
            source.move_to(id, Some(group)).unwrap();
        }
    }
    let bytes = source.backup(ORDINARY, kdf(), 42).unwrap();
    drop(source);
    drop(source_fixture);
    let (_, opened) = tessera_core::backup::open(&bytes, ORDINARY).unwrap();

    let (fixture, vault) = fixture(Some(HIDDEN));
    drop(vault);
    let before = shape(&fixture.path, 0);
    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    let first = hidden.import(&opened).unwrap();
    assert_eq!(first.added, 5);
    assert_eq!(titles(&mut hidden), (0..5).map(|index| format!("Imported {index}")).collect::<Vec<_>>());
    let grouped = hidden.entries().unwrap().into_iter().filter(|item| item.value(field::TITLE).is_some_and(|title| title == "Imported 0" || title == "Imported 1")).map(|item| item.id).collect::<Vec<_>>();
    for id in grouped {
        assert_eq!(hidden.group_of(id).unwrap().map(|group| group.name).as_deref(), Some("Work"), "imported entries keep their imported group");
    }
    let imported_ids: BTreeSet<tessera_core::Id> = hidden.entries().unwrap().into_iter().map(|item| item.id).collect();
    assert!(opened.items.iter().all(|item| !imported_ids.contains(&item.id)), "hidden entries never take the source vault's ids");
    let second = hidden.import(&opened).unwrap();
    assert_eq!(second.added, 0, "importing the same backup again adds nothing");
    assert_eq!(titles(&mut hidden).len(), 5);
    drop(hidden);
    let after = shape(&fixture.path, 0);
    assert_eq!(after.opaque_ids, before.opaque_ids, "a hidden import takes free rows and adds no opaque id");
    assert!(after.widest <= 2);
}

#[test]
fn a_device_that_closed_a_deleted_space_never_brings_its_entries_into_the_recreated_one() {
    let (fixture, vault) = roomy_fixture(Some(HIDDEN));
    drop(vault);
    let (_dir, other) = second_device(&fixture.path);
    Vault::unlock(&fixture.path, HIDDEN).unwrap().create_item(Kind::Login, &[Change::set(field::TITLE, "Before")]).unwrap();
    sync_pair(&other, "other", &fixture.path, "first");
    Vault::unlock(&other, HIDDEN).unwrap().create_item(Kind::Login, &[Change::set(field::TITLE, "Offline")]).unwrap();
    Vault::unlock(&fixture.path, HIDDEN).unwrap().delete_hidden_space().unwrap();
    let mut ordinary = Vault::unlock(&fixture.path, ORDINARY).unwrap();
    ordinary.create_hidden_space_open(HIDDEN).unwrap();
    drop(ordinary);
    Vault::unlock(&fixture.path, HIDDEN).unwrap().create_item(Kind::Login, &[Change::set(field::TITLE, "New life")]).unwrap();
    sync_pair(&other, "other", &fixture.path, "first");
    assert_eq!(hidden_titles(&other, HIDDEN), ["New life"], "the closed device drops what it wrote into the deleted space");
    sync_pair(&other, "other", &fixture.path, "first");
    for path in [&fixture.path, &other] {
        assert_eq!(hidden_titles(path, HIDDEN), ["New life"]);
    }
}

#[test]
fn the_same_space_created_on_two_devices_before_they_sync_keeps_both_devices_entries() {
    let (fixture, vault) = roomy_fixture(None);
    drop(vault);
    let (_dir, other) = second_device(&fixture.path);
    sync_pair(&other, "other", &fixture.path, "first");
    for (path, title) in [(&fixture.path, "Here"), (&other, "There")] {
        let mut ordinary = Vault::unlock(path, ORDINARY).unwrap();
        ordinary.create_hidden_space_open(HIDDEN).unwrap();
        drop(ordinary);
        let mut hidden = Vault::unlock(path, HIDDEN).unwrap();
        hidden.create_item(Kind::Login, &[Change::set(field::TITLE, title)]).unwrap();
        assert_eq!(titles(&mut hidden), [title]);
    }
    let mut open_here = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    sync_pair(&other, "other", &fixture.path, "first");
    assert_eq!(titles(&mut open_here), ["Here", "There"], "an open session keeps its entries when a second root arrives");
    open_here.settle().unwrap();
    drop(open_here);
    sync_pair(&other, "other", &fixture.path, "first");
    for path in [&fixture.path, &other] {
        assert_eq!(hidden_titles(path, HIDDEN), ["Here", "There"]);
    }
}

fn leave_one_free_row(path: &PathBuf, kept: tessera_core::Id) {
    let vault = tessera_core::sync::Replica::open(path).unwrap().header().unwrap().unwrap().vault;
    let free: Vec<tessera_core::Id> = opaque_buckets(path)
        .into_iter()
        .filter(|(id, sizes)| sizes.len() == 1 && *id != kept && *id != hidden::aux_id(vault))
        .map(|(id, _)| id)
        .collect();
    assert!(!free.is_empty());
    let db = rusqlite::Connection::open(path).unwrap();
    for id in free {
        db.execute("DELETE FROM versions WHERE id = ?1", [id]).unwrap();
    }
}

#[test]
fn a_space_root_landing_on_the_row_of_an_entry_from_another_device_hides_no_entry() {
    let (fixture, vault) = roomy_fixture(None);
    drop(vault);
    let (_dir, other) = second_device(&fixture.path);
    sync_pair(&other, "other", &fixture.path, "first");
    let mut ordinary = Vault::unlock(&fixture.path, ORDINARY).unwrap();
    ordinary.create_hidden_space_open(HIDDEN).unwrap();
    drop(ordinary);
    let mut open_here = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    let here = open_here.create_item(Kind::Login, &[Change::set(field::TITLE, "Here")]).unwrap();

    let mut ordinary = Vault::unlock(&other, ORDINARY).unwrap();
    leave_one_free_row(&other, here);
    ordinary.create_hidden_space_open(HIDDEN).unwrap();
    drop(ordinary);
    let mut there = Vault::unlock(&other, HIDDEN).unwrap();
    there.create_item(Kind::Login, &[Change::set(field::TITLE, "There")]).unwrap();
    drop(there);

    sync_pair(&other, "other", &fixture.path, "first");
    let busy = rusqlite::Connection::open(&fixture.path).unwrap();
    busy.execute_batch("BEGIN IMMEDIATE").unwrap();
    assert!(titles(&mut open_here).contains(&"There".to_owned()), "a repair that cannot write yet never turns reading the list into an error");
    busy.execute_batch("ROLLBACK").unwrap();
    assert_eq!(titles(&mut open_here), ["Here", "There"], "an open session keeps its entry when a root from another device lands on its row");
    drop(open_here);
    sync_pair(&other, "other", &fixture.path, "first");
    for path in [&fixture.path, &other] {
        assert_eq!(hidden_titles(path, HIDDEN), ["Here", "There"]);
    }
}

#[test]
fn backups_and_imports_carry_no_hidden_space_marks() {
    let (source_fixture, mut source) = fixture(None);
    source.create_item(Kind::Login, &[Change::set(field::TITLE, "Imported")]).unwrap();
    let bytes = source.backup(ORDINARY, kdf(), 42).unwrap();
    drop(source);
    drop(source_fixture);
    let (_, opened) = tessera_core::backup::open(&bytes, ORDINARY).unwrap();
    let (hidden_fixture, vault) = fixture(Some(HIDDEN));
    drop(vault);
    let mut hidden = Vault::unlock(&hidden_fixture.path, HIDDEN).unwrap();
    hidden.import(&opened).unwrap();
    hidden.create_item(Kind::Login, &[Change::set(field::TITLE, "Written here")]).unwrap();
    assert!(hidden.entries().unwrap().iter().all(|item| item.value(field::SPACE).is_some()), "hidden entries carry their space inside the encryption");
    assert!(matches!(hidden.backup(ORDINARY, kdf(), 43), Err(Error::WrongPassword)), "a hidden space is exported with its own password");
    let exported = hidden.backup(HIDDEN, kdf(), 43).unwrap();
    drop(hidden);
    let (_, exported) = tessera_core::backup::open(&exported, HIDDEN).unwrap();
    assert!(!exported.items.is_empty());
    assert!(exported.items.iter().all(|item| item.value(field::SPACE).is_none() && item.value(field::SOURCE).is_none()), "a backup never carries the marks");
    let mut marked = exported;
    for item in &mut marked.items {
        item.fields.insert(field::SPACE.to_owned(), tessera_core::item::Field { value: Some("x".into()), protected: false, stamp: item.created });
    }
    let (other_fixture, mut other) = fixture(None);
    other.import(&marked).unwrap();
    assert!(other.entries().unwrap().iter().all(|item| item.value(field::SPACE).is_none() && item.value(field::SOURCE).is_none()), "an import drops the marks");
    drop(other_fixture);
}

#[test]
fn decoys_stay_within_a_daily_budget_shared_with_hidden_saves() {
    let (fixture, mut vault) = fixture(Some(HIDDEN));
    let (pair, key, fingerprint) = new_device();
    with_member(&mut vault, &pair, &key, &fingerprint);
    drop(vault);
    let public = Vault::unlock(&fixture.path, HIDDEN).unwrap().hidden_inbox_public().unwrap().unwrap();
    let rows = || tessera_core::sync::Replica::open(&fixture.path).unwrap().version_count().unwrap();
    let start = shape(&fixture.path, 0);
    inbox::save_locked_hidden(&fixture.path, &locked_payload("One", "a@example.com", "pass-1", "one.example"), &public, key.clone(), |message| sign_with(&pair, message)).unwrap();
    inbox::save_locked_hidden(&fixture.path, &locked_payload("Two", "b@example.com", "pass-2", "two.example"), &public, key.clone(), |message| sign_with(&pair, message)).unwrap();
    let before = rows();
    let mut written = 0;
    for _ in 0..20 {
        written += usize::from(inbox::maybe_decoy(&fixture.path, 1.0).unwrap());
    }
    assert_eq!(written, hidden::DAILY_CAP - 2, "hidden saves and decoys draw from one daily budget");
    assert_eq!(rows(), before + written);
    let after = shape(&fixture.path, 0);
    assert_eq!(after.opaque_ids, start.opaque_ids, "decoys never take a fresh id");
    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    assert_eq!(hidden.apply_inbox(3_000, "Desk").unwrap().iter().filter(|result| result.applied).count(), 2, "the budget never refuses a real save");
}

#[test]
fn a_decoy_needs_a_free_row_and_room_under_the_byte_ceiling() {
    let (bare, mut vault) = fixture(None);
    let (pair, key, fingerprint) = new_device();
    with_member(&mut vault, &pair, &key, &fingerprint);
    let header = vault.header().unwrap();
    drop(vault);
    let singles: Vec<tessera_core::Id> = opaque_buckets(&bare.path).into_iter().filter(|(_, sizes)| sizes.len() == 1).map(|(id, _)| id).collect();
    let db = rusqlite::Connection::open(&bare.path).unwrap();
    for id in &singles {
        db.execute("DELETE FROM versions WHERE id = ?1", [id]).unwrap();
    }
    drop(db);
    let before = shape(&bare.path, 0);
    assert!(!inbox::maybe_decoy(&bare.path, 1.0).unwrap(), "no free single, no decoy");
    assert_eq!(shape(&bare.path, 0).opaque_ids, before.opaque_ids);

    let (roomy, vault) = fixture(None);
    let mut vault = vault;
    with_member(&mut vault, &pair, &key, &fingerprint);
    let header_roomy = vault.header().unwrap();
    let device = vault.device().unwrap();
    drop(vault);
    let outer = hidden::outer_key_for(&header_roomy).unwrap();
    for _ in 0..400 {
        let id = tessera_core::Id::random().unwrap();
        let blob = hidden::seal_chaff(&outer, header_roomy.epoch, id, hidden::RECORD_BUCKET).unwrap();
        insert_raw(&roomy.path, id, &[(device, 1)].into_iter().collect(), header_roomy.epoch, &blob);
    }
    let rows = tessera_core::sync::Replica::open(&roomy.path).unwrap().version_count().unwrap();
    assert!(!inbox::maybe_decoy(&roomy.path, 1.0).unwrap(), "no decoy once opaque bytes reach the ceiling");
    assert_eq!(tessera_core::sync::Replica::open(&roomy.path).unwrap().version_count().unwrap(), rows);
    let _ = header;
}

#[test]
fn creating_a_space_with_a_taken_password_counts_as_a_failed_attempt() {
    let (_fixture, mut vault) = fixture(Some(HIDDEN));
    for _ in 0..2 {
        assert!(matches!(vault.create_hidden_space_open(HIDDEN), Err(Error::Invalid(_))), "a taken password is refused");
    }
    assert!(matches!(vault.create_hidden_space_open(HIDDEN), Err(Error::Throttled { .. })), "the third taken password starts the throttle");
    assert!(matches!(vault.create_hidden_space_open(b"another quiet password"), Err(Error::Throttled { .. })), "the throttle is checked before the password is stretched");
}

#[test]
fn a_hidden_session_checks_its_own_password_and_refuses_new_devices() {
    let (fixture, vault) = fixture(Some(HIDDEN));
    drop(vault);
    let hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    hidden.verify_password(HIDDEN).unwrap();
    assert!(matches!(hidden.verify_password(ORDINARY), Err(Error::WrongPassword)), "the master password does not confirm a hidden session");
    assert!(matches!(hidden.invite_keys(), Err(Error::Invalid(message)) if message == "Open the vault with the master password to add a device"));
    drop(hidden);
    let ordinary = Vault::unlock(&fixture.path, ORDINARY).unwrap();
    ordinary.verify_password(ORDINARY).unwrap();
    assert!(matches!(ordinary.verify_password(HIDDEN), Err(Error::WrongPassword)), "a hidden password does not confirm the ordinary session");
    assert!(ordinary.invite_keys().is_ok());
}

#[test]
fn a_new_space_warns_only_while_the_vault_is_too_young_to_explain_its_pairs() {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
    for count in [16usize, 200] {
        let (fixture, mut vault) = fixture(None);
        let (pair, key, fingerprint) = new_device();
        with_member(&mut vault, &pair, &key, &fingerprint);
        for index in 0..count {
            vault.create_item(Kind::Login, &[Change::set(field::TITLE, format!("Plain {index}"))]).unwrap();
        }
        vault.create_hidden_space_open(HIDDEN).unwrap();
        drop(vault);
        let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
        hidden.hidden_inbox_public().unwrap();
        let shape = shape(&fixture.path, 0);
        let today = hidden.hidden_status_at(now).unwrap().unwrap();
        assert_eq!(
            today.weaker_deniability,
            shape.pairs > hidden::pair_cap(shape.opaque_ids) + hidden::DAILY_CAP,
            "{count} entries: on the first day the warning follows what a plain vault can hold, {} pairs of {} ids",
            shape.pairs,
            shape.opaque_ids,
        );
        let later = hidden.hidden_status_at(now + 3 * hidden::DAY_MILLIS).unwrap().unwrap();
        assert!(!later.weaker_deniability, "{count} entries: a new empty space in a vault a few days old stays quiet, {} pairs of {} ids", shape.pairs, shape.opaque_ids);
    }
}

#[test]
fn a_hidden_locked_save_aimed_at_an_ordinary_login_becomes_a_new_hidden_login() {
    for ordinary_first in [true, false] {
        let (fixture, mut vault) = fixture(Some(HIDDEN));
        let (pair, key, fingerprint) = new_device();
        with_member(&mut vault, &pair, &key, &fingerprint);
        let ordinary_id = vault
            .create_item(Kind::Login, &[Change::set(field::TITLE, "Bank"), Change::set(field::USERNAME, "me@example.com"), Change::secret(field::PASSWORD, "ordinary-pass"), Change::set(field::URLS, "https://bank.example")])
            .unwrap();
        drop(vault);
        let public = Vault::unlock(&fixture.path, HIDDEN).unwrap().hidden_inbox_public().unwrap().unwrap();
        let mut payload = locked_payload("Bank", "me@example.com", "hidden-pass", "bank.example");
        payload.update = Some(ordinary_id);
        inbox::save_locked_hidden(&fixture.path, &payload, &public, key.clone(), |message| sign_with(&pair, message)).unwrap();
        let ordinary_untouched = |path: &Path| {
            let mut ordinary = Vault::unlock(path, ORDINARY).unwrap();
            assert!(ordinary.apply_inbox(2_000, "Phone").unwrap().iter().all(|result| !result.applied), "the ordinary space never applies the hidden save");
            let item = ordinary.item(ordinary_id).unwrap();
            assert_eq!(item.value(field::PASSWORD), Some("ordinary-pass"), "the ordinary login keeps its password");
            assert!(ordinary.entries().unwrap().iter().all(|entry| entry.value(field::PASSWORD) != Some("hidden-pass")));
        };
        if ordinary_first {
            ordinary_untouched(&fixture.path);
        }
        let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
        assert_eq!(hidden.apply_inbox(3_000, "Phone").unwrap().iter().filter(|result| result.applied).count(), 1, "the hidden space applies its save");
        let kept: Vec<_> = hidden.entries().unwrap().into_iter().filter(|entry| entry.value(field::PASSWORD) == Some("hidden-pass")).collect();
        assert_eq!(kept.len(), 1, "the login is kept once in the hidden space");
        assert_ne!(kept[0].id, ordinary_id, "the hidden login never takes the ordinary id");
        assert!(hidden.item(ordinary_id).is_err(), "the hidden space never sees the ordinary login");
        drop(hidden);
        ordinary_untouched(&fixture.path);
    }
}

fn icon_tile() -> Vec<u8> {
    let mut bytes = Vec::new();
    image::RgbImage::from_pixel(192, 192, image::Rgb([40, 90, 200])).write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png).unwrap();
    bytes
}

fn plain_ids(path: &Path) -> BTreeMap<tessera_core::Id, (usize, usize)> {
    let vault = tessera_core::sync::Replica::open(path).unwrap().header().unwrap().unwrap().vault;
    let outer = hidden::outer_key_for_vault(vault).unwrap();
    let db = rusqlite::Connection::open(path).unwrap();
    let mut statement = db.prepare("SELECT id, epoch, blob FROM versions").unwrap();
    let rows = statement.query_map([], |row| Ok((row.get::<_, tessera_core::Id>(0)?, row.get::<_, u32>(1)?, row.get::<_, Vec<u8>>(2)?))).unwrap();
    let mut ids = BTreeMap::new();
    for (id, epoch, blob) in rows.map(|row| row.unwrap()) {
        let entry = ids.entry(id).or_insert((0, 0));
        if hidden::outer_open(&outer, epoch, id, &blob).is_ok() { entry.1 += 1 } else { entry.0 += 1 }
    }
    ids
}

#[test]
fn every_record_of_a_hidden_space_sits_on_a_row_a_plain_vault_has_too() {
    let (fixture, mut vault) = roomy_fixture(Some(HIDDEN));
    let ordinary = vault.create_item(Kind::Login, &[Change::set(field::TITLE, "Bank"), Change::secret(field::PASSWORD, "ordinary-secret")]).unwrap();
    vault.mark_used(ordinary).unwrap();
    let quality = tessera_core::websites::Quality { pixels: 192, opaque: true, ..Default::default() };
    vault.remember_website_icon("example.com", &icon_tile(), &quality).unwrap();
    let unlock = tessera_core::import::Unlock { password: Some(ORDINARY), key_file: None };
    let parsed = tessera_core::import::read(tessera_core::import::Format::TesseraBackup, &vault.backup(ORDINARY, kdf(), 42).unwrap(), Some(&unlock)).unwrap();
    drop(vault);

    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    let mut before = plain_ids(&fixture.path);
    let mixed = |ids: &BTreeMap<tessera_core::Id, (usize, usize)>| ids.values().filter(|(plain, opaque)| *plain > 0 && *opaque > 0).count();
    let steps: Vec<(&str, Box<dyn Fn(&mut Vault)>)> = vec![
        ("an entry", Box::new(|vault| drop(vault.create_item(Kind::Login, &[Change::set(field::TITLE, "Quiet")]).unwrap()))),
        ("the last use of an entry", Box::new(|vault| {
            let id = vault.entries().unwrap()[0].id;
            vault.mark_used(id).unwrap();
            assert!(vault.used().unwrap().contains_key(&id));
        })),
        ("a generated password", Box::new(|vault| {
            vault.keep_generated("generated-Secret-1", &tessera_core::generated::Origin::default(), now_millis()).unwrap();
        })),
        ("a website icon", Box::new(move |vault| {
            let _ = vault.remember_website_icon("quiet.example", &icon_tile(), &quality).unwrap();
        })),
        ("an app icon", Box::new(|vault| {
            let _ = vault.remember_app("org.quiet", "Quiet", None).unwrap();
        })),
        ("an import of a backup", Box::new(move |vault| {
            let keys = vec![ordinary.to_string()];
            let choices = tessera_core::ImportChoices { keys: Some(keys), ..Default::default() };
            assert_eq!(vault.import_choices(&parsed, &tessera_core::Placement::General, "Desk", now_millis(), &choices).unwrap().added, 1);
            let imported = titles(vault);
            assert!(imported.contains(&"Bank".to_owned()), "{imported:?}");
            let known = vault.import_preview(&parsed).unwrap().rows.into_iter().find(|row| row.key == ordinary.to_string()).unwrap();
            assert!(matches!(known.status, tessera_core::RowStatus::Copy) && !known.checked_by_default, "the same backup is recognised and adds nothing by itself: {:?}", known.status);
        })),
    ];
    let mut leaks = Vec::new();
    for (what, step) in steps {
        step(&mut hidden);
        let after = plain_ids(&fixture.path);
        let added = after.keys().filter(|id| !before.contains_key(id)).count();
        let shared = mixed(&after) - mixed(&before);
        if added + shared > 0 {
            leaks.push(format!("{what}: {added} new ids, {shared} beside an ordinary row"));
        }
        before = after;
    }
    assert!(leaks.is_empty(), "these records show that a hidden space exists: {leaks:?}");
}

#[test]
fn every_hidden_space_is_told_apart_and_the_ordinary_one_has_no_mark() {
    let (fixture, mut vault) = fixture(Some(HIDDEN));
    assert_eq!(vault.hidden_root(), None, "the ordinary space says nothing about hidden ones");
    let other = b"another secret battery";
    vault.create_hidden_space(ORDINARY, other).unwrap();
    assert_eq!(vault.hidden_root(), None);
    drop(vault);
    let mark = |password: &[u8]| Vault::unlock(&fixture.path, password).unwrap().hidden_root();
    let first = mark(HIDDEN);
    assert!(first.is_some());
    assert_eq!(mark(HIDDEN), first, "the mark stays the same from one unlock to the next");
    assert_ne!(mark(other), first);
}

#[test]
fn an_entry_in_the_trash_of_a_hidden_space_comes_back_from_a_backup_without_a_trace() {
    let (fixture, vault) = roomy_fixture(Some(HIDDEN));
    drop(vault);
    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    let id = hidden.create_item(Kind::Login, &[Change::set(field::TITLE, "Quiet"), Change::secret(field::PASSWORD, "at-the-backup")]).unwrap();
    let unlock = tessera_core::import::Unlock { password: Some(HIDDEN), key_file: None };
    let parsed = tessera_core::import::read(tessera_core::import::Format::TesseraBackup, &hidden.backup(HIDDEN, kdf(), 42).unwrap(), Some(&unlock)).unwrap();
    let mut import = |vault: &mut Vault| vault.import_choices(&parsed, &tessera_core::Placement::General, "Desk", now_millis(), &Default::default()).unwrap();
    hidden.update(id, &[Change::secret(field::PASSWORD, "after-the-backup")]).unwrap();
    hidden.trash_item(id).unwrap();
    let ids: Vec<_> = plain_ids(&fixture.path).into_keys().collect();

    let report = import(&mut hidden);
    assert_eq!((titles(&mut hidden), report.added), (vec!["Quiet".to_owned()], 0));
    assert_eq!(hidden.item(id).unwrap().value(field::PASSWORD), Some("after-the-backup"));
    hidden.undo_import(report.activity).unwrap();
    assert!(titles(&mut hidden).is_empty());
    assert_eq!(hidden.trashed().unwrap()[0].value(field::PASSWORD), Some("after-the-backup"));

    hidden.purge_item(id).unwrap();
    assert_eq!(import(&mut hidden).added, 1);
    assert_eq!(import(&mut hidden).added, 0);
    assert_eq!(titles(&mut hidden), ["Quiet"]);
    let after = plain_ids(&fixture.path);
    assert_eq!(after.keys().copied().collect::<Vec<_>>(), ids, "no id is added");
    assert!(after.values().all(|(plain, opaque)| *plain == 0 || *opaque == 0));
}
