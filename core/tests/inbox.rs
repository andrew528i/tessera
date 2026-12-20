use std::path::PathBuf;

use aws_lc_rs::digest;
use aws_lc_rs::encoding::AsDer;
use aws_lc_rs::signature::{KeyPair, ML_DSA_87_SIGNING, PqdsaKeyPair};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use pollster::block_on;
use rusqlite::{Connection, params};
use tempfile::TempDir;
use tessera_core::Action;
use tessera_core::crypto::KdfParams;
use tessera_core::generated::Origin;
use tessera_core::id::Id;
use tessera_core::inbox::{self, LockedLogin};
use tessera_core::item::field;
use tessera_core::members::{self, Claim, DeviceKind};
use tessera_core::protocol::{Blob, Hello, Page, Welcome};
use tessera_core::save::{SaveOutcome, SaveRequest, Target};
use tessera_core::sync::{self, Applied, Remote, Replica, Report};
use tessera_core::{Error, Header, Kind, Result, Vault};
use zeroize::Zeroizing;

const PASSWORD: &[u8] = b"correct horse battery";

fn kdf() -> KdfParams {
    KdfParams::with_cost(KdfParams::MIN_MEMORY_KIB, KdfParams::MIN_ITERATIONS, 1).unwrap()
}

fn keypair() -> (PqdsaKeyPair, Vec<u8>) {
    let pair = PqdsaKeyPair::generate(&ML_DSA_87_SIGNING).unwrap();
    let public = pair.public_key().as_der().unwrap().as_ref().to_vec();
    (pair, public)
}

fn sign_with(pair: &PqdsaKeyPair, message: &[u8]) -> Result<Vec<u8>> {
    let mut signature = vec![0u8; ML_DSA_87_SIGNING.signature_len()];
    let length = pair.sign(message, &mut signature).map_err(|_| Error::Crypto)?;
    signature.truncate(length);
    Ok(signature)
}

struct Phone {
    _dir: TempDir,
    path: PathBuf,
    name: String,
    pair: PqdsaKeyPair,
    public: Vec<u8>,
    vault: Option<Vault>,
}

impl Phone {
    fn founder() -> Self {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("replica.db");
        let (pair, public) = keypair();
        let name = members::fingerprint(&public);
        let vault = Vault::create(&path, PASSWORD, kdf()).unwrap();
        Self { _dir: dir, path, name, pair, public, vault: Some(vault) }
    }

    fn join(from: &Phone) -> Self {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("replica.db");
        let (pair, public) = keypair();
        let name = members::fingerprint(&public);
        let source = Replica::open(&from.path).unwrap();
        Replica::open(&path).unwrap().join(&source.header().unwrap().unwrap(), &source.statements().unwrap()).unwrap();
        Self { _dir: dir, path, name, pair, public, vault: None }
    }

    fn sign(&self, message: &[u8]) -> Result<Vec<u8>> {
        sign_with(&self.pair, message)
    }

    fn unlock(&mut self, password: &[u8]) -> Result<()> {
        self.vault = Some(Vault::unlock(&self.path, password)?);
        Ok(())
    }

    fn vault(&mut self) -> &mut Vault {
        self.vault.as_mut().expect("the device is unlocked")
    }

    fn payload(title: &str, username: Option<&str>, password: &str, domain: Option<&str>, package: Option<&str>) -> LockedLogin {
        LockedLogin {
            title: title.to_owned(),
            username: username.map(str::to_owned),
            password: password.to_owned(),
            domain: domain.map(str::to_owned),
            package: package.map(str::to_owned),
            origin: None,
            created: 1_000,
            device: Id::default(),
            update: None,
            group: None,
            as_new: false,
            via_app: false,
        }
    }

    fn save_locked(&self, payload: &LockedLogin) -> Id {
        inbox::save_locked(&self.path, payload, self.public.clone(), |message| self.sign(message)).unwrap()
    }

    fn sql(&self) -> Connection {
        Connection::open(&self.path).unwrap()
    }

