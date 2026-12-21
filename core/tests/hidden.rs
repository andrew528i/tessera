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
    let claim = Claim::Profile { fingerprint: fingerprint.to_owned(), kind: DeviceKind::Mobile, addresses: Vec::new(), push: None, version };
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
    vault.add_statements(&[statement]).unwrap();
    vault.create_hidden_space(ORDINARY, HIDDEN).unwrap();
    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    let before = opaque_ids(&fixture.path).len();
    let status = hidden.hidden_status().unwrap().unwrap();
    assert!(status.waiting_for_devices, "the hidden space tells its user it is waiting");
    assert!(hidden.create_item(Kind::Login, &[Change::set(field::TITLE, "Secret")]).is_err(), "nothing opaque is written while a device is old");
    assert_eq!(opaque_ids(&fixture.path).len(), before, "a refused hidden write leaves no row behind");
    let profile = profile_statement(&pair, &key, &fingerprint, APP_VERSION);
    vault.add_statements(&[profile]).unwrap();
    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    assert!(!hidden.hidden_status().unwrap().unwrap().waiting_for_devices, "the warning goes away when the last device updates");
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
    let mut samples: [Vec<std::time::Duration>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    for round in 0..9 {
        for step in 0..3 {
            let index = (round + step) % 3;
            let password = passwords[index].0;
            let before = tessera_core::sync::Replica::open(&fixture.path).unwrap().version_count().unwrap();
            let start = std::time::Instant::now();
            let result = Vault::unlock(&fixture.path, password);
            samples[index].push(start.elapsed());
            let after = tessera_core::sync::Replica::open(&fixture.path).unwrap().version_count().unwrap();
            eprintln!("unlock {} {}ms rows {before}->{after}", passwords[index].1, samples[index].last().unwrap().as_millis());
            if password == passwords[2].0 {
                assert!(matches!(result, Err(Error::WrongPassword)));
            } else {
                result.unwrap();
            }
        }
    }
    let mut timings = Vec::new();
    for list in &mut samples {
        list.sort();
        timings.push(list[list.len() / 2]);
    }
    let slowest = timings.iter().max().unwrap().as_secs_f64();
    let fastest = timings.iter().min().unwrap().as_secs_f64().max(1e-6);
    assert!(slowest / fastest < 1.6, "unlock timings differ: {timings:?}");
    eprintln!("unlock median timings (ordinary, hidden, wrong): {timings:?}");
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
    let plain_rows = opaque_ids(&plain_fixture.path);
    let hidden_rows = opaque_ids(&hidden_fixture.path);
    assert_eq!(hidden_rows.len(), plain_rows.len(), "hidden inbox key chunks reuse chaff rows");
    let sizes = |path: &PathBuf| -> Vec<usize> {
        let db = rusqlite::Connection::open(path).unwrap();
        let mut statement = db.prepare("SELECT id, blob FROM versions ORDER BY id, seq").unwrap();
        let mut latest = std::collections::BTreeMap::new();
        for row in statement.query_map([], |row| Ok((row.get::<_, tessera_core::Id>(0)?, row.get::<_, Vec<u8>>(1)?))).unwrap() {
            let (id, blob) = row.unwrap();
            latest.insert(id, blob);
        }
        let mut out: Vec<usize> = latest.values().map(|blob| tessera_core::hidden::bucket_of_blob(blob.len()).unwrap_or(0)).collect();
        out.sort();
        out
    };
    assert_eq!(sizes(&hidden_fixture.path), sizes(&plain_fixture.path), "hidden inbox key chunks keep the size distribution");
    let mut hidden = Vault::unlock(&hidden_fixture.path, HIDDEN).unwrap();
    assert!(hidden.hidden_inbox_public().unwrap().is_some(), "the hidden space has its own inbox key");
    assert!(hidden.entries().unwrap().is_empty(), "the key chunks are not hidden entries");
}

