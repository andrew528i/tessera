use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use pollster::block_on;
use proptest::prelude::*;
use proptest::strategy::{BoxedStrategy, Union};
use proptest::test_runner::{Config as RunnerConfig, RngSeed, TestCaseError, TestError};
use proptest_state_machine::{ReferenceStateMachine, StateMachineTest};
use tempfile::TempDir;
use tessera_core::crypto::KdfParams;
use tessera_core::id::Id;
use tessera_core::item::field;
use tessera_core::inbox::{self, LockedLogin};
use tessera_core::members::{self, Claim, DeviceKind, APP_VERSION};
use tessera_core::protocol::{Blob, Hello, Page, Welcome};
use tessera_core::save::{SaveOutcome, SaveRequest, Target};
use tessera_core::sync::{self, Applied, Remote, Replica, Report};
use tessera_core::vault::GroupTarget;
use tessera_core::{Change, Error, Header, Item, Kind, Result, Vault};

const PASSWORD: &[u8] = b"correct horse battery";
const DAY: u64 = 24 * 60 * 60 * 1000;
const BASE_SEED: u64 = 0x5EED_2026_1205;

const VALUES: [&str; 15] = [
    "",
    "Mail",
    "Work",
    "Почта",
    "البنك",
    "🔐 key",
    "long",
    "alice",
    "bob",
    "ALICE",
    "pass-1",
    "pass-2",
    "secret-старый",
    "line one\nline two",
    "a👨‍👩‍👧",
];

fn val(index: u8) -> String {
    let text = VALUES[(index as usize) % VALUES.len()];
    if text == "long" { "x".repeat(400) } else { text.to_owned() }
}

const SITES: [&str; 3] = ["shop.test", "bank.test", "mail.test"];

fn site_url(index: u8) -> String {
    format!("https://{}", SITES[(index as usize) % SITES.len()])
}

fn site_base(url: &str) -> String {
    let url = url.trim().to_lowercase();
    let rest = url.split_once("://").map_or(url.as_str(), |(_, rest)| rest);
    let rest = rest.strip_prefix("www.").unwrap_or(rest);
    rest.split(['/', '?', '#']).next().unwrap_or("").to_owned()
}

const GROUP_NAMES: [&str; 5] = ["Work", "Family", "Travel", "Money", "Работа"];
const TOTP_A: &str = "otpauth://totp/Example:alice?secret=JBSWY3DPEHPK3PXP&algorithm=SHA1&digits=6&period=30&issuer=Example";
const TOTP_B: &str = "otpauth://totp/Other:bob?secret=KRSXG5CTMVRXEZLU&algorithm=SHA256&digits=8&period=60&issuer=Other";

fn totp_text(which: u8) -> &'static str {
    if which.is_multiple_of(2) { TOTP_A } else { TOTP_B }
}

const EDIT_FIELDS: [&str; 9] = [
    field::TITLE,
    field::USERNAME,
    field::PASSWORD,
    field::NOTES,
    field::CARD_HOLDER,
    field::CARD_NUMBER,
    field::CARD_EXPIRY,
    field::SSH_PRIVATE,
    field::SSH_PUBLIC,
];

fn is_secret(name: &str) -> bool {
    matches!(
        name,
        field::PASSWORD | field::TOTP | field::CARD_NUMBER | field::CARD_CVV | field::CARD_PIN | field::SSH_PRIVATE | field::SSH_PASSPHRASE
    )
}

fn kdf() -> KdfParams {
    KdfParams::with_cost(KdfParams::MIN_MEMORY_KIB, KdfParams::MIN_ITERATIONS, 1).unwrap()
}