    fn entries(&mut self) -> Vec<(String, Option<String>, Option<String>)> {
        let mut entries: Vec<(String, Option<String>, Option<String>)> = self
            .vault()
            .entries()
            .unwrap()
            .iter()
            .map(|item| {
                (
                    item.value(field::TITLE).unwrap_or_default().to_owned(),
                    item.value(field::USERNAME).map(str::to_owned),
                    item.value(field::PASSWORD).map(str::to_owned),
                )
            })
            .collect();
        entries.sort();
        entries
    }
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

fn sync(client: &mut Phone, server: &mut Phone) -> Report {
    let mut replica = Replica::open(&client.path).unwrap();
    let mut remote = Direct { server: Replica::open(&server.path).unwrap(), client: client.name.clone() };
    block_on(sync::sync(&mut replica, &server.name, &mut remote)).unwrap()
}

fn inject(phone: &Phone, record: Id, blob: &[u8], device: Id, counter: u64) {
    let db = phone.sql();
    let meta: Option<Vec<u8>> = db.query_row("SELECT value FROM meta WHERE key = 'seq'", [], |row| row.get(0)).ok();
    let meta = meta.map(|bytes| u64::from_be_bytes(bytes.try_into().unwrap())).unwrap_or(0);
    let highest: u64 = db.query_row("SELECT COALESCE(MAX(seq), 0) FROM versions", [], |row| row.get::<_, i64>(0)).unwrap() as u64;
    let seq = meta.max(highest) + 1;
    db.execute("INSERT OR REPLACE INTO meta (key, value) VALUES ('seq', ?1)", params![seq.to_be_bytes().as_slice()]).unwrap();
    let hash = digest::digest(&digest::SHA256, blob).as_ref().to_vec();
    let mut vector = Vec::new();
    vector.extend_from_slice(device.as_bytes());
    vector.extend_from_slice(&counter.to_be_bytes());
    db.execute(
        "INSERT INTO versions (id, hash, vector, epoch, blob, seq, source) VALUES (?1, ?2, ?3, 1, ?4, ?5, NULL)",
        params![record.as_bytes().as_slice(), hash, vector, blob, seq as i64],
    )
    .unwrap();
}

fn setup() -> (Phone, Phone) {
    let mut desk = Phone::founder();
    let phone = Phone::join(&desk);
    let desk_claim = Claim::Add { fingerprint: desk.name.clone(), name: "Desk".into(), kind: DeviceKind::Desktop };
    let phone_claim = Claim::Add { fingerprint: phone.name.clone(), name: "Phone".into(), kind: DeviceKind::Mobile };
    let statements = vec![desk.vault().sign_claim(desk_claim).unwrap(), desk.vault().sign_claim(phone_claim).unwrap()];
    desk.vault().add_statements(&statements).unwrap();
    let mut phone = phone;
    sync(&mut phone, &mut desk);
    (desk, phone)
}

#[test]
fn a_new_vault_creates_an_inbox_key_and_an_old_vault_gets_one_on_unlock() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("replica.db");
    let mut vault = Vault::create(&path, PASSWORD, kdf()).unwrap();
    let first = vault.members().unwrap().inbox.expect("a new vault has an inbox key");
    assert_eq!(first.len(), inbox::PUBLIC_KEY_LEN);
    assert_eq!(vault.inbox_secret(&first).unwrap().unwrap().len(), inbox::SECRET_KEY_LEN);
    let entries = vault.entries().unwrap().len();
    drop(vault);

    let db = Connection::open(&path).unwrap();
    let statements: Vec<(Vec<u8>, Vec<u8>)> = {
        let mut statement = db.prepare("SELECT digest, body FROM statements").unwrap();
        let rows = statement.query_map([], |row| Ok((row.get::<_, Vec<u8>>(0)?, row.get::<_, Vec<u8>>(1)?))).unwrap();
        rows.map(|row| row.unwrap()).collect()
    };
    let mut inbox_rows = 0;
    for (digest, body) in statements {
        let envelope: serde_json::Value = serde_json::from_slice(&body).unwrap();
        let body_bytes = STANDARD.decode(envelope["body"].as_str().unwrap()).unwrap();
        if String::from_utf8_lossy(&body_bytes).contains("\"claim\":\"inbox\"") {
            db.execute("DELETE FROM statements WHERE digest = ?1", params![digest]).unwrap();
            inbox_rows += 1;
        }
    }
    assert_eq!(inbox_rows, 1);
    db.execute("DELETE FROM versions WHERE id = ?1", params![inbox::key_id(&first).unwrap().as_bytes().as_slice()]).unwrap();
    drop(db);