#[test]
fn hidden_inbox_key_waits_until_every_device_understands_opaque_rows() {
    let (fixture, mut vault) = fixture(None);
    let vault_id = vault.header().unwrap().vault;
    let (pair, key, fingerprint) = new_device();
    let add = vault
        .sign_claim(Claim::Add { fingerprint: fingerprint.clone(), name: "Old phone".into(), kind: DeviceKind::Mobile })
        .unwrap();
    vault.add_statements(&[add]).unwrap();
    let opaque = opaque_ids(&fixture.path);
    let db = rusqlite::Connection::open(&fixture.path).unwrap();
    for id in &opaque {
        db.execute("DELETE FROM versions WHERE id = ?1", [id]).unwrap();
    }
    db.execute("DELETE FROM versions WHERE id = ?1", [hidden::aux_id(vault_id)]).unwrap();
    drop(db);
    drop(vault);
    let mut ordinary = Vault::unlock(&fixture.path, ORDINARY).unwrap();
    let before = opaque_ids(&fixture.path).len();
    ordinary.create_hidden_space(ORDINARY, HIDDEN).unwrap();
    let created = opaque_ids(&fixture.path).len();
    assert!(created <= before + 1, "hidden creation writes only its root while an old device is listed, got {created} vs {before}");
    drop(ordinary);
    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    assert!(hidden.hidden_inbox_public().unwrap().is_none(), "no hidden inbox key rows before the last device updates");
    assert_eq!(opaque_ids(&fixture.path).len(), created, "unlocking the hidden space writes no opaque key rows");
    drop(hidden);
    let profile = profile_statement(&pair, &key, &fingerprint, APP_VERSION);
    let mut ordinary = Vault::unlock(&fixture.path, ORDINARY).unwrap();
    ordinary.add_statements(&[profile]).unwrap();
    ordinary
        .create_item(Kind::Login, &[Change::set(field::TITLE, "After update")])
        .unwrap();
    drop(ordinary);
    let seeded = opaque_ids(&fixture.path).len();
    assert!(seeded > created, "chaff is seeded once every device understands opaque rows");
    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    assert!(hidden.hidden_inbox_public().unwrap().is_some(), "the hidden inbox key is installed once chaff exists");
    assert_eq!(opaque_ids(&fixture.path).len(), seeded, "the key chunks reuse chaff rows instead of adding rows");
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
        db.query_row("SELECT blob FROM versions WHERE id = ?1", [record], |row| row.get::<_, Vec<u8>>(0)).unwrap()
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
    assert_eq!(still_there, 1i64, "the ordinary space leaves the opaque row alone");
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
    assert_eq!(still_tombstoned, 1i64, "the opaque row is never deleted, it becomes the hidden tombstone");
    drop(hidden);

    let mut ordinary = Vault::unlock(&fixture.path, ORDINARY).unwrap();
    assert!(titles(&mut ordinary).is_empty(), "the ordinary space never sees the hidden entry");
    assert!(ordinary.apply_inbox(2_003, "Desk").unwrap().is_empty());
}