fn fingerprint(name: &str) -> String {
    format!("{name:-<43}")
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
        Self { _dir: dir, path, name: fingerprint(name), vault: Some(vault) }
    }

    fn join(name: &str, from: &Device) -> Self {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("replica.db");
        let source = Replica::open(&from.path).unwrap();
        Replica::open(&path).unwrap().join(&source.header().unwrap().unwrap(), &source.statements().unwrap()).unwrap();
        Self { _dir: dir, path, name: fingerprint(name), vault: None }
    }

    fn unlock(&mut self) {
        if self.vault.is_none() {
            tessera_core::attempts::succeed(&self.path);
            self.vault = Some(Vault::unlock(&self.path, PASSWORD).unwrap());
        }
    }

    fn lock(&mut self) {
        self.vault = None;
    }

    fn vault(&mut self) -> &mut Vault {
        self.vault.as_mut().expect("the device is unlocked")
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

fn sync(client: &mut Device, server: &mut Device) -> Report {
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum MKind {
    Login,
    Wifi,
    Card,
    Note,
    Ssh,
}

impl MKind {
    fn core(self) -> Kind {
        match self {
            Self::Card => Kind::Card,
            Self::Note => Kind::Note,
            Self::Ssh => Kind::Ssh,
            Self::Login | Self::Wifi => Kind::Login,
        }
    }

    fn from_index(index: u8) -> Self {
        match index % 5 {
            0 => Self::Login,
            1 => Self::Card,
            2 => Self::Note,
            3 => Self::Ssh,
            _ => Self::Wifi,
        }
    }

    fn fields(self) -> &'static [&'static str] {
        match self {
            Self::Login => &[field::TITLE, field::USERNAME, field::PASSWORD, field::NOTES],
            Self::Wifi => &[field::TITLE, field::USERNAME, field::PASSWORD, field::NOTES],
            Self::Card => &[field::TITLE, field::CARD_HOLDER, field::CARD_NUMBER, field::CARD_EXPIRY, field::NOTES],
            Self::Note => &[field::TITLE, field::NOTES],
            Self::Ssh => &[field::TITLE, field::SSH_PRIVATE, field::SSH_PUBLIC, field::NOTES],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Val {
    text: String,
    protected: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Slot {
    seq: u64,
    value: Option<Val>,
}

fn slot_order(slot: &Slot) -> (u64, Option<(&str, bool)>) {
    (slot.seq, slot.value.as_ref().map(|value| (value.text.as_str(), value.protected)))
}

fn merge_slot(left: &Slot, right: &Slot) -> Slot {
    if slot_order(right) > slot_order(left) { right.clone() } else { left.clone() }
}

fn merge_option(left: &Slot, right: &Slot) -> Slot {
    match (left.value.is_some(), right.value.is_some()) {
        (true, false) => left.clone(),
        (false, true) => right.clone(),
        _ => merge_slot(left, right),
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct GroupSlot {
    seq: u64,
    value: Option<u16>,
}

impl GroupSlot {
    fn empty() -> Self {
        Self { seq: 0, value: None }
    }
}

fn merge_group(left: &GroupSlot, right: &GroupSlot) -> GroupSlot {
    if (right.seq, right.value) > (left.seq, left.value) { right.clone() } else { left.clone() }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct TrashSlot {
    seq: u64,
    value: Option<u64>,
}

impl TrashSlot {
    fn empty() -> Self {
        Self { seq: 0, value: None }
    }
}

fn merge_trash(left: &TrashSlot, right: &TrashSlot) -> TrashSlot {
    if (right.seq, right.value) > (left.seq, left.value) { right.clone() } else { left.clone() }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct ModelVersion {
    seq: u64,
    content: BTreeMap<String, Val>,
    options: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct EntryModel {
    kind: MKind,
    fields: BTreeMap<String, Slot>,
    options: BTreeMap<String, Slot>,
    group: GroupSlot,
    trashed: TrashSlot,
    history: Vec<ModelVersion>,
    purged: bool,
}

impl EntryModel {
    fn new(kind: MKind) -> Self {
        Self {
            kind,
            fields: BTreeMap::new(),
            options: BTreeMap::new(),
            group: GroupSlot::empty(),
            trashed: TrashSlot::empty(),
            history: Vec::new(),
            purged: false,
        }
    }

    fn options_snapshot(&self) -> BTreeMap<String, String> {
        self.options
            .iter()
            .filter_map(|(name, slot)| slot.value.as_ref().map(|value| (name.clone(), value.text.clone())))
            .collect()
    }

    fn set_option(&mut self, name: &str, value: Option<String>, seq: u64) {
        let value = value.filter(|text| !text.is_empty());
        let next = value.map(|text| Val { text, protected: false });
        match self.options.get(name) {
            Some(current) if current.seq >= seq => {}
            Some(current) if current.value == next => {}
            None if next.is_none() => {}
            _ => {
                self.options.insert(name.to_owned(), Slot { seq, value: next });
            }
        }
    }

    fn content(&self) -> BTreeMap<String, Val> {
        self.fields
            .iter()
            .filter_map(|(name, slot)| slot.value.as_ref().map(|value| (name.clone(), value.clone())))
            .collect()
    }

    fn value(&self, name: &str) -> Option<&str> {
        self.fields.get(name).and_then(|slot| slot.value.as_ref()).map(|value| value.text.as_str())
    }

    fn set_field(&mut self, name: &str, value: Option<String>, protected: bool, seq: u64) {
        let value = value.filter(|text| !text.is_empty());
        let protected = protected && value.is_some();
        let next = value.map(|text| Val { text, protected });
        match self.fields.get(name) {
            Some(current) if current.seq >= seq => {}
            Some(current) if current.value == next => {}
            None if next.is_none() => {}
            _ => {
                self.fields.insert(name.to_owned(), Slot { seq, value: next });
            }
        }
    }

    fn unchanged_since(&self, version: &ModelVersion) -> bool {
        let core = |content: &BTreeMap<String, Val>| -> BTreeMap<String, tessera_core::item::Value> {
            content.iter().map(|(name, value)| (name.clone(), tessera_core::item::Value { value: value.text.clone(), protected: value.protected })).collect()
        };
        let options = self.options_snapshot();
        tessera_core::item::field_changes(&core(&version.content), Some(&version.options), &core(&self.content()), Some(&options)).is_empty()
    }

    fn remember(&mut self, seq: u64) {
        if self.purged {
            return;
        }
        let content = self.content();
        if content.is_empty() {
            return;
        }
        let options = self.options_snapshot();
        if self.history.iter().any(|version| version.content == content && version.options == options) {
            return;
        }
        self.history.push(ModelVersion { seq, content, options });
        if self.history.len() > 10 {
            let excess = self.history.len() - 10;
            self.history.drain(..excess);
        }
    }

    fn apply(&mut self, changes: &[(String, Option<String>, bool)], seq: u64) {
        for (name, value, protected) in changes {
            if tessera_core::item::option::known(name) {
                let valid = value.as_deref().is_none_or(|text| tessera_core::item::option::valid(name, text));
                if valid {
                    self.set_option(name, value.clone(), seq);
                }
                continue;
            }
            let mut value = value.clone();
            let mut protected = *protected || is_secret(name);
            if name == field::TOTP
                && let Some(text) = value.as_deref().filter(|text| !text.trim().is_empty())
            {
                value = Some(text.trim().to_owned());
                protected = true;
            }
            if name == field::URLS {
                value = value.as_deref().map(canonical_urls).filter(|text| !text.is_empty());
            }
            self.set_field(name, value, protected, seq);
        }
    }

    fn purge(&mut self) {
        self.fields.clear();
        self.options.clear();
        self.history.clear();
        self.group = GroupSlot::empty();
        self.trashed = TrashSlot::empty();
        self.purged = true;
    }
}

fn canonical_urls(text: &str) -> String {
    tessera_core::format::websites(text)
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct GroupModel {
    name: Slot,
    purged: bool,
}

impl GroupModel {
    fn new(name: &str, seq: u64) -> Self {
        Self { name: Slot { seq, value: Some(Val { text: name.to_owned(), protected: false }) }, purged: false }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
struct ModelVector(BTreeMap<u8, u64>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VectorRelation {
    Equal,
    Newer,
    Older,
    Concurrent,
}

impl ModelVector {
    fn get(&self, device: u8) -> u64 {
        self.0.get(&device).copied().unwrap_or(0)
    }

    fn set(&mut self, device: u8, counter: u64) {
        if counter > 0 {
            self.0.insert(device, counter);
        }
    }

    fn join(&mut self, other: &ModelVector) {
        for (device, counter) in &other.0 {
            let entry = self.0.entry(*device).or_insert(0);
            *entry = (*entry).max(*counter);
        }
    }

    fn relation(&self, other: &ModelVector) -> VectorRelation {
        let mut newer = false;
        let mut older = false;
        for device in self.0.keys().chain(other.0.keys()) {
            match self.get(*device).cmp(&other.get(*device)) {
                std::cmp::Ordering::Greater => newer = true,
                std::cmp::Ordering::Less => older = true,
                std::cmp::Ordering::Equal => {}
            }
        }
        match (newer, older) {
            (false, false) => VectorRelation::Equal,
            (true, false) => VectorRelation::Newer,
            (false, true) => VectorRelation::Older,
            (true, true) => VectorRelation::Concurrent,
        }
    }

    fn covers(&self, other: &ModelVector) -> bool {
        matches!(self.relation(other), VectorRelation::Equal | VectorRelation::Newer)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct StoredRow {
    vector: ModelVector,
    item: EntryModel,
}

#[derive(Clone, Debug)]
struct DeviceModel {
    entries: BTreeMap<u16, EntryModel>,
    rows: BTreeMap<u16, Vec<StoredRow>>,
    device: u8,
    counter: u64,
    groups: BTreeMap<u16, GroupModel>,
    records: BTreeMap<String, BTreeSet<u16>>,
    record_seqs: BTreeMap<String, u64>,
    locked: bool,
    used: BTreeSet<u16>,
}

impl DeviceModel {
    fn new(locked: bool, device: u8) -> Self {
        Self {
            entries: BTreeMap::new(),
            rows: BTreeMap::new(),
            device,
            counter: 0,
            groups: BTreeMap::new(),
            records: BTreeMap::new(),
            record_seqs: BTreeMap::new(),
            locked,
            used: BTreeSet::new(),
        }
    }

    fn used_keys(&self) -> BTreeSet<u16> {
        self.records.values().flatten().copied().collect()
    }

    fn joined_rows(&self, key: u16) -> ModelVector {
        let mut joined = ModelVector::default();
        if let Some(rows) = self.rows.get(&key) {
            for row in rows {
                joined.join(&row.vector);
            }
        }
        joined
    }

    fn next_row_vector(&mut self, key: u16) -> ModelVector {
        let mut vector = self.joined_rows(key);
        self.counter += 1;
        vector.set(self.device, self.counter);
        vector
    }

    fn store_row(&mut self, key: u16, mut row: StoredRow) -> bool {
        let rows = self.rows.entry(key).or_default();
        if let Some(twin) = rows.iter().find(|twin| twin.item == row.item)
            && !twin.vector.covers(&row.vector)
        {
            row.vector.join(&twin.vector);
        }
        let mut dominated: Vec<usize> = Vec::new();
        let mut concurrent = 0usize;
        for (index, sibling) in rows.iter().enumerate() {
            match sibling.vector.relation(&row.vector) {
                VectorRelation::Newer => return false,
                VectorRelation::Equal if sibling.item <= row.item => return false,
                VectorRelation::Equal | VectorRelation::Older => dominated.push(index),
                VectorRelation::Concurrent => concurrent += 1,
            }
        }
        assert!(concurrent < 64, "too many concurrent entry versions in the model");
        for index in dominated.into_iter().rev() {
            rows.remove(index);
        }
        rows.push(row);
        true
    }

    fn recompute(&mut self, key: u16) {
        let Some(rows) = self.rows.get(&key) else {
            return;
        };
        if rows.is_empty() {
            self.entries.remove(&key);
            return;
        }
        let items: Vec<EntryModel> = rows.iter().map(|row| row.item.clone()).collect();
        self.entries.insert(key, merge_entries(items));
    }

    fn refresh_views(&mut self) {
        let keys: Vec<u16> = self.rows.keys().copied().collect();
        for key in keys {
            self.recompute(key);
        }
    }

    fn store_written(&mut self, key: u16, mut item: EntryModel) {
        let known = self.entries.get(&key).map(|before| before.history.iter().map(|version| version.seq).collect::<Vec<_>>()).unwrap_or_default();
        if item.history.last().is_some_and(|newest| !known.contains(&newest.seq) && item.unchanged_since(newest)) {
            item.history.pop();
        }
        let vector = self.next_row_vector(key);
        let stored = self.store_row(key, StoredRow { vector, item });
        assert!(stored, "a saved row must replace its siblings");
        self.recompute(key);
    }

    fn write_entry(&mut self, key: u16, work: impl FnOnce(&mut EntryModel)) {
        let mut item = self.entries.get(&key).cloned().unwrap_or_else(|| panic!("write to an unknown entry {key}"));
        work(&mut item);
        self.store_written(key, item);
    }

    fn create_entry(&mut self, key: u16, item: EntryModel) {
        let mut vector = ModelVector::default();
        self.counter += 1;
        vector.set(self.device, self.counter);
        let stored = self.store_row(key, StoredRow { vector, item });
        assert!(stored, "a new row must be stored");
        self.recompute(key);
    }

    fn settle(&mut self) {
        let keys: Vec<u16> = self.rows.iter().filter(|(_, rows)| rows.len() > 1).map(|(key, _)| *key).collect();
        for key in keys {
            self.recompute(key);
            let Some(item) = self.entries.get(&key).cloned() else {
                continue;
            };
            let vector = self.joined_rows(key);
            let stored = self.store_row(key, StoredRow { vector, item });
            assert!(stored, "settling must replace the concurrent rows");
            self.recompute(key);
        }
    }

    fn live_entries(&self) -> impl Iterator<Item = (u16, &EntryModel)> {
        self.entries.iter().filter(|(_, entry)| !entry.purged).map(|(key, entry)| (*key, entry))
    }

    fn live_untrashed(&self) -> impl Iterator<Item = (u16, &EntryModel)> {
        self.entries.iter().filter(|(_, entry)| !entry.purged && entry.trashed.value.is_none()).map(|(key, entry)| (*key, entry))
    }

    fn live_trashed(&self) -> impl Iterator<Item = (u16, &EntryModel)> {
        self.entries.iter().filter(|(_, entry)| !entry.purged && entry.trashed.value.is_some()).map(|(key, entry)| (*key, entry))
    }

    fn live_groups(&self) -> impl Iterator<Item = (u16, &GroupModel)> {
        self.groups.iter().filter(|(_, group)| !group.purged).map(|(key, group)| (*key, group))
    }

    fn group_live(&self, key: u16) -> bool {
        self.groups.get(&key).is_some_and(|group| !group.purged)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum SaveExpect {
    Created { key: Option<u16>, title: String },
    UpdatedPassword { key: u16, title: String },
    AddedLogin { key: u16, title: String },
    AlreadyHasPassword { key: u16, title: String },
    NeedsUsername,
    Duplicate,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Expect {
    None,
    Ok,
    Error,
    Save(SaveExpect),
    Import { added: usize, replaced: usize, copied: usize, skipped_user: usize, skipped_copies: usize, skipped_recycle: usize },
}

#[derive(Clone, Debug)]
struct ModelState {
    devices: Vec<DeviceModel>,
    names: Vec<String>,
    next_id: u16,
    next_slot: u8,
    next_device: u8,
    seq: u64,
    fake_days: u64,
    expect: Expect,
}

impl ModelState {
    fn current(&self, device: u8) -> &DeviceModel {
        &self.devices[device as usize]
    }

    fn current_mut(&mut self, device: u8) -> &mut DeviceModel {
        &mut self.devices[device as usize]
    }
}

#[derive(Clone, Debug)]
enum Action {
    Create { device: u8, kind: u8, title: u8, a: u8, b: u8, site: u8 },
    EditField { device: u8, entry: u16, field: u8, value: u8 },
    EditSeveral { device: u8, entry: u16, title: u8, username: u8, password: u8 },
    EditLoaded { device: u8, entry: u16, field: u8, value: u8 },
    Rename { device: u8, entry: u16, title: u8 },
    AddWebsite { device: u8, entry: u16, site: u8 },
    RemoveWebsite { device: u8, entry: u16, site: u8 },
    MoveToGroup { device: u8, entry: u16, group: Option<u16> },
    MoveMany { device: u8, first: u16, second: u16, group: Option<u16> },
    CreateGroup { device: u8, name: u8 },
    RenameGroup { device: u8, group: u16, name: u8 },
    DeleteGroup { device: u8, group: u16, mode: u8, target: Option<u16> },
    Trash { device: u8, entry: u16 },
    TrashMany { device: u8, first: u16, second: u16 },
    RestoreTrash { device: u8, entry: u16 },
    SetOption { device: u8, entry: u16, value: u8 },
    Purge { device: u8, entry: u16 },
    Advance { device: u8, days: u8 },
    RestoreVersion { device: u8, entry: u16, seq: u64 },
    OpenVersion { device: u8, entry: u16, seq: u64 },
    AttachTotp { device: u8, entry: u16, which: u8 },
    AttachTotpNew { device: u8, which: u8 },
    Save {
        device: u8,
        site: u8,
        title: u8,
        username: u8,
        password: u8,
        current: u8,
        changing: bool,
        signup: bool,
        as_new: bool,
    },
    Import { device: u8, format: u8, choice: u8, conflict: bool, title: u8, username: u8, password: u8, site: u8 },
    Sync { client: u8, server: u8 },
    Lock { device: u8 },
    Unlock { device: u8 },
    WrongUnlock { device: u8 },
    AddDevice { source: u8 },
    RemoveDevice { device: u8, signer: u8 },
    MarkUsed { device: u8, entry: u16 },
    Search { device: u8, entry: u16 },
    BackupRoundTrip { device: u8 },
}

fn text() -> impl Strategy<Value = u8> {
    0u8..VALUES.len() as u8
}

fn nonempty() -> impl Strategy<Value = u8> {
    1u8..VALUES.len() as u8
}

fn site() -> impl Strategy<Value = u8> {
    0u8..SITES.len() as u8
}

fn pair_strategy(state: &ModelState, predicate: impl Fn(&EntryModel) -> bool) -> BoxedStrategy<(u8, u16)> {
    let mut pairs = Vec::new();
    for (index, device) in state.devices.iter().enumerate() {
        for (key, entry) in &device.entries {
            if predicate(entry) {
                pairs.push((index as u8, *key));
            }
        }
    }
    if pairs.is_empty() { Just((0, 0)).boxed() } else { prop::sample::select(pairs).boxed() }
}

fn untrashed_pair(state: &ModelState) -> BoxedStrategy<(u8, u16)> {
    pair_strategy(state, |entry| !entry.purged && entry.trashed.value.is_none())
}

fn live_pair(state: &ModelState) -> BoxedStrategy<(u8, u16)> {
    pair_strategy(state, |entry| !entry.purged)
}

fn trashed_pair(state: &ModelState) -> BoxedStrategy<(u8, u16)> {
    pair_strategy(state, |entry| !entry.purged && entry.trashed.value.is_some())
}

fn move_group_pair(state: &ModelState) -> BoxedStrategy<(u8, u16, Option<u16>)> {
    let mut triples = Vec::new();
    for (index, device) in state.devices.iter().enumerate() {
        let groups: Vec<Option<u16>> = std::iter::once(None).chain(device.live_groups().map(|(key, _)| Some(key))).collect();
        for (key, entry) in &device.entries {
            if !entry.purged {
                for group in &groups {
                    triples.push((index as u8, *key, *group));
                }
            }
        }
    }
    if triples.is_empty() { Just((0, 0, None)).boxed() } else { prop::sample::select(triples).boxed() }
}

fn group_on_device(state: &ModelState) -> BoxedStrategy<(u8, u16)> {
    let mut pairs = Vec::new();
    for (index, device) in state.devices.iter().enumerate() {
        for (key, _) in device.live_groups() {
            pairs.push((index as u8, key));
        }
    }
    if pairs.is_empty() { Just((0, 0)).boxed() } else { prop::sample::select(pairs).boxed() }
}

struct CoreMachine;

impl ReferenceStateMachine for CoreMachine {
    type State = ModelState;
    type Transition = Action;

    fn init_state() -> BoxedStrategy<Self::State> {
        (2usize..=3)
            .prop_map(|count| ModelState {
                devices: (0..count).map(|index| DeviceModel::new(false, index as u8)).collect(),
                names: (0..count).map(|index| format!("d{index}")).collect(),
                next_id: 1,
                next_slot: count as u8,
                next_device: count as u8,
                seq: 1,
                fake_days: 0,
                expect: Expect::None,
            })
            .boxed()
    }

    fn preconditions(state: &Self::State, transition: &Self::Transition) -> bool {
        let unlocked = |device: u8| state.devices.get(device as usize).is_some_and(|device| !device.locked);
        let live = |device: u8, key: u16| state.devices.get(device as usize).is_some_and(|device| device.entries.get(&key).is_some_and(|entry| !entry.purged));
        let live_untrashed = |device: u8, key: u16| {
            state.devices.get(device as usize).is_some_and(|device| {
                device.entries.get(&key).is_some_and(|entry| !entry.purged && entry.trashed.value.is_none())
            })
        };
        match transition {
            Action::Create { device, .. } | Action::AttachTotpNew { device, .. } => unlocked(*device),
            Action::CreateGroup { device, name } => {
                unlocked(*device)
                    && !state.devices.iter().any(|device| {
                        device.live_groups().any(|(_, group)| {
                            group.name.value.as_ref().is_some_and(|existing| existing.text.to_lowercase() == GROUP_NAMES[(*name as usize) % GROUP_NAMES.len()].to_lowercase())
                        })
                    })
            }
            Action::EditField { device, entry, field: field_index, .. } | Action::EditLoaded { device, entry, field: field_index, .. } => {
                unlocked(*device)
                    && live_untrashed(*device, *entry)
                    && state.devices[*device as usize]
                        .entries
                        .get(entry)
                        .is_some_and(|item| item.kind.fields().contains(&EDIT_FIELDS[(*field_index as usize) % EDIT_FIELDS.len()]))
            }
            Action::EditSeveral { device, entry, .. } => {
                unlocked(*device)
                    && live_untrashed(*device, *entry)
                    && state.devices[*device as usize].entries.get(entry).is_some_and(|item| item.kind == MKind::Login || item.kind == MKind::Wifi)
            }
            Action::Rename { device, entry, .. } => unlocked(*device) && live_untrashed(*device, *entry),
            Action::AddWebsite { device, entry, .. } | Action::RemoveWebsite { device, entry, .. } => {
                unlocked(*device) && live_untrashed(*device, *entry) && !matches!(state.devices[*device as usize].entries[entry].kind, MKind::Wifi)
            }
            Action::MoveToGroup { device, entry, group } => {
                unlocked(*device)
                    && live(*device, *entry)
                    && group.is_none_or(|group| state.devices[*device as usize].group_live(group))
            }
            Action::MoveMany { device, first, second, group } => {
                unlocked(*device)
                    && first != second
                    && live(*device, *first)
                    && live(*device, *second)
                    && group.is_none_or(|group| state.devices[*device as usize].group_live(group))
            }
            Action::RenameGroup { device, group, name } => {
                unlocked(*device)
                    && state.devices[*device as usize].group_live(*group)
                    && !state.devices.iter().any(|device| {
                        device.live_groups().any(|(key, existing)| key != *group && existing.name.value.as_ref().is_some_and(|existing_name| existing_name.text.to_lowercase() == GROUP_NAMES[(*name as usize) % GROUP_NAMES.len()].to_lowercase()))
                    })
            }
            Action::DeleteGroup { device, group, mode, target } => {
                unlocked(*device)
                    && state.devices[*device as usize].group_live(*group)
                    && (*mode != 1 || target.is_some_and(|target| target != *group && state.devices[*device as usize].group_live(target)))
            }
            Action::Trash { device, entry, .. } => unlocked(*device) && live_untrashed(*device, *entry),
            Action::TrashMany { device, first, second } => {
                unlocked(*device) && first != second && live_untrashed(*device, *first) && live_untrashed(*device, *second)
            }
            Action::RestoreTrash { device, entry, .. } => unlocked(*device) && live(*device, *entry) && state.devices[*device as usize].entries[entry].trashed.value.is_some(),
            Action::SetOption { device, entry, .. } => {
                unlocked(*device)
                    && live_untrashed(*device, *entry)
                    && state.devices[*device as usize].entries.get(entry).is_some_and(|item| item.kind == MKind::Note)
            }
            Action::Purge { device, entry, .. } => unlocked(*device) && live(*device, *entry),
            Action::Advance { device, .. } => unlocked(*device),
            Action::RestoreVersion { device, entry, seq, .. } | Action::OpenVersion { device, entry, seq, .. } => {
                unlocked(*device)
                    && live(*device, *entry)
                    && state.devices[*device as usize].entries[entry].history.iter().any(|version| version.seq == *seq)
            }
            Action::AttachTotp { device, entry, .. } => unlocked(*device) && live_untrashed(*device, *entry),
            Action::Save { device, site, title, username, password, current, changing, signup, as_new } => {
                unlocked(*device)
                    && simulate_save(state, *device, *site, *title, *username, *password, *current, *changing, *signup, *as_new, state.seq).is_some()
            }
            Action::Import { device, format, choice, conflict, title, username, password, site } => {
                unlocked(*device)
                    && simulate_import(state, *device, *format, *choice, *conflict, *title, *username, *password, *site, state.seq).is_some()
            }
            Action::Sync { client, server } => {
                client != server && state.devices.get(*client as usize).is_some() && state.devices.get(*server as usize).is_some()
            }
            Action::Lock { device } => unlocked(*device),
            Action::Unlock { device } | Action::WrongUnlock { device } => state.devices.get(*device as usize).is_some_and(|device| device.locked),
            Action::AddDevice { source } => state.devices.len() < 3 && unlocked(*source),
            Action::RemoveDevice { device, signer } => {
                state.devices.len() > 2 && device != signer && *device as usize == state.devices.len() - 1 && unlocked(*signer)
            }
            Action::MarkUsed { device, entry } => unlocked(*device) && live_untrashed(*device, *entry),
            Action::Search { device, entry } => unlocked(*device) && live_untrashed(*device, *entry),
            Action::BackupRoundTrip { device } => unlocked(*device),
        }
    }

    #[allow(clippy::vec_init_then_push)]
    fn transitions(state: &Self::State) -> BoxedStrategy<Self::Transition> {
        let count = state.devices.len() as u8;
        let devices = 0u8..count;
        let mut options: Vec<(u32, BoxedStrategy<Action>)> = Vec::new();
        options.push((
            10,
            (devices.clone(), 0u8..5, nonempty(), text(), text(), site())
                .prop_map(|(device, kind, title, a, b, site)| Action::Create { device, kind, title, a, b, site })
                .boxed(),
        ));
        options.push((
            9,
            (untrashed_pair(state), 0u8..EDIT_FIELDS.len() as u8, text())
                .prop_map(|((device, entry), field, value)| Action::EditField { device, entry, field, value })
                .boxed(),
        ));
        options.push((
            3,
            (untrashed_pair(state), nonempty(), text(), nonempty())
                .prop_map(|((device, entry), title, username, password)| Action::EditSeveral { device, entry, title, username, password })
                .boxed(),
        ));
        options.push((
            3,
            (untrashed_pair(state), 0u8..EDIT_FIELDS.len() as u8, nonempty())
                .prop_map(|((device, entry), field, value)| Action::EditLoaded { device, entry, field, value })
                .boxed(),
        ));
        options.push((
            3,
            (
                pair_strategy(state, |entry| !entry.purged && entry.trashed.value.is_none() && entry.kind == MKind::Note),
                0u8..3,
            )
                .prop_map(|((device, entry), value)| Action::SetOption { device, entry, value })
                .boxed(),
        ));
        options.push((
            3,
            (untrashed_pair(state), nonempty())
                .prop_map(|((device, entry), title)| Action::Rename { device, entry, title })
                .boxed(),
        ));
        options.push((
            3,
            (untrashed_pair(state), site())
                .prop_map(|((device, entry), site)| Action::AddWebsite { device, entry, site })
                .boxed(),
        ));
        options.push((
            2,
            (untrashed_pair(state), site())
                .prop_map(|((device, entry), site)| Action::RemoveWebsite { device, entry, site })
                .boxed(),
        ));
        options.push((
            2,
            move_group_pair(state)
                .prop_map(|(device, entry, group)| Action::MoveToGroup { device, entry, group })
                .boxed(),
        ));
        let mut move_many_actions = Vec::new();
        for (index, device) in state.devices.iter().enumerate() {
            let groups: Vec<Option<u16>> = std::iter::once(None).chain(device.live_groups().map(|(key, _)| Some(key))).collect();
            let keys: Vec<u16> = device.live_entries().map(|(key, _)| key).collect();
            for left in 0..keys.len() {
                for right in left + 1..keys.len() {
                    for group in &groups {
                        move_many_actions.push(Action::MoveMany { device: index as u8, first: keys[left], second: keys[right], group: *group });
                    }
                }
            }
        }
        if !move_many_actions.is_empty() {
            options.push((3, prop::sample::select(move_many_actions).boxed()));
        }
        options.push((
            2,
            (devices.clone(), 0u8..GROUP_NAMES.len() as u8)
                .prop_map(|(device, name)| Action::CreateGroup { device, name })
                .boxed(),
        ));
        options.push((
            1,
            (group_on_device(state), 0u8..GROUP_NAMES.len() as u8)
                .prop_map(|((device, group), name)| Action::RenameGroup { device, group, name })
                .boxed(),
        ));
        let mut delete_group_actions = Vec::new();
        for (index, device) in state.devices.iter().enumerate() {
            let groups: Vec<u16> = device.live_groups().map(|(key, _)| key).collect();
            for &group in &groups {
                delete_group_actions.push(Action::DeleteGroup { device: index as u8, group, mode: 0, target: None });
                delete_group_actions.push(Action::DeleteGroup { device: index as u8, group, mode: 2, target: None });
                for &target in &groups {
                    if target != group {
                        delete_group_actions.push(Action::DeleteGroup { device: index as u8, group, mode: 1, target: Some(target) });
                    }
                }
            }
        }
        if !delete_group_actions.is_empty() {
            options.push((2, prop::sample::select(delete_group_actions).boxed()));
        }
        options.push((
            2,
            untrashed_pair(state)
                .prop_map(|(device, entry)| Action::Trash { device, entry })
                .boxed(),
        ));
        let mut trash_many_actions = Vec::new();
        for (index, device) in state.devices.iter().enumerate() {
            let keys: Vec<u16> = device.live_untrashed().map(|(key, _)| key).collect();
            for left in 0..keys.len() {
                for right in left + 1..keys.len() {
                    trash_many_actions.push(Action::TrashMany { device: index as u8, first: keys[left], second: keys[right] });
                }
            }
        }
        if !trash_many_actions.is_empty() {
            options.push((3, prop::sample::select(trash_many_actions).boxed()));
        }
        options.push((
            2,
            trashed_pair(state)
                .prop_map(|(device, entry)| Action::RestoreTrash { device, entry })
                .boxed(),
        ));
        options.push((
            1,
            live_pair(state)
                .prop_map(|(device, entry)| Action::Purge { device, entry })
                .boxed(),
        ));
        options.push((
            1,
            (devices.clone(), 1u8..36)
                .prop_map(|(device, days)| Action::Advance { device, days })
                .boxed(),
        ));
        let versioned_keys: Vec<u16> = state.devices[0].live_entries().filter(|(_, entry)| !entry.history.is_empty()).map(|(key, _)| key).collect();
        if !versioned_keys.is_empty() {
            let mut restore_actions = Vec::new();
            let mut open_actions = Vec::new();
            for device in 0..count {
                for key in &versioned_keys {
                    if let Some(entry) = state.devices[device as usize].entries.get(key) {
                        for version in &entry.history {
                            restore_actions.push(Action::RestoreVersion { device, entry: *key, seq: version.seq });
                            open_actions.push(Action::OpenVersion { device, entry: *key, seq: version.seq });
                        }
                    }
                }
            }
            if !restore_actions.is_empty() {
                options.push((4, prop::sample::select(restore_actions).boxed()));
                options.push((1, prop::sample::select(open_actions).boxed()));
            }
        }
        options.push((
            3,
            (untrashed_pair(state), 0u8..2)
                .prop_map(|((device, entry), which)| Action::AttachTotp { device, entry, which })
                .boxed(),
        ));
        options.push((
            1,
            (devices.clone(), 0u8..2).prop_map(|(device, which)| Action::AttachTotpNew { device, which }).boxed(),
        ));
        let saved_passwords: Vec<u8> = (0..VALUES.len() as u8)
            .filter(|index| {
                let text = val(*index);
                state
                    .devices
                    .iter()
                    .any(|device| device.live_entries().any(|(_, entry)| entry.value(field::PASSWORD) == Some(text.as_str())))
            })
            .collect();
        let current_pool = if saved_passwords.is_empty() { (0..VALUES.len() as u8).collect() } else { saved_passwords };
        let saved_usernames: Vec<u8> = (0..VALUES.len() as u8)
            .filter(|index| {
                let text = val(*index);
                state.devices.iter().any(|device| device.live_entries().any(|(_, entry)| entry.value(field::USERNAME) == Some(text.as_str())))
            })
            .collect();
        let username_pool = if saved_usernames.is_empty() { (0..VALUES.len() as u8).collect() } else { saved_usernames };
        options.push((
            5,
            (devices.clone(), site(), text(), text(), nonempty(), text())
                .prop_map(|(device, site, title, username, password, current)| Action::Save {
                    device,
                    site,
                    title,
                    username,
                    password,
                    current,
                    changing: false,
                    signup: false,
                    as_new: false,
                })
                .boxed(),
        ));
        options.push((
            5,
            (devices.clone(), site(), prop::sample::select(username_pool.clone()), text(), nonempty(), prop::sample::select(current_pool.clone()))
                .prop_map(|(device, site, username, title, password, current)| Action::Save {
                    device,
                    site,
                    title,
                    username,
                    password,
                    current,
                    changing: true,
                    signup: false,
                    as_new: false,
                })
                .boxed(),
        ));
        options.push((
            4,
            (devices.clone(), site(), prop::sample::select(username_pool.clone()), text(), nonempty(), Just(0u8))
                .prop_map(|(device, site, username, title, password, current)| Action::Save {
                    device,
                    site,
                    title,
                    username,
                    password,
                    current,
                    changing: false,
                    signup: true,
                    as_new: false,
                })
                .boxed(),
        ));
        options.push((
            2,
            (devices.clone(), site(), text(), text(), nonempty(), Just(0u8))
                .prop_map(|(device, site, title, username, password, current)| Action::Save {
                    device,
                    site,
                    title,
                    username,
                    password,
                    current,
                    changing: false,
                    signup: false,
                    as_new: true,
                })
                .boxed(),
        ));
        options.push((
            5,
            (devices.clone(), 0u8..7, 0u8..3, any::<bool>(), prop::sample::select(vec![1u8, 2, 3, 7, 8]), prop::sample::select(vec![0u8, 1, 2, 7, 8]), prop::sample::select(vec![10u8, 11, 1, 2]), site())
                .prop_map(|(device, format, choice, conflict, title, username, password, site)| Action::Import {
                    device,
                    format,
                    choice,
                    conflict,
                    title,
                    username,
                    password,
                    site,
                })
                .boxed(),
        ));
        options.push((
            14,
            (devices.clone(), devices.clone())
                .prop_filter("two devices", |(client, server)| client != server)
                .prop_map(|(client, server)| Action::Sync { client, server })
                .boxed(),
        ));
        options.push((3, devices.clone().prop_map(|device| Action::Lock { device }).boxed()));
        options.push((4, devices.clone().prop_map(|device| Action::Unlock { device }).boxed()));
        options.push((1, devices.clone().prop_map(|device| Action::WrongUnlock { device }).boxed()));
        if state.devices.len() < 3 {
            options.push((2, devices.clone().prop_map(|source| Action::AddDevice { source }).boxed()));
        } else {
            options.push((
                1,
                (0u8..state.devices.len() as u8, devices.clone())
                    .prop_map(|(device, signer)| Action::RemoveDevice { device, signer })
                    .boxed(),
            ));
        }
        options.push((
            2,
            untrashed_pair(state)
                .prop_map(|(device, entry)| Action::MarkUsed { device, entry })
                .boxed(),
        ));
        options.push((
            1,
            untrashed_pair(state)
                .prop_map(|(device, entry)| Action::Search { device, entry })
                .boxed(),
        ));
        options.push((1, devices.clone().prop_map(|device| Action::BackupRoundTrip { device }).boxed()));
        Union::new_weighted(options).boxed()
    }

    fn apply(mut state: Self::State, transition: &Self::Transition) -> Self::State {
        state.expect = Expect::None;
        let seq = state.seq;
        match transition {
            Action::Create { device, kind, title, a, b, site } => {
                state.seq += 1;
                let kind = MKind::from_index(*kind);
                let title_text = val(*title);
                let a_text = val(*a);
                let b_text = val(*b);
                let mut entry = EntryModel::new(kind);
                let changes = create_changes(kind, &title_text, &a_text, &b_text, *site);
                let existing = state.current(*device).live_untrashed().any(|(_, item)| identity_matches(item, &entry_with(kind, &changes)));
                if existing {
                    state.expect = Expect::Error;
                } else {
                    entry.apply(&changes, seq);
                    let key = state.next_id;
                    state.next_id += 1;
                    state.current_mut(*device).create_entry(key, entry);
                    state.expect = Expect::Ok;
                }
            }
            Action::EditField { device, entry, field: field_index, value } => {
                state.seq += 1;
                let name = EDIT_FIELDS[(*field_index as usize) % EDIT_FIELDS.len()];
                let text = val(*value);
                let changes = vec![(name.to_owned(), Some(text.clone()).filter(|text| !text.is_empty()), is_secret(name))];
                let duplicate = update_would_duplicate(state.current(*device), *entry, &changes);
                if duplicate {
                    state.expect = Expect::Error;
                } else {
                    state.current_mut(*device).write_entry(*entry, |item| {
                        item.remember(seq);
                        item.apply(&changes, seq);
                    });
                }
            }
            Action::EditSeveral { device, entry, title, username, password } => {
                state.seq += 1;
                let changes = vec![
                    (field::TITLE.to_owned(), Some(val(*title)).filter(|text| !text.is_empty()), false),
                    (field::USERNAME.to_owned(), Some(val(*username)).filter(|text| !text.is_empty()), false),
                    (field::PASSWORD.to_owned(), Some(val(*password)).filter(|text| !text.is_empty()), true),
                ];
                let duplicate = update_would_duplicate(state.current(*device), *entry, &changes);
                if duplicate {
                    state.expect = Expect::Error;
                } else {
                    state.current_mut(*device).write_entry(*entry, |item| {
                        item.remember(seq);
                        item.apply(&changes, seq);
                    });
                }
            }
            Action::EditLoaded { device, entry, field: field_index, value } => {
                state.seq += 1;
                let name = EDIT_FIELDS[(*field_index as usize) % EDIT_FIELDS.len()];
                let changes = vec![(name.to_owned(), Some(val(*value)).filter(|text| !text.is_empty()), is_secret(name))];
                let duplicate = update_would_duplicate(state.current(*device), *entry, &changes);
                if duplicate {
                    state.expect = Expect::Error;
                } else {
                    state.current_mut(*device).write_entry(*entry, |item| {
                        item.remember(seq);
                        item.apply(&changes, seq);
                    });
                }
            }
            Action::Rename { device, entry, title } => {
                state.seq += 1;
                let changes = vec![(field::TITLE.to_owned(), Some(val(*title)).filter(|text| !text.is_empty()), false)];
                if update_would_duplicate(state.current(*device), *entry, &changes) {
                    state.expect = Expect::Error;
                } else {
                    state.current_mut(*device).write_entry(*entry, |item| {
                        item.remember(seq);
                        item.apply(&changes, seq);
                    });
                }
            }
            Action::AddWebsite { device, entry, site } => {
                state.seq += 1;
                let url = site_url(*site);
                let item = state.current(*device).entries.get(entry).unwrap();
                let current = item.value(field::URLS).unwrap_or("").to_owned();
                let mut urls: Vec<String> = current.lines().map(str::to_owned).filter(|line| !line.is_empty()).collect();
                if !urls.iter().any(|known| known.eq_ignore_ascii_case(&url)) {
                    urls.push(url);
                }
                let changes = vec![(field::URLS.to_owned(), Some(urls.join("\n")).filter(|text| !text.is_empty()), false)];
                state.current_mut(*device).write_entry(*entry, |item| {
                    item.remember(seq);
                    item.apply(&changes, seq);
                });
            }
            Action::RemoveWebsite { device, entry, site } => {
                state.seq += 1;
                let url = site_url(*site);
                let item = state.current(*device).entries.get(entry).unwrap();
                let current = item.value(field::URLS).unwrap_or("").to_owned();
                let urls: Vec<String> = current.lines().map(str::to_owned).filter(|line| !line.is_empty() && !line.eq_ignore_ascii_case(&url)).collect();
                let joined = urls.join("\n");
                let changes = vec![(field::URLS.to_owned(), Some(joined).filter(|text| !text.is_empty()), false)];
                state.current_mut(*device).write_entry(*entry, |item| {
                    item.remember(seq);
                    item.apply(&changes, seq);
                });
            }
            Action::MoveToGroup { device, entry, group } => {
                state.seq += 1;
                let valid = group.is_none_or(|group| state.current(*device).group_live(group));
                if !valid {
                    state.expect = Expect::Error;
                } else {
                    state.current_mut(*device).write_entry(*entry, |item| {
                        if item.group.value != *group {
                            item.group = GroupSlot { seq, value: *group };
                        }
                    });
                }
            }
            Action::MoveMany { device, first, second, group } => {
                state.seq += 1;
                for key in [*first, *second] {
                    let changed = state.current(*device).entries.get(&key).is_some_and(|item| item.group.value != *group);
                    if changed {
                        state.current_mut(*device).write_entry(key, |item| {
                            item.group = GroupSlot { seq, value: *group };
                        });
                    }
                }
            }
            Action::CreateGroup { device, name } => {
                state.seq += 1;
                let name = GROUP_NAMES[(*name as usize) % GROUP_NAMES.len()].to_owned();
                let duplicate = state.devices.iter().any(|device| {
                    device.live_groups().any(|(_, group)| group.name.value.as_ref().is_some_and(|existing| existing.text.to_lowercase() == name.to_lowercase()))
                });
                if duplicate {
                    state.expect = Expect::Error;
                } else {
                    let key = state.next_id;
                    state.next_id += 1;
                    state.current_mut(*device).groups.insert(key, GroupModel::new(&name, seq));
                    state.expect = Expect::Ok;
                }
            }
            Action::RenameGroup { device, group, name } => {
                state.seq += 1;
                let name = GROUP_NAMES[(*name as usize) % GROUP_NAMES.len()].to_owned();
                let duplicate = state.devices.iter().any(|model| {
                    model.live_groups().any(|(key, existing)| {
                        key != *group && existing.name.value.as_ref().is_some_and(|existing| existing.text.to_lowercase() == name.to_lowercase())
                    })
                });
                if duplicate {
                    state.expect = Expect::Error;
                } else {
                    let current = state.current_mut(*device).groups.get_mut(group).unwrap();
                    if current.name.value.as_ref().map(|value| value.text.as_str()) != Some(name.as_str()) {
                        current.name = Slot { seq, value: Some(Val { text: name, protected: false }) };
                    }
                }
            }
            Action::DeleteGroup { device, group, mode, target } => {
                state.seq += 1;
                let target_group = if *mode == 1 { *target } else { None };
                let members: Vec<u16> = state
                    .current(*device)
                    .entries
                    .iter()
                    .filter(|(_, entry)| !entry.purged && entry.group.value == Some(*group))
                    .map(|(key, _)| *key)
                    .collect();
                state.current_mut(*device).groups.get_mut(group).unwrap().purged = true;
                for key in members {
                    state.current_mut(*device).write_entry(key, |item| {
                        item.group = GroupSlot { seq, value: target_group };
                        if *mode == 2 && item.trashed.value.is_none() {
                            item.trashed = TrashSlot { seq, value: Some(0) };
                        }
                    });
                }
            }
            Action::Trash { device, entry } => {
                state.seq += 1;
                let now_day = 0;
                state.current_mut(*device).write_entry(*entry, |item| {
                    if item.trashed.value.is_none() {
                        item.trashed = TrashSlot { seq, value: Some(now_day) };
                    }
                });
            }
            Action::TrashMany { device, first, second } => {
                state.seq += 1;
                for key in [*first, *second] {
                    if state.current(*device).entries[&key].trashed.value.is_none() {
                        state.current_mut(*device).write_entry(key, |item| {
                            item.trashed = TrashSlot { seq, value: Some(0) };
                        });
                    }
                }
            }
            Action::RestoreTrash { device, entry } => {
                state.seq += 1;
                let trashed = state.current(*device).entries[entry].trashed.value.is_some();
                if trashed {
                    let duplicate = state.current(*device).live_untrashed().any(|(key, item)| key != *entry && identity_equal(item, &state.current(*device).entries[entry]));
                    if duplicate {
                        state.expect = Expect::Error;
                    } else {
                        state.current_mut(*device).write_entry(*entry, |item| item.trashed = TrashSlot { seq, value: None });
                        state.expect = Expect::Ok;
                    }
                } else {
                    state.expect = Expect::Ok;
                }
            }
            Action::Purge { device, entry } => {
                state.seq += 1;
                state.current_mut(*device).write_entry(*entry, |item| item.purge());
            }
            Action::Advance { device, days } => {
                state.fake_days += u64::from(*days);
                state.seq += 1;
                let now = state.fake_days;
                let purged: Vec<u16> = state
                    .current(*device)
                    .entries
                    .iter()
                    .filter(|(_, entry)| !entry.purged && entry.trashed.value.is_some_and(|day| now.saturating_sub(day) >= 30))
                    .map(|(key, _)| *key)
                    .collect();
                for key in purged {
                    state.current_mut(*device).write_entry(key, |item| item.purge());
                }
            }
            Action::RestoreVersion { device, entry, seq: version } => {
                state.seq += 1;
                let chosen = state.current(*device).entries[entry].history.iter().find(|candidate| candidate.seq == *version).unwrap();
                let content = chosen.content.clone();
                let options = chosen.options.clone();
                state.current_mut(*device).write_entry(*entry, |item| {
                    item.remember(seq);
                    let names: Vec<String> = item.content().into_keys().chain(content.keys().cloned()).collect();
                    for name in names {
                        let value = content.get(&name);
                        item.set_field(&name, value.map(|value| value.text.clone()), value.is_some_and(|value| value.protected), seq);
                    }
                    for name in tessera_core::item::option::ALL {
                        item.set_option(name, options.get(name).cloned(), seq);
                    }
                });
            }
            Action::SetOption { device, entry, value } => {
                state.seq += 1;
                let value = match *value {
                    0 => Some(tessera_core::item::option::OFF.to_owned()),
                    1 => Some(tessera_core::item::option::ON.to_owned()),
                    _ => None,
                };
                let changes = vec![(tessera_core::item::option::MARKDOWN.to_owned(), value, false)];
                state.current_mut(*device).write_entry(*entry, |item| {
                    item.remember(seq);
                    item.apply(&changes, seq);
                });
            }
            Action::OpenVersion { .. } => {}
            Action::AttachTotp { device, entry, which } => {
                state.seq += 1;
                let changes = vec![(field::TOTP.to_owned(), Some(totp_text(*which).to_owned()), true)];
                state.current_mut(*device).write_entry(*entry, |item| {
                    item.remember(seq);
                    item.apply(&changes, seq);
                });
            }
            Action::AttachTotpNew { device, which } => {
                state.seq += 1;
                let title = if which % 2 == 0 { "Example" } else { "Other" };
                let username = if which % 2 == 0 { "alice" } else { "bob" };
                let changes = vec![
                    (field::TITLE.to_owned(), Some(title.to_owned()), false),
                    (field::USERNAME.to_owned(), Some(username.to_owned()), false),
                    (field::TOTP.to_owned(), Some(totp_text(*which).to_owned()), true),
                ];
                let kind = MKind::Login;
                let existing = state.current(*device).live_untrashed().any(|(_, item)| identity_matches(item, &entry_with(kind, &changes)));
                if existing {
                    state.expect = Expect::Error;
                } else {
                    let mut entry = EntryModel::new(kind);
                    entry.apply(&changes, seq);
                    let key = state.next_id;
                    state.next_id += 1;
                    state.current_mut(*device).create_entry(key, entry);
                    state.expect = Expect::Ok;
                }
            }
            Action::Save { device, site, title, username, password, current, changing, signup, as_new } => {
                state.seq += 1;
                let (effect, mut expect) = simulate_save(&state, *device, *site, *title, *username, *password, *current, *changing, *signup, *as_new, seq)
                    .expect("preconditions reject ambiguous saves");
                match effect {
                    Some(SaveEffect::Created(kind, changes, title)) => {
                        let key = state.next_id;
                        state.next_id += 1;
                        let mut entry = EntryModel::new(kind);
                        entry.apply(&changes, seq);
                        state.current_mut(*device).create_entry(key, entry);
                        expect = SaveExpect::Created { key: Some(key), title };
                    }
                    Some(SaveEffect::Updated(key, entry)) => {
                        state.current_mut(*device).store_written(key, entry);
                        match &mut expect {
                            SaveExpect::UpdatedPassword { key: expect_key, .. } | SaveExpect::AddedLogin { key: expect_key, .. } => *expect_key = key,
                            _ => {}
                        }
                    }
                    Some(SaveEffect::Duplicate) => {
                        expect = SaveExpect::Duplicate;
                    }
                    None => {}
                }
                state.expect = Expect::Save(expect);
            }
            Action::Import { device: _, .. } => {
                state.seq += 1;
                // implemented below
                apply_import_model(&mut state, transition, seq);
            }
            Action::Sync { client, server } => {
                let client_index = *client as usize;
                let server_index = *server as usize;
                let from_server: Vec<(u16, StoredRow)> = row_snapshot(&state.devices[server_index]);
                for (key, row) in from_server {
                    state.devices[client_index].store_row(key, row);
                }
                let from_client: Vec<(u16, StoredRow)> = row_snapshot(&state.devices[client_index]);
                for (key, row) in from_client {
                    state.devices[server_index].store_row(key, row);
                }
                let (groups, records, record_seqs) = merge_shared(&state.devices[client_index], &state.devices[server_index]);
                for index in [client_index, server_index] {
                    let device = &mut state.devices[index];
                    device.groups = groups.clone();
                    device.records = records.clone();
                    device.record_seqs = record_seqs.clone();
                    device.refresh_views();
                    if !device.locked {
                        device.settle();
                    }
                    device.used = device.used_keys();
                }
            }
            Action::Lock { device } => {
                state.current_mut(*device).locked = true;
            }
            Action::Unlock { device } => {
                state.current_mut(*device).locked = false;
            }
            Action::WrongUnlock { .. } => {
                state.expect = Expect::Error;
            }
            Action::AddDevice { source } => {
                let name_slot = state.next_slot;
                state.next_slot += 1;
                let mut clone = state.devices[*source as usize].clone();
                clone.locked = false;
                clone.device = state.next_device;
                state.next_device += 1;
                clone.counter = 0;
                state.devices.push(clone);
                state.names.push(format!("d{name_slot}"));
            }
            Action::RemoveDevice { device, .. } => {
                state.devices.remove(*device as usize);
                state.names.remove(*device as usize);
            }
            Action::MarkUsed { device, entry } => {
                state.seq += 1;
                let name = state.names[*device as usize].clone();
                let live: BTreeSet<u16> = state.current(*device).live_untrashed().map(|(key, _)| key).collect();
                let model = state.current_mut(*device);
                let record = model.records.entry(name.clone()).or_default();
                record.retain(|key| live.contains(key));
                if live.contains(entry) {
                    record.insert(*entry);
                }
                model.record_seqs.insert(name, seq);
                model.used = model.used_keys();
            }
            Action::Search { .. } => {}
            Action::BackupRoundTrip { .. } => {}
        }
        state
    }
}

fn entry_with(kind: MKind, changes: &[(String, Option<String>, bool)]) -> EntryModel {
    let mut entry = EntryModel::new(kind);
    entry.apply(changes, 0);
    entry
}

fn identity(entry: &EntryModel) -> (MKind, String, String) {
    let text = |name: &str| entry.value(name).unwrap_or("").trim().to_lowercase();
    let kind = if entry.kind == MKind::Wifi { MKind::Login } else { entry.kind };
    let username = if entry.kind.core() == Kind::Login { text(field::USERNAME) } else { String::new() };
    (kind, text(field::TITLE), username)
}

fn identity_equal(left: &EntryModel, right: &EntryModel) -> bool {
    identity(left) == identity(right)
}

fn identity_matches(entry: &EntryModel, candidate: &EntryModel) -> bool {
    identity_equal(entry, candidate)
}

fn update_would_duplicate(device: &DeviceModel, entry_key: u16, changes: &[(String, Option<String>, bool)]) -> bool {
    let Some(current) = device.entries.get(&entry_key) else {
        return false;
    };
    if current.trashed.value.is_some() {
        return false;
    }
    let mut candidate = current.clone();
    candidate.apply(changes, u64::MAX);
    let before = identity(current);
    let after = identity(&candidate);
    if before == after {
        return false;
    }
    device.live_untrashed().any(|(key, item)| key != entry_key && identity(item) == after)
}

fn create_changes(kind: MKind, title: &str, a: &str, b: &str, site: u8) -> Vec<(String, Option<String>, bool)> {
    let mut changes = vec![(field::TITLE.to_owned(), Some(title.to_owned()).filter(|text| !text.is_empty()), false)];
    match kind {
        MKind::Login => {
            changes.push((field::USERNAME.to_owned(), Some(b.to_owned()).filter(|text| !text.is_empty()), false));
            changes.push((field::PASSWORD.to_owned(), Some(a.to_owned()).filter(|text| !text.is_empty()), true));
            changes.push((field::URLS.to_owned(), Some(site_url(site)), false));
        }
        MKind::Wifi => {
            changes.push((field::USERNAME.to_owned(), Some(b.to_owned()).filter(|text| !text.is_empty()), false));
            changes.push((field::PASSWORD.to_owned(), Some(a.to_owned()).filter(|text| !text.is_empty()), true));
            changes.push((field::URLS.to_owned(), Some("androidapp://com.android.settings".to_owned()), false));
        }
        MKind::Card => {
            changes.push((field::CARD_HOLDER.to_owned(), Some(b.to_owned()).filter(|text| !text.is_empty()), false));
            changes.push((field::CARD_NUMBER.to_owned(), Some(a.to_owned()).filter(|text| !text.is_empty()), true));
        }
        MKind::Note => {
            changes.push((field::NOTES.to_owned(), Some(a.to_owned()).filter(|text| !text.is_empty()), false));
        }
        MKind::Ssh => {
            changes.push((field::SSH_PRIVATE.to_owned(), Some(a.to_owned()).filter(|text| !text.is_empty()), true));
            changes.push((field::SSH_PUBLIC.to_owned(), Some(b.to_owned()).filter(|text| !text.is_empty()), false));
        }
    }
    changes
}

type ChangeTuple = (String, Option<String>, bool);

#[derive(Clone, Debug)]
enum SaveEffect {
    Created(MKind, Vec<ChangeTuple>, String),
    Updated(u16, EntryModel),
    Duplicate,
}

fn change_tuple(name: &str, value: Option<String>, protected: bool) -> ChangeTuple {
    (name.to_owned(), value.filter(|text| !text.is_empty()), protected)
}

fn belongs_domain(entry: &EntryModel, domain: &str) -> bool {
    let domain = domain.strip_prefix("www.").unwrap_or(domain).to_lowercase();
    entry.value(field::URLS).is_some_and(|urls| urls.lines().any(|line| site_base(line) == domain))
}

fn find_unique<'a>(related: &[(u16, &'a EntryModel)], mut predicate: impl FnMut(&&'a EntryModel) -> bool) -> std::result::Result<Option<(u16, &'a EntryModel)>, ()> {
    let mut found = related.iter().copied().filter(|(_, entry)| predicate(entry));
    let first = found.next();
    if found.next().is_some() { Err(()) } else { Ok(first) }
}

#[allow(clippy::too_many_arguments)]
fn simulate_save(
    state: &ModelState,
    device: u8,
    site: u8,
    title_idx: u8,
    username_idx: u8,
    password_idx: u8,
    current_idx: u8,
    changing: bool,
    signup: bool,
    as_new: bool,
    seq: u64,
) -> Option<(Option<SaveEffect>, SaveExpect)> {
    let model = &state.devices[device as usize];
    let domain = SITES[(site as usize) % SITES.len()];
    let new_password = val(password_idx);
    let raw_name = val(username_idx);
    let name = raw_name.trim();
    let name = (!name.is_empty()).then_some(name.to_owned());
    let current = changing.then(|| val(current_idx));
    let title_text = val(title_idx);
    let related: Vec<(u16, &EntryModel)> = model
        .live_untrashed()
        .filter(|(_, entry)| entry.kind.core() == Kind::Login && belongs_domain(entry, domain))
        .collect();
    let same_username = |entry: &EntryModel, wanted: &str| entry.value(field::USERNAME).is_some_and(|existing| existing.eq_ignore_ascii_case(wanted));
    let password_is = |entry: &EntryModel, wanted: &str| entry.value(field::PASSWORD) == Some(wanted);
    let empty_username = |entry: &EntryModel| entry.value(field::USERNAME).is_none_or(str::is_empty);

    let mut existing: Option<(u16, &EntryModel)> = None;
    if as_new {
        existing = None;
    } else if changing {
        let cur = current.as_deref();
        if let Some(cur) = cur {
            let first = find_unique(&related, |entry| password_is(entry, cur) && name.as_deref().is_some_and(|name| same_username(entry, name))).ok()?;
            if first.is_some() {
                existing = first;
            } else {
                let second = find_unique(&related, |entry| password_is(entry, cur)).ok()?;
                if second.is_some() {
                    existing = second;
                }
            }
        }
    } else if signup {
        let first = if let Some(name) = name.as_deref() {
            find_unique(&related, |entry| same_username(entry, name)).ok()?
        } else {
            None
        };
        if first.is_some() {
            existing = first;
        } else {
            let second = find_unique(&related, |entry| empty_username(entry) && password_is(entry, &new_password)).ok()?;
            if second.is_some() {
                existing = second;
            } else {
                if name.is_none() && related.len() == 1 {
                    let about = related[0].1;
                    let direct = belongs_domain(about, domain);
                    if !direct {
                        existing = Some(related[0]);
                    }
                }
            }
        }
    } else if let Some(name) = name.as_deref() {
        let first = find_unique(&related, |entry| same_username(entry, name)).ok()?;
        if first.is_some() {
            existing = first;
        } else {
            let second = find_unique(&related, |entry| empty_username(entry) && password_is(entry, &new_password)).ok()?;
            if second.is_some() {
                existing = second;
            }
        }
    } else {
        let first = find_unique(&related, |entry| password_is(entry, &new_password)).ok()?;
        if first.is_some() {
            existing = first;
        } else if related.len() == 1 {
            existing = Some(related[0]);
        }
    }

    if let Some((key, entry)) = existing {
        let title = entry.value(field::TITLE).unwrap_or("").trim().to_owned();
        let password_changed = entry.value(field::PASSWORD) != Some(new_password.as_str());
        let named = name.is_some() && empty_username(entry);
        if !password_changed && !named {
            return Some((None, SaveExpect::AlreadyHasPassword { key, title }));
        }
        let mut updated = entry.clone();
        updated.remember(seq);
        let mut changes: Vec<ChangeTuple> = Vec::new();
        if password_changed {
            changes.push(change_tuple(field::PASSWORD, Some(new_password.clone()), true));
        }
        if named {
            changes.push(change_tuple(field::USERNAME, name.clone(), false));
        }
        updated.apply(&changes, seq);
        let expect = if password_changed {
            SaveExpect::UpdatedPassword { key, title }
        } else {
            SaveExpect::AddedLogin { key, title }
        };
        return Some((Some(SaveEffect::Updated(key, updated)), expect));
    }

    if name.is_none() && !signup {
        return Some((None, SaveExpect::NeedsUsername));
    }

    let mut title = if title_text.trim().is_empty() { "Login".to_owned() } else { title_text.clone() };
    let mut distinct = as_new;
    let url = site_url(site);
    let place = domain.strip_prefix("www.").unwrap_or(domain).to_owned();
    for _attempt in 0..20 {
        let candidate = entry_from_changes(MKind::Login, &[
            change_tuple(field::TITLE, Some(title.clone()), false),
            change_tuple(field::USERNAME, name.clone(), false),
            change_tuple(field::PASSWORD, Some(new_password.clone()), true),
            change_tuple(field::URLS, Some(url.clone()), false),
        ]);
        let clash: Vec<(u16, &EntryModel)> = model.live_untrashed().filter(|(_, entry)| identity(entry) == identity(&candidate)).collect();
        if clash.len() > 1 {
            return None;
        }
        if clash.is_empty() {
            let changes = vec![
                change_tuple(field::TITLE, Some(title.clone()), false),
                change_tuple(field::USERNAME, name.clone(), false),
                change_tuple(field::PASSWORD, Some(new_password.clone()), true),
                change_tuple(field::URLS, Some(url.clone()), false),
            ];
            return Some((Some(SaveEffect::Created(MKind::Login, changes, title.clone())), SaveExpect::Created { key: None, title }));
        }
        let (clash_key, existing_item) = clash[0];
        let ours = belongs_domain(existing_item, domain) || existing_item.value(field::URLS).is_none_or(|urls| urls.lines().all(|line| line.trim().is_empty()));
        let same_login = empty_username(existing_item)
            || name.is_none()
            || existing_item.value(field::USERNAME).is_some_and(|username| username.eq_ignore_ascii_case(name.as_deref().unwrap_or("")));
        let separate = format!("{title} ({place})");
        if separate != title && (distinct || !ours || !same_login) {
            title = separate;
            distinct = true;
            continue;
        }
        if distinct || !ours || !same_login {
            return Some((Some(SaveEffect::Duplicate), SaveExpect::Duplicate));
        }
        let existing_title = existing_item.value(field::TITLE).unwrap_or("").trim().to_owned();
        let existing_password = existing_item.value(field::PASSWORD);
        let existing_urls: Vec<String> = existing_item.value(field::URLS).unwrap_or("").lines().filter(|line| !line.trim().is_empty()).map(str::to_owned).collect();
        let password_changed = existing_password != Some(new_password.as_str());
        let add_name = empty_username(existing_item) && name.is_some();
        let add_url = !url.is_empty() && existing_urls.iter().all(|known| !known.trim().eq_ignore_ascii_case(url.trim()));
        if !password_changed && !add_name && !add_url {
            return Some((None, SaveExpect::AlreadyHasPassword { key: clash_key, title: existing_title }));
        }
        let mut updated = existing_item.clone();
        updated.remember(seq);
        let mut changes: Vec<ChangeTuple> = Vec::new();
        if password_changed {
            changes.push(change_tuple(field::PASSWORD, Some(new_password.clone()), true));
        }
        if add_name {
            changes.push(change_tuple(field::USERNAME, name.clone(), false));
        }
        if add_url {
            let mut urls = existing_urls;
            urls.push(url.clone());
            changes.push(change_tuple(field::URLS, Some(urls.join("\n")), false));
        }
        updated.apply(&changes, seq);
        let expect = if password_changed {
            SaveExpect::UpdatedPassword { key: clash_key, title: existing_title }
        } else {
            SaveExpect::AddedLogin { key: clash_key, title: existing_title }
        };
        return Some((Some(SaveEffect::Updated(clash_key, updated)), expect));
    }
    None
}

fn entry_from_changes(kind: MKind, changes: &[ChangeTuple]) -> EntryModel {
    let mut entry = EntryModel::new(kind);
    entry.apply(changes, 0);
    entry
}

fn row_snapshot(device: &DeviceModel) -> Vec<(u16, StoredRow)> {
    let mut rows = Vec::new();
    for (key, siblings) in &device.rows {
        for row in siblings {
            rows.push((*key, row.clone()));
        }
    }
    rows
}

type SharedState = (BTreeMap<u16, GroupModel>, BTreeMap<String, BTreeSet<u16>>, BTreeMap<String, u64>);

fn merge_shared(left: &DeviceModel, right: &DeviceModel) -> SharedState {
    let mut groups = BTreeMap::new();
    let group_keys: BTreeSet<u16> = left.groups.keys().chain(right.groups.keys()).copied().collect();
    for key in group_keys {
        let group = match (left.groups.get(&key), right.groups.get(&key)) {
            (Some(a), Some(b)) => {
                if a == b {
                    a.clone()
                } else {
                    GroupModel { name: merge_slot(&a.name, &b.name), purged: a.purged || b.purged }
                }
            }
            (Some(a), None) => a.clone(),
            (None, Some(b)) => b.clone(),
            (None, None) => unreachable!(),
        };
        groups.insert(key, group);
    }
    let mut record_seqs: BTreeMap<String, u64> = left.record_seqs.clone();
    for (name, seq) in &right.record_seqs {
        let current = record_seqs.entry(name.clone()).or_insert(0);
        if *seq > *current {
            *current = *seq;
        }
    }
    let mut records: BTreeMap<String, BTreeSet<u16>> = BTreeMap::new();
    let names: BTreeSet<&String> = left.records.keys().chain(right.records.keys()).collect();
    for name in names {
        let left_seq = left.record_seqs.get(name).copied().unwrap_or(0);
        let right_seq = right.record_seqs.get(name).copied().unwrap_or(0);
        let keys = if right_seq > left_seq {
            right.records.get(name).cloned().unwrap_or_default()
        } else if left_seq > right_seq {
            left.records.get(name).cloned().unwrap_or_default()
        } else {
            let mut keys = left.records.get(name).cloned().unwrap_or_default();
            if let Some(more) = right.records.get(name) {
                keys.extend(more.iter().copied());
            }
            keys
        };
        records.insert(name.clone(), keys);
    }
    (groups, records, record_seqs)
}

fn merge_entries(items: Vec<EntryModel>) -> EntryModel {
    let mut iter = items.into_iter();
    let Some(first) = iter.next() else {
        panic!("merged entries must not be empty");
    };
    let rest: Vec<EntryModel> = iter.collect();
    let kind = first.kind;
    for other in &rest {
        assert_eq!(other.kind, kind, "merged entries must be of one kind");
    }
    if first.purged || rest.iter().any(|item| item.purged) {
        let mut entry = EntryModel::new(kind);
        entry.purge();
        return entry;
    }
    let mut fields = first.fields.clone();
    let mut options = first.options.clone();
    let mut group = first.group.clone();
    let mut trashed = first.trashed.clone();
    let mut history = first.history.clone();
    let mut sides = vec![(first.content(), first.fields.clone(), first.options_snapshot())];
    for other in rest {
        for (name, slot) in &other.fields {
            let merged = match fields.get(name) {
                Some(ours) => merge_slot(ours, slot),
                None => slot.clone(),
            };
            fields.insert(name.clone(), merged);
        }
        for (name, slot) in &other.options {
            let merged = match options.get(name) {
                Some(ours) => merge_option(ours, slot),
                None => slot.clone(),
            };
            options.insert(name.clone(), merged);
        }
        group = merge_group(&group, &other.group);
        trashed = merge_trash(&trashed, &other.trashed);
        sides.push((other.content(), other.fields.clone(), other.options_snapshot()));
        history.extend(other.history);
    }
    let merged_content: BTreeMap<String, Val> = fields
        .iter()
        .filter_map(|(name, slot)| slot.value.as_ref().map(|value| (name.clone(), value.clone())))
        .collect();
    for (content, side_fields, side_options) in &sides {
        if content.is_empty() || *content == merged_content {
            continue;
        }
        let replaced = fields
            .iter()
            .filter(|(name, slot)| side_fields.get(*name).map(|side| side.seq) != Some(slot.seq))
            .map(|(_, slot)| slot.seq)
            .max();
        if let Some(seq) = replaced {
            history.push(ModelVersion { seq, content: content.clone(), options: side_options.clone() });
        }
    }
    history.sort_by(|a, b| (a.seq, &a.content, &a.options).cmp(&(b.seq, &b.content, &b.options)));
    let mut seen: Vec<(BTreeMap<String, Val>, BTreeMap<String, String>)> = Vec::new();
    history.retain(|version| {
        let key = (version.content.clone(), version.options.clone());
        if seen.contains(&key) {
            false
        } else {
            seen.push(key);
            true
        }
    });
    if history.len() > 10 {
        let excess = history.len() - 10;
        history.drain(..excess);
    }
    EntryModel { kind, fields, options, group, trashed, history, purged: false }
}

const FORMAT_SOURCES: [&str; 7] = ["Chrome", "Firefox", "Apple Passwords", "1Password", "KeePassXC", "Bitwarden", "Bitwarden"];

fn csv_cell(text: &str) -> String {
    if text.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_owned()
    }
}

fn import_file(format: u8, title: &str, username: &str, password: &str, url: &str) -> Vec<u8> {
    match format % 7 {
        0 => format!(
            "name,url,username,password,note\n{},{},{},{},\n",
            csv_cell(title),
            csv_cell(url),
            csv_cell(username),
            csv_cell(password)
        ),
        1 => format!(
            "\"url\",\"username\",\"password\",\"httpRealm\",\"formActionOrigin\",\"guid\",\"timeCreated\",\"timeLastUsed\",\"timePasswordChanged\"\r\n\"{}\",\"{}\",\"{}\",\"\",\"\",\"{{11111111-1111-4111-8111-111111111111}}\",\"0\",\"0\",\"0\"\r\n",
            url.replace('"', "\"\""),
            username.replace('"', "\"\""),
            password.replace('"', "\"\"")
        ),
        2 => format!(
            "Title,URL,Username,Password,Notes,OTPAuth\n{},{},{},{},,\n",
            csv_cell(title),
            csv_cell(url),
            csv_cell(username),
            csv_cell(password)
        ),
        3 => format!(
            "Title,Url,Username,Password,OTPAuth,Favorite,Archived,Tags,Notes\n{},{},{},{},,false,false,,\n",
            csv_cell(title),
            csv_cell(url),
            csv_cell(username),
            csv_cell(password)
        ),
        4 => format!(
            "\"Group\",\"Title\",\"Username\",\"Password\",\"URL\",\"Notes\",\"TOTP\",\"Icon\",\"Last Modified\",\"Created\"\n\"\",\"{}\",\"{}\",\"{}\",\"{}\",\"\",\"\",\"0\",\"2026-12-16T22:02:46Z\",\"2026-12-16T22:02:46Z\"\n",
            title.replace('"', "\"\""),
            username.replace('"', "\"\""),
            password.replace('"', "\"\""),
            url.replace('"', "\"\"")
        ),
        5 => format!(
            "folder,favorite,type,name,notes,fields,reprompt,login_uri,login_username,login_password,login_totp\n0,0,login,{},,,0,{},{},{},\n",
            csv_cell(title),
            csv_cell(url),
            csv_cell(username),
            csv_cell(password)
        ),
        _ => format!(
            "{{\"encrypted\":false,\"folders\":[],\"items\":[{{\"id\":\"11111111-1111-4111-8111-111111111111\",\"type\":1,\"name\":{},\"notes\":\"\",\"login\":{{\"username\":{},\"password\":{},\"uris\":[{{\"uri\":{}}}]}}}}]}}",
            serde_json::to_string(title).unwrap(),
            serde_json::to_string(username).unwrap(),
            serde_json::to_string(password).unwrap(),
            serde_json::to_string(url).unwrap()
        ),
    }
    .into_bytes()
}

fn import_format(format: u8) -> tessera_core::import::Format {
    use tessera_core::import::Format;
    match format % 7 {
        0 => Format::ChromeCsv,
        1 => Format::FirefoxCsv,
        2 => Format::AppleCsv,
        3 => Format::OnePasswordCsv,
        4 => Format::KeePassCsv,
        5 => Format::BitwardenCsv,
        _ => Format::BitwardenJson,
    }
}

fn import_draft_fields(format: u8, title: &str, username: &str, password: &str, site: u8) -> Vec<ChangeTuple> {
    let url = site_url(site);
    let title = if format % 7 == 1 {
        SITES[(site as usize) % SITES.len()].to_owned()
    } else {
        title.trim().to_owned()
    };
    let mut changes = vec![change_tuple(field::TITLE, Some(title), false)];
    if !username.trim().is_empty() {
        changes.push(change_tuple(field::USERNAME, Some(username.trim().to_owned()), false));
    }
    changes.push(change_tuple(field::PASSWORD, Some(password.to_owned()), true));
    changes.push(change_tuple(field::URLS, Some(url), false));
    changes
}

fn login_match_keys(kind: MKind, fields: &[ChangeTuple]) -> Vec<String> {
    if kind.core() != Kind::Login {
        return Vec::new();
    }
    let text = |name: &str| {
        fields
            .iter()
            .find(|(field_name, _, _)| field_name == name)
            .and_then(|(_, value, _)| value.clone())
            .unwrap_or_default()
            .trim()
            .to_lowercase()
    };
    let username = text(field::USERNAME);
    let title = text(field::TITLE);
    let site_title = if username.is_empty() { title.clone() } else { String::new() };
    let urls = fields.iter().find(|(name, _, _)| name == field::URLS).and_then(|(_, value, _)| value.clone()).unwrap_or_default();
    let mut tokens = BTreeSet::new();
    for line in urls.lines().map(str::trim).filter(|line| !line.is_empty()) {
        if let Some(package) = line.strip_prefix("androidapp://") {
            tokens.insert(format!("app:{}", package.to_lowercase()));
        } else {
            tokens.insert(format!("web:{}", site_base(line)));
        }
    }
    if tokens.is_empty() {
        vec![format!("plain|{username}|{title}")]
    } else {
        tokens.into_iter().map(|site| format!("{site}|{username}|{site_title}")).collect()
    }
}

fn entry_match_fields(entry: &EntryModel) -> Vec<ChangeTuple> {
    entry.content().into_iter().map(|(name, value)| (name, Some(value.text), value.protected)).collect()
}

fn find_conflict(model: &DeviceModel, draft: &[ChangeTuple], kind: MKind) -> Option<Option<(u16, EntryModel)>> {
    let draft_values: BTreeMap<String, String> = draft.iter().filter_map(|(name, value, _)| value.clone().map(|text| (name.clone(), text))).collect();
    let draft_keys: BTreeSet<String> = login_match_keys(kind, draft).into_iter().collect();
    let mut matches = Vec::new();
    for (key, entry) in model.live_untrashed() {
        let content: BTreeMap<String, String> = entry.content().into_iter().map(|(name, value)| (name, value.text)).collect();
        if entry.kind == kind && content == draft_values {
            return Some(Some((u16::MAX, entry.clone())));
        }
        let entry_fields = entry_match_fields(entry);
        let keys: BTreeSet<String> = login_match_keys(entry.kind, &entry_fields).into_iter().collect();
        if !draft_keys.is_empty() && !keys.is_disjoint(&draft_keys) {
            matches.push((key, entry.clone()));
        }
    }
    if matches.len() > 1 { None } else { Some(matches.into_iter().next()) }
}

#[derive(Debug)]
struct ImportSim {
    created: Option<EntryModel>,
    updated: Option<(u16, EntryModel)>,
    expect: Expect,
}

fn rename_title(model: &DeviceModel, kind: MKind, changes: &[ChangeTuple], source: &str) -> Vec<ChangeTuple> {
    let title = changes
        .iter()
        .find(|(name, _, _)| name == field::TITLE)
        .and_then(|(_, value, _)| value.clone())
        .unwrap_or_default();
    let base = if title.trim().is_empty() { "Untitled".to_owned() } else { title.trim().to_owned() };
    let taken: BTreeSet<(MKind, String, String)> = model.live_untrashed().map(|(_, entry)| identity(entry)).collect();
    for index in 0..usize::MAX {
        let name = match index {
            0 => format!("{base} ({source})"),
            number => format!("{base} ({source} {})", number + 1),
        };
        let own = change_tuple(field::TITLE, Some(name), false);
        let mut candidate = changes.to_vec();
        if let Some(slot) = candidate.iter_mut().find(|(field_name, _, _)| field_name == field::TITLE) {
            *slot = own;
        } else {
            candidate.push(own);
        }
        let entry = entry_from_changes(kind, &candidate);
        if !taken.contains(&identity(&entry)) {
            return candidate;
        }
        if index > 1000 {
            break;
        }
    }
    changes.to_vec()
}

#[allow(clippy::too_many_arguments)]
fn simulate_import(
    state: &ModelState,
    device: u8,
    format: u8,
    choice: u8,
    conflict_flag: bool,
    title_idx: u8,
    username_idx: u8,
    password_idx: u8,
    site: u8,
    seq: u64,
) -> Option<ImportSim> {
    let model = &state.devices[device as usize];
    let title = val(title_idx);
    let username = val(username_idx);
    let password = val(password_idx);
    let _ = conflict_flag;
    let changes = import_draft_fields(format, &title, &username, &password, site);
    let source = FORMAT_SOURCES[(format % 7) as usize];
    let find = find_conflict(model, &changes, MKind::Login)?;
    match find {
        Some((u16::MAX, _)) => Some(ImportSim {
            created: None,
            updated: None,
            expect: Expect::Import { added: 0, replaced: 0, copied: 0, skipped_user: 0, skipped_copies: 1, skipped_recycle: 0 },
        }),
        None => {            let final_changes = if model.live_untrashed().any(|(_, entry)| {
                let candidate = entry_from_changes(MKind::Login, &changes);
                identity(entry) == identity(&candidate)
            }) {
                rename_title(model, MKind::Login, &changes, source)
            } else {
                changes.clone()
            };
            let mut entry = EntryModel::new(MKind::Login);
            entry.apply(&final_changes, seq);
            Some(ImportSim {
                created: Some(entry),
                updated: None,
                expect: Expect::Import { added: 1, replaced: 0, copied: 0, skipped_user: 0, skipped_copies: 0, skipped_recycle: 0 },
            })
        }
        Some((key, existing)) => {
            let choice = choice % 3;
            match choice {
                0 => {
                    let final_changes = rename_title(model, MKind::Login, &changes, source);
                    let mut entry = EntryModel::new(MKind::Login);
                    entry.apply(&final_changes, seq);
                    Some(ImportSim {
                        created: Some(entry),
                        updated: None,
                        expect: Expect::Import { added: 0, replaced: 0, copied: 1, skipped_user: 0, skipped_copies: 0, skipped_recycle: 0 },
                    })
                }
                1 => {
                    let mut updated = existing.clone();
                    updated.remember(seq);
                    updated.apply(&changes, seq);
                    Some(ImportSim {
                        created: None,
                        updated: Some((key, updated)),
                        expect: Expect::Import { added: 0, replaced: 1, copied: 0, skipped_user: 0, skipped_copies: 0, skipped_recycle: 0 },
                    })
                }
                _ => Some(ImportSim {
                    created: None,
                    updated: None,
                    expect: Expect::Import { added: 0, replaced: 0, copied: 0, skipped_user: 1, skipped_copies: 0, skipped_recycle: 0 },
                }),
            }
        }
    }
}

fn apply_import_model(state: &mut ModelState, action: &Action, seq: u64) {
    let Action::Import { device, format, choice, conflict, title, username, password, site } = action else {
        unreachable!()
    };
    let sim = simulate_import(state, *device, *format, *choice, *conflict, *title, *username, *password, *site, seq).expect("preconditions reject ambiguous imports");
    state.expect = sim.expect;
    if let Some(entry) = sim.created {
        let key = state.next_id;
        state.next_id += 1;
        state.current_mut(*device).create_entry(key, entry);
    }
    if let Some((key, entry)) = sim.updated {
        state.current_mut(*device).store_written(key, entry);
    }
}

fn change_core(changes: &[ChangeTuple]) -> Vec<Change> {
    changes
        .iter()
        .map(|(name, value, protected)| Change { name: name.clone(), value: value.clone(), protected: *protected })
        .collect()
}

fn panic_text(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(text) = payload.downcast_ref::<String>() {
        text.clone()
    } else if let Some(text) = payload.downcast_ref::<&str>() {
        (*text).to_owned()
    } else {
        "panic without a message".to_owned()
    }
}

struct Sut {
    devices: Vec<Device>,
    ids: HashMap<u16, Id>,
    reverse_ids: HashMap<Id, u16>,
    group_ids: HashMap<u16, Id>,
    reverse_groups: HashMap<Id, u16>,
    history_stamps: HashMap<(u16, u64), tessera_core::clock::Stamp>,
    last_ref: RefCell<Option<ModelState>>,
}

impl Sut {
    fn bind(&mut self, key: u16, id: Id) {
        self.ids.insert(key, id);
        self.reverse_ids.insert(id, key);
    }

    fn bind_group(&mut self, key: u16, id: Id) {
        self.group_ids.insert(key, id);
        self.reverse_groups.insert(id, key);
    }

    fn id(&self, key: u16) -> Id {
        *self.ids.get(&key).unwrap_or_else(|| panic!("no real id for entry {key}"))
    }

    fn group_id(&self, key: u16) -> Id {
        *self.group_ids.get(&key).unwrap_or_else(|| panic!("no real id for group {key}"))
    }

    fn snapshot_device(&mut self, device: usize) -> BTreeMap<Id, Item> {
        self.devices[device]
            .vault()
            .items()
            .unwrap()
            .filter(|item| item.kind != Kind::Group && !item.kind.is_record())
            .map(|item| (item.id, item.clone()))
            .collect()
    }
}

fn actual_content(item: &Item) -> BTreeMap<String, Val> {
    item.fields
        .iter()
        .filter(|(name, _)| !matches!(name.as_str(), field::GROUP | field::TRASHED))
        .filter_map(|(name, field)| {
            field.value.as_ref().map(|value| (name.clone(), Val { text: value.clone(), protected: field.protected }))
        })
        .collect()
}

fn actual_version_content(version: &tessera_core::item::Version) -> BTreeMap<String, Val> {
    version
        .fields
        .iter()
        .map(|(name, value)| (name.clone(), Val { text: value.value.clone(), protected: value.protected }))
        .collect()
}

impl StateMachineTest for CoreMachine {
    type SystemUnderTest = Sut;
    type Reference = CoreMachine;

    fn init_test(ref_state: &ModelState) -> Self::SystemUnderTest {
        let count = ref_state.devices.len();
        let mut devices = vec![Device::founder("d0")];
        for index in 1..count {
            devices.push(Device::join(&format!("d{index}"), &devices[0]));
        }
        for device in &mut devices[1..] {
            device.unlock();
        }
        let claims: Vec<Vec<u8>> = (0..count)
            .map(|index| {
                let name = format!("d{index}");
                devices[0]
                    .vault()
                    .sign_claim(Claim::Add { fingerprint: fingerprint(&name), name, kind: if index == 0 { DeviceKind::Desktop } else { DeviceKind::Mobile } })
                    .unwrap()
            })
            .collect();
        devices[0].vault().add_statements(&claims).unwrap();
        for index in 1..count {
            let (client, server) = pair_slice(&mut devices, index, 0);
            sync(client, server);
        }
        let mut sut = Sut {
            devices,
            ids: HashMap::new(),
            reverse_ids: HashMap::new(),
            group_ids: HashMap::new(),
            reverse_groups: HashMap::new(),
            history_stamps: HashMap::new(),
            last_ref: RefCell::new(Some(ref_state.clone())),
        };
        compare_all(&mut sut, ref_state);
        sut
    }

    fn apply(mut sut: Self::SystemUnderTest, ref_state: &ModelState, transition: Action) -> Self::SystemUnderTest {
        let old_ref = sut.last_ref.borrow().clone().expect("previous model state");
        std::thread::sleep(Duration::from_millis(2));
        let expect = ref_state.expect.clone();
        match &transition {
            Action::Create { device, kind, title, a, b, site } => {                let index = *device as usize;
                let kind = MKind::from_index(*kind);
                let changes = create_changes(kind, &val(*title), &val(*a), &val(*b), *site);
                let before = sut.snapshot_device(index);
                let result = sut.devices[index].vault().create_item(kind.core(), &change_core(&changes));
                match &expect {
                    Expect::Ok => {
                        let id = result.expect("create should succeed");
                        let key = old_ref.next_id;
                        sut.bind(key, id);
                        let _ = changed_keys(&mut sut, &before, index);
                        assert_only_changed(&mut sut, &before, index, [key], "create");
                    }
                    Expect::Error => assert!(result.is_err(), "create should be rejected as a duplicate"),
                    _ => {}
                }
            }
            Action::EditField { device, entry, field: field_index, value } => {
                let index = *device as usize;
                let name = EDIT_FIELDS[(*field_index as usize) % EDIT_FIELDS.len()];
                let text = val(*value);
                let changes = vec![change_tuple(name, Some(text), is_secret(name))];
                let id = sut.id(*entry);
                let before = sut.snapshot_device(index);
                let result = sut.devices[index].vault().update(id, &change_core(&changes));
                assert_expect_ok(result, &expect, "update");
                if !matches!(&expect, Expect::Error) {
                    assert_only_changed(&mut sut, &before, index, [*entry], "update");
                }
            }
            Action::EditLoaded { device, entry, field: field_index, value } => {
                let index = *device as usize;
                let name = EDIT_FIELDS[(*field_index as usize) % EDIT_FIELDS.len()];
                let changes = vec![change_tuple(name, Some(val(*value)), is_secret(name))];
                let id = sut.id(*entry);
                let revision = {
                    let vault = sut.devices[index].vault();
                    let item = vault.item(id).unwrap();
                    tessera_core::item::revision(item)
                };
                let before = sut.snapshot_device(index);
                let result = sut.devices[index].vault().update_loaded(id, &revision, &change_core(&changes));
                assert_expect_ok(result, &expect, "update_loaded");
                if !matches!(&expect, Expect::Error) {
                    assert_only_changed(&mut sut, &before, index, [*entry], "action");
                }
            }
            Action::SetOption { device, entry, value } => {
                let index = *device as usize;
                let name = tessera_core::item::option::MARKDOWN;
                let change = match *value {
                    0 => Change::set(name, tessera_core::item::option::OFF),
                    1 => Change::set(name, tessera_core::item::option::ON),
                    _ => Change::clear(name),
                };
                let id = sut.id(*entry);
                let before = sut.snapshot_device(index);
                let result = sut.devices[index].vault().update(id, &[change]);
                assert_expect_ok(result, &expect, "option");
                if !matches!(&expect, Expect::Error) {
                    assert_only_changed(&mut sut, &before, index, [*entry], "option");
                }
            }
            Action::EditSeveral { device, entry, title, username, password } => {
                let index = *device as usize;
                let changes = vec![
                    change_tuple(field::TITLE, Some(val(*title)), false),
                    change_tuple(field::USERNAME, Some(val(*username)), false),
                    change_tuple(field::PASSWORD, Some(val(*password)), true),
                ];
                let id = sut.id(*entry);
                let before = sut.snapshot_device(index);
                let result = sut.devices[index].vault().update(id, &change_core(&changes));
                assert_expect_ok(result, &expect, "update_several");
                if !matches!(&expect, Expect::Error) {
                    assert_only_changed(&mut sut, &before, index, [*entry], "action");
                }
            }
            Action::Rename { device, entry, title } => {
                let index = *device as usize;
                let changes = vec![change_tuple(field::TITLE, Some(val(*title)), false)];
                let id = sut.id(*entry);
                let before = sut.snapshot_device(index);
                let result = sut.devices[index].vault().update(id, &change_core(&changes));
                assert_expect_ok(result, &expect, "rename");
                if !matches!(&expect, Expect::Error) {
                    assert_only_changed(&mut sut, &before, index, [*entry], "action");
                }
            }
            Action::AddWebsite { device, entry, site } => {
                let index = *device as usize;
                let id = sut.id(*entry);
                let current = sut.devices[index].vault().item(id).unwrap().value(field::URLS).unwrap_or("").to_owned();
                let url = site_url(*site);
                let mut urls: Vec<String> = current.lines().map(str::to_owned).filter(|line| !line.is_empty()).collect();
                if !urls.iter().any(|known| known.eq_ignore_ascii_case(&url)) {
                    urls.push(url);
                }
                let changes = vec![change_tuple(field::URLS, Some(urls.join("\n")), false)];
                let before = sut.snapshot_device(index);
                sut.devices[index].vault().update(id, &change_core(&changes)).expect("add website");
                assert_only_changed(&mut sut, &before, index, [*entry], "action");
            }
            Action::RemoveWebsite { device, entry, site } => {
                let index = *device as usize;
                let id = sut.id(*entry);
                let current = sut.devices[index].vault().item(id).unwrap().value(field::URLS).unwrap_or("").to_owned();
                let url = site_url(*site);
                let urls: Vec<String> = current.lines().map(str::to_owned).filter(|line| !line.is_empty() && !line.eq_ignore_ascii_case(&url)).collect();
                let changes = vec![change_tuple(field::URLS, Some(urls.join("\n")), false)];
                let before = sut.snapshot_device(index);
                sut.devices[index].vault().update(id, &change_core(&changes)).expect("remove website");
                assert_only_changed(&mut sut, &before, index, [*entry], "action");
            }
            Action::MoveToGroup { device, entry, group } => {
                let index = *device as usize;
                let id = sut.id(*entry);
                let target = group.map(|key| sut.group_id(key));
                let before = sut.snapshot_device(index);
                let result = sut.devices[index].vault().move_to(id, target);
                assert_expect_ok(result, &expect, "move_to");
                assert_only_changed(&mut sut, &before, index, [*entry], "action");
            }
            Action::MoveMany { device, first, second, group } => {
                let index = *device as usize;
                let target = group.map(|key| sut.group_id(key));
                let first_id = sut.id(*first);
                let second_id = sut.id(*second);
                let before = sut.snapshot_device(index);
                let changed = sut.devices[index].vault().move_each(&[(first_id, target), (second_id, target)]).expect("move_many");
                let expected = old_ref.devices[index]
                    .entries
                    .iter()
                    .filter(|(key, entry)| !entry.purged && (**key == *first || **key == *second) && entry.group.value != *group)
                    .count();
                assert_eq!(changed, expected, "move_many changed count differs");
                assert_only_changed(&mut sut, &before, index, [*first, *second], "move_many");
            }
            Action::CreateGroup { device, name } => {
                let index = *device as usize;
                let group_name = GROUP_NAMES[(*name as usize) % GROUP_NAMES.len()];
                let result = sut.devices[index].vault().create_group(group_name);
                match &expect {
                    Expect::Ok => {
                        let id = result.expect("create group");
                        let key = old_ref.next_id;
                        sut.bind_group(key, id);
                    }
                    Expect::Error => assert!(result.is_err(), "create group should fail"),
                    _ => {}
                }
            }
            Action::RenameGroup { device, group, name } => {
                let index = *device as usize;
                let id = sut.group_id(*group);
                let group_name = GROUP_NAMES[(*name as usize) % GROUP_NAMES.len()];
                let result = sut.devices[index].vault().rename_group(id, group_name);
                assert_expect_ok(result, &expect, "rename_group");
            }
            Action::DeleteGroup { device, group, mode, target } => {
                let index = *device as usize;
                let id = sut.group_id(*group);
                let destination = if *mode == 1 { GroupTarget::Group(target.map(|key| sut.group_id(key))) } else if *mode == 2 { GroupTarget::Trash } else { GroupTarget::Group(None) };
                let before = sut.snapshot_device(index);
                let moved = sut.devices[index].vault().delete_group(id, destination).expect("delete_group");
                let allowed: Vec<u16> = old_ref.devices[index]
                    .entries
                    .iter()
                    .filter(|(_, entry)| !entry.purged && entry.group.value == Some(*group))
                    .map(|(key, _)| *key)
                    .collect();
                let expected = old_ref.devices[index]
                    .entries
                    .iter()
                    .filter(|(_, entry)| !entry.purged && entry.group.value == Some(*group) && entry.trashed.value.is_none())
                    .count();
                assert_eq!(moved, expected, "delete_group moved count differs");
                assert_only_changed(&mut sut, &before, index, allowed, "delete_group");
            }
            Action::Trash { device, entry } => {
                let index = *device as usize;
                let id = sut.id(*entry);
                let before = sut.snapshot_device(index);
                sut.devices[index].vault().trash_item(id).expect("trash");
                assert_only_changed(&mut sut, &before, index, [*entry], "action");
            }
            Action::TrashMany { device, first, second } => {
                let index = *device as usize;
                let first_id = sut.id(*first);
                let second_id = sut.id(*second);
                let before = sut.snapshot_device(index);
                let trashed = sut.devices[index].vault().trash_many(&[first_id, second_id]).expect("trash_many");
                assert_eq!(trashed, 2, "trash_many trashed a different number of entries");
                assert_only_changed(&mut sut, &before, index, [*first, *second], "trash_many");
            }
            Action::RestoreTrash { device, entry } => {
                let index = *device as usize;
                let id = sut.id(*entry);
                let before = sut.snapshot_device(index);
                let result = sut.devices[index].vault().restore_item(id);
                assert_expect_ok(result, &expect, "restore_item");
                if !matches!(&expect, Expect::Error) {
                    assert_only_changed(&mut sut, &before, index, [*entry], "action");
                } else {
                    assert_eq!(sut.snapshot_device(index), before);
                }
            }
            Action::Purge { device, entry } => {
                let index = *device as usize;
                let id = sut.id(*entry);
                sut.devices[index].vault().purge_item(id).expect("purge");
                assert!(sut.devices[index].vault().item(id).is_err(), "a purged entry must be gone");
            }
            Action::Advance { device, .. } => {
                let index = *device as usize;
                let now = tessera_core::clock::now_millis() + ref_state.fake_days * DAY;
                let expected_purged_keys: Vec<u16> = old_ref.devices[index]
                    .entries
                    .iter()
                    .filter(|(_, entry)| {
                        !entry.purged
                            && entry.trashed.value.is_some_and(|day| ref_state.fake_days.saturating_sub(day) >= 30)
                            && ref_state.devices[index].entries.values().any(|now_entry| now_entry.purged && !entry.purged)
                    })
                    .map(|(key, _)| *key)
                    .collect();
                let expected_purged: Vec<u16> = old_ref.devices[index]
                    .entries
                    .iter()
                    .filter(|(key, entry)| {
                        !entry.purged
                            && entry.trashed.value.is_some_and(|day| ref_state.fake_days.saturating_sub(day) >= 30)
                            && ref_state.devices[index].entries.get(key).is_some_and(|now_entry| now_entry.purged)
                    })
                    .map(|(key, _)| *key)
                    .collect();
                let purged_count = sut.devices[index].vault().purge_expired(now).expect("purge_expired");
                assert_eq!(purged_count, expected_purged.len(), "purge_expired purged a different number of entries");
                for key in &expected_purged {
                    if let Some(id) = sut.ids.get(key) {
                        assert!(sut.devices[index].vault().item(*id).is_err(), "expired entry {key} is still readable");
                    }
                }
                let _ = expected_purged_keys;
            }
            Action::RestoreVersion { device, entry, seq: version } => {
                let index = *device as usize;
                let id = sut.id(*entry);
                let stamp = *sut.history_stamps.get(&(*entry, *version)).unwrap_or_else(|| panic!("no real stamp for history {entry}/{version}"));
                let expected = ref_state.devices[index].entries[entry].content();
                let before = sut.snapshot_device(index);
                sut.devices[index].vault().restore_version(id, stamp).expect("restore_version");
                assert_only_changed(&mut sut, &before, index, [*entry], "action");
                let restored = sut.devices[index].vault().item(id).unwrap();
                assert_eq!(actual_content(restored), expected, "restored fields differ from the chosen version");
            }
            Action::OpenVersion { device, entry, seq: version } => {
                let index = *device as usize;
                let id = sut.id(*entry);
                let expected = ref_state.devices[index].entries[entry].history.iter().find(|v| v.seq == *version).unwrap().content.clone();
                let item = sut.devices[index].vault().item(id).unwrap().clone();
                let stamp = *sut.history_stamps.get(&(*entry, *version)).unwrap_or_else(|| panic!("no real stamp for history {entry}/{version}"));
                let found = item.history.iter().find(|candidate| candidate.stamp == stamp).expect("version missing");
                assert_eq!(actual_version_content(found), expected, "opened version differs");
            }
            Action::AttachTotp { device, entry, which } => {
                let index = *device as usize;
                let id = sut.id(*entry);
                let changes = vec![change_tuple(field::TOTP, Some(totp_text(*which).to_owned()), true)];
                let before = sut.snapshot_device(index);
                sut.devices[index].vault().update(id, &change_core(&changes)).expect("attach totp");
                assert_only_changed(&mut sut, &before, index, [*entry], "action");
            }
            Action::AttachTotpNew { device, which } => {
                let index = *device as usize;
                let title = if which % 2 == 0 { "Example" } else { "Other" };
                let username = if which % 2 == 0 { "alice" } else { "bob" };
                let changes = vec![
                    change_tuple(field::TITLE, Some(title.to_owned()), false),
                    change_tuple(field::USERNAME, Some(username.to_owned()), false),
                    change_tuple(field::TOTP, Some(totp_text(*which).to_owned()), true),
                ];
                let before = sut.snapshot_device(index);
                let result = sut.devices[index].vault().create_item(Kind::Login, &change_core(&changes));
                match &expect {
                    Expect::Ok => {
                        let id = result.expect("create totp entry");
                        sut.bind(old_ref.next_id, id);
                        assert_only_changed(&mut sut, &before, index, [old_ref.next_id], "attach totp new");
                    }
                    Expect::Error => assert!(result.is_err()),
                    _ => {}
                }
            }
            Action::Save { device, site, title, username, password, current, changing, signup, as_new } => {
                let index = *device as usize;
                let title_text = val(*title);
                let username_text = val(*username);
                let username_trim = username_text.trim();
                let request = SaveRequest {
                    target: Target { domain: Some(SITES[(*site as usize) % SITES.len()].to_owned()), ..Target::default() },
                    title: title_text,
                    username: (!username_trim.is_empty()).then(|| username_trim.to_owned()),
                    password: zeroize::Zeroizing::new(val(*password)),
                    current: changing.then(|| zeroize::Zeroizing::new(val(*current))),
                    signup: *signup,
                    changing: *changing,
                    picked: None,
                    as_new: *as_new,
                    group: None,
                    update: None,
                    id: None,
                };
                let before = sut.snapshot_device(index);
                let result = sut.devices[index].vault().save_login(&request);
                match &expect {
                    Expect::Save(SaveExpect::Duplicate) => assert!(matches!(result, Err(Error::Duplicate { .. })), "save should be rejected as duplicate, got {result:?}"),
                    Expect::Save(SaveExpect::NeedsUsername) => {
                        assert!(matches!(&result, Err(Error::Invalid(message)) if message == "a login needs a username"), "save should ask for a username, got {result:?}");
                        assert_eq!(sut.snapshot_device(index), before, "a rejected save must change nothing");
                    }
                    Expect::Save(expected) => {
                        let outcome = result.expect("save_login should succeed");
                        match (expected, &outcome) {
                            (SaveExpect::Created { key, title }, SaveOutcome::Created { id, title: got }) => {
                                assert_eq!(title, got, "created title mismatch");
                                sut.bind(key.unwrap(), *id);
                                assert_only_changed(&mut sut, &before, index, [key.unwrap()], "save created");
                            }
                            (SaveExpect::UpdatedPassword { key, title }, SaveOutcome::UpdatedPassword { id, title: got }) => {
                                assert_eq!(title, got, "updated title mismatch");
                                assert_eq!(*id, sut.id(*key), "updated wrong entry");
                                assert_only_changed(&mut sut, &before, index, [*key], "save update");
                            }
                            (SaveExpect::AddedLogin { key, title }, SaveOutcome::AddedLogin { id, title: got }) => {
                                assert_eq!(title, got);
                                assert_eq!(*id, sut.id(*key));
                                assert_only_changed(&mut sut, &before, index, [*key], "save update");
                            }
                            (SaveExpect::AlreadyHasPassword { key, title }, SaveOutcome::AlreadyHasPassword { id, title: got }) => {
                                assert_eq!(title, got);
                                assert_eq!(*id, sut.id(*key));
                                assert_eq!(sut.snapshot_device(index), before, "AlreadyHasPassword must change nothing");
                            }
                            (expected, got) => panic!("save outcome mismatch: expected {expected:?}, got {got:?}"),
                        }
                    }
                    other => panic!("unexpected save expectation {other:?}"),
                }
            }
            Action::Import { device, format, choice, conflict, title, username, password, site } => {
                let index = *device as usize;
                let title_text = val(*title);
                let username_text = val(*username);
                let password_text = val(*password);
                let url = site_url(*site);
                let bytes = import_file(*format, &title_text, &username_text, &password_text, &url);
                let parsed = tessera_core::import::read(import_format(*format), &bytes, None).expect("generated import file must parse");
                let choice_value = match choice % 3 {
                    0 => tessera_core::ConflictChoice::KeepBoth,
                    1 => tessera_core::ConflictChoice::Replace,
                    _ => tessera_core::ConflictChoice::Skip,
                };
                let choices = tessera_core::ImportChoices { keys: None, conflicts: BTreeMap::new(), default_conflict: choice_value };
                let before_ids: BTreeSet<Id> = sut.devices[index].vault().items().unwrap().map(|item| item.id).collect();
                let report = sut.devices[index]
                    .vault()
                    .import_choices(&parsed, &tessera_core::Placement::General, &format!("d{index}"), tessera_core::clock::now_millis(), &choices)
                    .expect("import should succeed");
                if let Expect::Import { added, replaced, copied, skipped_user, skipped_copies, skipped_recycle } = &expect {
                    assert_eq!(report.added, *added, "import added count");
                    assert_eq!(report.replaced, *replaced, "import replaced count");
                    assert_eq!(report.copied, *copied, "import copied count");
                    assert_eq!(report.skipped_user, *skipped_user, "import skipped_user count");
                    assert_eq!(report.skipped_copies, *skipped_copies, "import skipped_copies count");
                    assert_eq!(report.skipped_recycle, *skipped_recycle, "import skipped_recycle count");
                }
                let after_ids: BTreeSet<Id> = sut.devices[index].vault().items().unwrap().map(|item| item.id).collect();
                let new_ids: Vec<Id> = after_ids.difference(&before_ids).copied().collect();
                if ref_state.next_id > old_ref.next_id {
                    assert_eq!(new_ids.len(), 1, "import should create exactly one new entry");
                    sut.bind(old_ref.next_id, new_ids[0]);
                } else {
                    assert!(new_ids.is_empty(), "import should not create unexpected entries: {new_ids:?}");
                }
                let _ = conflict;
            }
            Action::Sync { client, server } => {
                let (left, right) = pair_slice(&mut sut.devices, *client as usize, *server as usize);
                sync(left, right);
            }
            Action::Lock { device } => {
                sut.devices[*device as usize].lock();
            }
            Action::Unlock { device } => {
                assert!(sut.devices[*device as usize].vault.is_none());
                sut.devices[*device as usize].unlock();
            }
            Action::WrongUnlock { device } => {
                let index = *device as usize;
                let result = Vault::unlock(&sut.devices[index].path, b"not the master password");
                assert!(result.is_err(), "wrong password must not unlock");
                assert!(sut.devices[index].vault.is_none());
            }
            Action::AddDevice { source } => {
                let index = sut.devices.len();
                let slot = old_ref.next_slot;
                let name = format!("d{slot}");
                let source_device = &sut.devices[*source as usize];
                let fingerprint_name = fingerprint(&name);
                source_device.vault.as_ref().expect("source unlocked");
                let claim = {
                    let vault = sut.devices[*source as usize].vault();
                    vault.sign_claim(Claim::Add { fingerprint: fingerprint_name, name: name.clone(), kind: DeviceKind::Mobile }).unwrap()
                };
                sut.devices[*source as usize].vault().add_statements(std::slice::from_ref(&claim)).unwrap();
                for (index, device) in sut.devices.iter().enumerate() {
                    if index != *source as usize {
                        let _ = Replica::open(&device.path).unwrap().add_statement(&claim);
                    }
                }
                let mut joined = Device::join(&name, &sut.devices[*source as usize]);
                joined.unlock();
                {
                    let source_device = &mut sut.devices[*source as usize];
                    sync(&mut joined, source_device);
                }
                sut.devices.push(joined);
                assert_eq!(sut.devices.len(), index + 1);
            }
            Action::RemoveDevice { device, signer } => {
                let target = *device as usize;
                let signer_index = *signer as usize;
                let fingerprint_name = sut.devices[target].name.clone();
                let statement = sut.devices[signer_index]
                    .vault()
                    .sign_claim(Claim::Remove { fingerprint: fingerprint_name })
                    .unwrap();
                sut.devices[signer_index].vault().add_statements(&[statement]).unwrap();
                let removed = sut.devices.remove(target);
                drop(removed);
            }
            Action::MarkUsed { device, entry } => {
                let index = *device as usize;
                let id = sut.id(*entry);
                sut.devices[index].vault().mark_used(id).expect("mark_used");
            }
            Action::Search { device, entry } => {
                let index = *device as usize;
                let id = sut.id(*entry);
                let query = old_ref.devices[index].entries[entry].value(field::TITLE).unwrap_or("").to_owned();
                let (items, groups) = {
                    let vault = sut.devices[index].vault();
                    let groups: HashMap<Id, String> = vault.groups().unwrap().into_iter().map(|group| (group.id, group.name)).collect();
                    let items: Vec<Item> = vault.entries().unwrap().into_iter().cloned().collect();
                    (items, groups)
                };
                let ids: Vec<Id> = items.iter().map(|item| item.id).collect();
                let candidates: Vec<tessera_core::search::Candidate<'_>> = items
                    .iter()
                    .map(|item| tessera_core::search::Candidate {
                        title: item.value(field::TITLE).unwrap_or(""),
                        username: item.value(field::USERNAME).unwrap_or(""),
                        urls: &[],
                        group: item.group().and_then(|id| groups.get(&id)).map(String::as_str).unwrap_or(""),
                        notes: item.value(field::NOTES).unwrap_or(""),
                        tags: &[],
                        touched: 0,
                        boost: 0,
                    })
                    .collect();
                let ranked = tessera_core::search::rank(&candidates, &query, &[], tessera_core::clock::now_millis());
                if !query.trim().is_empty() {
                    let expected = ids.iter().position(|candidate| *candidate == id).unwrap();
                    assert!(ranked.contains(&expected), "search for {query:?} did not find the entry {id}");
                }
            }
            Action::BackupRoundTrip { device } => {
                let index = *device as usize;
                let bytes = sut.devices[index].vault().backup(PASSWORD, kdf(), tessera_core::clock::now_millis()).expect("backup");
                let (_info, backup) = tessera_core::backup::open(&bytes, PASSWORD).expect("backup opens");
                let original: BTreeMap<Id, Item> = sut.devices[index]
                    .vault()
                    .items()
                    .unwrap()
                    .filter(|item| !matches!(item.kind, Kind::Usage | Kind::Activity | Kind::Inbox | Kind::InboxKey | Kind::AppIcon | Kind::WebsiteIcon))
                    .map(|item| (item.id, item.clone()))
                    .collect();
                let backed: BTreeMap<Id, Item> = backup.items.iter().cloned().map(|item| (item.id, item)).collect();
                assert_eq!(backed, original, "backup round trip lost or changed items");
            }
        }
        compare_all(&mut sut, ref_state);
        sut
    }

    fn check_invariants(sut: &Self::SystemUnderTest, ref_state: &ModelState) {
        *sut.last_ref.borrow_mut() = Some(ref_state.clone());
    }
}

fn assert_expect_ok<T: std::fmt::Debug>(result: Result<T>, expect: &Expect, what: &str) {
    match expect {
        Expect::Error => assert!(result.is_err(), "{what} should fail, got {result:?}"),
        _ => {
            result.unwrap_or_else(|error| panic!("{what} failed unexpectedly: {error}"));
        }
    }
}

fn changed_keys(sut: &mut Sut, before: &BTreeMap<Id, Item>, device: usize) -> BTreeSet<u16> {
    let after = sut.snapshot_device(device);
    let ids: BTreeSet<Id> = before.keys().chain(after.keys()).copied().collect();
    let mut changed = BTreeSet::new();
    for id in ids {
        if before.get(&id) != after.get(&id) {
            let key = sut.reverse_ids.get(&id).copied().unwrap_or_else(|| panic!("changed entry {id} is unknown to the model"));
            changed.insert(key);
        }
    }
    changed
}

fn assert_only_changed(sut: &mut Sut, before: &BTreeMap<Id, Item>, device: usize, allowed: impl IntoIterator<Item = u16>, what: &str) {
    let changed = changed_keys(sut, before, device);
    let allowed: BTreeSet<u16> = allowed.into_iter().collect();
    assert!(changed.is_subset(&allowed), "{what}: unexpected changed entries {:?}", changed.difference(&allowed).collect::<Vec<_>>());
}

fn pair_slice<T>(slice: &mut [T], a: usize, b: usize) -> (&mut T, &mut T) {
    if a < b {
        let (left, right) = slice.split_at_mut(b);
        (&mut left[a], &mut right[0])
    } else {
        let (left, right) = slice.split_at_mut(a);
        (&mut right[0], &mut left[b])
    }
}

fn compare_all(sut: &mut Sut, ref_state: &ModelState) {
    assert_eq!(sut.devices.len(), ref_state.devices.len(), "device count differs from the model");
    for (index, model) in ref_state.devices.iter().enumerate() {
        if model.locked {
            assert!(sut.devices[index].vault.is_none(), "device {index} is locked in the model but still open");
            continue;
        }
        let (actual_entries, actual_groups, group_counts, actual_used, entry_order, trashed_order, history) = {
            let vault = sut.devices[index].vault();
            let items: Vec<Item> = vault.items().unwrap().cloned().collect();
            let actual_entries: BTreeMap<Id, Item> = items.iter().filter(|item| item.kind != Kind::Group).map(|item| (item.id, item.clone())).collect();
            let groups = vault.groups().unwrap();
            let actual_groups: BTreeMap<Id, String> = groups.iter().map(|group| (group.id, group.name.clone())).collect();
            let group_counts: BTreeMap<Id, usize> = groups.iter().map(|group| (group.id, group.count)).collect();
            let group_order: Vec<(Id, String)> = groups.iter().map(|group| (group.id, group.name.clone())).collect();
            let actual_used: BTreeMap<Id, u64> = vault.used().unwrap();
            let entry_order: Vec<Id> = vault.entries().unwrap().into_iter().map(|item| item.id).collect();
            let trashed_order: Vec<(Id, u64)> = vault
                .trashed()
                .unwrap()
                .into_iter()
                .map(|item| (item.id, item.trashed_at().unwrap_or(0)))
                .collect();
            let mut history = Vec::new();
            for (id, item) in &actual_entries {
                for version in &item.history {
                    history.push((*id, version.clone()));
                }
            }
            (actual_entries, actual_groups, group_counts, actual_used, (entry_order, group_order), trashed_order, history)
        };
        let _ = history;

        assert_eq!(actual_groups.len(), model.live_groups().count(), "device {index}: group count differs");
        let mut model_group_names: Vec<String> = Vec::new();
        for (key, group) in model.live_groups() {
            let id = sut.group_ids.get(&key).unwrap_or_else(|| panic!("device {index}: model group {key} has no real id"));
            let actual = actual_groups.get(id).unwrap_or_else(|| panic!("device {index}: group {key} is missing in the vault"));
            let expected = group.name.value.as_ref().map(|value| value.text.as_str()).unwrap_or("");
            assert_eq!(actual, expected, "device {index}: group {key} name differs from the model");
            model_group_names.push(expected.to_lowercase());
            let count = model
                .live_untrashed()
                .filter(|(_, entry)| entry.group.value == Some(key))
                .count();
            assert_eq!(group_counts.get(id).copied().unwrap_or(0), count, "device {index}: group {key} count differs");
        }
        for (key, group) in &model.groups {
            if group.purged && let Some(id) = sut.group_ids.get(key) {
                assert!(!actual_groups.contains_key(id), "device {index}: purged group {key} is still visible");
            }
        }
        model_group_names.sort();
        let actual_group_names: Vec<String> = entry_order.1.iter().map(|(_, name)| name.to_lowercase()).collect();
        assert_eq!(actual_group_names, model_group_names, "device {index}: groups list/order differs");
        let _ = &group_counts;

        let expected_live: BTreeMap<u16, &EntryModel> = model.live_entries().collect();
        assert_eq!(actual_entries.len(), expected_live.len(), "device {index}: entry count differs: actual {:?} model {:?}", actual_entries.keys().collect::<Vec<_>>(), expected_live.keys().collect::<Vec<_>>());
        for (key, entry) in &expected_live {
            let id = sut.ids.get(key).unwrap_or_else(|| panic!("device {index}: model entry {key} has no real id"));
            let actual = actual_entries.get(id).unwrap_or_else(|| panic!("device {index}: entry {key} ({id}) is missing in the vault"));
            assert_eq!(actual.kind, entry.kind.core(), "device {index}: entry {key} kind differs");
            assert_eq!(actual_content(actual), entry.content(), "device {index}: entry {key} fields differ from the model");
            assert_eq!(actual.options(), entry.options_snapshot(), "device {index}: entry {key} options differ from the model");
            let actual_group = actual.group().map(|gid| {
                *sut.reverse_groups.get(&gid).unwrap_or_else(|| panic!("device {index}: entry {key} is in an unknown group {gid}"))
            });
            assert_eq!(actual_group, entry.group.value, "device {index}: entry {key} group differs");
            assert_eq!(actual.trashed_at().is_some(), entry.trashed.value.is_some(), "device {index}: entry {key} trash state differs");
            assert_eq!(actual.history.len(), entry.history.len(), "device {index}: entry {key} history length differs: actual {:?} model {:?}", actual.history.iter().map(actual_version_content).collect::<Vec<_>>(), entry.history.iter().map(|v| v.content.clone()).collect::<Vec<_>>());
            let mut previous: Option<tessera_core::clock::Stamp> = None;
            for (version, expected_version) in actual.history.iter().zip(&entry.history) {
                assert_eq!(actual_version_content(version), expected_version.content, "device {index}: entry {key} history version {expected_version:?} differs");
                if let Some(prev) = previous {
                    assert!(prev <= version.stamp, "device {index}: entry {key} history is not sorted");
                }
                previous = Some(version.stamp);
                sut.history_stamps.insert((*key, expected_version.seq), version.stamp);
            }
        }
        for (key, entry) in &model.entries {
            if entry.purged
                && let Some(id) = sut.ids.get(key)
            {
                assert!(!actual_entries.contains_key(id), "device {index}: purged entry {key} is still visible");
            }
        }
        for id in actual_entries.keys() {
            assert!(sut.reverse_ids.contains_key(id), "device {index}: vault holds an entry {id} the model does not know");
        }

        let actual_used_keys: BTreeSet<u16> = actual_used
            .keys()
            .map(|id| *sut.reverse_ids.get(id).unwrap_or_else(|| panic!("device {index}: recent list holds unknown entry {id}")))
            .collect();
        assert_eq!(actual_used_keys, model.used_keys(), "device {index}: recent list differs from the model");

        let entry_titles: Vec<String> = entry_order
            .0
            .iter()
            .map(|id| {
                let item = actual_entries.get(id).unwrap();
                item.value(field::TITLE).unwrap_or("").to_lowercase()
            })
            .collect();
        let mut sorted_titles = entry_titles.clone();
        sorted_titles.sort();
        assert_eq!(entry_titles, sorted_titles, "device {index}: entries are not in title order");
        let expected_order_keys: BTreeSet<u16> = entry_order
            .0
            .iter()
            .map(|id| *sut.reverse_ids.get(id).unwrap_or_else(|| panic!("device {index}: entry list holds unknown entry {id}")))
            .collect();
        let model_live_keys: BTreeSet<u16> = model.live_untrashed().map(|(key, _)| key).collect();
        assert_eq!(expected_order_keys, model_live_keys, "device {index}: entries list differs from the model");
        let mut previous_trash: Option<u64> = None;
        for (id, at) in &trashed_order {
            if let Some(prev) = previous_trash {
                assert!(prev >= *at, "device {index}: trash list is not newest first");
            }
            previous_trash = Some(*at);
            assert!(sut.reverse_ids.contains_key(id), "device {index}: trash holds unknown entry {id}");
        }
        let trashed_keys: BTreeSet<u16> = trashed_order.iter().map(|(id, _)| sut.reverse_ids[id]).collect();
        let model_trashed_keys: BTreeSet<u16> = model.live_trashed().map(|(key, _)| key).collect();
        assert_eq!(trashed_keys, model_trashed_keys, "device {index}: trash list differs from the model");
    }
}

fn describe_action(action: &Action) -> String {
    match action {
        Action::Create { device, kind, title, a, b, site } => {
            format!("on device d{device} create {:?} titled {:?} (a={:?}, b={:?}, site={})", MKind::from_index(*kind), val(*title), val(*a), val(*b), SITES[*site as usize % SITES.len()])
        }
        Action::EditField { device, entry, field, value } => format!("on device d{device} edit entry key {entry} field {} to {:?}", EDIT_FIELDS[*field as usize % EDIT_FIELDS.len()], val(*value)),
        Action::EditSeveral { device, entry, .. } => format!("on device d{device} edit several fields of entry key {entry}"),
        Action::EditLoaded { device, entry, field, value } => format!("on device d{device} edit loaded entry key {entry} field {} to {:?}", EDIT_FIELDS[*field as usize % EDIT_FIELDS.len()], val(*value)),
        Action::SetOption { device, entry, value } => format!("on device d{device} set option of entry key {entry} to {value}"),
        Action::Rename { device, entry, title } => format!("on device d{device} rename entry key {entry} to {:?}", val(*title)),
        Action::AddWebsite { device, entry, site } => format!("on device d{device} add website {} to entry key {entry}", SITES[*site as usize % SITES.len()]),
        Action::RemoveWebsite { device, entry, site } => format!("on device d{device} remove website {} from entry key {entry}", SITES[*site as usize % SITES.len()]),
        Action::MoveToGroup { device, entry, group } => format!("on device d{device} move entry key {entry} to group {group:?}"),
        Action::MoveMany { device, first, second, group } => format!("on device d{device} move entries key {first} and {second} to group {group:?}"),
        Action::CreateGroup { device, name } => format!("on device d{device} create group {:?}", GROUP_NAMES[*name as usize % GROUP_NAMES.len()]),
        Action::RenameGroup { device, group, name } => format!("on device d{device} rename group {group} to {:?}", GROUP_NAMES[*name as usize % GROUP_NAMES.len()]),
        Action::DeleteGroup { device, group, mode, target } => format!("on device d{device} delete group {group} ({} -> {target:?})", ["general", "group", "trash"][*mode as usize % 3]),
        Action::Trash { device, entry } => format!("on device d{device} move entry key {entry} to trash"),
        Action::TrashMany { device, first, second } => format!("on device d{device} move entries key {first} and {second} to trash"),
        Action::RestoreTrash { device, entry } => format!("on device d{device} restore entry key {entry} from trash"),
        Action::Purge { device, entry } => format!("on device d{device} purge entry key {entry}"),
        Action::Advance { device, days } => format!("on device d{device} wait {days} fake days"),
        Action::RestoreVersion { device, entry, seq } => format!("on device d{device} restore version {seq} of entry key {entry}"),
        Action::OpenVersion { device, entry, seq } => format!("on device d{device} open version {seq} of entry key {entry}"),
        Action::AttachTotp { device, entry, which } => format!("on device d{device} attach TOTP {which} to entry key {entry}"),
        Action::AttachTotpNew { device, which } => format!("on device d{device} create an entry for TOTP {which}"),
        Action::Save { device, site, title, username, password, changing, signup, as_new, .. } => format!(
            "on device d{device} autofill-save password {:?} for {} (title {:?}, login {:?}, changing={changing}, signup={signup}, as_new={as_new})",
            val(*password),
            SITES[*site as usize % SITES.len()],
            val(*title),
            val(*username)
        ),
        Action::Import { device, format, choice, .. } => format!("on device d{device} import a {} file with conflict choice {}", FORMAT_SOURCES[*format as usize % 7], ["keep both", "replace", "skip"][*choice as usize % 3]),
        Action::Sync { client, server } => format!("sync d{client} with d{server}"),
        Action::Lock { device } => format!("lock d{device}"),
        Action::Unlock { device } => format!("unlock d{device}"),
        Action::WrongUnlock { device } => format!("try to unlock d{device} with the wrong password"),
        Action::AddDevice { source } => format!("add a device joined from d{source}"),
        Action::RemoveDevice { device, signer } => format!("remove d{device} signed by d{signer}"),
        Action::MarkUsed { device, entry } => format!("on device d{device} use entry key {entry}"),
        Action::Search { device, entry } => format!("on device d{device} search for entry key {entry}"),
        Action::BackupRoundTrip { device } => format!("on device d{device} write a backup and read it back"),
    }
}

fn describe_chain(initial: &ModelState, transitions: &[Action]) -> String {
    let mut lines = Vec::new();
    lines.push(format!("initial: {} devices, next_id={}, next_slot={}", initial.devices.len(), initial.next_id, initial.next_slot));
    for (index, action) in transitions.iter().enumerate() {
        lines.push(format!("{:2}. {}", index + 1, describe_action(action)));
    }
    lines.join("\n")
}

#[allow(clippy::result_large_err)]
fn run_one_seed(seed: u64, size: std::ops::Range<usize>, max_shrink: u32) -> std::result::Result<usize, (String, Vec<Action>, ModelState)> {
    let config = RunnerConfig {
        cases: 1,
        rng_seed: RngSeed::Fixed(seed),
        failure_persistence: None,
        max_shrink_iters: max_shrink,
        ..RunnerConfig::default()
    };
    let strategy = CoreMachine::sequential_strategy(size);
    let mut runner = proptest::test_runner::TestRunner::new(config.clone());
    let count = std::cell::Cell::new(0usize);
    let result = runner.run(&strategy, |(initial, transitions, seen_counter)| {
        let state = initial.clone();
        let actions = transitions.clone();
        count.set(actions.len());
        let case_config = config.clone();
        let outcome = catch_unwind(AssertUnwindSafe(move || {
            CoreMachine::test_sequential(case_config, state, actions, seen_counter);
        }));
        match outcome {
            Ok(()) => Ok(()),
            Err(payload) => Err(TestCaseError::fail(panic_text(payload))),
        }
    });
    match result {
        Ok(()) => Ok(count.get()),
        Err(TestError::Fail(reason, (initial, transitions, _))) => Err((reason.to_string(), transitions, initial)),
        Err(TestError::Abort(reason)) => panic!("scenario run aborted: {reason}"),
    }
}

#[test]
fn scenario_core_short_budget() {
    let cases: u64 = std::env::var("SCENARIO_CASES").ok().and_then(|value| value.parse().ok()).unwrap_or(60);
    let base = std::env::var("SCENARIO_SEED").ok().and_then(|value| value.parse().ok()).unwrap_or(BASE_SEED);
    for case in 0..cases {
        let seed = base.wrapping_add(case).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        if let Err((reason, transitions, initial)) = run_one_seed(seed, 5..30, 300) {
            let chain = describe_chain(&initial, &transitions);
            panic!("scenario chain failed (seed {seed}): {reason}\n{chain}");
        }
    }
}

const S01_SEED: u64 = 10412820003715325923;

#[test]
fn s01_restore_twice_then_sync_converges() {
    if let Err((reason, transitions, initial)) = run_one_seed(S01_SEED, 5..30, 300) {
        let chain = describe_chain(&initial, &transitions);
        panic!("S-01 regression still fails (seed {S01_SEED}): {reason}\n{chain}");
    }
}

#[test]
fn scenario_core_saved_chains() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/scenario-saved-chains.txt");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return;
    };
    for (line_index, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() != 3 {
            panic!("saved chain line {} is malformed: {line:?}", line_index + 1);
        }
        let seed: u64 = parts[0].parse().expect("saved chain seed");
        let low: usize = parts[1].parse().expect("saved chain low size");
        let high: usize = parts[2].parse().expect("saved chain high size");
        if let Err((reason, transitions, initial)) = run_one_seed(seed, low..high, 300) {
            let chain = describe_chain(&initial, &transitions);
            panic!("saved chain failed (seed {seed}, line {}): {reason}\n{chain}", line_index + 1);
        }
    }
}

#[test]
#[ignore = "soak"]
fn scenario_core_soak() {
    let seconds: u64 = std::env::var("SOAK_SECONDS").ok().and_then(|value| value.parse().ok()).unwrap_or(7200);
    let deadline_epoch: Option<u64> = std::env::var("SOAK_DEADLINE").ok().and_then(|value| value.parse().ok());
    let start_seed: u64 = std::env::var("SOAK_START_SEED").ok().and_then(|value| value.parse().ok()).unwrap_or_else(tessera_core::clock::now_millis);
    let max_shrink: u32 = std::env::var("SOAK_SHRINK").ok().and_then(|value| value.parse().ok()).unwrap_or(1);
    let started = Instant::now();
    let mut seed = start_seed;
    let mut chains = 0u64;
    let mut steps = 0u64;
    let mut failures = 0u64;
    loop {
        let elapsed = started.elapsed().as_secs();
        let now_epoch = tessera_core::clock::now_millis() / 1000;
        if elapsed >= seconds || deadline_epoch.is_some_and(|deadline| now_epoch >= deadline) {
            break;
        }
        match run_one_seed(seed, 5..50, max_shrink) {
            Ok(count) => steps += count as u64,
            Err((reason, transitions, initial)) => {
                failures += 1;
                let chain = describe_chain(&initial, &transitions);
                eprintln!("SOAK FAILURE seed={seed} reason={reason}\n{chain}");
                print!("SOAK FAILURE seed={seed} reason={reason}\n{chain}\n");
                let path = std::env::var("SOAK_FAILURES").unwrap_or_else(|_| {
                    let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_owned());
                    format!("{home}/.local/state/tessera-scenarios/core-failures.txt")
                });
                if let Some(parent) = std::path::Path::new(&path).parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                use std::io::Write;
                if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
                    let _ = writeln!(file, "seed={seed}\n{chain}\n---");
                }
            }
        }
        chains += 1;
        seed = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        if chains.is_multiple_of(25) {
            eprintln!("soak: {chains} chains, {failures} failures, {}s", started.elapsed().as_secs());
        }
    }
    let summary = format!(
        "soak finished: {chains} chains, about {steps} steps, {failures} failures, {}s",
        started.elapsed().as_secs()
    );
    eprintln!("{summary}");
    println!("{summary}");
    assert!(chains > 0 && failures == 0, "{summary}");
}



const HIDDEN_PASSWORD: &[u8] = b"hidden horse battery";

#[derive(Clone, Debug)]
enum HiddenAction {
    CreateOrdinary { title: u8, password: u8 },
    EditOrdinary { key: u16, title: u8 },
    DeleteOrdinary { key: u16 },
    MoveManyOrdinary { first: u16, second: Option<u16> },
    TrashManyOrdinary { first: u16, second: Option<u16> },
    DeleteGroupOrdinary { trash: bool },
    CreateHidden { title: u8, password: u8 },
    EditHidden { key: u16, title: u8 },
    DeleteHidden { key: u16 },
    MoveManyHidden { first: u16, second: Option<u16> },
    TrashManyHidden { first: u16, second: Option<u16> },
    DeleteGroupHidden { trash: bool },
    LockedInbox { title: u8, password: u8 },
}

struct HiddenRules {
    ordinary: BTreeMap<u16, (String, String)>,
    hidden: BTreeMap<u16, (String, String)>,
    next: u16,
}

fn describe_hidden(initial: &HiddenRules, actions: &[HiddenAction]) -> String {
    let mut lines = vec![format!("initial: ordinary={} hidden={}", initial.ordinary.len(), initial.hidden.len())];
    for (index, action) in actions.iter().enumerate() {
        lines.push(format!("{:2}. {:?}", index + 1, action));
    }
    lines.join("\n")
}

fn hidden_snapshot(vault: &mut Vault) -> BTreeMap<String, (String, String)> {
    vault
        .entries()
        .unwrap()
        .into_iter()
        .map(|item| {
            (
                item.id.to_string(),
                (
                    item.value(field::TITLE).unwrap_or_default().to_owned(),
                    item.value(field::PASSWORD).unwrap_or_default().to_owned(),
                ),
            )
        })
        .collect()
}

fn ordinary_items_snapshot(vault: &mut Vault) -> BTreeMap<Id, Item> {
    vault.items().unwrap().cloned().map(|item| (item.id, item)).collect()
}

struct RawShape {
    rows: Vec<(u32, usize, usize, bool, usize)>,
    ids: usize,
    opaque_ids: usize,
    pairs: usize,
    widest: usize,
    odd_opaque: usize,
}

fn pair_limit(path: &std::path::Path, opaque_ids: usize) -> usize {
    let replica = Replica::open(path).unwrap();
    let members = members::Members::compute(replica.header().unwrap().as_ref(), &replica.statements().unwrap());
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
    let device_days = members.devices.values().map(|member| (now.saturating_sub(member.added) / tessera_core::hidden::DAY_MILLIS) as usize + 1).sum();
    tessera_core::hidden::pair_warning(opaque_ids, device_days)
}

fn column_profile(path: &PathBuf) -> std::result::Result<RawShape, String> {
    let vault = Replica::open(path).map_err(|error| error.to_string())?.header().map_err(|error| error.to_string())?.ok_or("no header")?.vault;
    let outer = tessera_core::hidden::outer_key_for_vault(vault).map_err(|error| error.to_string())?;
    let db = rusqlite::Connection::open(path).map_err(|error| error.to_string())?;
    let mut statement = db.prepare("SELECT id, vector, epoch, blob, source FROM versions ORDER BY id, seq").map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, Id>(0)?,
                row.get::<_, Vec<u8>>(1)?,
                row.get::<_, u32>(2)?,
                row.get::<_, Vec<u8>>(3)?,
                row.get::<_, Option<String>>(4)?,
            ))
        })
        .map_err(|error| error.to_string())?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|error| error.to_string())?;
    let device: Vec<u8> = db.query_row("SELECT value FROM meta WHERE key = 'device'", [], |row| row.get(0)).map_err(|error| error.to_string())?;
    let mut groups: BTreeMap<Id, (usize, bool)> = BTreeMap::new();
    let mut profile = Vec::new();
    let mut odd_opaque = 0;
    for (id, vector, epoch, blob, source) in &rows {
        let bucket = tessera_core::hidden::bucket_of_blob(blob.len()).unwrap_or(blob.len());
        profile.push((*epoch, id.0.len(), vector.len(), source.is_some(), bucket));
        let opaque = tessera_core::hidden::outer_open(&outer, *epoch, *id, blob).is_ok();
        if opaque && (tessera_core::hidden::bucket_of_blob(blob.len()).is_none() || vector.chunks(24).any(|entry| entry[..16] == device[..])) {
            odd_opaque += 1;
        }
        let group = groups.entry(*id).or_insert((0, true));
        group.0 += 1;
        group.1 &= opaque;
    }
    profile.sort();
    Ok(RawShape {
        rows: profile,
        ids: groups.len(),
        opaque_ids: groups.values().filter(|(_, opaque)| *opaque).count(),
        pairs: groups.values().filter(|(count, opaque)| *opaque && *count == 2).count(),
        widest: groups.values().map(|(count, _)| *count).max().unwrap_or(0),
        odd_opaque,
    })
}

fn rule9_device() -> (aws_lc_rs::signature::PqdsaKeyPair, Vec<u8>, String) {
    use aws_lc_rs::encoding::AsDer;
    use aws_lc_rs::signature::{KeyPair, ML_DSA_87_SIGNING, PqdsaKeyPair};
    let pair = PqdsaKeyPair::generate(&ML_DSA_87_SIGNING).unwrap();
    let key = pair.public_key().as_der().unwrap().as_ref().to_vec();
    let fingerprint = members::fingerprint(&key);
    (pair, key, fingerprint)
}

fn rule9_sign(pair: &aws_lc_rs::signature::PqdsaKeyPair, message: &[u8]) -> tessera_core::Result<Vec<u8>> {
    let mut signature = vec![0; 4627];
    let length = pair.sign(message, &mut signature).map_err(|_| Error::Crypto)?;
    signature.truncate(length);
    Ok(signature)
}

fn rule9_member(vault: &mut Vault, pair: &aws_lc_rs::signature::PqdsaKeyPair, key: &[u8], fingerprint: &str) -> std::result::Result<(), String> {
    let add = vault
        .sign_claim(Claim::Add { fingerprint: fingerprint.to_owned(), name: "Rule9".into(), kind: DeviceKind::Desktop })
        .map_err(|error| error.to_string())?;
    let claim = Claim::Profile {
        fingerprint: fingerprint.to_owned(),
        kind: DeviceKind::Desktop,
        addresses: Vec::new(),
        push: None,
        version: APP_VERSION,
        release: None,
    };
    let profile = members::sign_device(claim, u64::from(APP_VERSION), key, |message| rule9_sign(pair, message))
        .map_err(|error| error.to_string())?;
    vault.add_statements(&[add, profile]).map_err(|error| error.to_string())
}

fn run_hidden_seed(seed: u64, size: std::ops::Range<usize>) -> std::result::Result<usize, String> {
    let directory = tempfile::tempdir().map_err(|error| error.to_string())?;
    let hidden_path = directory.path().join("hidden.db");
    let plain_path = directory.path().join("plain.db");
    let mut hidden_vault = Vault::create_with_hidden(&hidden_path, PASSWORD, Some(HIDDEN_PASSWORD), kdf()).map_err(|error| error.to_string())?;
    let mut plain_vault = Vault::create_with_hidden(&plain_path, PASSWORD, None, kdf()).map_err(|error| error.to_string())?;
    let mut hidden_view = Vault::unlock(&hidden_path, HIDDEN_PASSWORD).map_err(|error| error.to_string())?;
    let (rule9_pair, rule9_key, rule9_fingerprint) = rule9_device();
    rule9_member(&mut hidden_vault, &rule9_pair, &rule9_key, &rule9_fingerprint)?;
    rule9_member(&mut plain_vault, &rule9_pair, &rule9_key, &rule9_fingerprint)?;
    let hidden_inbox_public = hidden_view
        .hidden_inbox_public()
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "hidden inbox key missing".to_owned())?;
    let mut state = HiddenRules { ordinary: BTreeMap::new(), hidden: BTreeMap::new(), next: 1 };
    let mut rng = seed | 1;
    let mut next = move || {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        rng
    };
    let count = size.start + (next() as usize % (size.end - size.start).max(1));
    let mut actions = Vec::new();
    let mut gen_next = 1u16;
    let mut ord_keys: Vec<u16> = Vec::new();
    let mut hid_keys: Vec<u16> = Vec::new();
    let mut ord_group: Option<Vec<u16>> = None;
    let mut hid_group: Option<Vec<u16>> = None;
    let pick = |next: &mut dyn FnMut() -> u64, keys: &[u16]| -> (u16, Option<u16>) {
        let at = (next() as usize) % keys.len();
        let first = keys[at];
        if keys.len() > 1 && next().is_multiple_of(2) {
            let second = keys[(at + 1 + (next() as usize) % (keys.len() - 1)) % keys.len()];
            (first, Some(second))
        } else {
            (first, None)
        }
    };
    for _ in 0..count {
        let roll = next() % 100;
        let action = if roll < 16 {
            let key = gen_next;
            gen_next += 1;
            ord_keys.push(key);
            HiddenAction::CreateOrdinary { title: (next() % 3) as u8, password: (next() % 3) as u8 }
        } else if roll < 26 && !ord_keys.is_empty() {
            let key = ord_keys[(next() as usize) % ord_keys.len()];
            HiddenAction::EditOrdinary { key, title: (next() % 3) as u8 }
        } else if roll < 34 && !ord_keys.is_empty() {
            let key = ord_keys[(next() as usize) % ord_keys.len()];
            ord_keys.retain(|held| *held != key);
            HiddenAction::DeleteOrdinary { key }
        } else if roll < 42 && !ord_keys.is_empty() && ord_group.is_none() {
            let (first, second) = pick(&mut next, &ord_keys);
            let mut keys = vec![first];
            if let Some(second) = second {
                keys.push(second);
            }
            ord_group = Some(keys.clone());
            HiddenAction::MoveManyOrdinary { first, second }
        } else if roll < 46 && !ord_keys.is_empty() {
            let (first, second) = pick(&mut next, &ord_keys);
            ord_keys.retain(|held| *held != first && Some(*held) != second);
            HiddenAction::TrashManyOrdinary { first, second }
        } else if roll < 52 && ord_group.is_some() {
            let trash = next() % 2 == 0;
            if trash {
                for key in ord_group.take().unwrap_or_default() {
                    ord_keys.retain(|held| *held != key);
                }
            } else {
                ord_group = None;
            }
            HiddenAction::DeleteGroupOrdinary { trash }
        } else if roll < 74 && hid_keys.len() < 30 {
            let key = gen_next;
            gen_next += 1;
            hid_keys.push(key);
            HiddenAction::CreateHidden { title: (next() % 3) as u8, password: (next() % 3) as u8 }
        } else if roll < 82 && !hid_keys.is_empty() {
            let key = hid_keys[(next() as usize) % hid_keys.len()];
            HiddenAction::EditHidden { key, title: (next() % 3) as u8 }
        } else if roll < 86 && !hid_keys.is_empty() {
            let key = hid_keys[(next() as usize) % hid_keys.len()];
            hid_keys.retain(|held| *held != key);
            HiddenAction::DeleteHidden { key }
        } else if roll < 90 && !hid_keys.is_empty() && hid_group.is_none() {
            let (first, second) = pick(&mut next, &hid_keys);
            let mut keys = vec![first];
            if let Some(second) = second {
                keys.push(second);
            }
            hid_group = Some(keys.clone());
            HiddenAction::MoveManyHidden { first, second }
        } else if roll < 94 && !hid_keys.is_empty() {
            let (first, second) = pick(&mut next, &hid_keys);
            hid_keys.retain(|held| *held != first && Some(*held) != second);
            HiddenAction::TrashManyHidden { first, second }
        } else if roll < 98 && hid_group.is_some() {
            let trash = next() % 2 == 0;
            if trash {
                for key in hid_group.take().unwrap_or_default() {
                    hid_keys.retain(|held| *held != key);
                }
            } else {
                hid_group = None;
            }
            HiddenAction::DeleteGroupHidden { trash }
        } else if hid_keys.len() < 30 {
            let key = gen_next;
            gen_next += 1;
            hid_keys.push(key);
            HiddenAction::CreateHidden { title: (next() % 3) as u8, password: (next() % 3) as u8 }
        } else {
            HiddenAction::LockedInbox { title: (next() % 3) as u8, password: (next() % 3) as u8 }
        };
        actions.push(action);
    }
    if !actions.iter().any(|action| matches!(action, HiddenAction::LockedInbox { .. })) {
        actions.push(HiddenAction::LockedInbox { title: 0, password: 0 });
    }
    let titles = ["Shop", "Mail", "Bank"];
    let secrets = ["pass-one", "pass-two", "pass-three"];
    let mut ordinary_group: Option<(Id, Id, Vec<u16>)> = None;
    let mut hidden_group: Option<(Id, Vec<u16>)> = None;
    let mut locked_saves = 0usize;
    for (step, action) in actions.iter().enumerate() {
        let ordinary_before = ordinary_items_snapshot(&mut hidden_vault);
        let hidden_before = hidden_snapshot(&mut hidden_view);
        match action {
            HiddenAction::CreateOrdinary { title, password } => {
                let key = state.next;
                state.next += 1;
                let name = format!("{} {key}", titles[*title as usize % 3]);
                let secret = secrets[*password as usize % 3].to_owned();
                let changes = [Change::set(field::TITLE, &name), Change::secret(field::PASSWORD, &secret)];
                hidden_vault.create_item(Kind::Login, &changes).map_err(|error| format!("step {step}: {error}\n{}", describe_hidden(&state, &actions[..=step])))?;
                plain_vault.create_item(Kind::Login, &changes).map_err(|error| format!("plain step {step}: {error}"))?;
                state.ordinary.insert(key, (name, secret));
            }
            HiddenAction::EditOrdinary { key, title } => {
                let id = ordinary_id(&mut hidden_vault, &state, *key)?;
                let id_plain = ordinary_id(&mut plain_vault, &state, *key)?;
                let name = format!("{} {}", titles[*title as usize % 3], *key);
                hidden_vault.update(id, &[Change::set(field::TITLE, &name)]).map_err(|error| error.to_string())?;
                plain_vault.update(id_plain, &[Change::set(field::TITLE, &name)]).map_err(|error| error.to_string())?;
                if let Some(entry) = state.ordinary.get_mut(key) {
                    entry.0 = name;
                }
            }
            HiddenAction::DeleteOrdinary { key } => {
                let id = ordinary_id(&mut hidden_vault, &state, *key)?;
                let id_plain = ordinary_id(&mut plain_vault, &state, *key)?;
                hidden_vault.trash_item(id).map_err(|error| error.to_string())?;
                plain_vault.trash_item(id_plain).map_err(|error| error.to_string())?;
                state.ordinary.remove(key);
            }
            HiddenAction::MoveManyOrdinary { first, second } => {
                let keys: Vec<u16> = std::iter::once(*first).chain(second.iter().copied()).collect();
                let name = format!("Batch {step}");
                let mut ids = Vec::new();
                let mut plain_ids = Vec::new();
                for key in &keys {
                    ids.push(ordinary_id(&mut hidden_vault, &state, *key)?);
                    plain_ids.push(ordinary_id(&mut plain_vault, &state, *key)?);
                }
                let group = hidden_vault.create_group(&name).map_err(|error| error.to_string())?;
                let plain_group = plain_vault.create_group(&name).map_err(|error| error.to_string())?;
                hidden_vault.move_many(&ids, Some(group)).map_err(|error| format!("step {step}: {error}"))?;
                plain_vault.move_many(&plain_ids, Some(plain_group)).map_err(|error| format!("plain step {step}: {error}"))?;
                ordinary_group = Some((group, plain_group, keys));
            }
            HiddenAction::TrashManyOrdinary { first, second } => {
                let keys: Vec<u16> = std::iter::once(*first).chain(second.iter().copied()).collect();
                let mut ids = Vec::new();
                let mut plain_ids = Vec::new();
                for key in &keys {
                    ids.push(ordinary_id(&mut hidden_vault, &state, *key)?);
                    plain_ids.push(ordinary_id(&mut plain_vault, &state, *key)?);
                }
                hidden_vault.trash_many(&ids).map_err(|error| format!("step {step}: {error}"))?;
                plain_vault.trash_many(&plain_ids).map_err(|error| format!("plain step {step}: {error}"))?;
                for key in &keys {
                    state.ordinary.remove(key);
                }
                if let Some((_, _, grouped)) = &mut ordinary_group {
                    grouped.retain(|key| !keys.contains(key));
                }
            }
            HiddenAction::DeleteGroupOrdinary { trash } => {
                let Some((group, plain_group, keys)) = ordinary_group.take() else {
                    return Err(format!("step {step}: no ordinary group to delete"));
                };
                let target = if *trash { GroupTarget::Trash } else { GroupTarget::Group(None) };
                hidden_vault.delete_group(group, target).map_err(|error| format!("step {step}: {error}"))?;
                plain_vault.delete_group(plain_group, target).map_err(|error| format!("plain step {step}: {error}"))?;
                if *trash {
                    for key in &keys {
                        state.ordinary.remove(key);
                    }
                }
            }
            HiddenAction::CreateHidden { title, password } => {
                let key = state.next;
                state.next += 1;
                let name = format!("{} {key}", titles[*title as usize % 3]);
                let secret = secrets[*password as usize % 3].to_owned();
                let id = hidden_view
                    .create_item(Kind::Login, &[Change::set(field::TITLE, &name), Change::secret(field::PASSWORD, &secret)])
                    .map_err(|error| format!("hidden step {step}: {error}\n{}", describe_hidden(&state, &actions[..=step])))?;
                state.hidden.insert(key, (name, secret));
                hidden_view.item(id).map_err(|error| error.to_string())?;
            }
            HiddenAction::EditHidden { key, title } => {
                let id = hidden_id(&mut hidden_view, &state, *key)?;
                let name = format!("{} {}", titles[*title as usize % 3], *key);
                hidden_view.update(id, &[Change::set(field::TITLE, &name)]).map_err(|error| error.to_string())?;
                if let Some(entry) = state.hidden.get_mut(key) {
                    entry.0 = name;
                }
            }
            HiddenAction::DeleteHidden { key } => {
                let id = hidden_id(&mut hidden_view, &state, *key)?;
                hidden_view.purge_item(id).map_err(|error| error.to_string())?;
                state.hidden.remove(key);
            }
            HiddenAction::MoveManyHidden { first, second } => {
                let keys: Vec<u16> = std::iter::once(*first).chain(second.iter().copied()).collect();
                let name = format!("Quiet batch {step}");
                let mut ids = Vec::new();
                for key in &keys {
                    ids.push(hidden_id(&mut hidden_view, &state, *key)?);
                }
                let group = hidden_view.create_group(&name).map_err(|error| format!("hidden step {step}: {error}"))?;
                hidden_view.move_many(&ids, Some(group)).map_err(|error| format!("hidden step {step}: {error}"))?;
                hidden_group = Some((group, keys));
            }
            HiddenAction::TrashManyHidden { first, second } => {
                let keys: Vec<u16> = std::iter::once(*first).chain(second.iter().copied()).collect();
                let mut ids = Vec::new();
                for key in &keys {
                    ids.push(hidden_id(&mut hidden_view, &state, *key)?);
                }
                hidden_view.trash_many(&ids).map_err(|error| format!("hidden step {step}: {error}"))?;
                for key in &keys {
                    state.hidden.remove(key);
                }
                if let Some((_, grouped)) = &mut hidden_group {
                    grouped.retain(|key| !keys.contains(key));
                }
            }
            HiddenAction::DeleteGroupHidden { trash } => {
                let Some((group, keys)) = hidden_group.take() else {
                    return Err(format!("step {step}: no hidden group to delete"));
                };
                let target = if *trash { GroupTarget::Trash } else { GroupTarget::Group(None) };
                hidden_view.delete_group(group, target).map_err(|error| format!("hidden step {step}: {error}"))?;
                if *trash {
                    for key in &keys {
                        state.hidden.remove(key);
                    }
                }
            }
            HiddenAction::LockedInbox { title, password } => {
                let payload = LockedLogin {
                    title: format!("{} {step}", titles[*title as usize % 3]),
                    username: Some("rule9@example.com".into()),
                    password: secrets[*password as usize % 3].to_owned(),
                    domain: Some("inbox.example".into()),
                    package: None,
                    origin: None,
                    created: 1_700_000_000_000,
                    device: Default::default(),
                    update: None,
                    group: None,
                    as_new: false,
                    via_app: false,
                };
                inbox::save_locked_hidden(&hidden_path, &payload, &hidden_inbox_public, rule9_key.clone(), |message| {
                    rule9_sign(&rule9_pair, message)
                })
                .map_err(|error| format!("hidden inbox step {step}: {error}\n{}", describe_hidden(&state, &actions[..=step])))?;
                inbox::save_locked(&plain_path, &payload, rule9_key.clone(), |message| rule9_sign(&rule9_pair, message))
                    .map_err(|error| format!("plain inbox step {step}: {error}\n{}", describe_hidden(&state, &actions[..=step])))?;
                locked_saves += 1;
                drop(hidden_view);
                hidden_view = Vault::unlock(&hidden_path, HIDDEN_PASSWORD).map_err(|error| error.to_string())?;
                hidden_view.hidden_inbox_public().map_err(|error| error.to_string())?;
            }
        }
        let ordinary_after = ordinary_items_snapshot(&mut hidden_vault);
        let hidden_after = hidden_snapshot(&mut hidden_view);
        match action {
            HiddenAction::CreateOrdinary { .. }
            | HiddenAction::EditOrdinary { .. }
            | HiddenAction::DeleteOrdinary { .. }
            | HiddenAction::MoveManyOrdinary { .. }
            | HiddenAction::TrashManyOrdinary { .. }
            | HiddenAction::DeleteGroupOrdinary { .. } => {
                if !hidden_before.is_empty() || !hidden_after.is_empty() {
                    assert_eq!(hidden_before, hidden_after, "rule 9: an ordinary action changed hidden data at step {step}: {}", describe_hidden(&state, &actions[..=step]));
                }
            }
            HiddenAction::CreateHidden { .. }
            | HiddenAction::EditHidden { .. }
            | HiddenAction::DeleteHidden { .. }
            | HiddenAction::MoveManyHidden { .. }
            | HiddenAction::TrashManyHidden { .. }
            | HiddenAction::DeleteGroupHidden { .. } => {
                assert_eq!(ordinary_before, ordinary_after, "rule 9: a hidden action changed ordinary data at step {step}: {}", describe_hidden(&state, &actions[..=step]));
            }
            HiddenAction::LockedInbox { .. } => {
                assert_eq!(ordinary_before, ordinary_after, "rule 9: a hidden inbox save changed ordinary data at step {step}: {}", describe_hidden(&state, &actions[..=step]));
                assert_eq!(hidden_before, hidden_after, "rule 9: a locked inbox save changed hidden entries at step {step}: {}", describe_hidden(&state, &actions[..=step]));
            }
        }
        let ordinary_titles: Vec<String> = ordinary_after
            .values()
            .filter(|item| item.kind != Kind::Group && !item.kind.is_record() && item.trashed_at().is_none())
            .map(|item| item.value(field::TITLE).unwrap_or_default().to_owned())
            .collect();
        let expected_ordinary: Vec<String> = state.ordinary.values().map(|entry| entry.0.clone()).collect();
        let mut left = ordinary_titles.clone();
        let mut right = expected_ordinary.clone();
        left.sort();
        right.sort();
        assert_eq!(left, right, "rule 9: ordinary model differs at step {step}: {}", describe_hidden(&state, &actions[..=step]));
        let hidden_titles: Vec<String> = hidden_after.values().map(|entry| entry.0.clone()).collect();
        let expected_hidden: Vec<String> = state.hidden.values().map(|entry| entry.0.clone()).collect();
        let mut left = hidden_titles;
        let mut right = expected_hidden;
        left.sort();
        right.sort();
        assert_eq!(left, right, "rule 9: hidden model differs at step {step}: {}", describe_hidden(&state, &actions[..=step]));
        let hidden_shape = column_profile(&hidden_path)?;
        let plain_shape = column_profile(&plain_path)?;
        let weaker = hidden_view.hidden_status().map_err(|error| error.to_string())?.is_some_and(|status| status.weaker_deniability);
        for (name, shape) in [("hidden", &hidden_shape), ("plain", &plain_shape)] {
            assert!(
                shape.rows.iter().all(|row| row.0 == 1 && row.1 == 16 && row.2 > 0 && row.2 <= 48 && !row.3),
                "rule 9: plain columns of the {name} vault look ordinary at step {step}: {:?}",
                shape.rows
            );
            assert!(shape.widest <= 2, "rule 9: an id of the {name} vault holds {} rows at step {step}", shape.widest);
            assert_eq!(shape.odd_opaque, 0, "rule 9: an opaque row of the {name} vault is off the buckets or names its device at step {step}");
        }
        let plain_sizes: BTreeSet<usize> = plain_shape.rows.iter().map(|row| row.4).collect();
        assert!(
            hidden_shape.rows.iter().all(|row| plain_sizes.contains(&row.4) || tessera_core::hidden::bucket_of_blob(row.4 + 2 * tessera_core::crypto::SEAL_OVERHEAD).is_some()),
            "rule 9: a row of the hidden vault has a size no plain vault writes at step {step}"
        );
        assert!(
            plain_shape.pairs <= tessera_core::hidden::pair_cap(plain_shape.opaque_ids) + locked_saves,
            "rule 9: a plain vault exceeds its own pair share plus one decoy per visible locked save at step {step}"
        );
        if !weaker {
            assert_eq!(hidden_shape.opaque_ids, plain_shape.opaque_ids, "rule 9: opaque id counts differ at step {step}");
            assert_eq!(
                hidden_shape.ids + locked_saves,
                plain_shape.ids,
                "rule 9: a hidden locked save pairs with chaff while the plain twin's ordinary save adds its record id, step {step}"
            );
            assert!(
                hidden_shape.pairs <= pair_limit(&hidden_path, hidden_shape.opaque_ids),
                "rule 9: the hidden vault shows more paired ids than a plain vault of its age can at step {step}: {} of {}",
                hidden_shape.pairs,
                hidden_shape.opaque_ids
            );
        }
    }
    Ok(actions.len())
}

fn ordinary_id(vault: &mut Vault, state: &HiddenRules, key: u16) -> std::result::Result<Id, String> {
    let (title, _) = state.ordinary.get(&key).ok_or_else(|| "missing ordinary key".to_owned())?;
    vault
        .entries()
        .map_err(|error| error.to_string())?
        .into_iter()
        .find(|item| item.value(field::TITLE) == Some(title.as_str()))
        .map(|item| item.id)
        .ok_or_else(|| format!("ordinary entry {title} is missing"))
}

fn hidden_id(vault: &mut Vault, state: &HiddenRules, key: u16) -> std::result::Result<Id, String> {
    let (title, _) = state.hidden.get(&key).ok_or_else(|| "missing hidden key".to_owned())?;
    vault
        .entries()
        .map_err(|error| error.to_string())?
        .into_iter()
        .find(|item| item.value(field::TITLE) == Some(title.as_str()))
        .map(|item| item.id)
        .ok_or_else(|| format!("hidden entry {title} is missing"))
}

#[test]
fn scenario_hidden_rule9_short_budget() {
    let cases: u64 = std::env::var("HIDDEN_CASES").ok().and_then(|value| value.parse().ok()).unwrap_or(20);
    for case in 0..cases {
        let seed = BASE_SEED.wrapping_add(case + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        if let Err(reason) = run_hidden_seed(seed, 5..20) {
            panic!("hidden rule 9 chain failed (seed {seed}): {reason}");
        }
    }
}

#[test]
#[ignore = "soak"]
fn scenario_hidden_rule9_soak() {
    let seconds: u64 = std::env::var("SOAK_SECONDS").ok().and_then(|value| value.parse().ok()).unwrap_or(3600);
    let deadline_epoch: Option<u64> = std::env::var("SOAK_DEADLINE").ok().and_then(|value| value.parse().ok());
    let start_seed: u64 = std::env::var("SOAK_START_SEED").ok().and_then(|value| value.parse().ok()).unwrap_or_else(tessera_core::clock::now_millis);
    let started = std::time::Instant::now();
    let mut seed = start_seed;
    let mut chains = 0usize;
    loop {
        if started.elapsed().as_secs() >= seconds {
            break;
        }
        if let Some(deadline) = deadline_epoch
            && tessera_core::clock::now_millis() >= deadline * 1000
        {
            break;
        }
        if let Err(reason) = run_hidden_seed(seed, 5..50) {
            eprintln!("HIDDEN SOAK FAILURE seed={seed} reason={reason}");
            panic!("hidden rule 9 soak failed (seed {seed}): {reason}");
        }
        chains += 1;
        seed = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        if chains.is_multiple_of(25) {
            eprintln!("hidden soak: {chains} chains, {}s", started.elapsed().as_secs());
        }
    }
    eprintln!("hidden soak finished: {chains} chains in {}s", started.elapsed().as_secs());
    assert!(chains > 0, "not a single chain ran");
}