    let replica = Replica::open(&path).unwrap();
    assert!(replica.members().unwrap().inbox.is_none(), "an old vault has no inbox key");
    let payload = Phone::payload("Shop", Some("me@example.com"), "secret", Some("shop.example"), None);
    let (pair, public) = keypair();
    assert!(matches!(inbox::save_locked(&path, &payload, public, |message| sign_with(&pair, message)), Err(Error::Invalid(_))));

    let mut unlocked = Vault::unlock(&path, PASSWORD).unwrap();
    let second = unlocked.members().unwrap().inbox.expect("the first unlock creates an inbox key");
    assert_ne!(second, first);
    assert_eq!(second.len(), inbox::PUBLIC_KEY_LEN);
    assert_eq!(unlocked.inbox_secret(&second).unwrap().unwrap().len(), inbox::SECRET_KEY_LEN);
    assert_eq!(unlocked.entries().unwrap().len(), entries);
    assert_eq!(Vault::unlock(&path, PASSWORD).unwrap().members().unwrap().inbox.as_deref(), Some(second.as_slice()), "the key stays");
}

#[test]
fn a_locked_save_syncs_and_is_applied_by_the_first_unlocked_device() {
    let (mut desk, mut phone) = setup();
    let public = desk.vault().members().unwrap().inbox.unwrap();
    let record = phone.save_locked(&Phone::payload("Shop", Some("me@example.com"), "secret-1", Some("shop.example"), None));
    assert!(desk.vault().entries().unwrap().is_empty());
    sync(&mut desk, &mut phone);

    let results = desk.vault().apply_inbox(2_000, "Desk").unwrap();
    assert_eq!(results.len(), 1);
    assert!(results[0].applied, "{:?}", results[0]);
    assert_eq!(results[0].record, record);
    assert_eq!(results[0].item, Some(inbox::item_id(record).unwrap()));
    assert_eq!(desk.entries(), [("Shop".to_owned(), Some("me@example.com".to_owned()), Some("secret-1".to_owned()))]);
    let id = inbox::item_id(record).unwrap();
    let item = desk.vault().item(id).unwrap().clone();
    assert_eq!(item.value(field::URLS), Some("https://shop.example"));
    let activity = desk.vault().activity().unwrap();
    assert_eq!(activity.len(), 1);
    assert_eq!(activity[0].action, Action::Inbox);
    assert_eq!(activity[0].entries, [id]);
    assert_eq!(activity[0].device, "Desk");

    assert!(desk.vault().apply_inbox(2_001, "Desk").unwrap().is_empty(), "an applied record is gone");
    phone.unlock(PASSWORD).unwrap();
    sync(&mut phone, &mut desk);
    assert_eq!(phone.entries(), desk.entries());
    assert!(phone.vault().apply_inbox(2_002, "Phone").unwrap().is_empty(), "the tombstone syncs");
    assert!(desk.vault().members().unwrap().inbox.is_some());
    let _ = public;
}

#[test]
fn two_devices_applying_the_same_record_at_once_keep_one_login() {
    let (mut desk, mut phone) = setup();
    let mut laptop = Phone::join(&desk);
    let laptop_claim = Claim::Add { fingerprint: laptop.name.clone(), name: "Laptop".into(), kind: DeviceKind::Desktop };
    let statement = desk.vault().sign_claim(laptop_claim).unwrap();
    desk.vault().add_statements(&[statement]).unwrap();
    sync(&mut laptop, &mut desk);
    laptop.unlock(PASSWORD).unwrap();
    let record = phone.save_locked(&Phone::payload("Shop", Some("me@example.com"), "secret-1", Some("shop.example"), None));
    sync(&mut desk, &mut phone);
    sync(&mut phone, &mut desk);
    sync(&mut laptop, &mut desk);

    let left = desk.vault().apply_inbox(2_000, "Desk").unwrap();
    let right = laptop.vault().apply_inbox(2_000, "Laptop").unwrap();
    assert!(left[0].applied && right[0].applied);
    assert_eq!(left[0].item, right[0].item);
    assert_eq!(desk.vault().entries().unwrap().len(), 1);
    assert_eq!(laptop.vault().entries().unwrap().len(), 1);

    sync(&mut laptop, &mut desk);
    sync(&mut laptop, &mut desk);
    assert_eq!(desk.vault().entries().unwrap().len(), 1);
    assert_eq!(desk.entries(), laptop.entries());
    assert_eq!(desk.vault().entries().unwrap()[0].id, inbox::item_id(record).unwrap());

    let _ = phone.save_locked(&Phone::payload("Shop", Some("me@example.com"), "secret-2", Some("shop.example"), None));
    sync(&mut desk, &mut phone);
    sync(&mut laptop, &mut desk);
    let left = desk.vault().apply_inbox(2_100, "Desk").unwrap();
    let right = laptop.vault().apply_inbox(2_100, "Laptop").unwrap();
    assert!(left[0].applied && right[0].applied);
    assert_eq!(left[0].item, Some(inbox::item_id(record).unwrap()));
    assert_eq!(right[0].item, left[0].item, "both devices update the same entry");
    sync(&mut laptop, &mut desk);
    sync(&mut laptop, &mut desk);
    assert_eq!(desk.vault().entries().unwrap().len(), 1);
    assert_eq!(desk.entries(), [("Shop".to_owned(), Some("me@example.com".to_owned()), Some("secret-2".to_owned()))]);
    assert_eq!(desk.entries(), laptop.entries());
}