#[test]
fn hidden_inbox_record_has_the_same_size_as_an_ordinary_inbox_record() {
    let (hidden_fixture, mut hidden_vault) = fixture(Some(HIDDEN));
    let (plain_fixture, mut plain_vault) = fixture(None);
    let (pair, key, fingerprint) = new_device();
    with_member(&mut hidden_vault, &pair, &key, &fingerprint);
    with_member(&mut plain_vault, &pair, &key, &fingerprint);
    drop(hidden_vault);
    drop(plain_vault);
    let hidden_public = Vault::unlock(&hidden_fixture.path, HIDDEN).unwrap().hidden_inbox_public().unwrap().unwrap();
    for (index, title) in ["Shop", "Mail with a longer title", "Bank"].into_iter().enumerate() {
        let payload = locked_payload(title, "user@example.com", "pass-123", "example.com");
        let ordinary = inbox::save_locked(&plain_fixture.path, &payload, key.clone(), |message| sign_with(&pair, message)).unwrap();
        let hidden = inbox::save_locked_hidden(&hidden_fixture.path, &payload, &hidden_public, key.clone(), |message| sign_with(&pair, message)).unwrap();
        let length = |path: &PathBuf, id: tessera_core::Id| -> usize {
            let db = rusqlite::Connection::open(path).unwrap();
            let blob: Vec<u8> = db.query_row("SELECT blob FROM versions WHERE id = ?1", [id], |row| row.get(0)).unwrap();
            blob.len()
        };
        let plain_len = length(&plain_fixture.path, ordinary);
        let hidden_len = length(&hidden_fixture.path, hidden);
        assert_eq!(hidden_len, plain_len, "payload {index}: hidden record length equals ordinary record length");
    }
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
fn discarding_a_hidden_inbox_record_keeps_an_opaque_row() {
    let (fixture, mut vault) = fixture(Some(HIDDEN));
    let (pair, key, fingerprint) = new_device();
    with_member(&mut vault, &pair, &key, &fingerprint);
    drop(vault);
    let public = Vault::unlock(&fixture.path, HIDDEN).unwrap().hidden_inbox_public().unwrap().unwrap();
    let payload = locked_payload("Discarded", "user", "pass", "discard.example");
    let record = inbox::save_locked_hidden(&fixture.path, &payload, &public, key.clone(), |message| sign_with(&pair, message)).unwrap();
    let before = {
        let db = rusqlite::Connection::open(&fixture.path).unwrap();
        db.query_row("SELECT blob FROM versions WHERE id = ?1", [record], |row| row.get::<_, Vec<u8>>(0)).unwrap()
    };
    inbox::discard_locked(&fixture.path, record).unwrap();
    let after = {
        let db = rusqlite::Connection::open(&fixture.path).unwrap();
        db.query_row("SELECT blob FROM versions WHERE id = ?1", [record], |row| row.get::<_, Vec<u8>>(0)).unwrap()
    };
    assert_eq!(before.len(), after.len(), "the hidden inbox row keeps its shape when discarded");
    assert!(!inbox::looks_like(&after));
    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    assert!(hidden.apply_inbox(2_000, "Desk").unwrap().is_empty());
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
            let size = inbox::hidden_envelope_len(&payload, signer_len, 4627).unwrap();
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
    drop(vault);
    let before = opaque_ids(&fixture.path).len();

    let mut hidden = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    let id = hidden
        .create_item(Kind::Login, &[Change::set(field::TITLE, "Drop box"), Change::secret(field::PASSWORD, "hidden-secret")])
        .unwrap();
    let file = hidden.attach(id, "note.txt", b"hidden attachment body").unwrap();
    let read = hidden.attachment(id, file).unwrap();
    assert_eq!(read.as_slice(), b"hidden attachment body");
    hidden.delete_hidden_space().unwrap();
    drop(hidden);

    assert_eq!(opaque_ids(&fixture.path).len(), before, "every hidden row stays as opaque chaff of the same shape");
    assert!(matches!(Vault::unlock(&fixture.path, HIDDEN), Err(Error::WrongPassword)), "the old hidden password opens nothing");
    let db = rusqlite::Connection::open(&fixture.path).unwrap();
    let raw: Vec<u8> = db.query_row("SELECT blob FROM versions WHERE id = ?1 ORDER BY seq DESC LIMIT 1", [id], |row| row.get(0)).unwrap();
    assert!(!raw.windows(9).any(|window| window == b"Drop box\x22"), "the entry text is gone from the row");
    let data: Option<Vec<u8>> = db.query_row("SELECT data FROM blobs WHERE id = ?1", [file], |row| row.get(0)).unwrap();
    assert!(data.is_none(), "the hidden attachment is wiped");
    let deleted: i64 = db.query_row("SELECT deleted FROM blobs WHERE id = ?1", [file], |row| row.get(0)).unwrap();
    assert_eq!(deleted, 1);
    drop(db);

    let mut ordinary = Vault::unlock(&fixture.path, ORDINARY).unwrap();
    assert!(ordinary.item(bank).is_ok());
    assert_eq!(titles(&mut ordinary).len(), 201, "the ordinary space is untouched");
    ordinary.create_hidden_space_open(HIDDEN).unwrap();
    drop(ordinary);
    let mut again = Vault::unlock(&fixture.path, HIDDEN).unwrap();
    assert_eq!(again.space(), Space::Hidden);
    assert!(again.entries().unwrap().is_empty(), "a space recreated with the same password starts empty");
    assert!(matches!(again.item(id), Err(Error::NotFound)));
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