#[test]
fn a_password_change_between_saving_and_applying_still_applies() {
    let (mut desk, mut phone) = setup();
    let public = desk.vault().members().unwrap().inbox.unwrap();
    let record = phone.save_locked(&Phone::payload("Shop", Some("me@example.com"), "secret-1", Some("shop.example"), None));
    desk.vault().change_password(b"a new master password", kdf()).unwrap();
    let changed = desk.vault().members().unwrap().inbox.expect("the inbox key survives a password change");
    assert_eq!(changed, public, "the key pair stays the same");
    assert_eq!(desk.vault().inbox_secret(&changed).unwrap().unwrap().len(), inbox::SECRET_KEY_LEN);
    sync(&mut desk, &mut phone);
    sync(&mut phone, &mut desk);
    let results = desk.vault().apply_inbox(2_000, "Desk").unwrap();
    assert_eq!(results.len(), 1);
    assert!(results[0].applied, "{:?}", results[0]);
    assert_eq!(results[0].record, record);
    assert_eq!(desk.entries(), [("Shop".to_owned(), Some("me@example.com".to_owned()), Some("secret-1".to_owned()))]);
}

#[test]
fn forged_unknown_removed_tampered_and_replayed_records_are_rejected() {
    let (mut desk, mut phone) = setup();
    let header = desk.vault().header().unwrap();
    let vault_id = header.vault;
    let public = desk.vault().members().unwrap().inbox.unwrap();
    let record = |byte: u8| Id([byte; 16]);

    let valid = inbox::seal(
        &public,
        vault_id,
        record(1),
        &Phone::payload("Shop", Some("me@example.com"), "secret-1", Some("shop.example"), None),
        phone.public.clone(),
        |message| phone.sign(message),
    )
    .unwrap();
    let mut forged: serde_json::Value = serde_json::from_slice(&valid).unwrap();
    let mut signature = STANDARD.decode(forged["signature"].as_str().unwrap()).unwrap();
    signature[0] ^= 1;
    forged["signature"] = serde_json::Value::String(STANDARD.encode(signature));
    inject(&desk, record(1), &serde_json::to_vec(&forged).unwrap(), record(9), 1);

    let (attacker, attacker_public) = keypair();
    let unknown = inbox::seal(
        &public,
        vault_id,
        record(2),
        &Phone::payload("Bank", Some("me@example.com"), "secret-2", Some("bank.example"), None),
        attacker_public.clone(),
        |message| sign_with(&attacker, message),
    )
    .unwrap();
    inject(&desk, record(2), &unknown, record(9), 2);

    let removed_record = phone.save_locked(&Phone::payload("Mail", Some("me@example.com"), "secret-3", Some("mail.example"), None));
    sync(&mut desk, &mut phone);
    let removal = desk.vault().sign_claim(Claim::Remove { fingerprint: phone.name.clone() }).unwrap();
    desk.vault().add_statements(&[removal]).unwrap();
    assert!(!desk.vault().members().unwrap().contains(&phone.name));

    let mut tampered: serde_json::Value = serde_json::from_slice(&unknown).unwrap();
    let mut sealed = STANDARD.decode(tampered["sealed"].as_str().unwrap()).unwrap();
    let last = sealed.len() - 1;
    sealed[last] ^= 1;
    tampered["sealed"] = serde_json::Value::String(STANDARD.encode(sealed));
    tampered["id"] = serde_json::Value::String(record(3).to_string());
    let tampered = serde_json::to_vec(&tampered).unwrap();
    inject(&desk, record(3), &tampered, record(9), 3);

    let results = desk.vault().apply_inbox(2_000, "Desk").unwrap();
    let reason = |record: Id| results.iter().find(|result| result.record == record).map(|result| result.reason.clone()).unwrap_or_default();
    let applied = |record: Id| results.iter().find(|result| result.record == record).map(|result| result.applied).unwrap_or(false);
    assert!(!applied(record(1)), "a forged signature is refused");
    assert!(reason(record(1)).contains("signature"), "{}", reason(record(1)));
    assert!(!applied(record(2)) && reason(record(2)).contains("signer"), "{}", reason(record(2)));
    assert!(!applied(removed_record) && reason(removed_record).contains("signer"), "a removed device is refused: {}", reason(removed_record));
    assert!(!applied(record(3)), "tampered ciphertext is refused: {}", reason(record(3)));
    assert!(desk.vault().entries().unwrap().is_empty());

    let applied_record = record(4);
    let good = inbox::seal(
        &public,
        vault_id,
        applied_record,
        &Phone::payload("Shop", Some("me@example.com"), "secret-4", Some("shop.example"), None),
        desk.public.clone(),
        |message| sign_with(&desk.pair, message),
    )
    .unwrap();
    let desk_claim = Claim::Add { fingerprint: desk.name.clone(), name: "Desk".into(), kind: DeviceKind::Desktop };
    let statement = desk.vault().sign_claim(desk_claim).unwrap();
    desk.vault().add_statements(&[statement]).unwrap();
    inject(&desk, applied_record, &good, record(9), 4);
    let results = desk.vault().apply_inbox(2_001, "Desk").unwrap();
    assert!(results.iter().any(|result| result.record == applied_record && result.applied), "{results:?}");
    assert_eq!(desk.vault().entries().unwrap().len(), 1);

    let replay = inbox::seal(
        &public,
        vault_id,
        applied_record,
        &Phone::payload("Shop", Some("me@example.com"), "another-secret", Some("shop.example"), None),
        desk.public.clone(),
        |message| sign_with(&desk.pair, message),
    )
    .unwrap();
    inject(&desk, applied_record, &replay, record(9), 99);
    let results = desk.vault().apply_inbox(2_002, "Desk").unwrap();
    assert_eq!(results.len(), 1);
    assert!(!results[0].applied);
    assert!(results[0].reason.contains("replay"), "{}", results[0].reason);
    assert_eq!(desk.vault().entries().unwrap().len(), 1);
    assert_eq!(desk.vault().entries().unwrap()[0].value(field::PASSWORD), Some("secret-4"));
}

#[test]
fn a_swapped_inbox_key_never_lets_a_relay_inject_or_read() {
    let (mut desk, phone) = setup();
    let header = desk.vault().header().unwrap();
    let vault_id = header.vault;
    let public = desk.vault().members().unwrap().inbox.unwrap();
    let attacker = inbox::generate().unwrap();
    let attacker_public = attacker.public.clone();

    let foreign = inbox::seal(
        &attacker_public,
        vault_id,
        Id([5; 16]),
        &Phone::payload("Evil", Some("me@example.com"), "secret", Some("evil.example"), None),
        phone.public.clone(),
        |message| phone.sign(message),
    )
    .unwrap();
    inject(&desk, Id([5; 16]), &foreign, Id([9; 16]), 1);
    let results = desk.vault().apply_inbox(2_000, "Desk").unwrap();
    assert_eq!(results.len(), 1);
    assert!(!results[0].applied);
    assert!(desk.vault().entries().unwrap().is_empty());

    let db = desk.sql();
    let body: Vec<u8> = db
        .query_row("SELECT body FROM statements", [], |row| row.get(0))
        .map_err(|_| rusqlite::Error::QueryReturnedNoRows)
        .unwrap_or_default();
    let _ = body;
    let mut statement = db.prepare("SELECT digest, body FROM statements").unwrap();
    let rows: Vec<(Vec<u8>, Vec<u8>)> = statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .map(|row| row.unwrap())
        .collect();
    let mut swapped = 0;
    for (digest, body) in rows {
        let mut envelope: serde_json::Value = serde_json::from_slice(&body).unwrap();
        let mut inner: serde_json::Value = serde_json::from_slice(&STANDARD.decode(envelope["body"].as_str().unwrap()).unwrap()).unwrap();
        if inner["claim"] == "inbox" {
            let mut key = STANDARD.decode(inner["key"].as_str().unwrap()).unwrap();
            key[..attacker_public.len()].copy_from_slice(&attacker_public);
            inner["key"] = serde_json::Value::String(STANDARD.encode(key));
            envelope["body"] = serde_json::Value::String(STANDARD.encode(serde_json::to_vec(&inner).unwrap()));
            db.execute("UPDATE statements SET body = ?2 WHERE digest = ?1", params![digest, serde_json::to_vec(&envelope).unwrap()]).unwrap();
            swapped += 1;
        }
    }
    assert_eq!(swapped, 1);
    drop(statement);
    drop(db);
    assert!(desk.vault().members().unwrap().inbox.is_none(), "a swapped key is not signed by the vault");
    assert_ne!(public, attacker_public);
}

#[test]
fn an_applied_record_can_be_undone_like_an_import() {
    let (mut desk, mut phone) = setup();
    desk.vault().create_item(Kind::Login, &[tessera_core::Change::set(field::TITLE, "Shop"), tessera_core::Change::set(field::USERNAME, "me@example.com"), tessera_core::Change::secret(field::PASSWORD, "old-secret")]).unwrap();
    let existing = desk.vault().entries().unwrap()[0].id;
    let record = phone.save_locked(&Phone::payload("Shop", Some("me@example.com"), "new-secret", Some("shop.example"), None));
    sync(&mut desk, &mut phone);
    let results = desk.vault().apply_inbox(2_000, "Desk").unwrap();
    assert!(results[0].applied, "{:?}", results);
    assert_eq!(results[0].item, Some(existing), "the login of the target is updated, not duplicated");
    assert_eq!(desk.vault().entries().unwrap().len(), 1);
    assert_eq!(desk.vault().entries().unwrap()[0].value(field::PASSWORD), Some("new-secret"));
    let activity = desk.vault().activity().unwrap();
    assert_eq!(activity[0].action, Action::Inbox);
    let preview = desk.vault().undo_preview(activity[0].id).unwrap();
    assert_eq!((preview.entries, preview.restored), (0, 1));
    assert_eq!(desk.vault().undo_import(activity[0].id).unwrap(), 0);
    assert_eq!(desk.vault().entries().unwrap()[0].value(field::PASSWORD), Some("old-secret"));
    let _ = record;

    let created = phone.save_locked(&Phone::payload("New site", Some("new@example.com"), "fresh-secret", Some("new.example"), None));
    sync(&mut desk, &mut phone);
    let results = desk.vault().apply_inbox(2_001, "Desk").unwrap();
    assert!(results[0].applied, "{:?}", results);
    let made = inbox::item_id(created).unwrap();
    assert_eq!(results[0].item, Some(made));
    let activity = desk.vault().activity().unwrap();
    let inbox_activity = activity.iter().find(|activity| activity.entries.contains(&made)).unwrap();
    let preview = desk.vault().undo_preview(inbox_activity.id).unwrap();
    assert_eq!(preview.entries, 1);
    assert_eq!(desk.vault().undo_import(inbox_activity.id).unwrap(), 1);
    assert!(desk.vault().item(made).unwrap().trashed_at().is_some(), "the applied entry moves to the trash");
    assert_eq!(desk.vault().trashed().unwrap().len(), 1);
}

#[test]
fn the_generated_password_origin_travels_and_the_history_entry_is_forgotten() {
    let (mut desk, mut phone) = setup();
    let origin = Origin { place: Some("Firefox".into()), domain: Some("shop.example".into()), package: None, username: None };
    desk.vault().keep_generated("fresh-secret", &origin, 1_000).unwrap();
    assert_eq!(desk.vault().generated(2_000).unwrap().len(), 1);
    let mut payload = Phone::payload("Shop", Some("me@example.com"), "fresh-secret", Some("shop.example"), None);
    payload.origin = Some(origin);
    let record = phone.save_locked(&payload);
    sync(&mut desk, &mut phone);
    let results = desk.vault().apply_inbox(2_000, "Desk").unwrap();
    assert!(results[0].applied, "{:?}", results);
    assert!(desk.vault().generated(2_000).unwrap().is_empty());
    assert_eq!(results[0].record, record);
    let item_id = inbox::item_id(record).unwrap();
    assert_eq!(desk.vault().item(item_id).unwrap().value(field::PASSWORD), Some("fresh-secret"));
}

#[test]
fn saving_a_login_through_the_core_follows_the_autofill_rules() {
    let directory = tempfile::tempdir().unwrap();
    let mut vault = Vault::create(&directory.path().join("replica.db"), PASSWORD, kdf()).unwrap();
    let request = |target: Target, title: &str, username: Option<&str>, password: &str| SaveRequest {
        target,
        title: title.to_owned(),
        username: username.map(str::to_owned),
        password: Zeroizing::new(password.to_owned()),
        current: None,
        signup: false,
        changing: false,
        picked: None,
        as_new: false,
        group: None,
        update: None,
        id: None,
    };
    let target = Target { domain: Some("shop.example".into()), package: None, via_app: false, ..Target::default() };
    let existing = vault
        .create_item(Kind::Login, &[tessera_core::Change::set(field::TITLE, "Shop"), tessera_core::Change::set(field::USERNAME, "me@example.com"), tessera_core::Change::secret(field::PASSWORD, "old-secret"), tessera_core::Change::set(field::URLS, "https://shop.example")])
        .unwrap();
    let outcome = vault.save_login(&request(target.clone(), "Shop", Some("ME@example.com"), "new-secret")).unwrap();
    assert!(matches!(outcome, SaveOutcome::UpdatedPassword { id, .. } if id == existing));
    assert_eq!(vault.item(existing).unwrap().value(field::PASSWORD), Some("new-secret"));

    let other = Target { domain: Some("mail.example".into()), package: None, via_app: false, ..Target::default() };
    let outcome = vault.save_login(&request(other, "Shop", Some("me@example.com"), "mail-secret")).unwrap();
    let other_id = match &outcome {
        SaveOutcome::Created { title, id } => {
            assert_eq!(title, "Shop (mail.example)");
            *id
        }
        other => panic!("expected a separate entry, got {other:?}"),
    };
    assert_eq!(vault.entries().unwrap().len(), 2);

    let mut as_new = request(target.clone(), "Shop", Some("me@example.com"), "another-secret");
    as_new.as_new = true;
    let outcome = vault.save_login(&as_new).unwrap();
    match outcome {
        SaveOutcome::Created { title, .. } => assert_eq!(title, "Shop (shop.example)"),
        other => panic!("expected a separate entry, got {other:?}"),
    }
    let again = vault.save_login(&as_new).unwrap();
    match again {
        SaveOutcome::Created { title, .. } => assert_eq!(title, "Shop (shop.example) (shop.example)"),
        other => panic!("expected a separate entry, got {other:?}"),
    }

    let work = vault.create_group("Work").unwrap();
    let mut grouped = request(Target { domain: Some("chat.example".into()), package: None, via_app: false, ..Target::default() }, "Chat", Some("me@example.com"), "chat-secret");
    grouped.group = Some(work);
    let created = vault.save_login(&grouped).unwrap();
    let created_id = created.id();
    assert!(matches!(created, SaveOutcome::Created { .. }));
    assert_eq!(vault.group_of(created_id).unwrap().map(|group| group.name), Some("Work".to_owned()));

    let mut picked = request(target.clone(), "Wrong", Some("other@example.com"), "picked-secret");
    picked.update = Some(other_id);
    let updated = vault.save_login(&picked).unwrap();
    assert!(matches!(updated, SaveOutcome::UpdatedPassword { id, .. } if id == other_id));
    assert_eq!(vault.item(other_id).unwrap().value(field::PASSWORD), Some("picked-secret"));
    assert_eq!(vault.item(other_id).unwrap().value(field::USERNAME), Some("me@example.com"));
    assert_eq!(vault.group_of(other_id).unwrap(), None);
}
