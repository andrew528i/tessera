use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use aws_lc_rs::digest;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use rusqlite::{Connection, Transaction, TransactionBehavior};
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

use crate::activity::{self, Action, Activity};
use crate::backup;
use crate::clock::{Stamp, now_millis};
use crate::crypto::{KdfParams, Key};
use crate::error::{Error, Result, invalid};
use crate::hidden::{self, ChaffState, HiddenKeys, Space};
use crate::id::{ID_LEN, Id};
use crate::import::{self, Format, Parsed};
use crate::inbox;
use crate::item::{Attachment, Field, Item, Kind, field, is_known_field, is_secret_field};
use crate::keys::{Header, Keys};
use crate::members::{Claim, Members, resign, sign_vault};
use crate::order;
use crate::protocol::{MAX_ATTACHMENT, Version};
use crate::replica::{self, BlobRow, LIVE_BLOBS, Row};
use crate::save::{self, Candidate, SaveOutcome, SaveRequest};
use crate::vector::Vector;
use crate::webauthn::{self, Caller, CreatedPasskey, Passkey, PasskeySaved, Reason, Refusal, StoredPasskey};

pub const TRASH_MILLIS: u64 = 30 * 24 * 60 * 60 * 1000;
pub const MAX_GROUP_NAME: usize = 64;
pub const MAX_USED: usize = 256;
const USED_AGAIN_MILLIS: u64 = 60 * 1000;
pub const SILENT_MILLIS: u64 = 90 * 24 * 60 * 60 * 1000;
const LOCKED_ENTRY: &str = "this entry also holds changes made under another master password, recover them first";

#[derive(Clone, Debug, PartialEq, Eq, Zeroize, ZeroizeOnDrop)]
pub struct Change {
    pub name: String,
    pub value: Option<String>,
    pub protected: bool,
}

impl Change {
    pub fn set(name: &str, value: impl Into<String>) -> Self {
        Self { name: name.to_owned(), value: Some(value.into()), protected: false }
    }

    pub fn secret(name: &str, value: impl Into<String>) -> Self {
        Self { name: name.to_owned(), value: Some(value.into()), protected: true }
    }

    pub fn clear(name: &str) -> Self {
        Self { name: name.to_owned(), value: None, protected: false }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldEdit {
    pub name: String,
    pub before: Option<String>,
    pub after: Option<String>,
    pub protected: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub id: Id,
    pub name: String,
    pub count: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Placement {
    KeepFolders,
    Group(String),
    General,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportedEntry {
    pub id: Id,
    pub title: String,
    pub group: String,
    pub outcome: String,
}

#[derive(Debug, PartialEq, Eq)]
pub struct ImportReport {
    pub activity: Id,
    pub added: usize,
    pub replaced: usize,
    pub copied: usize,
    pub updated: usize,
    pub skipped_user: usize,
    pub skipped_copies: usize,
    pub skipped_recycle: usize,
    pub duplicates: usize,
    pub renamed: usize,
    pub groups: usize,
    pub weak: usize,
    pub reused: usize,
    pub skipped: Vec<import::Skipped>,
    pub imported: Vec<ImportedEntry>,
    pub group_names: Vec<String>,
    pub created_group_names: Vec<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ConflictChoice {
    #[default]
    KeepBoth,
    Replace,
    Skip,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportChoices {
    pub keys: Option<Vec<String>>,
    pub conflicts: BTreeMap<String, ConflictChoice>,
    pub default_conflict: ConflictChoice,
}

impl Default for ImportChoices {
    fn default() -> Self {
        Self { keys: None, conflicts: BTreeMap::new(), default_conflict: ConflictChoice::KeepBoth }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RowStatus {
    New,
    Copy,
    Conflict { existing_id: Id, existing_title: String, existing_group: String, changed_fields: Vec<String> },
    Update { existing_id: Id, existing_title: String, existing_group: String, changed_fields: Vec<String> },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreviewRow {
    pub key: String,
    pub kind: Kind,
    pub title: String,
    pub username: String,
    pub host: String,
    pub group: Option<String>,
    pub in_recycle_bin: bool,
    pub expired: bool,
    pub warnings: Vec<import::Warning>,
    pub status: RowStatus,
    pub checked_by_default: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportPreview {
    pub rows: Vec<PreviewRow>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UndoPreview {
    pub entries: usize,
    pub edited: usize,
    pub restored: usize,
    pub groups: Vec<String>,
    pub undone: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupTarget {
    Group(Option<Id>),
    Trash,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowField {
    pub name: String,
    pub value: String,
    pub protected: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowVersion {
    pub at: u64,
    pub fields: Vec<RowField>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowExisting {
    pub id: Id,
    pub title: String,
    pub group: String,
    pub fields: Vec<RowField>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowDetails {
    pub key: String,
    pub kind: Kind,
    pub title: String,
    pub username: String,
    pub group: Option<String>,
    pub status: RowStatus,
    pub fields: Vec<RowField>,
    pub history: Vec<RowVersion>,
    pub existing: Option<RowExisting>,
}

struct PairShape {
    pairs: usize,
    opaque: usize,
    warning: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HiddenStatus {
    pub waiting_for_devices: bool,
    pub waiting_for: Vec<String>,
    pub weaker_deniability: bool,
    pub entries: usize,
    pub opaque_rows: usize,
}

type Usage = BTreeMap<(Id, Option<Vec<u8>>), u64>;

pub struct Vault {
    pub(crate) db: Connection,
    path: PathBuf,
    pub(crate) keys: Keys,
    space: Space,
    hidden: Option<HiddenKeys>,
    outer: Option<Key>,
    master: Option<Key>,
    cache: BTreeMap<Id, Item>,
    split: BTreeSet<Id>,
    foreign: BTreeSet<Id>,
    opaque: BTreeSet<Id>,
    chaff: BTreeSet<Id>,
    freed: BTreeSet<Id>,
    stale: BTreeSet<Id>,
    born: Option<Stamp>,
    root: Option<Id>,
    newer: bool,
    newest: Option<Stamp>,
    seen: Option<i64>,
    suppress: bool,
    settling: bool,
    awaiting_sync: bool,
    hidden_inbox: Vec<inbox::KeyPair>,
    allowed_cache: Option<(Vec<u8>, bool)>,
}

struct Merged {
    item: Option<Item>,
    readable: Vec<Row>,
    unreadable: Vec<Row>,
    newer: Vec<Row>,
    opaque: Vec<Row>,
    chaff: Vec<Row>,
    deleted: Option<bool>,
    target: Option<Stamp>,
    displaced: Vec<(Item, Vec<Row>)>,
    dead: Vec<String>,
}

impl Merged {
    fn blocks(&self, vector: &Vector) -> bool {
        self.unreadable.iter().chain(self.newer.iter()).any(|row| vector.covers(&row.vector))
    }
}

fn merge_rows_plain(keys: &Keys, rows: Vec<Row>) -> Merged {
    merge_rows_with(keys, Space::Ordinary, None, None, rows)
}

fn merge_rows_with(keys: &Keys, space: Space, hidden: Option<&HiddenKeys>, outer: Option<&Key>, rows: Vec<Row>) -> Merged {
    let mut merged =
        Merged { item: None, readable: Vec::new(), unreadable: Vec::new(), newer: Vec::new(), opaque: Vec::new(), chaff: Vec::new(), deleted: None, target: None, displaced: Vec::new(), dead: Vec::new() };
    let mut items = Vec::new();
    let mut tombstones: Vec<(Option<Stamp>, bool, Row)> = Vec::new();
    for row in rows {
        let opened = match space {
            Space::Ordinary => match keys.open_item(row.id, row.epoch, &row.blob) {
                Ok(opened) => Ok(opened),
                Err(Error::Newer) => Err(Error::Newer),
                Err(_) => {
                    if outer.is_some_and(|outer| hidden::outer_open(outer, row.epoch, row.id, &row.blob).is_ok()) {
                        merged.opaque.push(row);
                    } else {
                        merged.unreadable.push(row);
                    }
                    continue;
                }
            },
            Space::Hidden => {
                let Some(outer) = outer else { continue };
                let Ok(inner) = hidden::outer_open(outer, row.epoch, row.id, &row.blob) else { continue };
                let Some(hidden) = hidden else { continue };
                match hidden.open_item(row.epoch, row.id, &inner) {
                    Ok(opened) => Ok(opened),
                    Err(Error::Newer) => Err(Error::Newer),
                    Err(_) => {
                        merged.chaff.push(row);
                        continue;
                    }
                }
            }
        };
        let opened = match opened {
            Ok(opened) => opened,
            Err(Error::Newer) => {
                merged.newer.push(row);
                continue;
            }
            Err(_) => {
                merged.unreadable.push(row);
                continue;
            }
        };
        if space == Space::Hidden && hidden::is_tombstone(&opened) {
            merged.dead.extend(hidden::dead_tags(&opened));
            tombstones.push((hidden::tombstone_target(&opened), hidden::is_root(&opened), row));
            continue;
        }
        if items.first().is_some_and(|first: &Item| first.id != opened.id || (space == Space::Ordinary && first.kind != opened.kind)) {
            merged.unreadable.push(row);
            continue;
        }
        items.push(opened);
        merged.readable.push(row);
    }
    if space == Space::Hidden {
        let wiped = tombstones.iter().any(|(target, _, _)| target.is_none());
        let targets: BTreeSet<Stamp> = tombstones.iter().filter_map(|(target, _, _)| *target).collect();
        let mut gone = Vec::new();
        let mut incarnations: BTreeMap<Stamp, (Vec<Item>, Vec<Row>)> = BTreeMap::new();
        for (item, row) in items.into_iter().zip(std::mem::take(&mut merged.readable)) {
            if wiped || targets.contains(&item.created) {
                gone.push(row);
                continue;
            }
            let incarnation = incarnations.entry(item.created).or_default();
            incarnation.0.push(item);
            incarnation.1.push(row);
        }
        let buried: BTreeSet<String> = incarnations.values().flat_map(|(items, _)| items.iter().filter(|item| hidden::is_root(item)).flat_map(hidden::dead_tags)).collect();
        let dead_roots: Vec<Stamp> = incarnations
            .iter()
            .filter(|(created, (items, _))| items.iter().any(hidden::is_root) && hidden::space_tag(**created).is_ok_and(|tag| buried.contains(&tag)))
            .map(|(created, _)| *created)
            .collect();
        for created in dead_roots {
            if let Some((_, rows)) = incarnations.remove(&created) {
                gone.extend(rows);
            }
        }
        let rooted = incarnations.iter().find(|(_, (items, _))| items.iter().any(hidden::is_root)).map(|(created, _)| *created);
        let first_live = rooted.or_else(|| incarnations.keys().next().copied());
        let first_gone = targets.first().copied();
        let winner_gone = wiped || (rooted.is_none() && first_gone.is_some_and(|gone| first_live.is_none_or(|live| gone < live)));
        if !winner_gone
            && let Some((winner, rows)) = first_live.and_then(|key| incarnations.remove(&key))
        {
            merged.item = Item::merge_many(winner).ok();
            merged.readable = rows;
        }
        for (items, rows) in incarnations.into_values() {
            if let Ok(item) = Item::merge_many(items) {
                merged.displaced.push((item, rows));
            }
        }
        if winner_gone {
            merged.deleted = Some(tombstones.iter().any(|(_, root, _)| *root));
            merged.target = if wiped { None } else { first_gone };
        }
        merged.readable.extend(gone);
        merged.readable.extend(tombstones.into_iter().map(|(_, _, row)| row));
        if merged.deleted.is_some() {
            let others = std::mem::take(&mut merged.unreadable);
            merged.readable.extend(others);
        }
        return merged;
    }
    merged.item = Item::merge_many(items).ok();
    merged
}

fn seal_space(keys: &Keys, space: Space, hidden: Option<&HiddenKeys>, outer: Option<&Key>, item: &Item) -> Result<Vec<u8>> {    match space {
        Space::Ordinary => keys.seal_item(item),
        Space::Hidden => {
            let hidden = hidden.ok_or(Error::Corrupt)?;
            let outer = outer.ok_or(Error::Corrupt)?;
            hidden::seal_hidden(outer, hidden, keys.epoch(), item)
        }
    }
}

fn statements_digest(statements: &[Vec<u8>]) -> Vec<u8> {
    let mut context = digest::Context::new(&digest::SHA256);
    for statement in statements {
        context.update(&(statement.len() as u64).to_be_bytes());
        context.update(statement);
    }
    context.finish().as_ref().to_vec()
}

fn waiting_for(header: &Header, statements: &[Vec<u8>]) -> Vec<String> {
    Members::compute(Some(header), statements).behind().into_iter().map(|member| member.name.clone()).collect()
}

fn allowed_value(header: &Header, statements: &[Vec<u8>]) -> bool {
    waiting_for(header, statements).is_empty()
}

fn merge_rows(keys: &Keys, rows: Vec<Row>) -> Merged {
    merge_rows_plain(keys, rows)
}

#[derive(Default)]
struct SpaceRows {
    freed: Vec<Id>,
    free: Vec<Id>,
    dead: Vec<String>,
}

impl SpaceRows {
    fn take(&mut self) -> Result<Option<Id>> {
        let pool = if self.freed.is_empty() { &mut self.free } else { &mut self.freed };
        if pool.is_empty() {
            return Ok(None);
        }
        let index = hidden::random_below(pool.len())?;
        Ok(Some(pool.swap_remove(index)))
    }
}

fn cover(db: &Connection, outer: &Key, since: u64, device: Id) -> Result<()> {
    let mut groups: BTreeMap<Id, Vec<Row>> = BTreeMap::new();
    for row in replica::all_rows(db)? {
        groups.entry(row.id).or_default().push(row);
    }
    let written: BTreeSet<Id> = replica::ids_since(db, since)?;
    let opaque: Vec<(&Id, &Vec<Row>)> =
        groups.iter().filter(|(_, rows)| rows.iter().all(|row| hidden::outer_open(outer, row.epoch, row.id, &row.blob).is_ok())).collect();
    let pairs = opaque.iter().filter(|(_, rows)| rows.len() > 1).count();
    let block = replica::count_since(db, since)?;
    let paired = written.iter().filter(|id| groups.get(id).is_some_and(|rows| rows.len() > 1)).count();
    if pairs > 0 && paired > 0 {
        let wanted = (paired * opaque.len()).div_ceil(pairs).saturating_sub(block);
        let mut singles: Vec<&Id> = opaque.iter().filter(|(id, rows)| rows.len() == 1 && !written.contains(id)).map(|(id, _)| *id).collect();
        for _ in 0..wanted.min(singles.len()) {
            let id = *singles.swap_remove(hidden::random_below(singles.len())?);
            let row = &groups[&id][0];
            let inner = hidden::outer_open(outer, row.epoch, id, &row.blob)?;
            let blob = hidden::copy_chaff(outer, row.epoch, id, &inner)?;
            let vector = hidden::derive([&row.vector], device)?;
            replica::store_version(db, &Version { id, vector, epoch: row.epoch, blob }, None)?;
        }
    }
    replica::shuffle_since(db, since)
}

fn plain_len_of<'a>(outer: &Key, rows: impl IntoIterator<Item = &'a Row>) -> usize {
    rows.into_iter()
        .filter_map(|row| hidden::outer_open(outer, row.epoch, row.id, &row.blob).ok())
        .map(|inner| inner.len().saturating_sub(crate::crypto::SEAL_OVERHEAD))
        .max()
        .unwrap_or(0)
}

fn is_free_row(outer: &Key, row: &Row) -> bool {
    hidden::bucket_of_blob(row.blob.len()).is_some() && hidden::outer_open(outer, row.epoch, row.id, &row.blob).is_ok()
}

fn own_vector(keys: &Keys, hidden: &HiddenKeys, outer: &Key, rows: Vec<Row>, device: Id, burst: bool) -> Result<Vector> {
    let merged = merge_rows_with(keys, Space::Hidden, Some(hidden), Some(outer), rows);
    match (merged.readable.is_empty(), burst) {
        (true, true) => hidden::lineage(),
        (true, false) => hidden::fresh(device),
        (false, _) => hidden::derive(merged.readable.iter().map(|row| &row.vector), device),
    }
}

fn newest(item: &Item) -> Option<Stamp> {
    item.fields
        .values()
        .map(|field| field.stamp)
        .chain(item.attachments.values().map(|attachment| attachment.stamp))
        .chain(item.history.iter().map(|version| version.stamp))
        .chain(item.purged)
        .chain([item.created])
        .max()
}

impl Vault {
    pub fn is_set_up(path: &Path) -> Result<bool> {
        Ok(replica::header(&replica::open(path)?)?.is_some())
    }

    pub fn create(path: &Path, password: &[u8], kdf: KdfParams) -> Result<Self> {
        Self::create_with_hidden(path, password, None, kdf)
    }

    pub fn create_with_hidden(path: &Path, password: &[u8], hidden_password: Option<&[u8]>, kdf: KdfParams) -> Result<Self> {
        let db = replica::open(path)?;
        if replica::header(&db)?.is_some() {
            return Err(invalid("this device already holds a vault"));
        }
        crate::attempts::succeed(path);
        if let Some(hidden_password) = hidden_password
            && hidden_password == password
        {
            return Err(hidden::invalid_password());
        }
        let (header, keys) = Header::create(password, kdf)?;
        Self::found(db, path, header, keys, password, hidden_password).inspect_err(|_| Self::discard(path))
    }

    pub fn discard(path: &Path) {
        for suffix in ["", "-wal", "-shm"] {
            let mut file = path.as_os_str().to_owned();
            file.push(suffix);
            let _ = std::fs::remove_file(file);
        }
    }

    fn found(db: Connection, path: &Path, header: Header, keys: Keys, password: &[u8], hidden_password: Option<&[u8]>) -> Result<Self> {
        let master = header.kdf.stretch(password)?;
        let dummy = HiddenKeys::derive(&master)?;
        replica::set_header(&db, &header)?;
        let mut vault = Self::with_space(db, path, keys, Space::Ordinary, None, Some(master), None)?;
        vault.suppress = true;
        vault.ensure_aux()?;
        vault.ensure_inbox()?;
        let now = now_millis();
        let hidden = HiddenKeys::derive(&header.kdf.stretch(hidden_password.unwrap_or(password))?)?;
        let pair = inbox::generate()?;
        vault.write_root_chaff(&dummy.root, now)?;
        vault.suppress = false;
        let reserve = if hidden_password.is_some() { 1 + inbox::keypair_parts(&pair).len() } else { 0 };
        vault.maintain_with(now, 0, reserve)?;
        if hidden_password.is_some() {
            vault.write_hidden_root(&hidden, now, true)?;
            vault.install_hidden_inbox(&hidden, &pair, true, now)?;
        }
        Ok(vault)
    }

    pub fn unlock(path: &Path, password: &[u8]) -> Result<Self> {
        crate::attempts::check(path)?;
        match Self::unlock_checked(path, password) {
            Ok(vault) => {
                crate::attempts::succeed(path);
                Ok(vault)
            }
            Err(Error::WrongPassword) => {
                crate::attempts::failed(path)?;
                Err(Error::WrongPassword)
            }
            Err(error) => Err(error),
        }
    }

    pub fn verify_password(&self, password: &[u8]) -> Result<()> {
        crate::attempts::check(&self.path)?;
        match self.password_matches(password) {
            Ok(()) => {
                crate::attempts::succeed(&self.path);
                Ok(())
            }
            Err(Error::WrongPassword) => {
                crate::attempts::failed(&self.path)?;
                Err(Error::WrongPassword)
            }
            Err(error) => Err(error),
        }
    }

    fn password_matches(&self, password: &[u8]) -> Result<()> {
        let header = self.header()?;
        match self.space {
            Space::Ordinary => header.unlock(password).map(drop),
            Space::Hidden => self.confirm_hidden(&HiddenKeys::derive(&header.kdf.stretch(password)?)?),
        }
    }

    pub fn invite_keys(&self) -> Result<(Header, Keys)> {
        if self.space != Space::Ordinary {
            return Err(invalid("Open the vault with the master password to add a device"));
        }
        Ok((self.header()?, self.keys.clone()))
    }

    fn unlock_checked(path: &Path, password: &[u8]) -> Result<Self> {
        let db = replica::open(path)?;
        let header = replica::header(&db)?.ok_or_else(|| invalid("this device holds no vault yet"))?;
        let master = header.master(password)?;
        let ordinary = header.unlock_with(&master);
        let hidden = HiddenKeys::derive(&master)?;
        let outer = hidden::outer_key_for(&header)?;
        let statements = replica::statements(&db)?;
        let digest = statements_digest(&statements);
        let allowed = allowed_value(&header, &statements);
        let hidden_ok = Self::open_hidden_space(&db, &hidden, &outer).is_ok();
        if let Ok(keys) = ordinary {
            let fresh_clone = replica::all_rows(&db)?.is_empty();
            let mut vault = Self::with_space(db, path, keys, Space::Ordinary, None, Some(master), Some((digest, allowed)))?;
            vault.awaiting_sync = fresh_clone;
            vault.suppress = true;
            if !fresh_clone {
                vault.ensure_aux()?;
            }
            vault.ensure_inbox()?;
            let now = now_millis();
            vault.ensure_dummy_root(&hidden.root, now)?;
            vault.suppress = false;
            vault.maintain(now, 0)?;
            return Ok(vault);
        }
        if hidden_ok {
            let keys = Keys::for_hidden(header.epoch, &hidden.master)?;
            let mut vault = Self::with_space(db, path, keys, Space::Hidden, Some(hidden), Some(master), Some((digest, allowed)))?;
            let now = now_millis();
            vault.maintain(now, 0)?;
            return Ok(vault);
        }
        if let Ok(keys) = Keys::for_hidden(header.epoch, &hidden.master) {
            let _ = Self::with_space(db, path, keys, Space::Hidden, Some(hidden), Some(master), Some((digest, allowed)));
        }
        Err(Error::WrongPassword)
    }

    pub fn open_hidden(path: &Path, password: &[u8]) -> Result<Self> {
        crate::attempts::check(path)?;
        match Self::open_hidden_checked(path, password) {
            Ok(vault) => {
                crate::attempts::succeed(path);
                Ok(vault)
            }
            Err(Error::WrongPassword) => {
                crate::attempts::failed(path)?;
                Err(Error::WrongPassword)
            }
            Err(error) => Err(error),
        }
    }

    fn open_hidden_checked(path: &Path, password: &[u8]) -> Result<Self> {
        let db = replica::open(path)?;
        let header = replica::header(&db)?.ok_or_else(|| invalid("this device holds no vault yet"))?;
        let master = header.master(password)?;
        let hidden = HiddenKeys::derive(&master)?;
        let outer = hidden::outer_key_for(&header)?;
        let hidden_ok = Self::open_hidden_space(&db, &hidden, &outer).is_ok();
        if header.unlock_with(&master).is_ok() || !hidden_ok {
            return Err(Error::WrongPassword);
        }
        let statements = replica::statements(&db)?;
        let allowed = (statements_digest(&statements), allowed_value(&header, &statements));
        let keys = Keys::for_hidden(header.epoch, &hidden.master)?;
        Self::with_space(db, path, keys, Space::Hidden, Some(hidden), Some(master), Some(allowed))
    }

    fn open_hidden_space(db: &Connection, hidden: &HiddenKeys, outer: &Key) -> Result<()> {
        let mut live = BTreeSet::new();
        let mut gone = BTreeSet::new();
        for row in replica::all_rows(db)? {
            let Ok(inner) = hidden::outer_open(outer, row.epoch, row.id, &row.blob) else { continue };
            let Ok(item) = hidden.open_item(row.epoch, row.id, &inner) else { continue };
            if hidden::is_tombstone(&item) {
                gone.insert(row.id);
            } else if hidden::is_root(&item) {
                live.insert(row.id);
            }
        }
        if live.iter().any(|id| !gone.contains(id)) { Ok(()) } else { Err(Error::WrongPassword) }
    }

    pub fn with_keys_read(path: &Path, keys: Keys) -> Result<Self> {
        Self::with_space(replica::open(path)?, path, keys, Space::Ordinary, None, None, None)
    }

    pub fn with_keys(path: &Path, keys: Keys) -> Result<Self> {
        let db = replica::open(path)?;
        let mut vault = Self::with_space(db, path, keys, Space::Ordinary, None, None, None)?;
        vault.ensure_inbox()?;
        vault.ensure_aux()?;
        Ok(vault)
    }

    pub fn ensure_inbox(&mut self) -> Result<bool> {
        let header = self.header()?;
        if header.is_legacy() || !self.keys.can_sign() {
            return Ok(false);
        }
        if self.cache.values().any(|item| item.kind == Kind::InboxKey && item.value(field::INBOX_PUBLIC).is_some()) {
            return Ok(false);
        }
        if self.members()?.inbox.is_some() {
            return Ok(false);
        }
        let pair = inbox::generate()?;
        let id = inbox::key_id(&pair.public)?;
        let statement = sign_vault(Claim::Inbox { key: pair.public.clone() }, now_millis(), &header, &self.keys)?;
        self.write(|batch| {
            let mut item = Item::new(id, Kind::InboxKey, batch.stamp);
            item.set(field::INBOX_KEY, Some(STANDARD.encode(pair.secret.as_slice())), true, batch.stamp);
            item.set(field::INBOX_PUBLIC, Some(STANDARD.encode(&pair.public)), false, batch.stamp);
            batch.save(item)
        })?;
        self.add_statements(&[statement])?;
        Ok(true)
    }

    pub fn fork(&self) -> Result<Self> {
        let db = replica::open(&self.path)?;
        Self::with_space(db, &self.path, self.keys.clone(), self.space, self.hidden.clone(), self.master.clone(), self.allowed_cache.clone())
    }

    fn with_space(
        db: Connection,
        path: &Path,
        keys: Keys,
        space: Space,
        hidden: Option<HiddenKeys>,
        master: Option<Key>,
        allowed: Option<(Vec<u8>, bool)>,
    ) -> Result<Self> {
        let header = replica::header(&db)?.ok_or(Error::Corrupt)?;
        let outer = hidden::outer_key_for(&header)?;
        let mut vault = Self {
            db,
            path: path.to_owned(),
            keys,
            space,
            hidden,
            outer: Some(outer),
            master,
            cache: BTreeMap::new(),
            split: BTreeSet::new(),
            foreign: BTreeSet::new(),
            opaque: BTreeSet::new(),
            chaff: BTreeSet::new(),
            freed: BTreeSet::new(),
            stale: BTreeSet::new(),
            born: None,
            root: None,
            newer: false,
            newest: None,
            seen: None,
            suppress: false,
            settling: false,
            awaiting_sync: false,
            hidden_inbox: Vec::new(),
            allowed_cache: allowed,
        };
        vault.refresh()?;
        Ok(vault)
    }

    pub fn space(&self) -> Space {
        self.space
    }

    pub fn hidden_root(&self) -> Option<Id> {
        self.hidden.as_ref().filter(|_| self.space == Space::Hidden).map(|hidden| hidden.root)
    }

    pub(crate) fn aux_item(&self) -> Result<Option<Item>> {
        let header = self.header()?;
        let rows = replica::siblings(&self.db, hidden::aux_id(header.vault))?;
        if rows.is_empty() {
            return Ok(None);
        }
        Ok(merge_rows_plain(&self.keys, rows).item)
    }

    fn write_aux<T>(&mut self, work: impl FnOnce(&mut Item, Stamp) -> Result<T>) -> Result<T> {
        self.refresh()?;
        let tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let header = replica::header(&tx)?.ok_or(Error::Corrupt)?;
        if header.epoch > self.keys.epoch() {
            return Err(Error::Rekeyed);
        }
        if let Some(newest) = self.newest {
            replica::observe(&tx, newest)?;
        }
        let stamp = replica::tick(&tx, now_millis())?;
        let id = hidden::aux_id(header.vault);
        let rows = replica::siblings(&tx, id)?;
        let merged = merge_rows_plain(&self.keys, rows.clone());
        let mut item = match merged.item {
            Some(item) => item,
            None => Item::new(id, Kind::InboxKey, stamp),
        };
        let result = work(&mut item, stamp)?;
        let vector = replica::stamp_vector(&tx, Vector::joined(merged.readable.iter().map(|row| &row.vector)), &rows)?;
        let blob = self.keys.seal_item(&item)?;
        replica::store_version(&tx, &Version { id, vector, epoch: self.keys.epoch(), blob }, None)?;
        tx.commit()?;
        self.seen = Some(replica::data_version(&self.db)?);
        Ok(result)
    }

    pub fn ensure_aux(&mut self) -> Result<()> {
        if self.space != Space::Ordinary {
            return Ok(());
        }
        let seed = self.keys.vault_seed()?;
        let outer = self.outer.as_ref().ok_or(Error::Corrupt)?;
        let outer_text = STANDARD.encode(outer.as_bytes());
        let missing = match self.aux_item()? {
            None => true,
            Some(item) => item.value(hidden::AUX_OUTER).is_none() || item.value(hidden::AUX_SEED).is_none(),
        };
        if missing {
            self.write_aux(|item, stamp| {
                if item.value(hidden::AUX_OUTER).is_none() {
                    item.set(hidden::AUX_OUTER, Some(outer_text.clone()), false, stamp);
                }
                if item.value(hidden::AUX_SEED).is_none() {
                    item.set(hidden::AUX_SEED, Some(seed.to_string()), false, stamp);
                }
                if item.value(hidden::AUX_RATIO).is_none() {
                    item.set(hidden::AUX_RATIO, Some(format!("{:.6}", hidden::ratio_from_seed(seed))), false, stamp);
                }
                Ok(())
            })?;
        }
        Ok(())
    }

    fn load_hidden_inbox(&self) -> Result<Vec<inbox::KeyPair>> {
        let Some(hidden) = self.hidden.as_ref() else { return Ok(Vec::new()) };
        let Some(outer) = self.outer.as_ref() else { return Ok(Vec::new()) };
        let mut sets: BTreeMap<Stamp, Vec<String>> = BTreeMap::new();
        let mut groups: BTreeMap<Id, Vec<Row>> = BTreeMap::new();
        for row in replica::all_rows(&self.db)? {
            groups.entry(row.id).or_default().push(row);
        }
        for rows in groups.into_values() {
            let merged = merge_rows_with(&self.keys, Space::Hidden, Some(hidden), Some(outer), rows);
            let Some(item) = merged.item else { continue };
            if item.kind != Kind::InboxKey || item.is_purged() {
                continue;
            }
            if let Some(part) = item.value(inbox::HIDDEN_FIELD) {
                sets.entry(item.created).or_default().push(part.to_owned());
            }
        }
        Ok(sets
            .into_values()
            .filter_map(|parts| inbox::join_keypair_parts(&parts).ok())
            .filter_map(|encoded| inbox::decode_keypair(&encoded).ok())
            .collect())
    }

    fn install_hidden_inbox(&mut self, hidden: &HiddenKeys, pair: &inbox::KeyPair, burst: bool, now: u64) -> Result<bool> {
        if !self.opaque_allowed()? {
            return Ok(false);
        }
        let parts = inbox::keypair_parts(pair);
        if !burst {
            let shape = self.pair_shape(now)?;
            if shape.pairs + parts.len() > shape.warning {
                return Ok(false);
            }
        }
        let mut rows = self.space_rows(hidden)?;
        if rows.freed.len() + rows.free.len() < parts.len() {
            return Ok(false);
        }
        let tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let header = replica::header(&tx)?.ok_or(Error::Corrupt)?;
        let outer = hidden::outer_key_for(&header)?;
        let epoch = header.epoch;
        let device = replica::device(&tx)?;
        let since = replica::seq(&tx)?;
        let stamp = Stamp { millis: now_millis().max(1), counter: 0, device };
        for part in parts {
            let id = rows.take()?.ok_or(Error::Corrupt)?;
            let mut item = Item::new(id, Kind::InboxKey, stamp);
            item.set(inbox::HIDDEN_FIELD, Some(part), false, stamp);
            let blob = hidden::seal_hidden(&outer, hidden, epoch, &item)?;
            let vector = own_vector(&self.keys, hidden, &outer, replica::siblings(&tx, id)?, device, burst)?;
            replica::store_version(&tx, &Version { id, vector, epoch, blob }, None)?;
        }
        if !burst {
            cover(&tx, &outer, since, device)?;
        }
        tx.commit()?;
        self.invalidate();
        Ok(true)
    }

    fn space_rows(&self, hidden: &HiddenKeys) -> Result<SpaceRows> {
        let outer = self.outer.as_ref().ok_or(Error::Corrupt)?;
        let mut groups: BTreeMap<Id, Vec<Row>> = BTreeMap::new();
        for row in replica::all_rows(&self.db)? {
            groups.entry(row.id).or_default().push(row);
        }
        let mut rows = SpaceRows::default();
        for (id, group) in groups {
            let free = group.len() == 1 && is_free_row(outer, &group[0]);
            let merged = merge_rows_with(&self.keys, Space::Hidden, Some(hidden), Some(outer), group);
            rows.dead.extend(merged.dead.iter().cloned());
            if merged.deleted.is_some() {
                rows.freed.push(id);
            } else if free && merged.readable.is_empty() && merged.newer.is_empty() {
                rows.free.push(id);
            }
        }
        Ok(rows)
    }

    fn hidden_inbox_pair(&mut self, now: u64) -> Result<Option<inbox::KeyPair>> {
        if let Some(pair) = self.hidden_inbox.first() {
            return Ok(Some(pair.clone()));
        }
        if self.space != Space::Hidden {
            return Ok(None);
        }
        let mut pairs = self.load_hidden_inbox()?;
        if pairs.is_empty() {
            let Some(hidden) = self.hidden.clone() else { return Ok(None) };
            let pair = inbox::generate()?;
            if !self.install_hidden_inbox(&hidden, &pair, false, now)? {
                return Ok(None);
            }
            pairs.push(pair);
        }
        let pair = pairs[0].clone();
        self.hidden_inbox = pairs;
        self.invalidate();
        self.refresh()?;
        Ok(Some(pair))
    }

    pub fn hidden_inbox_public(&mut self) -> Result<Option<Vec<u8>>> {
        self.hidden_inbox_public_at(now_millis())
    }

    pub fn hidden_inbox_public_at(&mut self, now: u64) -> Result<Option<Vec<u8>>> {
        if self.space != Space::Hidden {
            return Ok(None);
        }
        Ok(self.hidden_inbox_pair(now)?.map(|pair| pair.public))
    }

    fn aux_state(&mut self) -> Result<ChaffState> {
        let Some(item) = self.aux_item()? else {
            return Ok(ChaffState { seed: self.keys.vault_seed()?, ..Default::default() });
        };
        let number = |name: &str| item.value(name).and_then(|value| value.parse::<u64>().ok());
        Ok(ChaffState {
            seed: number(hidden::AUX_SEED).filter(|seed| *seed != 0).unwrap_or(self.keys.vault_seed()?),
            seeded: number(hidden::AUX_SEEDED).unwrap_or(0),
            ord: number(hidden::AUX_ORD).unwrap_or(0),
            day: number(hidden::AUX_DAY).unwrap_or(0),
            day_count: number(hidden::AUX_DAY_COUNT).unwrap_or(0) as usize,
            week: number(hidden::AUX_WEEK).unwrap_or(0),
            paired: number(hidden::AUX_PAIRED).unwrap_or(0),
        })
    }

    fn save_aux_state(&mut self, state: &ChaffState) -> Result<()> {
        let seed = state.seed;
        self.write_aux(|item, stamp| {
            item.set(hidden::AUX_SEED, Some(seed.to_string()), false, stamp);
            item.set(hidden::AUX_RATIO, Some(format!("{:.6}", hidden::ratio_from_seed(seed))), false, stamp);
            item.set(hidden::AUX_SEEDED, Some(state.seeded.to_string()), false, stamp);
            item.set(hidden::AUX_ORD, Some(state.ord.to_string()), false, stamp);
            item.set(hidden::AUX_DAY, Some(state.day.to_string()), false, stamp);
            item.set(hidden::AUX_DAY_COUNT, Some(state.day_count.to_string()), false, stamp);
            item.set(hidden::AUX_WEEK, Some(state.week.to_string()), false, stamp);
            if state.paired != 0 {
                item.set(hidden::AUX_PAIRED, Some(state.paired.to_string()), false, stamp);
            }
            Ok(())
        })
    }

    fn epoch_of(&self) -> Result<u32> {
        Ok(self.header()?.epoch.min(self.keys.epoch()))
    }

    fn write_opaque_blob(&mut self, id: Id, epoch: u32, blob: Vec<u8>, vector: Vector) -> Result<()> {
        self.write_opaque(id, epoch, blob, vector, false)
    }

    fn write_opaque(&mut self, id: Id, epoch: u32, blob: Vec<u8>, vector: Vector, covered: bool) -> Result<()> {
        let outer = self.outer.clone().ok_or(Error::Corrupt)?;
        let tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let since = replica::seq(&tx)?;
        replica::store_version(&tx, &Version { id, vector, epoch, blob }, None)?;
        if covered {
            cover(&tx, &outer, since, replica::device(&tx)?)?;
        }
        tx.commit()?;
        self.invalidate();
        Ok(())
    }

    fn write_root_chaff(&mut self, root: &Id, now: u64) -> Result<()> {
        if !replica::siblings(&self.db, *root)?.is_empty() {
            return Ok(());
        }
        let outer = self.outer.as_ref().ok_or(Error::Corrupt)?.clone();
        let epoch = self.epoch_of()?;
        let blob = hidden::seal_chaff(&outer, epoch, *root, 1024)?;
        self.write_opaque_blob(*root, epoch, blob, hidden::lineage()?)?;
        let _ = now;
        Ok(())
    }

    fn ensure_dummy_root(&mut self, root: &Id, now: u64) -> Result<()> {
        if self.space == Space::Ordinary {
            self.write_root_chaff(root, now)?;
        }
        Ok(())
    }

    fn write_hidden_root(&mut self, hidden: &HiddenKeys, now: u64, burst: bool) -> Result<()> {
        let outer = self.outer.as_ref().ok_or(Error::Corrupt)?.clone();
        let epoch = self.epoch_of()?;
        let device = self.device()?;
        let mut rows = self.space_rows(hidden)?;
        let id = if self.opaque_allowed()? { rows.take()?.unwrap_or(hidden.root) } else { hidden.root };
        let stamp = crate::clock::Stamp { millis: now.max(1), counter: 0, device };
        let mut item = Item::new(id, Kind::InboxKey, stamp);
        item.set(hidden::ROOT, Some("1".into()), false, stamp);
        item.set("custom.over", Some("0".into()), false, stamp);
        rows.dead.sort();
        rows.dead.dedup();
        if !rows.dead.is_empty() {
            item.set(hidden::DEAD, Some(serde_json::to_string(&rows.dead).map_err(|_| Error::Corrupt)?), false, stamp);
        }
        let blob = hidden::seal_hidden(&outer, hidden, epoch, &item)?;
        let vector = own_vector(&self.keys, hidden, &outer, replica::siblings(&self.db, id)?, device, burst)?;
        self.write_opaque(id, epoch, blob, vector, !burst)?;
        self.invalidate();
        Ok(())
    }

    fn opaque_allowed(&mut self) -> Result<bool> {
        let header = self.header()?;
        let statements = replica::statements(&self.db)?;
        let digest = statements_digest(&statements);
        if let Some((cached, value)) = &self.allowed_cache
            && *cached == digest
        {
            return Ok(*value);
        }
        let value = allowed_value(&header, &statements);
        self.allowed_cache = Some((digest, value));
        Ok(value)
    }

    fn maintain(&mut self, now: u64, new_entries: usize) -> Result<()> {
        self.maintain_with(now, new_entries, 0)
    }

    fn maintain_with(&mut self, now: u64, new_entries: usize, reserve: usize) -> Result<()> {
        if self.space == Space::Hidden && !self.suppress && self.opaque_allowed()? {
            self.settle()?;
            return Ok(());
        }
        if self.suppress || self.space == Space::Hidden {
            return Ok(());
        }
        self.refresh()?;
        let allowed = self.opaque_allowed()?;
        if self.awaiting_sync {
            if self.opaque.len() <= 1 {
                return Ok(());
            }
            self.awaiting_sync = false;
        }
        self.ensure_aux()?;
        let state = self.aux_state()?;
        let rows = replica::all_rows(&self.db)?;
        let outer = self.outer.as_ref().ok_or(Error::Corrupt)?.clone();
        let mut groups: BTreeMap<Id, Vec<Row>> = BTreeMap::new();
        for row in rows {
            groups.entry(row.id).or_default().push(row);
        }
        let mut ordinary_bytes = 0usize;
        let mut opaque_rows = 0usize;
        let mut opaque_bytes = 0usize;
        let mut buckets: Vec<usize> = Vec::new();
        let mut singles: Vec<Id> = Vec::new();
        for (id, group) in &groups {
            let Some(last) = group.last() else { continue };
            if let Some(item) = self.cache.get(id) {
                if !item.is_purged() && !item.kind.is_record() {
                    let latest = last.blob.len();
                    ordinary_bytes += latest;
                    if latest >= crate::crypto::SEAL_OVERHEAD {
                        buckets.push(latest - crate::crypto::SEAL_OVERHEAD);
                    }
                }
                continue;
            }
            if self.opaque.contains(id) {
                opaque_rows += 1;
                opaque_bytes += group.iter().map(|row| row.blob.len()).sum::<usize>();
                if group.len() == 1 && is_free_row(&outer, last) {
                    singles.push(*id);
                }
            }
        }
        let ordinary_entries = self.cache.values().filter(|item| is_entry(item)).count();
        let size = hidden::VaultSize { ordinary_entries, opaque_rows, opaque_bytes, ordinary_bytes };
        let plan = hidden::plan(&state, &size, allowed, now, new_entries);
        let byte_ceiling = size.ordinary_bytes.saturating_mul(2).saturating_add(4 * 1024 * 1024);
        let pick_len = |buckets: &[usize]| -> Result<usize> {
            if hidden::random_unit()? < hidden::RECORD_CHANCE {
                Ok(hidden::RECORD_BUCKET)
            } else if buckets.is_empty() {
                Ok(1024)
            } else {
                Ok(buckets[hidden::random_below(buckets.len())?])
            }
        };
        let epoch = self.epoch_of()?;
        if plan.add > 0 {
            let mut ids: BTreeSet<Id> = groups.keys().copied().collect();
            for _ in 0..plan.add {
                let mut id = Id::random()?;
                while ids.contains(&id) {
                    id = Id::random()?;
                }
                ids.insert(id);
                let blob = hidden::seal_chaff(&outer, epoch, id, pick_len(&buckets)?)?;
                if opaque_bytes.saturating_add(blob.len()) > byte_ceiling {
                    break;
                }
                opaque_bytes += blob.len();
                self.write_opaque_blob(id, epoch, blob, hidden::lineage()?)?;
                opaque_rows += 1;
                singles.push(id);
                if state.paired != 0 && hidden::random_unit()? < hidden::LATE_PAIRS {
                    let partner = if hidden::random_unit()? < 0.5 { singles.len() - 1 } else { hidden::random_below(singles.len())? };
                    let partner = singles.swap_remove(partner);
                    let blob = hidden::seal_chaff(&outer, epoch, partner, pick_len(&buckets)?)?;
                    opaque_bytes += blob.len();
                    self.write_opaque_blob(partner, epoch, blob, hidden::lineage()?)?;
                }
            }
        }
        let mut next = plan.state.clone();
        if next.seed == 0 {
            next.seed = state.seed;
        }
        let pairing = allowed && state.paired == 0 && next.seeded != 0;
        if pairing {
            let share = hidden::PAIR_MIN + hidden::random_unit()? * (hidden::PAIR_SHARE - hidden::PAIR_MIN);
            let wanted = ((share * opaque_rows as f64).round() as usize).saturating_sub(reserve).min(singles.len());
            for _ in 0..wanted {
                let id = singles.swap_remove(hidden::random_below(singles.len())?);
                let blob = hidden::seal_chaff(&outer, epoch, id, pick_len(&buckets)?)?;
                self.write_opaque_blob(id, epoch, blob, hidden::lineage()?)?;
            }
            next.paired = now.max(1);
        }
        if plan.update || plan.add > 0 || pairing || state.seeded == 0 && allowed {
            self.save_aux_state(&next)?;
        }
        if opaque_rows > 0 && hidden::random_unit()? < hidden::SWEEP_CHANCE {
            let count = hidden::SWEEP_MIN + hidden::random_below(hidden::SWEEP_MAX - hidden::SWEEP_MIN + 1)?;
            self.rewrap(count)?;
        }
        self.invalidate();
        Ok(())
    }

    fn rewrap_with(&mut self, max_extra: usize) -> Result<()> {
        if max_extra == 0 {
            return Ok(());
        }
        let roll = hidden::random_below(usize::MAX)?;
        let count = if self.space == Space::Ordinary { 1 + roll % max_extra } else { roll % (max_extra + 1) };
        self.rewrap(count)
    }

    fn rewrap(&mut self, count: usize) -> Result<()> {
        if count == 0 {
            return Ok(());
        }
        let outer = self.outer.as_ref().ok_or(Error::Corrupt)?.clone();
        let mut groups: BTreeMap<Id, usize> = BTreeMap::new();
        let mut sealed: BTreeSet<Id> = BTreeSet::new();
        for row in replica::all_rows(&self.db)? {
            *groups.entry(row.id).or_default() += 1;
            if hidden::outer_open(&outer, row.epoch, row.id, &row.blob).is_err() {
                sealed.insert(row.id);
            }
        }
        let mut pool: Vec<Id> = groups.into_keys().filter(|id| !sealed.contains(id)).collect();
        let mut chosen = Vec::new();
        while chosen.len() < count && !pool.is_empty() {
            chosen.push(pool.swap_remove(hidden::random_below(pool.len())?));
        }
        if chosen.is_empty() {
            return Ok(());
        }
        let tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let device = replica::device(&tx)?;
        for id in chosen {
            let rows = replica::siblings(&tx, id)?;
            let Ok(opened) = rows.iter().map(|row| hidden::outer_open(&outer, row.epoch, id, &row.blob)).collect::<Result<Vec<_>>>() else { continue };
            let Some(first) = opened.first() else { continue };
            let copies = opened.iter().all(|inner| inner.as_slice() == first.as_slice());
            let pick = if copies { 0 } else { hidden::random_below(rows.len())? };
            let vector = if copies {
                hidden::derive(rows.iter().map(|row| &row.vector), device)?
            } else {
                hidden::derive([&rows[pick].vector], device)?
            };
            let blob = hidden::copy_chaff(&outer, rows[pick].epoch, id, &opened[pick])?;
            replica::store_version(&tx, &Version { id, vector, epoch: rows[pick].epoch, blob }, None)?;
        }
        tx.commit()?;
        self.invalidate();
        Ok(())
    }

    pub fn hidden_status(&mut self) -> Result<Option<HiddenStatus>> {
        self.hidden_status_at(now_millis())
    }

    pub fn hidden_status_at(&mut self, now: u64) -> Result<Option<HiddenStatus>> {
        if self.space != Space::Hidden {
            return Ok(None);
        }
        self.refresh()?;
        let root = self.root;
        let allowed = self.opaque_allowed()?;
        let entries = self.cache.values().filter(|item| Some(item.id) != root && is_entry(item)).count();
        let shape = self.pair_shape(now)?;
        let flagged = root.and_then(|root| self.cache.get(&root)).and_then(|item| item.value("custom.over")).is_some_and(|value| value != "0");
        let over_target = flagged || shape.pairs > shape.warning || entries.saturating_add(1) > shape.opaque.max(hidden::FLOOR);
        Ok(Some(HiddenStatus {
            waiting_for_devices: !allowed,
            waiting_for: if allowed { Vec::new() } else { waiting_for(&self.header()?, &replica::statements(&self.db)?) },
            weaker_deniability: over_target,
            entries,
            opaque_rows: shape.opaque,
        }))
    }

    fn pair_shape(&self, now: u64) -> Result<PairShape> {
        let outer = self.outer.as_ref().ok_or(Error::Corrupt)?;
        let mut groups: BTreeMap<Id, (usize, bool)> = BTreeMap::new();
        for row in replica::all_rows(&self.db)? {
            let opaque = hidden::outer_open(outer, row.epoch, row.id, &row.blob).is_ok();
            let entry = groups.entry(row.id).or_insert((0, true));
            entry.0 += 1;
            entry.1 &= opaque;
        }
        let opaque = groups.values().filter(|(_, opaque)| *opaque).count();
        let pairs = groups.values().filter(|(rows, opaque)| *opaque && *rows > 1).count();
        let members = Members::compute(Some(&self.header()?), &replica::statements(&self.db)?);
        let device_days: usize = members.devices.values().map(|member| (now.saturating_sub(member.added) / hidden::DAY_MILLIS) as usize + 1).sum();
        Ok(PairShape { pairs, opaque, warning: hidden::pair_warning(opaque, device_days) })
    }

    pub fn keys(&self) -> &Keys {
        &self.keys
    }

    pub fn header(&self) -> Result<Header> {
        replica::header(&self.db)?.ok_or(Error::Corrupt)
    }

    pub fn device(&self) -> Result<Id> {
        replica::device(&self.db)
    }

    pub fn changes(&self) -> Result<u64> {
        replica::seq(&self.db)
    }

    pub fn refresh(&mut self) -> Result<()> {
        let version = replica::data_version(&self.db)?;
        if self.seen == Some(version) {
            return Ok(());
        }
        let header = self.header()?;
        let rival = self.keys.can_sign() && header.signer.as_deref() != self.keys.signer_public();
        if header.epoch > self.keys.epoch() || (header.epoch == self.keys.epoch() && rival) {
            return Err(Error::Rekeyed);
        }
        let mut groups: BTreeMap<Id, Vec<Row>> = BTreeMap::new();
        let mut newer = replica::statements(&self.db)?
            .iter()
            .any(|statement| crate::members::version(statement).is_some_and(|version| version > crate::format::CURRENT));
        for row in replica::all_rows(&self.db)? {
            if self.space == Space::Ordinary && inbox::looks_like(&row.blob) {
                if inbox::newer(&row.blob) {
                    newer = true;
                }
                continue;
            }
            groups.entry(row.id).or_default().push(row);
        }
        let mut cache = BTreeMap::new();
        let mut split = BTreeSet::new();
        let mut foreign = BTreeSet::new();
        let mut opaque = BTreeSet::new();
        let mut chaff = BTreeSet::new();
        let mut freed = BTreeSet::new();
        let mut root = None;
        let mut root_deleted = false;
        let mut displaced = false;
        let mut dead: BTreeSet<String> = BTreeSet::new();
        let hidden = self.hidden.clone();
        let outer = self.outer.clone();
        let inbox_pair = self.hidden_inbox.clone();
        for (id, rows) in groups {
            let single = self.space == Space::Hidden && rows.len() == 1 && outer.as_ref().is_some_and(|outer| is_free_row(outer, &rows[0]));
            let merged = merge_rows_with(&self.keys, self.space, hidden.as_ref(), outer.as_ref(), rows);
            dead.extend(merged.dead.iter().cloned());
            displaced |= !merged.displaced.is_empty();
            if let Some(was_root) = merged.deleted {
                root_deleted |= was_root;
                if merged.readable.len() > 1 || !merged.displaced.is_empty() {
                    split.insert(id);
                } else {
                    freed.insert(id);
                }
                continue;
            }
            if merged.readable.len() > 1 || !merged.displaced.is_empty() {
                split.insert(id);
            }
            if !merged.newer.is_empty() {
                newer = true;
            }
            if !merged.unreadable.is_empty() {
                foreign.insert(id);
            }
            for row in &merged.opaque {
                opaque.insert(row.id);
            }
            if single && merged.readable.is_empty() && merged.newer.is_empty() {
                let record = merged.chaff.first().is_some_and(|row| {
                    outer.as_ref().is_some_and(|outer| {
                        hidden::outer_open(outer, row.epoch, row.id, &row.blob)
                            .is_ok_and(|inner| inbox::open_any_hidden_record(&inbox_pair, header.vault, row.id, &inner).is_ok())
                    })
                });
                if !record {
                    chaff.insert(id);
                }
            }
            if let Some(item) = merged.item {
                if self.space == Space::Hidden && hidden::is_root(&item) && root.and_then(|root| cache.get(&root)).is_none_or(|current: &Item| item.created < current.created) {
                    root = Some(id);
                }
                cache.insert(id, item);
            }
        }
        if self.space == Space::Hidden && root.is_none() && root_deleted {
            self.wipe_hidden()?;
            self.close_hidden();
            return Err(Error::Rekeyed);
        }
        let born = root.and_then(|root| cache.get(&root)).map(|item: &Item| item.created);
        let mut stale = std::mem::take(&mut self.stale);
        if let Some(root_item) = root.and_then(|root| cache.get(&root)) {
            dead.extend(hidden::dead_tags(root_item));
        }
        if let (Some(opened), Some(born)) = (self.born, born)
            && opened != born
            && dead.contains(&hidden::space_tag(opened)?)
        {
            let device = replica::device(&self.db)?;
            stale.extend(
                cache
                    .iter()
                    .filter(|(id, item)| Some(**id) != root && item.created.device == device && item.value(field::SPACE).is_none())
                    .map(|(id, _)| *id),
            );
        }
        stale.extend(cache.iter().filter(|(_, item)| item.value(field::SPACE).is_some_and(|tag| dead.contains(tag))).map(|(id, _)| *id));
        stale.retain(|id| cache.contains_key(id));
        for id in &stale {
            cache.remove(id);
            split.insert(*id);
        }
        self.stale = stale;
        if born.is_some() {
            self.born = born;
        }
        self.newest = cache.values().filter_map(newest).max();
        self.cache = cache;
        self.split = split;
        self.foreign = foreign;
        self.opaque = opaque;
        self.chaff = chaff;
        self.freed = freed;
        self.root = root;
        self.newer = newer;
        self.seen = Some(version);
        if displaced && self.space == Space::Hidden && !self.suppress && !self.settling && self.opaque_allowed()? {
            self.settling = true;
            let settled = self.settle();
            let refreshed = if settled.is_ok() { self.refresh() } else { Ok(()) };
            self.settling = false;
            if settled.is_err() {
                self.invalidate();
            }
            refreshed?;
        }
        Ok(())
    }

    pub fn newer_format(&mut self) -> Result<bool> {
        self.refresh()?;
        Ok(self.newer)
    }

    pub(crate) fn invalidate(&mut self) {
        self.seen = None;
    }

    pub fn items(&mut self) -> Result<impl Iterator<Item = &Item>> {
        self.refresh()?;
        Ok(self.cache.values().filter(|item| !item.is_purged() && !item.kind.is_record()))
    }

    pub fn entries(&mut self) -> Result<Vec<&Item>> {
        let mut entries: Vec<&Item> = self
            .items()?
            .filter(|item| item.kind != Kind::Group && item.trashed_at().is_none())
            .collect();
        entries.sort_by_cached_key(|item| sort_key(item));
        Ok(entries)
    }

    pub fn trashed(&mut self) -> Result<Vec<&Item>> {
        let mut trashed: Vec<&Item> = self
            .items()?
            .filter(|item| item.kind != Kind::Group && item.trashed_at().is_some())
            .collect();
        trashed.sort_by_key(|item| std::cmp::Reverse(item.trashed_at()));
        Ok(trashed)
    }

    pub fn item(&mut self, id: Id) -> Result<&Item> {
        self.refresh()?;
        self.cache.get(&id).filter(|item| !item.is_purged() && !item.kind.is_record()).ok_or(Error::NotFound)
    }

    pub fn peek(&self, id: Id) -> Option<&Item> {
        self.cache.get(&id).filter(|item| !item.is_purged() && !item.kind.is_record())
    }

    pub fn export_passkey(&mut self, id: Id, credential_id: Option<&[u8]>, password: &[u8]) -> Result<Zeroizing<String>> {
        self.verify_password(password)?;
        crate::format::passkey_file(self.item(id)?, credential_id).ok_or(Error::NotFound)
    }

    pub fn mark_used(&mut self, id: Id) -> Result<()> {
        self.touch(id, None)
    }

    pub fn mark_passkey_used(&mut self, id: Id, credential_id: &[u8]) -> Result<()> {
        self.touch(id, Some(webauthn::encode(credential_id)))
    }

    fn touch(&mut self, id: Id, credential: Option<String>) -> Result<()> {
        self.refresh()?;
        let live: BTreeSet<Id> = self.cache.values().filter(|item| is_entry(item)).map(|item| item.id).collect();
        if !live.contains(&id) {
            return Err(Error::NotFound);
        }
        let device = self.device()?;
        let shared = usage_id(device)?;
        let record = match self.space {
            Space::Ordinary => Some(shared),
            Space::Hidden => self.cache.values().find(|item| item.kind == Kind::Usage && item.created.device == device && item.id != shared).map(|item| item.id),
        };
        let names: Vec<String> = std::iter::once(id.to_string()).chain(credential.map(|credential| format!("{id}:{credential}"))).collect();
        let now = now_millis();
        let recent = record.and_then(|record| self.cache.get(&record)).filter(|usage| !usage.is_purged());
        if names.iter().all(|name| recent.and_then(|usage| usage.fields.get(name)).is_some_and(|field| now.saturating_sub(field.stamp.millis) < USED_AGAIN_MILLIS)) {
            return Ok(());
        }
        self.write(|batch| {
            let mut usage = match record.map_or(Err(Error::NotFound), |record| batch.load(record)) {
                Ok(usage) => usage,
                Err(Error::NotFound) if batch.space == Space::Ordinary => Item::new(shared, Kind::Usage, batch.stamp),
                Err(Error::NotFound) => batch.insert(Kind::Usage)?,
                Err(error) => return Err(error),
            };
            for name in names {
                usage.fields.insert(name, Field { value: None, protected: false, stamp: batch.stamp });
            }
            usage.fields.retain(|name, _| name.split(':').next().and_then(|id| id.parse::<Id>().ok()).is_some_and(|id| live.contains(&id)));
            if usage.fields.len() > MAX_USED {
                let mut stamps: Vec<Stamp> = usage.fields.values().map(|field| field.stamp).collect();
                stamps.sort_unstable_by(|left, right| right.cmp(left));
                let oldest = stamps[MAX_USED - 1];
                usage.fields.retain(|_, field| field.stamp >= oldest);
            }
            batch.save(usage)
        })
    }

    pub fn forget_silent_usage(&mut self, now: u64) -> Result<usize> {
        self.refresh()?;
        let mine = usage_id(self.device()?)?;
        let silent: Vec<Id> = self
            .cache
            .values()
            .filter(|item| item.kind == Kind::Usage && !item.is_purged() && item.id != mine)
            .filter(|item| newest(item).is_none_or(|stamp| now.saturating_sub(stamp.millis) >= SILENT_MILLIS))
            .map(|item| item.id)
            .collect();
        if silent.is_empty() {
            return Ok(0);
        }
        self.write(|batch| {
            for id in &silent {
                let usage = batch.load(*id)?;
                batch.purge(usage)?;
            }
            Ok(silent.len())
        })
    }

    pub(crate) fn records(&mut self, kind: Kind) -> Result<Vec<Item>> {
        self.refresh()?;
        Ok(self.cache.values().filter(|item| item.kind == kind && !item.is_purged()).cloned().collect())
    }

    pub fn used(&mut self) -> Result<BTreeMap<Id, u64>> {
        Ok(self.usage()?.into_iter().filter_map(|((id, credential), at)| credential.is_none().then_some((id, at))).collect())
    }

    pub fn passkeys_used(&mut self) -> Result<BTreeMap<(Id, Vec<u8>), u64>> {
        Ok(self.usage()?.into_iter().filter_map(|((id, credential), at)| Some(((id, credential?), at))).collect())
    }

    fn usage(&mut self) -> Result<Usage> {
        self.refresh()?;
        let mut used = BTreeMap::new();
        for usage in self.cache.values().filter(|item| item.kind == Kind::Usage && !item.is_purged()) {
            for (name, field) in &usage.fields {
                let (id, credential) = match name.split_once(':') {
                    Some((id, credential)) => match webauthn::decode(credential) {
                        Some(credential) => (id, Some(credential)),
                        None => continue,
                    },
                    None => (name.as_str(), None),
                };
                if let Ok(id) = id.parse::<Id>() {
                    let at = used.entry((id, credential)).or_insert(0);
                    *at = field.stamp.millis.max(*at);
                }
            }
        }
        Ok(used)
    }

    pub fn groups(&mut self) -> Result<Vec<Group>> {
        self.refresh()?;
        let mut groups: Vec<Group> = ordered_groups(&self.cache)
            .into_iter()
            .map(|group| Group { id: group.id, name: group.value(field::TITLE).unwrap_or_default().to_owned(), count: 0 })
            .collect();
        for item in self.cache.values() {
            if !is_entry(item) {
                continue;
            }
            if let Some(group) = item.group().and_then(|id| groups.iter_mut().find(|group| group.id == id)) {
                group.count += 1;
            }
        }
        Ok(groups)
    }

    pub fn group_of(&mut self, id: Id) -> Result<Option<Group>> {
        let group = self.item(id)?.group();
        Ok(group.and_then(|group| self.groups().ok()?.into_iter().find(|candidate| candidate.id == group)))
    }

    pub fn create_item(&mut self, kind: Kind, changes: &[Change]) -> Result<Id> {
        if kind == Kind::Group {
            return Err(invalid("groups are created with create_group"));
        }
        let changes = normalize(changes)?;
        if kind != Kind::Note && has_option_change(&changes) {
            return Err(invalid("options belong to notes"));
        }
        let taken = self.identities()?;
        let id = self.write(|batch| {
            let mut item = batch.insert(kind)?;
            apply(&mut item, &changes, batch.stamp);
            item.detect_markdown(batch.stamp);
            check_unique(&taken, &item)?;
            let id = item.id;
            batch.save(item)?;
            Ok(id)
        })?;
        self.forget_saved_passwords(&changes)?;
        Ok(id)
    }

    pub fn update(&mut self, id: Id, changes: &[Change]) -> Result<()> {
        let changes = normalize(changes)?;
        let taken = self.identities()?;
        self.write(|batch| {
            let mut item = batch.entry(id)?;
            if item.kind != Kind::Note && has_option_change(&changes) {
                return Err(invalid("options belong to notes"));
            }
            let before = identity(&item);
            let notes = changes.iter().any(|change| change.name == field::NOTES);
            item.remember(batch.stamp);
            apply(&mut item, &changes, batch.stamp);
            if notes {
                item.detect_markdown(batch.stamp);
            }
            if item.trashed_at().is_none() && identity(&item) != before {
                check_unique(&taken, &item)?;
            }
            batch.save(item)
        })?;
        self.forget_saved_passwords(&changes)
    }

    pub fn update_loaded(&mut self, id: Id, revision: &str, changes: &[Change]) -> Result<()> {
        if revision.trim().is_empty() {
            return Err(invalid("the entry was not loaded completely"));
        }
        let changes = normalize(changes)?;
        if changes.is_empty() {
            self.refresh()?;
            if crate::item::revision(self.item(id)?) != revision {
                return Err(Error::Conflict);
            }
            return Ok(());
        }
        let taken = self.identities()?;
        self.write(|batch| {
            let mut item = batch.entry(id)?;
            if crate::item::revision(&item) != revision {
                return Err(Error::Conflict);
            }
            if item.kind != Kind::Note && has_option_change(&changes) {
                return Err(invalid("options belong to notes"));
            }
            let before = identity(&item);
            let notes = changes.iter().any(|change| change.name == field::NOTES);
            item.remember(batch.stamp);
            apply(&mut item, &changes, batch.stamp);
            if notes {
                item.detect_markdown(batch.stamp);
            }
            if item.trashed_at().is_none() && identity(&item) != before {
                check_unique(&taken, &item)?;
            }
            batch.save(item)
        })?;
        self.forget_saved_passwords(&changes)
    }

    pub fn edit_fields(&mut self, id: Id, edits: &[FieldEdit]) -> Result<()> {
        let taken = self.identities()?;
        let mut written = Vec::new();
        self.write(|batch| {
            let mut item = batch.entry(id)?;
            if item.trashed_at().is_some() {
                return Err(Error::NotFound);
            }
            let mut changes = Vec::new();
            for edit in edits {
                if edit.name == field::URLS {
                    let mut lines: Vec<String> = item.value(field::URLS).unwrap_or_default().lines().map(str::trim).filter(|line| !line.is_empty()).map(str::to_owned).collect();
                    match (&edit.before, &edit.after) {
                        (Some(before), after) => {
                            let at = lines.iter().position(|line| line == before).ok_or(Error::Conflict)?;
                            match after {
                                Some(after) => lines[at] = after.clone(),
                                None => {
                                    lines.remove(at);
                                }
                            }
                        }
                        (None, Some(after)) => lines.push(after.clone()),
                        (None, None) => {}
                    }
                    let joined = (!lines.is_empty()).then(|| lines.join("\n"));
                    if joined.as_deref() != item.value(field::URLS).filter(|value| !value.is_empty()) {
                        changes.push(Change { name: field::URLS.to_owned(), value: joined, protected: false });
                    }
                } else {
                    let current = item.value(&edit.name).filter(|value| !value.is_empty());
                    if current != edit.before.as_deref() {
                        return Err(Error::Conflict);
                    }
                    if current != edit.after.as_deref() {
                        changes.push(Change { name: edit.name.clone(), value: edit.after.clone(), protected: edit.protected });
                    }
                }
            }
            let changes = normalize(&changes)?;
            if changes.is_empty() {
                return Ok(());
            }
            let before = identity(&item);
            item.remember(batch.stamp);
            apply(&mut item, &changes, batch.stamp);
            if identity(&item) != before {
                check_unique(&taken, &item)?;
            }
            written = changes;
            batch.save(item)
        })?;
        self.forget_saved_passwords(&written)
    }

    pub fn mark_task(&mut self, id: Id, revision: &str, line: usize, done: bool) -> Result<()> {
        let item = self.item(id)?;
        if crate::item::revision(item) != revision {
            return Err(Error::Conflict);
        }
        let notes = item.fields.get(field::NOTES).filter(|_| item.markdown()).ok_or_else(|| invalid("the entry has no Markdown note"))?;
        let text = notes.value.as_deref().unwrap_or_default();
        let marked = crate::markdown::mark_task(text, line, done).ok_or_else(|| invalid("the line is not a checklist item"))?;
        let change = Change { name: field::NOTES.to_owned(), value: Some(marked), protected: notes.protected };
        if change.value.as_deref() == Some(text) {
            return Ok(());
        }
        self.update_loaded(id, revision, &[change])
    }

    fn forget_saved_passwords(&mut self, changes: &[Change]) -> Result<()> {
        match changes.iter().find(|change| change.name == field::PASSWORD).and_then(|change| change.value.as_deref()) {
            Some(password) => self.forget_generated_password(password, now_millis()),
            None => Ok(()),
        }
    }

    pub fn restore_version(&mut self, id: Id, version: Stamp) -> Result<()> {
        self.write(|batch| {
            let mut item = batch.entry(id)?;
            let restored = item.history.iter().find(|candidate| candidate.stamp == version).cloned().ok_or(Error::NotFound)?;
            item.remember(batch.stamp);
            restore(&mut item, &restored.fields, restored.options.as_ref(), batch.stamp);
            batch.save(item)
        })
    }

    pub fn move_to(&mut self, id: Id, group: Option<Id>) -> Result<()> {
        self.move_each(&[(id, group)]).map(drop)
    }

    pub fn move_many(&mut self, ids: &[Id], group: Option<Id>) -> Result<usize> {
        let moves: Vec<(Id, Option<Id>)> = ids.iter().map(|id| (*id, group)).collect();
        self.move_each(&moves)
    }

    pub fn move_each(&mut self, moves: &[(Id, Option<Id>)]) -> Result<usize> {
        self.write(|batch| {
            let mut checked = BTreeSet::new();
            for (_, group) in moves {
                let Some(group) = *group else { continue };
                if !checked.insert(group) {
                    continue;
                }
                let target = batch.load(group)?;
                if target.kind != Kind::Group || target.trashed_at().is_some() {
                    return Err(Error::NotFound);
                }
            }
            let mut seen = BTreeSet::new();
            let mut changed = 0;
            for (id, group) in moves {
                if !seen.insert(*id) {
                    continue;
                }
                let mut item = batch.entry(*id)?;
                if item.group() == *group {
                    continue;
                }
                item.set(field::GROUP, group.map(|group| group.to_string()), false, batch.stamp);
                batch.save(item)?;
                changed += 1;
            }
            Ok(changed)
        })
    }

    pub fn trash_item(&mut self, id: Id) -> Result<()> {
        self.trash_many(&[id]).map(drop)
    }

    pub fn trash_many(&mut self, ids: &[Id]) -> Result<usize> {
        self.write(|batch| {
            let mut seen = BTreeSet::new();
            let mut trashed = 0;
            for id in ids {
                if !seen.insert(*id) {
                    continue;
                }
                let mut item = batch.entry(*id)?;
                if item.trashed_at().is_some() {
                    continue;
                }
                item.set(field::TRASHED, Some(batch.stamp.millis.to_string()), false, batch.stamp);
                batch.save(item)?;
                trashed += 1;
            }
            Ok(trashed)
        })
    }

    pub fn restore_item(&mut self, id: Id) -> Result<()> {
        self.restore_many(&[id]).map(drop)
    }

    pub fn restore_many(&mut self, ids: &[Id]) -> Result<usize> {
        self.refresh()?;
        let mut removed_groups: BTreeMap<Id, String> = BTreeMap::new();
        for item in self.cache.values().filter(|item| item.kind == Kind::Activity && !item.is_purged()) {
            if let Some(activity) = Activity::from_item(item) {
                for (id, name) in activity.removed_groups {
                    removed_groups.entry(id).or_insert(name);
                }
            }
        }
        let mut live_groups: BTreeMap<String, Id> = self
            .cache
            .values()
            .filter(|item| item.kind == Kind::Group && !item.is_purged() && item.trashed_at().is_none())
            .filter_map(|item| item.value(field::TITLE).map(|name| (name.trim().to_lowercase(), item.id)))
            .collect();
        let mut taken = self.identities()?;
        self.write(|batch| {
            let mut seen = BTreeSet::new();
            let mut restored = 0;
            for id in ids {
                if !seen.insert(*id) {
                    continue;
                }
                let mut item = batch.entry(*id)?;
                if item.trashed_at().is_none() {
                    continue;
                }
                check_unique(&taken, &item)?;
                taken.push((identity(&item), item.id));
                if let Some(group) = item.group() {
                    match batch.load(group) {
                        Ok(mut target) if target.kind == Kind::Group && target.trashed_at().is_some() => {
                            target.set(field::TRASHED, None, false, batch.stamp);
                            batch.save(target)?;
                        }
                        Ok(target) if target.kind == Kind::Group => {}
                        _ => {
                            if let Some(name) = removed_groups.get(&group) {
                                let key = name.trim().to_lowercase();
                                let target = match live_groups.get(&key) {
                                    Some(existing) => *existing,
                                    None => {
                                        let mut created = batch.insert(Kind::Group)?;
                                        created.set(field::TITLE, Some(name.clone()), false, batch.stamp);
                                        let created_id = created.id;
                                        batch.save(created)?;
                                        live_groups.insert(key, created_id);
                                        created_id
                                    }
                                };
                                item.set(field::GROUP, Some(target.to_string()), false, batch.stamp);
                            }
                        }
                    }
                }
                item.set(field::TRASHED, None, false, batch.stamp);
                batch.save(item)?;
                restored += 1;
            }
            Ok(restored)
        })
    }

    pub fn purge_item(&mut self, id: Id) -> Result<()> {
        self.write(|batch| {
            let item = batch.entry(id)?;
            batch.purge(item)
        })
    }

    pub fn purge_many(&mut self, ids: &[Id]) -> Result<usize> {
        self.write(|batch| {
            let mut purged = 0;
            for id in ids {
                let item = match batch.entry(*id) {
                    Err(Error::NotFound) => continue,
                    item => item?,
                };
                if item.trashed_at().is_some() {
                    batch.purge(item)?;
                    purged += 1;
                }
            }
            Ok(purged)
        })
    }

    pub fn purge_expired(&mut self, now: u64) -> Result<usize> {
        self.refresh()?;
        let expired: Vec<Id> = self
            .cache
            .values()
            .filter(|item| !item.is_purged() && !item.kind.is_record())
            .filter(|item| item.trashed_at().is_some_and(|at| now.saturating_sub(at) >= TRASH_MILLIS))
            .map(|item| item.id)
            .collect();
        if expired.is_empty() {
            return Ok(0);
        }
        self.write(|batch| {
            let mut purged = 0;
            for id in &expired {
                let item = match batch.load(*id) {
                    Err(Error::NotFound) => continue,
                    item => item?,
                };
                if item.trashed_at().is_some_and(|at| now.saturating_sub(at) >= TRASH_MILLIS) {
                    batch.purge(item)?;
                    purged += 1;
                }
            }
            Ok(purged)
        })
    }

    pub fn create_group(&mut self, name: &str) -> Result<Id> {
        let name = self.group_name(name, None)?;
        self.write(|batch| {
            let mut group = batch.insert(Kind::Group)?;
            group.set(field::TITLE, Some(name), false, batch.stamp);
            let id = group.id;
            batch.save(group)?;
            Ok(id)
        })
    }

    pub fn rename_group(&mut self, id: Id, name: &str) -> Result<()> {
        let name = self.group_name(name, Some(id))?;
        self.write(|batch| {
            let mut group = batch.group(id)?;
            group.set(field::TITLE, Some(name), false, batch.stamp);
            batch.save(group)
        })
    }

    pub fn move_group(&mut self, id: Id, index: usize) -> Result<()> {
        self.refresh()?;
        let mut order: Vec<(Id, Option<String>)> =
            ordered_groups(&self.cache).into_iter().map(|group| (group.id, position(group).map(str::to_owned))).collect();
        let from = order.iter().position(|(group, _)| *group == id).ok_or(Error::NotFound)?;
        let index = index.min(order.len() - 1);
        if from == index {
            return Ok(());
        }
        let moved = order.remove(from);
        order.insert(index, moved);
        let placed = placed(&order, index);
        self.write(|batch| {
            for (group, key) in placed {
                let mut item = batch.group(group)?;
                item.set(field::POSITION, Some(key), false, batch.stamp);
                batch.save(item)?;
            }
            Ok(())
        })
    }

    pub fn delete_group(&mut self, id: Id, target: GroupTarget) -> Result<usize> {
        self.refresh()?;
        if let GroupTarget::Group(Some(destination)) = target {
            if destination == id {
                return Err(invalid("cannot move the entries into the group being deleted"));
            }
            let group = self.cache.get(&destination).ok_or(Error::NotFound)?;
            if group.kind != Kind::Group || group.is_purged() || group.trashed_at().is_some() {
                return Err(Error::NotFound);
            }
        }
        let members: Vec<(Id, bool)> = self
            .cache
            .values()
            .filter(|item| item.kind != Kind::Group && !item.kind.is_record() && !item.is_purged() && item.group() == Some(id))
            .map(|item| (item.id, item.trashed_at().is_none()))
            .collect();
        let moved = members.iter().filter(|(_, live)| *live).count();
        self.write(|batch| {
            let group = batch.group(id)?;
            for (member, live) in &members {
                let mut item = batch.load(*member)?;
                match target {
                    GroupTarget::Group(destination) => {
                        item.set(field::GROUP, destination.map(|group| group.to_string()), false, batch.stamp);
                    }
                    GroupTarget::Trash => {
                        item.set(field::GROUP, None, false, batch.stamp);
                        if *live {
                            item.set(field::TRASHED, Some(batch.stamp.millis.to_string()), false, batch.stamp);
                        }
                    }
                }
                batch.save(item)?;
            }
            batch.purge(group)?;
            Ok(moved)
        })
    }

    pub fn restore_group(&mut self, name: &str, ids: &[Id]) -> Result<Id> {
        let name = self.free_group_name(name, None)?;
        let mut taken = self.identities()?;
        self.write(|batch| {
            let mut group = batch.insert(Kind::Group)?;
            group.set(field::TITLE, Some(name.clone()), false, batch.stamp);
            let group_id = group.id;
            batch.save(group)?;
            let mut seen = BTreeSet::new();
            for id in ids {
                if !seen.insert(*id) {
                    continue;
                }
                let mut item = batch.entry(*id)?;
                if item.trashed_at().is_some() {
                    check_unique(&taken, &item)?;
                    taken.push((identity(&item), item.id));
                }
                item.set(field::GROUP, Some(group_id.to_string()), false, batch.stamp);
                item.set(field::TRASHED, None, false, batch.stamp);
                batch.save(item)?;
            }
            Ok(group_id)
        })
    }

    pub fn attach(&mut self, id: Id, name: &str, data: &[u8]) -> Result<Id> {
        let name = name.trim();
        if name.is_empty() {
            return Err(invalid("the file needs a name"));
        }
        if data.len() > MAX_ATTACHMENT {
            return Err(invalid(format!("files are limited to {} MiB", MAX_ATTACHMENT / 1024 / 1024)));
        }
        self.write(|batch| {
            let mut item = batch.entry(id)?;
            let attachment = Id::random()?;
            batch.put_blob(attachment, data)?;
            item.attachments.insert(
                attachment,
                Attachment { name: name.to_owned(), size: data.len() as u64, removed: false, stamp: batch.stamp },
            );
            batch.save(item)?;
            Ok(attachment)
        })
    }

    pub fn detach(&mut self, id: Id, attachment: Id) -> Result<()> {
        self.write(|batch| {
            let mut item = batch.entry(id)?;
            let entry = item.attachments.get_mut(&attachment).filter(|entry| !entry.removed).ok_or(Error::NotFound)?;
            entry.removed = true;
            entry.stamp = batch.stamp;
            batch.drop_blob(attachment)?;
            batch.save(item)
        })
    }

    pub fn attachment(&mut self, id: Id, attachment: Id) -> Result<Zeroizing<Vec<u8>>> {
        if self.item(id)?.live_attachments().all(|(candidate, _)| *candidate != attachment) {
            return Err(Error::NotFound);
        }
        match replica::load_blob(&self.db, attachment)? {
            Some(BlobRow { data: Some(data), epoch, deleted: false, .. }) => match self.space {
                Space::Ordinary => self.keys.open_attachment(attachment, epoch, &data),
                Space::Hidden => self.hidden.as_ref().ok_or(Error::Corrupt)?.open_attachment(attachment, epoch, &data),
            },
            _ => Err(invalid("the file is not downloaded yet, sync this device with another one")),
        }
    }

    pub fn backup(&mut self, password: &[u8], kdf: KdfParams, now: u64) -> Result<Vec<u8>> {
        self.verify_password(password)?;
        self.refresh()?;
        let items: Vec<Item> = self
            .cache
            .values()
            .filter(|item| !item.is_purged() && !matches!(item.kind, Kind::Usage | Kind::Activity | Kind::Inbox | Kind::InboxKey | Kind::AppIcon | Kind::WebsiteIcon))
            .cloned()
            .map(without_space_marks)
            .collect();
        let mut files = Vec::new();
        for item in &items {
            for (id, _) in item.live_attachments() {
                if let Some(BlobRow { data: Some(data), epoch, deleted: false, .. }) = replica::load_blob(&self.db, *id)? {
                    files.push(backup::File { id: *id, data: self.keys.open_attachment(*id, epoch, &data)?.to_vec() });
                }
            }
        }
        let mut opaque = Vec::new();
        let outer = self.outer.as_ref().ok_or(Error::Corrupt)?;
        for row in replica::all_rows(&self.db)? {
            if self.keys.open_item(row.id, row.epoch, &row.blob).is_ok() {
                continue;
            }
            if hidden::outer_open(outer, row.epoch, row.id, &row.blob).is_ok() {
                opaque.push(backup::Opaque { id: row.id, epoch: row.epoch, vector: row.vector.to_bytes(), blob: row.blob.clone() });
            }
        }
        let header = self.header()?;
        let vault = header.vault;
        backup::seal(&backup::Backup { items, files, opaque, vault: Some(vault), header_kdf: Some(header.kdf) }, password, kdf, now)
    }

    pub fn import(&mut self, backup: &backup::Backup) -> Result<backup::Imported> {
        let state = self.backup_state()?;
        let (imported, _) = self.write(|batch| apply_backup(batch, backup, &state, None))?;
        Ok(imported)
    }

    pub fn restore_opaque(&mut self, backup: &backup::Backup) -> Result<usize> {
        if self.space != Space::Ordinary {
            return Err(invalid("opaque rows are restored from the ordinary space"));
        }
        let Some(old_vault) = backup.vault else { return Ok(0) };
        let old_outer = hidden::outer_key_for_vault(old_vault)?;
        let new_outer = self.outer.as_ref().ok_or(Error::Corrupt)?.clone();
        let aux = hidden::aux_id(self.header()?.vault);
        let mut restored = 0;
        let tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        for row in &backup.opaque {
            let Ok(inner) = hidden::outer_open(&old_outer, row.epoch, row.id, &row.blob) else { continue };
            if row.id == aux {
                continue;
            }
            let blob = hidden::outer_seal(&new_outer, row.epoch, row.id, &inner)?;
            let vector = Vector::from_bytes(&row.vector).unwrap_or_default();
            if vector.is_empty() {
                continue;
            }
            if replica::store_version(&tx, &Version { id: row.id, vector, epoch: row.epoch, blob }, None)? {
                restored += 1;
            }
        }
        tx.commit()?;
        self.invalidate();
        self.refresh()?;
        Ok(restored)
    }

    pub fn create_hidden_space(&mut self, current_password: &[u8], hidden_password: &[u8]) -> Result<()> {
        self.add_hidden_space(Some(current_password), hidden_password)
    }

    pub fn create_hidden_space_open(&mut self, hidden_password: &[u8]) -> Result<()> {
        self.add_hidden_space(None, hidden_password)
    }

    fn add_hidden_space(&mut self, current_password: Option<&[u8]>, hidden_password: &[u8]) -> Result<()> {
        if self.space != Space::Ordinary {
            return Err(invalid("a hidden space is created from the ordinary space"));
        }
        if String::from_utf8_lossy(hidden_password).chars().count() < 8 {
            return Err(invalid("the hidden password needs at least 8 characters"));
        }
        if current_password.is_some_and(|current| current == hidden_password) {
            return Err(hidden::invalid_password());
        }
        let header = self.header()?;
        if let Some(current_password) = current_password {
            self.verify_password(current_password)?;
        }
        crate::attempts::check(&self.path)?;
        let kek = header.kdf.stretch(hidden_password)?;
        let hidden = HiddenKeys::derive(&kek)?;
        if header.unlock_with(&kek).is_ok() {
            return Err(hidden::invalid_password());
        }
        let outer = self.outer.as_ref().ok_or(Error::Corrupt)?.clone();
        if Self::open_hidden_space(&self.db, &hidden, &outer).is_ok() {
            crate::attempts::failed(&self.path)?;
            return Err(invalid("this vault already has a hidden space with that password"));
        }
        let now = now_millis();
        self.write_hidden_root(&hidden, now, false)?;
        self.refresh()?;
        Ok(())
    }

    pub fn confirm_hidden(&self, candidate: &HiddenKeys) -> Result<()> {
        let own = self.hidden.as_ref().ok_or(Error::WrongPassword)?;
        aws_lc_rs::constant_time::verify_slices_are_equal(candidate.master.as_bytes(), own.master.as_bytes()).map_err(|_| Error::WrongPassword)
    }

    pub fn delete_hidden_space(&mut self) -> Result<()> {
        if self.space != Space::Hidden {
            return Err(invalid("a hidden space is deleted from the hidden space itself"));
        }
        self.refresh()?;
        self.wipe_hidden()?;
        self.close_hidden();
        Ok(())
    }

    fn wipe_hidden(&mut self) -> Result<()> {
        let hidden = self.hidden.clone().ok_or(Error::Corrupt)?;
        let outer = self.outer.as_ref().ok_or(Error::Corrupt)?.clone();
        let header = self.header()?;
        let epoch = self.epoch_of()?;
        let pairs = if self.hidden_inbox.is_empty() { self.load_hidden_inbox()? } else { self.hidden_inbox.clone() };
        let mut groups: BTreeMap<Id, Vec<Row>> = BTreeMap::new();
        for row in replica::all_rows(&self.db)? {
            groups.entry(row.id).or_default().push(row);
        }
        let tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let device = replica::device(&tx)?;
        let since = replica::seq(&tx)?;
        let stamp = Stamp { millis: now_millis().max(1), counter: 0, device };
        let mut attachments = BTreeSet::new();
        for (id, rows) in groups {
            let mut own = Vec::new();
            let mut plain_len = 0usize;
            let mut root = false;
            let mut live = false;
            let mut records = Vec::new();
            let mut dead = Vec::new();
            for row in &rows {
                let Ok(inner) = hidden::outer_open(&outer, row.epoch, id, &row.blob) else { continue };
                match hidden.open_item(row.epoch, id, &inner) {
                    Ok(item) => {
                        root |= hidden::is_root(&item);
                        dead.extend(hidden::dead_tags(&item));
                        if hidden::is_root(&item) && !hidden::is_tombstone(&item) {
                            dead.push(hidden::space_tag(item.created)?);
                        }
                        live |= !hidden::is_tombstone(&item);
                        for (attachment, _) in item.live_attachments() {
                            attachments.insert(*attachment);
                        }
                        plain_len = plain_len.max(inner.len().saturating_sub(crate::crypto::SEAL_OVERHEAD));
                        own.push(row);
                    }
                    Err(_) => {
                        if inbox::open_any_hidden_record(&pairs, header.vault, id, &inner).is_ok() {
                            records.push((row, inner.len()));
                        }
                    }
                }
            }
            if live {
                let blob = hidden.seal_tombstone(&outer, epoch, id, plain_len, root, None, &dead, stamp)?;
                let vector = hidden::derive(own.iter().map(|row| &row.vector), device)?;
                replica::store_version(&tx, &Version { id, vector, epoch, blob }, None)?;
            }
            for (row, length) in records {
                let mut inner = Zeroizing::new(vec![0u8; length]);
                crate::crypto::fill_random(&mut inner)?;
                let blob = hidden::outer_seal(&outer, row.epoch, id, &inner)?;
                let vector = hidden::derive([&row.vector], device)?;
                replica::store_version(&tx, &Version { id, vector, epoch: row.epoch, blob }, None)?;
            }
        }
        for attachment in &attachments {
            let blob_epoch = replica::load_blob(&tx, *attachment)?.map_or(epoch, |row| row.epoch);
            replica::drop_blob(&tx, *attachment, blob_epoch)?;
        }
        cover(&tx, &outer, since, device)?;
        tx.commit()?;
        self.invalidate();
        Ok(())
    }

    fn close_hidden(&mut self) {
        self.cache.clear();
        self.hidden = None;
        self.hidden_inbox.clear();
        self.chaff.clear();
        self.freed.clear();
        self.stale.clear();
        self.born = None;
        self.root = None;
        self.foreign.clear();
        self.opaque.clear();
        self.split.clear();
        self.invalidate();
    }

    fn backup_state(&mut self) -> Result<BackupState> {
        self.refresh()?;
        Ok(BackupState {
            groups: live_groups(&self.cache).map(|group| (group.value(field::TITLE).unwrap_or_default().to_owned(), group.id)).collect(),
            present: self.cache.values().filter(|item| is_entry(item)).map(content).collect(),
            known: self.cache.values().filter(|item| !item.is_purged()).map(|item| item.id).collect(),
            gone: self.cache.values().filter(|item| item.is_purged()).map(|item| item.id).collect(),
            sources: self.cache.values().filter_map(|item| item.value(field::SOURCE).and_then(|source| source.parse().ok()).map(|source| (source, item.id))).collect(),
        })
    }

    pub fn import_preview(&mut self, parsed: &Parsed) -> Result<ImportPreview> {
        self.refresh()?;
        self.preview_parsed(parsed)
    }

    pub fn import_row_details(&mut self, parsed: &Parsed, key: &str) -> Result<RowDetails> {
        self.refresh()?;
        let preview = self.preview_parsed(parsed)?;
        let row = preview.rows.into_iter().find(|row| row.key == key).ok_or(Error::NotFound)?;
        let draft = parsed.drafts.iter().find(|draft| draft.key == key).ok_or(Error::NotFound)?;
        let fields = ordered_fields(normalized_fields(&draft.changes)?);
        let backup_item = if parsed.format == Format::TesseraBackup {
            draft.key.parse::<Id>().ok().and_then(|id| parsed.backup.as_ref()?.items.iter().find(|item| item.id == id))
        } else {
            None
        };
        let mut history: Vec<RowVersion> = backup_item
            .map(|item| {
                item.history
                    .iter()
                    .map(|version| RowVersion {
                        at: version.stamp.millis,
                        fields: ordered_fields(
                            version
                                .fields
                                .iter()
                                .map(|(name, value)| (name.clone(), (value.value.clone(), value.protected || is_secret_field(name))))
                                .collect(),
                        ),
                    })
                    .collect()
            })
            .unwrap_or_default();
        history.sort_by_key(|version| version.at);
        let existing = match &row.status {
            RowStatus::Conflict { existing_id, existing_title, existing_group, .. }
            | RowStatus::Update { existing_id, existing_title, existing_group, .. } => self.cache.get(existing_id).map(|item| {
                let fields = item
                    .fields
                    .iter()
                    .filter(|(name, _)| name.as_str() != field::GROUP && name.as_str() != field::TRASHED)
                    .filter_map(|(name, field)| {
                        field
                            .value
                            .as_ref()
                            .map(|value| (name.clone(), (value.clone(), field.protected || is_secret_field(name))))
                    })
                    .collect();
                RowExisting { id: *existing_id, title: existing_title.clone(), group: existing_group.clone(), fields: ordered_fields(fields) }
            }),
            _ => None,
        };
        Ok(RowDetails {
            key: row.key,
            kind: row.kind,
            title: row.title,
            username: row.username,
            group: row.group,
            status: row.status,
            fields,
            history,
            existing,
        })
    }

    fn preview_parsed(&self, parsed: &Parsed) -> Result<ImportPreview> {
        let index = PreviewIndex::build(&self.cache);
        let mut rows = Vec::with_capacity(parsed.drafts.len());
        for draft in &parsed.drafts {
            if draft.kind == Kind::Group || draft.kind.is_record() {
                return Err(invalid("this file holds an entry that cannot be imported"));
            }
            let fields = normalized_fields(&draft.changes)?;
            let digest = fields_content(draft.kind, &fields);
            let backup_id = if parsed.format == Format::TesseraBackup { draft.key.parse::<Id>().ok() } else { None };
            let status = if let Some(existing) = backup_id.and_then(|id| index.by_id(id)) {
                if existing.content == digest {
                    RowStatus::Copy
                } else {
                    RowStatus::Update {
                        existing_id: existing.id,
                        existing_title: existing.title.clone(),
                        existing_group: existing.group.clone(),
                        changed_fields: changed_names(&fields, &existing.fields),
                    }
                }
            } else if index.by_content.contains_key(&digest) {
                RowStatus::Copy
            } else if let Some(existing) = match_keys(draft.kind, &fields)
                .into_iter()
                .find_map(|key| index.by_match.get(&key))
                .map(|slot| &index.entries[*slot])
            {
                RowStatus::Conflict {
                    existing_id: existing.id,
                    existing_title: existing.title.clone(),
                    existing_group: existing.group.clone(),
                    changed_fields: changed_names(&fields, &existing.fields),
                }
            } else if let Some(existing) = backup_id.and_then(|id| index.in_trash(id)) {
                RowStatus::Update {
                    existing_id: existing.id,
                    existing_title: existing.title.clone(),
                    existing_group: existing.group.clone(),
                    changed_fields: changed_names(&fields, &existing.fields),
                }
            } else {
                RowStatus::New
            };
            let checked_by_default = !(draft.recycle || matches!(status, RowStatus::Copy) || oversized(draft));
            let title = fields.get(field::TITLE).map(|(value, _)| value.clone()).unwrap_or_default();
            let username = if draft.kind == Kind::Login {
                fields.get(field::USERNAME).map(|(value, _)| value.clone()).unwrap_or_default()
            } else {
                String::new()
            };
            let host = fields
                .get(field::URLS)
                .and_then(|(value, _)| value.lines().next())
                .and_then(import_host)
                .unwrap_or_default();
            rows.push(PreviewRow {
                key: draft.key.clone(),
                kind: draft.kind,
                title,
                username,
                host,
                group: draft.group.clone(),
                in_recycle_bin: draft.recycle,
                expired: draft.expired,
                warnings: draft.warnings.clone(),
                status,
                checked_by_default,
            });
        }
        Ok(ImportPreview { rows })
    }

    pub fn import_drafts(&mut self, parsed: &Parsed, placement: &Placement, device_name: &str, now: u64) -> Result<ImportReport> {
        self.import_choices(parsed, placement, device_name, now, &ImportChoices::default())
    }

    pub fn import_choices(
        &mut self,
        parsed: &Parsed,
        placement: &Placement,
        device_name: &str,
        now: u64,
        choices: &ImportChoices,
    ) -> Result<ImportReport> {
        self.refresh()?;
        let preview = self.preview_parsed(parsed)?;
        let row_keys: BTreeSet<String> = preview.rows.iter().map(|row| row.key.clone()).collect();
        let selected: BTreeSet<String> = match &choices.keys {
            None => preview.rows.iter().filter(|row| row.checked_by_default).map(|row| row.key.clone()).collect(),
            Some(keys) => {
                for key in keys {
                    if !row_keys.contains(key) {
                        return Err(invalid("The file changed since it was read; read it again"));
                    }
                }
                keys.iter().cloned().collect()
            }
        };
        for key in choices.conflicts.keys() {
            if !row_keys.contains(key) {
                return Err(invalid("The file changed since it was read; read it again"));
            }
            let row = preview.rows.iter().find(|row| &row.key == key).unwrap();
            if !matches!(row.status, RowStatus::Conflict { .. }) {
                return Err(invalid(format!("entry {key} is not a conflict")));
            }
        }
        let old = activity::old_activities(self)?;
        let mut group_map: BTreeMap<String, Id> =
            live_groups(&self.cache).map(|group| (group.value(field::TITLE).unwrap_or_default().trim().to_lowercase(), group.id)).collect();
        let mut taken: Vec<(Identity, Id)> = self.cache.values().filter(|item| is_entry(item)).map(|item| (identity(item), item.id)).collect();
        let mut present: BTreeSet<Content> = self.cache.values().filter(|item| is_entry(item)).map(content).collect();
        let format = parsed.format;
        let source = format.source().name();
        let placement_text = placement_text(placement);
        let mut skipped = parsed.skipped.clone();
        let mut created_groups: Vec<Id> = Vec::new();
        let mut created_entries: Vec<Id> = Vec::new();
        let mut used_groups: BTreeSet<Id> = BTreeSet::new();
        let mut imported_entries: BTreeSet<Id> = BTreeSet::new();
        let mut imported_log: Vec<(Id, &'static str)> = Vec::new();
        let mut restores: Vec<(Id, Stamp)> = Vec::new();
        let mut added = 0usize;
        let mut replaced = 0usize;
        let mut copied = 0usize;
        let mut updated = 0usize;
        let mut skipped_user = 0usize;
        let mut skipped_copies = 0usize;
        let mut skipped_recycle = 0usize;
        let mut activity_id = Id::default();
        let mut outcome = String::new();
        let backup_items: HashMap<Id, &Item> = parsed
            .backup
            .as_ref()
            .filter(|_| format == Format::TesseraBackup)
            .map(|backup| {
                backup
                    .items
                    .iter()
                    .filter(|item| !item.is_purged() && item.kind != Kind::Group && !item.kind.is_record())
                    .map(|item| (item.id, item))
                    .collect()
            })
            .unwrap_or_default();
        let state = self.backup_state()?;
        self.write(|batch| {
            let mut target: Option<Option<Id>> = None;
            for (index, draft) in parsed.drafts.iter().enumerate() {
                let row = &preview.rows[index];
                if selected.contains(&row.key) && oversized(draft) {
                    skipped.push(import::Skipped { title: row.title.clone(), reason: import::SkipReason::TooLarge });
                    continue;
                }
                let draft_changes = without_foreign_options(draft.kind, &draft.changes);
                let fields = normalized_fields(&draft_changes)?;
                let options = normalized_options(draft.kind, &draft_changes)?;
                let digest = fields_content(draft.kind, &fields);
                let is_backup = format == Format::TesseraBackup;
                let backup_item = if is_backup { draft.key.parse::<Id>().ok().and_then(|id| backup_items.get(&id).copied()) } else { None };
                if !selected.contains(&row.key) {
                    if draft.recycle {
                        skipped_recycle += 1;
                    } else if matches!(row.status, RowStatus::Copy) {
                        skipped_copies += 1;
                    } else {
                        skipped_user += 1;
                    }
                    continue;
                }
                match &row.status {
                    RowStatus::New => {
                        if present.contains(&digest) {
                            skipped_copies += 1;
                            continue;
                        }
                        if let Some(original) = backup_item.filter(|_| is_backup) {
                            let mut item = original.clone();
                            item.format = crate::format::CURRENT;
                            item.keep_options_for_kind();
                            localize(batch, &state, &mut item)?;
                            item.id = living_id(item.id, &state.gone);
                            if let Some(group) = placement_group(batch, placement, draft.group.as_deref(), &mut group_map, &mut created_groups, &mut target)? {
                                item.set(field::GROUP, Some(group.to_string()), false, batch.stamp);
                                used_groups.insert(group);
                            } else if !matches!(placement, Placement::KeepFolders) || draft.group.is_none() {
                                item.set(field::GROUP, None, false, batch.stamp);
                            }
                            renew_backup_files(batch, parsed.backup.as_ref().unwrap(), &mut item)?;
                            item.detect_markdown(batch.stamp);
                            let id = item.id;
                            taken.push((identity(&item), id));
                            present.insert(digest);
                            batch.save(item)?;
                            added += 1;
                            created_entries.push(id);
                            imported_entries.insert(id);
                            imported_log.push((id, "new"));
                        } else {
                            let changes = normalize(&draft_changes)?;
                            let mut item = Item::new(batch.new_id()?, draft.kind, batch.stamp);
                            apply(&mut item, &changes, batch.stamp);
                            item.detect_markdown(batch.stamp);
                            if taken.iter().any(|(known, _)| *known == identity(&item)) {
                                rename_entry(&mut item, &taken, source, batch.stamp)?;
                            }
                            let group = placement_group(batch, placement, draft.group.as_deref(), &mut group_map, &mut created_groups, &mut target)?;
                            if let Some(group) = group {
                                used_groups.insert(group);
                            }
                            item.set(field::GROUP, group.map(|id| id.to_string()), false, batch.stamp);
                            let id = item.id;
                            taken.push((identity(&item), id));
                            present.insert(digest);
                            batch.save(item)?;
                            added += 1;
                            created_entries.push(id);
                            imported_entries.insert(id);
                            imported_log.push((id, "new"));
                        }
                    }
                    RowStatus::Copy => {
                        let changes = normalize(&draft_changes)?;
                        let mut item = Item::new(batch.new_id()?, draft.kind, batch.stamp);
                        apply(&mut item, &changes, batch.stamp);
                        item.detect_markdown(batch.stamp);
                        rename_entry(&mut item, &taken, source, batch.stamp)?;
                        let group = placement_group(batch, placement, draft.group.as_deref(), &mut group_map, &mut created_groups, &mut target)?;
                        if let Some(group) = group {
                            used_groups.insert(group);
                        }
                        item.set(field::GROUP, group.map(|id| id.to_string()), false, batch.stamp);
                        let id = item.id;
                        taken.push((identity(&item), id));
                        present.insert(digest);
                        batch.save(item)?;
                        copied += 1;
                        created_entries.push(id);
                        imported_entries.insert(id);
                        imported_log.push((id, "copied"));
                    }
                    RowStatus::Conflict { existing_id, .. } => {
                        let choice = choices.conflicts.get(&row.key).copied().unwrap_or(choices.default_conflict);
                        match choice {
                            ConflictChoice::Skip => skipped_user += 1,
                            ConflictChoice::Replace => {
                                replace_entry(batch, *existing_id, &fields, &options, &mut restores)?;
                                replaced += 1;
                                imported_entries.insert(*existing_id);
                                present.insert(digest);
                                imported_log.push((*existing_id, "updated"));
                            }
                            ConflictChoice::KeepBoth => {
                                let changes = normalize(&draft_changes)?;
                                let mut item = Item::new(batch.new_id()?, draft.kind, batch.stamp);
                                apply(&mut item, &changes, batch.stamp);
                                item.detect_markdown(batch.stamp);
                                rename_entry(&mut item, &taken, source, batch.stamp)?;
                                let group = placement_group(batch, placement, draft.group.as_deref(), &mut group_map, &mut created_groups, &mut target)?;
                                if let Some(group) = group {
                                    used_groups.insert(group);
                                }
                                item.set(field::GROUP, group.map(|id| id.to_string()), false, batch.stamp);
                                let id = item.id;
                                taken.push((identity(&item), id));
                                present.insert(digest);
                                batch.save(item)?;
                                copied += 1;
                                created_entries.push(id);
                                imported_entries.insert(id);
                                imported_log.push((id, "renamed"));
                            }
                        }
                    }
                    RowStatus::Update { existing_id, .. } => {
                        let Some(original) = backup_item else {
                            replace_entry(batch, *existing_id, &fields, &options, &mut restores)?;
                            replaced += 1;
                            imported_entries.insert(*existing_id);
                            imported_log.push((*existing_id, "updated"));
                            continue;
                        };
                        let current = batch.load(*existing_id)?;
                        let before = current.content();
                        let mut merged = current.clone();
                        merged.remember(batch.stamp);
                        let mut incoming = original.clone();
                        incoming.id = *existing_id;
                        copy_backup_files(batch, parsed.backup.as_ref().unwrap(), &incoming)?;
                        merged.merge(&incoming)?;
                        let returns = current.trashed_at().is_some() && original.trashed_at().is_none();
                        if merged == current && !returns {
                            skipped_copies += 1;
                            continue;
                        }
                        if returns {
                            merged.set(field::TRASHED, None, false, batch.stamp);
                            let grouped = merged.group().is_some_and(|group| batch.group(group).is_ok_and(|group| group.trashed_at().is_none()));
                            if !grouped {
                                let group = placement_group(batch, placement, draft.group.as_deref(), &mut group_map, &mut created_groups, &mut target)?;
                                used_groups.extend(group);
                                merged.set(field::GROUP, group.map(|id| id.to_string()), false, batch.stamp);
                            }
                            if taken.iter().any(|(known, _)| *known == identity(&merged)) {
                                rename_entry(&mut merged, &taken, source, batch.stamp)?;
                            }
                            taken.push((identity(&merged), *existing_id));
                            created_entries.push(*existing_id);
                        }
                        merged.detect_markdown(batch.stamp);
                        if let Some(version) = merged.history.iter().rev().find(|version| version.stamp == batch.stamp) {
                            restores.push((*existing_id, version.stamp));
                        } else if let Some(version) = merged.history.iter().rev().find(|version| version.fields == before) {
                            restores.push((*existing_id, version.stamp));
                        }
                        batch.save(merged)?;
                        updated += 1;
                        imported_entries.insert(*existing_id);
                        imported_log.push((*existing_id, "updated"));
                        present.insert(digest);
                    }
                }
            }
            outcome = format!(
                "{added} added, {replaced} replaced, {copied} copied, {updated} updated, {skipped_user} skipped, {skipped_copies} copies skipped, {skipped_recycle} left in recycle bin"
            );
            let mut action = Activity::new(Action::Import, now, device_name, format.name(), &outcome, &placement_text);
            action.entries = created_entries.clone();
            action.groups = created_groups.clone();
            action.merged = updated;
            action.restores = restores.clone();
            activity_id = activity::save(batch, action, &old)?;
            Ok(())
        })?;
        let duplicates = skipped_copies;
        let renamed = copied;
        let health = self.health()?;
        let weak = health.weak.iter().filter(|entry| imported_entries.contains(&entry.id)).count();
        let reused = health.reused.iter().flatten().filter(|entry| imported_entries.contains(&entry.id)).count();
        let group_name = |id: &Id| -> String {
            self.cache.get(id).and_then(|group| group.value(field::TITLE)).map(str::to_owned).unwrap_or_default()
        };
        let imported: Vec<ImportedEntry> = imported_log
            .iter()
            .filter_map(|(id, outcome)| {
                let item = self.cache.get(id)?;
                let group = item.value(field::GROUP).and_then(|value| value.parse::<Id>().ok()).map(|group| group_name(&group)).unwrap_or_default();
                Some(ImportedEntry {
                    id: *id,
                    title: item.value(field::TITLE).unwrap_or_default().to_owned(),
                    group,
                    outcome: (*outcome).to_owned(),
                })
            })
            .collect();
        let mut group_names: Vec<String> = used_groups.iter().map(group_name).collect();
        group_names.sort();
        group_names.dedup();
        let mut created_group_names: Vec<String> = created_groups.iter().map(group_name).collect();
        created_group_names.sort();
        created_group_names.dedup();
        Ok(ImportReport {
            activity: activity_id,
            added,
            replaced,
            copied,
            updated,
            skipped_user,
            skipped_copies,
            skipped_recycle,
            duplicates,
            renamed,
            groups: used_groups.len(),
            weak,
            reused,
            skipped: std::mem::take(&mut skipped),
            imported,
            group_names,
            created_group_names,
        })
    }

    pub fn undo_preview(&mut self, activity_id: Id) -> Result<UndoPreview> {
        self.refresh()?;
        let action = self.action(activity_id)?;
        if !matches!(action.action, Action::Import | Action::Inbox) {
            return Err(invalid("only an import can be undone"));
        }
        if action.undone.is_some() {
            return Ok(UndoPreview { entries: 0, edited: 0, restored: 0, groups: Vec::new(), undone: true });
        }
        let to_trash = self.undo_entries(&action);
        let entries = to_trash.len();
        let written = self.cache.get(&activity_id).map(|activity| activity.created);
        let edited = to_trash
            .iter()
            .filter(|id| self.cache.get(id).and_then(newest) > written)
            .count();
        let groups = self.undo_groups(&action, &to_trash).into_iter().map(|(_, name)| name).collect();
        let restored = action
            .restores
            .iter()
            .filter(|(id, stamp)| {
                self.cache
                    .get(id)
                    .filter(|item| is_entry(item))
                    .is_some_and(|item| item.history.iter().any(|version| version.stamp == *stamp))
            })
            .count();
        Ok(UndoPreview { entries, edited, restored, groups, undone: false })
    }

    fn undo_entries(&self, action: &Activity) -> Vec<Id> {
        action.entries.iter().copied().filter(|id| self.cache.get(id).is_some_and(is_entry)).collect()
    }

    fn undo_groups(&self, action: &Activity, to_trash: &[Id]) -> Vec<(Id, String)> {
        action
            .groups
            .iter()
            .copied()
            .filter_map(|group| {
                let item = self.cache.get(&group).filter(|item| item.kind == Kind::Group && !item.is_purged())?;
                let emptied = self.cache.values().filter(|entry| is_entry(entry) && entry.group() == Some(group)).all(|entry| to_trash.contains(&entry.id));
                emptied.then(|| (group, item.value(field::TITLE).unwrap_or_default().to_owned()))
            })
            .collect()
    }

    pub fn undo_import(&mut self, activity_id: Id) -> Result<usize> {
        self.refresh()?;
        let action = self.action(activity_id)?;
        if !matches!(action.action, Action::Import | Action::Inbox) {
            return Err(invalid("only an import can be undone"));
        }
        if action.undone.is_some() {
            return Ok(0);
        }
        let to_trash = self.undo_entries(&action);
        let written = self.cache.get(&activity_id).map(|activity| activity.created);
        let edited = to_trash
            .iter()
            .filter(|id| self.cache.get(id).and_then(newest) > written)
            .count();
        let removed_groups = self.undo_groups(&action, &to_trash);
        let restores = action.restores.clone();
        let now = now_millis();
        let trashed = to_trash.len();
        self.write(|batch| {
            for (id, version) in &restores {
                let Ok(mut item) = batch.entry(*id) else {
                    continue;
                };
                let Some(version) = item.history.iter().find(|candidate| candidate.stamp == *version).cloned() else {
                    continue;
                };
                item.remember(batch.stamp);
                restore(&mut item, &version.fields, version.options.as_ref(), batch.stamp);
                batch.save(item)?;
            }
            for id in &to_trash {
                let mut item = batch.load(*id)?;
                if item.trashed_at().is_none() {
                    item.set(field::TRASHED, Some(batch.stamp.millis.to_string()), false, batch.stamp);
                    batch.save(item)?;
                }
            }
            for (group, _) in &removed_groups {
                let item = batch.load(*group)?;
                batch.purge(item)?;
            }
            activity::mark(batch, activity_id, Some(edited), now, &removed_groups)?;
            Ok(())
        })?;
        Ok(trashed)
    }

    fn action(&mut self, id: Id) -> Result<Activity> {
        let item = self.cache.get(&id).filter(|item| item.kind == Kind::Activity && !item.is_purged()).cloned().ok_or(Error::NotFound)?;
        Activity::from_item(&item).ok_or(Error::Corrupt)
    }

    pub fn needs_recovery(&mut self) -> Result<bool> {
        self.refresh()?;
        Ok(!self.foreign.is_empty() && !replica::orphans(&self.db)?.is_empty())
    }

    pub fn settle(&mut self) -> Result<usize> {
        self.refresh()?;
        let split: Vec<Id> = self.split.iter().copied().collect();
        if split.is_empty() {
            return Ok(0);
        }
        let tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let since = replica::seq(&tx)?;
        let device = replica::device(&tx)?;
        let mut settled = 0;
        let keys = self.keys.clone();
        let hidden = self.hidden.clone();
        let outer = self.outer.clone();
        for id in split {
            let merged = merge_rows_with(&keys, self.space, hidden.as_ref(), outer.as_ref(), replica::siblings(&tx, id)?);
            if let (Some(hidden), Some(outer)) = (hidden.as_ref(), outer.as_ref())
                && !merged.displaced.is_empty()
            {
                for (item, _) in &merged.displaced {
                    let mut moved = item.clone();
                    moved.id = hidden.moved_id(id, item.created)?;
                    let there = merge_rows_with(&keys, Space::Hidden, Some(hidden), Some(outer), replica::siblings(&tx, moved.id)?);
                    let vector = if there.readable.is_empty() { hidden::fresh(device)? } else { hidden::derive(there.readable.iter().map(|row| &row.vector), device)? };
                    let blob = hidden::seal_hidden(outer, hidden, keys.epoch(), &moved)?;
                    replica::store_version(&tx, &Version { id: moved.id, vector, epoch: keys.epoch(), blob }, None)?;
                    let old = id.to_string();
                    let new = moved.id.to_string();
                    let group = moved.kind == Kind::Group && merged.item.as_ref().is_none_or(|winner| winner.kind != Kind::Group);
                    let stamp = Stamp { millis: now_millis().max(1), counter: 0, device };
                    for holder in self.cache.values().filter(|holder| holder.id != id && holder.id != moved.id) {
                        let mut changed = holder.clone();
                        let mut touched = false;
                        if group && holder.value(field::GROUP) == Some(old.as_str()) {
                            changed.set(field::GROUP, Some(new.clone()), false, stamp);
                            touched = true;
                        }
                        if holder.created == moved.created {
                            for (name, held) in &holder.fields {
                                if let Some(value) = held.value.as_ref().filter(|value| name != field::GROUP && value.contains(&old)) {
                                    changed.set(name, Some(value.replace(&old, &new)), held.protected, stamp);
                                    touched = true;
                                }
                            }
                        }
                        if touched {
                            let member = changed;
                            let rows = merge_rows_with(&keys, Space::Hidden, Some(hidden), Some(outer), replica::siblings(&tx, member.id)?);
                            let vector = hidden::derive(rows.readable.iter().map(|row| &row.vector), device)?;
                            let blob = hidden::seal_hidden(outer, hidden, keys.epoch(), &member)?;
                            replica::store_version(&tx, &Version { id: member.id, vector, epoch: keys.epoch(), blob }, None)?;
                        }
                    }
                }
                let replaced: Vec<&Row> = merged.readable.iter().chain(merged.displaced.iter().flat_map(|(_, rows)| rows.iter())).collect();
                let vector = hidden::derive(replaced.iter().map(|row| &row.vector), device)?;
                let blob = match merged.item.as_ref() {
                    Some(winner) => hidden::seal_hidden(outer, hidden, keys.epoch(), winner)?,
                    None => {
                        let stamp = Stamp { millis: now_millis().max(1), counter: 0, device };
                        hidden.seal_tombstone(outer, keys.epoch(), id, plain_len_of(outer, replaced.iter().copied()), merged.deleted.unwrap_or(false), merged.target, &merged.dead, stamp)?
                    }
                };
                if replica::store_version(&tx, &Version { id, vector, epoch: keys.epoch(), blob }, None)? {
                    settled += 1;
                }
                continue;
            }
            let stale = self.stale.contains(&id) && merged.deleted.is_none() && !merged.readable.is_empty();
            if let (Some(root), Some(hidden), Some(outer)) = (merged.deleted.or(stale.then_some(false)), hidden.as_ref(), outer.as_ref())
                && (stale || merged.readable.len() > 1)
            {
                let target = if stale { merged.item.as_ref().map(|item| item.created) } else { merged.target };
                let blob = hidden.seal_tombstone(outer, keys.epoch(), id, plain_len_of(outer, &merged.readable), root, target, &merged.dead, Stamp { millis: now_millis().max(1), counter: 0, device })?;
                let vector = hidden::derive(merged.readable.iter().map(|row| &row.vector), device)?;
                if replica::store_version(&tx, &Version { id, vector, epoch: keys.epoch(), blob }, None)? {
                    settled += 1;
                }
                continue;
            }
            if merged.item.is_none() || merged.readable.len() <= 1 {
                continue;
            }
            let vector = Vector::joined(merged.readable.iter().map(|row| &row.vector));
            if !merged.newer.is_empty() || merged.blocks(&vector) {
                continue;
            }
            let Some(item) = merged.item else {
                continue;
            };
            let Ok(blob) = seal_space(&keys, self.space, hidden.as_ref(), outer.as_ref(), &item) else {
                continue;
            };
            if replica::store_version(&tx, &Version { id, vector, epoch: keys.epoch(), blob }, None)? {
                settled += 1;
            }
        }
        if self.space == Space::Hidden
            && let Some(outer) = outer.as_ref()
        {
            cover(&tx, outer, since, device)?;
        }
        tx.commit()?;
        self.invalidate();
        Ok(settled)
    }

    pub fn tidy(&mut self) -> Result<()> {
        self.settle()?;
        self.apply_inbox(now_millis(), "")?;
        self.reclaim()?;
        self.purge_expired(now_millis())?;
        self.forget_silent_usage(now_millis())?;
        self.adopt_local_generated()?;
        self.forget_old_generated(now_millis())?;
        self.merge_duplicate_groups()
    }

    fn merge_duplicate_groups(&mut self) -> Result<()> {
        self.refresh()?;
        let mut winners: BTreeMap<String, Id> = BTreeMap::new();
        let mut moves: BTreeMap<Id, Id> = BTreeMap::new();
        for group in live_groups(&self.cache) {
            let name = group.value(field::TITLE).unwrap_or_default().trim().to_lowercase();
            match winners.get(&name) {
                Some(winner) => {
                    moves.insert(group.id, *winner);
                }
                None => {
                    winners.insert(name, group.id);
                }
            }
        }
        if moves.is_empty() {
            return Ok(());
        }
        let members: Vec<(Id, Id)> = self
            .cache
            .values()
            .filter(|item| item.kind != Kind::Group && !item.is_purged())
            .filter_map(|item| item.group().and_then(|group| moves.get(&group)).map(|winner| (item.id, *winner)))
            .collect();
        self.write(|batch| {
            for (member, winner) in &members {
                let mut item = batch.load(*member)?;
                item.set(field::GROUP, Some(winner.to_string()), false, batch.stamp);
                batch.save(item)?;
            }
            for loser in moves.keys() {
                let group = batch.load(*loser)?;
                batch.purge(group)?;
            }
            Ok(())
        })
    }

    pub fn members(&self) -> Result<Members> {
        Ok(Members::compute(Some(&self.header()?), &replica::statements(&self.db)?))
    }

    fn reclaim(&mut self) -> Result<()> {
        if !self.keys.can_sign() {
            return Ok(());
        }
        let tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let header = replica::header(&tx)?.ok_or(Error::Corrupt)?;
        if header.epoch != self.keys.epoch() {
            return Err(Error::Rekeyed);
        }
        let outdated: Vec<Vec<u8>> =
            replica::authored(&tx)?.into_iter().filter(|statement| crate::members::read(statement, &header).is_none()).collect();
        if outdated.is_empty() {
            return Ok(());
        }
        let current: Vec<(Claim, u64)> = replica::statements(&tx)?
            .iter()
            .filter_map(|statement| crate::members::read(statement, &header))
            .map(|read| (read.claim, read.at))
            .collect();
        for statement in &outdated {
            replica::forget_authored(&tx, statement)?;
            let Some((claim, at)) = crate::members::claim_of(statement) else {
                continue;
            };
            if !current.contains(&(claim.clone(), at)) {
                let signed = sign_vault(claim, at, &header, &self.keys)?;
                replica::add_statement(&tx, &signed)?;
                replica::author(&tx, &signed)?;
            }
        }
        replica::collect_statements(&tx)?;
        tx.commit()?;
        Ok(())
    }

    pub fn sign_claim(&self, claim: Claim) -> Result<Vec<u8>> {
        sign_vault(claim, now_millis(), &self.header()?, &self.keys)
    }

    pub fn add_statements(&mut self, statements: &[Vec<u8>]) -> Result<()> {
        let tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let header = replica::header(&tx)?.ok_or(Error::Corrupt)?;
        for statement in statements {
            if crate::members::read(statement, &header).is_none() {
                return Err(invalid("the statement is not valid for this vault"));
            }
            replica::add_statement(&tx, statement)?;
            replica::author(&tx, statement)?;
        }
        replica::collect_statements(&tx)?;
        tx.commit()?;
        Ok(())
    }

    pub fn upgrade_header(&mut self, password: &[u8], devices: &[Claim]) -> Result<bool> {
        let header = self.header()?;
        if !header.is_legacy() {
            return Ok(false);
        }
        let (upgraded, keys) = header.upgrade(&self.keys, password)?;
        let at = now_millis();
        let statements = devices.iter().map(|claim| sign_vault(claim.clone(), at, &upgraded, &keys)).collect::<Result<Vec<_>>>()?;
        let tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if replica::header(&tx)?.as_ref() != Some(&header) {
            return Err(Error::Rekeyed);
        }
        replica::set_header(&tx, &upgraded)?;
        for statement in &statements {
            replica::add_statement(&tx, statement)?;
        }
        replica::collect_statements(&tx)?;
        tx.commit()?;
        self.keys = keys;
        self.invalidate();
        Ok(true)
    }

    pub fn change_password(&mut self, password: &[u8], kdf: KdfParams) -> Result<()> {
        if self.space != Space::Ordinary {
            return Err(invalid("the ordinary master password is changed from the ordinary space"));
        }
        self.refresh()?;
        let old = self.header()?;
        let (header, keys) = old.rekey(&self.keys, password, kdf)?;
        let tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if replica::header(&tx)?.as_ref() != Some(&old) {
            return Err(Error::Rekeyed);
        }
        let ids: BTreeSet<Id> = replica::all_rows(&tx)?.into_iter().map(|row| row.id).collect();
        for id in ids {
            let rows = replica::siblings(&tx, id)?;
            let merged = merge_rows(&self.keys, rows.clone());
            if merged.item.is_none() {
                continue;
            }
            let vector = replica::stamp_vector(&tx, Vector::joined(merged.readable.iter().map(|row| &row.vector)), &rows)?;
            if !merged.newer.is_empty() || merged.blocks(&vector) {
                continue;
            }
            let Some(item) = merged.item else {
                continue;
            };
            if item.kind == Kind::InboxKey {
                continue;
            }
            let Ok(blob) = keys.seal_item(&item) else {
                continue;
            };
            replica::store_version(&tx, &Version { id, vector, epoch: keys.epoch(), blob }, None)?;
        }
        for blob in replica::blobs(&tx, LIVE_BLOBS)? {
            let plain = self.keys.open_attachment(blob.id, blob.epoch, blob.data.as_deref().ok_or(Error::Corrupt)?)?;
            replica::put_blob(&tx, blob.id, keys.epoch(), keys.seal_attachment(blob.id, &plain)?)?;
        }
        if !old.is_legacy() {
            for statement in resign(&replica::statements(&tx)?, &old, &header, &keys)? {
                replica::add_statement(&tx, &statement)?;
            }
        }
        replica::set_header(&tx, &header)?;
        replica::collect_statements(&tx)?;
        tx.commit()?;
        self.keys = keys;
        self.invalidate();
        self.refresh()
    }

    pub fn recover(&mut self, password: &[u8]) -> Result<usize> {
        crate::attempts::check(&self.path)?;
        self.refresh()?;
        let orphans: Vec<(Header, Keys)> = replica::orphans(&self.db)?
            .into_iter()
            .filter_map(|orphan| orphan.unlock(password).ok().map(|keys| (orphan, keys)))
            .collect();
        if orphans.is_empty() {
            crate::attempts::failed(&self.path)?;
            return Err(Error::WrongPassword);
        }
        crate::attempts::succeed(&self.path);
        let foreign: Vec<Id> = self.foreign.iter().copied().collect();
        let tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut recovered = 0;
        for &id in &foreign {
            let rows = replica::siblings(&tx, id)?;
            let mut merged = merge_rows(&self.keys, rows.clone());
            if !merged.newer.is_empty() {
                continue;
            }
            let mut vectors: Vec<Vector> = merged.readable.iter().map(|row| row.vector.clone()).collect();
            let mut still = Vec::new();
            for row in merged.unreadable.drain(..) {
                let Some(opened) = orphans.iter().find_map(|(_, keys)| keys.open_item(row.id, row.epoch, &row.blob).ok()) else {
                    still.push(row);
                    continue;
                };
                let joined = match merged.item.clone() {
                    None => Some(opened),
                    Some(mut item) => item.merge(&opened).ok().map(|_| item),
                };
                match joined {
                    Some(item) => {
                        merged.item = Some(item);
                        vectors.push(row.vector);
                    }
                    None => still.push(row),
                }
            }
            let Some(item) = merged.item else {
                continue;
            };
            let vector = replica::stamp_vector(&tx, Vector::joined(&vectors), &rows)?;
            if still.iter().any(|row| vector.covers(&row.vector)) {
                continue;
            }
            let Ok(blob) = self.keys.seal_item(&item) else {
                continue;
            };
            replica::store_version(&tx, &Version { id, vector, epoch: self.keys.epoch(), blob }, None)?;
            recovered += 1;
        }
        let mut sealed = Vec::new();
        for id in foreign {
            sealed.extend(merge_rows(&self.keys, replica::siblings(&tx, id)?).unreadable);
        }
        for (orphan, keys) in &orphans {
            if !sealed.iter().any(|row| matches!(keys.open_item(row.id, row.epoch, &row.blob), Ok(_) | Err(Error::Newer))) {
                replica::forget_orphan(&tx, orphan)?;
            }
        }
        tx.commit()?;
        self.invalidate();
        Ok(recovered)
    }

    pub fn inbox_secret(&mut self, public: &[u8]) -> Result<Option<Zeroizing<Vec<u8>>>> {
        self.refresh()?;
        let id = inbox::key_id(public)?;
        let Some(item) = self.cache.get(&id).filter(|item| item.kind == Kind::InboxKey && !item.is_purged()) else {
            return Ok(None);
        };
        let Some(encoded) = item.value(field::INBOX_KEY) else {
            return Ok(None);
        };
        let bytes = STANDARD.decode(encoded).map_err(|_| Error::Corrupt)?;
        if bytes.len() != inbox::SECRET_KEY_LEN {
            return Err(Error::Corrupt);
        }
        Ok(Some(Zeroizing::new(bytes)))
    }

    fn candidates(&mut self) -> Result<Vec<Candidate>> {
        self.refresh()?;
        let used = self.used()?;
        let mut candidates: Vec<Candidate> = self
            .cache
            .values()
            .filter(|item| is_entry(item) && item.kind == Kind::Login)
            .map(|item| Candidate {
                id: item.id,
                title: item.value(field::TITLE).unwrap_or_default().to_owned(),
                username: item.value(field::USERNAME).map(str::to_owned),
                urls: item.value(field::URLS).map(|urls| urls.lines().map(str::to_owned).collect()).unwrap_or_default(),
                used: used.get(&item.id).copied(),
                password: item.value(field::PASSWORD).map(|password| Zeroizing::new(password.to_owned())),
            })
            .collect();
        candidates.sort_by_key(|candidate| (candidate.title.to_lowercase(), candidate.id));
        Ok(candidates)
    }

    fn generated_matching(&mut self, password: &str) -> Result<Vec<Id>> {
        self.refresh()?;
        Ok(self
            .cache
            .values()
            .filter(|item| item.kind == Kind::Generated && !item.is_purged())
            .filter(|item| item.value(field::PASSWORD) == Some(password))
            .map(|item| item.id)
            .collect())
    }

    pub fn match_save(&mut self, request: &SaveRequest) -> Result<crate::save::SaveMatch> {
        let candidates = self.candidates()?;
        Ok(crate::save::match_save(&candidates, request))
    }

    pub fn save_login(&mut self, request: &SaveRequest) -> Result<SaveOutcome> {
        let candidates = self.candidates()?;
        let matched = crate::save::match_save(&candidates, request);
        let mut taken: Vec<(Identity, Id)> = self.cache.values().filter(|item| is_entry(item)).map(|item| (identity(item), item.id)).collect();
        let generated = self.generated_matching(&request.password)?;
        self.write(|batch| {
            let saved = save_in_batch(batch, request, matched.entry, &mut taken, &candidates)?;
            if matches!(saved.outcome, SaveOutcome::Created { .. } | SaveOutcome::UpdatedPassword { .. }) {
                for id in &generated {
                    if let Ok(item) = batch.load(*id) {
                        batch.purge(item)?;
                    }
                }
            }
            Ok(saved.outcome)
        })
    }

    pub fn passkeys(&mut self) -> Result<Vec<StoredPasskey>> {
        Ok(webauthn::stored(self.entries()?))
    }

    pub fn sign_passkey(&mut self, id: Id, credential_id: Option<&[u8]>, request: &str, caller: &Caller) -> Result<String> {
        let item = self.entries()?.into_iter().find(|item| item.id == id && item.kind == Kind::Login).ok_or(Error::NotFound)?;
        let passkey = match credential_id {
            Some(credential_id) => Passkey::find(item, credential_id),
            None => {
                let allowed = webauthn::allowed(request);
                let all = Passkey::all(item);
                let wanted = all.iter().position(|passkey| if allowed.is_empty() { passkey.discoverable } else { allowed.contains(&passkey.credential_id) });
                wanted.or((!all.is_empty()).then_some(0)).map(|index| all[index].clone())
            }
        };
        let passkey = passkey.ok_or_else(|| Refusal { reason: Reason::NotAllowed, message: "This login has no such passkey".into() })?;
        Ok(webauthn::authenticate(request, caller, &passkey)?)
    }

    pub fn create_passkey(&mut self, request: &str, caller: &Caller) -> Result<CreatedPasskey> {
        let known = self.passkeys()?;
        let registered = webauthn::register(request, caller, &known)?;
        let (id, title, saved) = self.save_passkey(&registered.passkey)?;
        Ok(CreatedPasskey { json: registered.json, id, title, saved })
    }

    pub fn remove_passkey(&mut self, id: Id, credential_id: &[u8]) -> Result<()> {
        let item = self.entries()?.into_iter().find(|item| item.id == id && item.kind == Kind::Login).ok_or(Error::NotFound)?;
        if Passkey::find(item, credential_id).is_none() {
            return Err(Error::NotFound);
        }
        let changes = Passkey::removal(item, credential_id);
        self.update(id, &changes)
    }

    pub fn name_passkey(&mut self, id: Id, credential_id: &[u8], label: &str) -> Result<()> {
        let item = self.entries()?.into_iter().find(|item| item.id == id && item.kind == Kind::Login).ok_or(Error::NotFound)?;
        if Passkey::find(item, credential_id).is_none() {
            return Err(Error::NotFound);
        }
        let changes = Passkey::naming(item, credential_id, label);
        self.update(id, &changes)
    }

    fn join_passkey(&mut self, id: Id, passkey: &Passkey) -> Result<PasskeySaved> {
        let item = self.item(id)?;
        let saved = if Passkey::all(item).iter().any(|kept| passkey.replaces(kept)) { PasskeySaved::Replaced } else { PasskeySaved::Added };
        let changes = passkey.changes(item);
        self.update(id, &changes)?;
        Ok(saved)
    }

    fn save_passkey(&mut self, passkey: &Passkey) -> Result<(Id, String, PasskeySaved)> {
        let target = save::Target { domain: Some(passkey.rp_id.clone()), ..save::Target::default() };
        let same_site = |candidate: &Candidate| matches!(save::score(candidate, &target), save::EXACT | save::SAME_SITE);
        let name = passkey.user_name.to_lowercase();
        let candidates = self.candidates()?;
        let login = save::rank(&candidates, &target)
            .into_iter()
            .find(|candidate| same_site(candidate) && candidate.username.as_deref().unwrap_or_default().to_lowercase() == name)
            .map(|candidate| (candidate.id, candidate.title.clone()));
        if let Some((id, title)) = login {
            let saved = self.join_passkey(id, passkey)?;
            return Ok((id, title, saved));
        }
        let title = save::site_title(&passkey.rp_id);
        let fields = |title: &str| {
            let mut changes = vec![Change::set(field::TITLE, title)];
            if !passkey.user_name.is_empty() {
                changes.push(Change::set(field::USERNAME, passkey.user_name.as_str()));
            }
            changes.push(Change::set(field::URLS, target.url()));
            changes.extend(passkey.first_changes());
            changes
        };
        match self.create_item(Kind::Login, &fields(&title)) {
            Ok(id) => Ok((id, title, PasskeySaved::Created)),
            Err(Error::Duplicate { id }) => {
                if let Some(existing) = candidates.iter().find(|candidate| candidate.id == id && same_site(candidate)) {
                    let title = existing.title.clone();
                    let saved = self.join_passkey(id, passkey)?;
                    return Ok((id, title, saved));
                }
                let named = format!("{title} ({})", passkey.rp_id);
                let id = self.create_item(Kind::Login, &fields(&named))?;
                Ok((id, named, PasskeySaved::Created))
            }
            Err(error) => Err(error),
        }
    }

    pub fn apply_inbox(&mut self, now: u64, device_name: &str) -> Result<Vec<inbox::AppliedRecord>> {
        self.refresh()?;
        if self.space == Space::Hidden {
            return self.apply_hidden_inbox(now, device_name);
        }
        let header = self.header()?;
        if header.is_legacy() {
            return Ok(Vec::new());
        }
        let members = Members::compute(Some(&header), &replica::statements(&self.db)?);
        let Some(public) = members.inbox.clone() else {
            return Ok(Vec::new());
        };
        let Some(secret) = self.inbox_secret(&public)? else {
            return Ok(Vec::new());
        };
        let mut groups: BTreeMap<Id, Vec<Row>> = BTreeMap::new();
        for row in replica::all_rows(&self.db)? {
            groups.entry(row.id).or_default().push(row);
        }
        let mut records: Vec<(Id, Vec<Vec<u8>>, bool)> = Vec::new();
        for (id, rows) in groups {
            if rows.iter().any(|row| inbox::newer(&row.blob)) {
                continue;
            }
            let mut blobs: Vec<Vec<u8>> = rows.iter().filter(|row| inbox::looks_like(&row.blob)).map(|row| row.blob.clone()).collect();
            if blobs.is_empty() {
                continue;
            }
            blobs.sort_by_cached_key(|blob| replica::hash(blob));
            let tombstoned = self.cache.get(&id).is_some_and(|item| item.kind == Kind::Inbox && item.is_purged());
            records.push((id, blobs, tombstoned));
        }
        let mut results = Vec::new();
        for (record, blobs, tombstoned) in records {
            if tombstoned {
                self.tombstone_inbox(record)?;
                results.push(inbox::AppliedRecord { record, item: None, applied: false, reason: "replay".to_owned(), title: None, username: None, result: None });
                continue;
            }
            let mut payload: Option<inbox::LockedLogin> = None;
            let mut reason = "the saved login is malformed".to_owned();
            for blob in &blobs {
                match inbox::parse(blob) {
                    Ok(envelope) => {
                        if let Err(error) = envelope.check_field(header.vault, record) {
                            reason = reason_text(error);
                            continue;
                        }
                        if !envelope.verify() {
                            reason = "the signature is wrong".to_owned();
                            continue;
                        }
                        if !members.contains(&crate::members::fingerprint(envelope.signer())) {
                            reason = "the signer is not a device of this vault".to_owned();
                            continue;
                        }
                        match envelope.open(&secret) {
                            Ok(opened) => {
                                payload = Some(opened);
                                break;
                            }
                            Err(error) => reason = reason_text(error),
                        }
                    }
                    Err(error) => reason = reason_text(error),
                }
            }
            let Some(payload) = payload else {
                self.tombstone_inbox(record)?;
                results.push(inbox::AppliedRecord { record, item: None, applied: false, reason, title: None, username: None, result: None });
                continue;
            };
            match self.apply_locked_login(record, None, &payload, now, device_name) {
                Ok(outcome) => {
                    results.push(inbox::AppliedRecord {
                        record,
                        item: Some(outcome.id),
                        applied: true,
                        reason: "applied".to_owned(),
                        title: Some(outcome.outcome.title().to_owned()),
                        username: outcome.username,
                        result: Some(outcome.outcome),
                    });
                    for _ in 1..blobs.len() {
                        results.push(inbox::AppliedRecord { record, item: None, applied: false, reason: "replay".to_owned(), title: None, username: None, result: None });
                    }
                }
                Err(error) => results.push(inbox::AppliedRecord { record, item: None, applied: false, reason: error.to_string(), title: None, username: None, result: None }),
            }
        }
        Ok(results)
    }

    fn apply_hidden_inbox(&mut self, now: u64, device_name: &str) -> Result<Vec<inbox::AppliedRecord>> {
        let header = self.header()?;
        if self.hidden_inbox_pair(now)?.is_none() {
            return Ok(Vec::new());
        }
        let pairs = self.hidden_inbox.clone();
        let outer = self.outer.clone().ok_or(Error::Corrupt)?;
        let members = Members::compute(Some(&header), &replica::statements(&self.db)?);
        let mut groups: BTreeMap<Id, Vec<Row>> = BTreeMap::new();
        for row in replica::all_rows(&self.db)? {
            groups.entry(row.id).or_default().push(row);
        }
        enum Found {
            Record(Box<inbox::HiddenRecord>),
            Rejected(String),
        }
        let mut candidates: Vec<(Id, Vec<u8>, Found)> = Vec::new();
        for (id, rows) in groups {
            if self.cache.get(&id).is_some_and(|item| item.kind == Kind::Inbox && item.is_purged()) {
                continue;
            }
            for row in &rows {
                let Ok(inner) = hidden::outer_open(&outer, row.epoch, row.id, &row.blob) else { continue };
                if inner.len() < inbox::CIPHERTEXT_LEN + crate::crypto::SEAL_OVERHEAD {
                    continue;
                }
                match inbox::open_any_hidden_record(&pairs, header.vault, row.id, &inner) {
                    Ok(record) => candidates.push((id, replica::hash(&inner), Found::Record(Box::new(record)))),
                    Err(Error::Invalid(message)) => candidates.push((id, replica::hash(&inner), Found::Rejected(message))),
                    Err(_) => {}
                }
            }
        }
        let mut results = Vec::new();
        for (record, row, found) in candidates {
            let payload = match found {
                Found::Rejected(reason) => {
                    self.tombstone_record(record, Some(row))?;
                    results.push(inbox::AppliedRecord { record, item: None, applied: false, reason, title: None, username: None, result: None });
                    continue;
                }
                Found::Record(record_payload) => *record_payload,
            };
            if !members.contains(&crate::members::fingerprint(&payload.signer)) {
                self.tombstone_record(record, Some(row))?;
                results.push(inbox::AppliedRecord {
                    record,
                    item: None,
                    applied: false,
                    reason: "the signer is not a device of this vault".to_owned(),
                    title: None,
                    username: None,
                    result: None,
                });
                continue;
            }
            match self.apply_locked_login(record, Some(row), &payload.payload, now, device_name) {
                Ok(outcome) => results.push(inbox::AppliedRecord {
                    record,
                    item: Some(outcome.id),
                    applied: true,
                    reason: "applied".to_owned(),
                    title: Some(outcome.outcome.title().to_owned()),
                    username: outcome.username,
                    result: Some(outcome.outcome),
                }),
                Err(error) => results.push(inbox::AppliedRecord {
                    record,
                    item: None,
                    applied: false,
                    reason: error.to_string(),
                    title: None,
                    username: None,
                    result: None,
                }),
            }
        }
        Ok(results)
    }

    fn tombstone_inbox(&mut self, record: Id) -> Result<()> {
        self.tombstone_record(record, None)
    }

    fn tombstone_record(&mut self, record: Id, row: Option<Vec<u8>>) -> Result<()> {
        self.write(|batch| {
            batch.applying = row;
            batch.tombstone_inbox(record)
        })
    }

    fn owns_row(&self, id: Id) -> Result<bool> {
        let merged = merge_rows_with(&self.keys, self.space, self.hidden.as_ref(), self.outer.as_ref(), replica::siblings(&self.db, id)?);
        Ok(!merged.readable.is_empty() || merged.deleted.is_some())
    }

    fn apply_locked_login(&mut self, record: Id, row: Option<Vec<u8>>, payload: &inbox::LockedLogin, now: u64, device_name: &str) -> Result<LockedApplied> {
        let candidates = self.candidates()?;
        let request = SaveRequest {
            target: crate::save::Target { domain: payload.domain.clone(), package: payload.package.clone(), via_app: payload.via_app, ..Default::default() },
            title: payload.title.clone(),
            username: payload.username.clone(),
            password: Zeroizing::new(payload.password.clone()),
            current: None,
            signup: false,
            changing: false,
            picked: None,
            as_new: payload.as_new,
            group: payload.group,
            update: payload.update,
            id: match self.space {
                Space::Hidden if self.owns_row(record)? => None,
                Space::Hidden => Some(record),
                Space::Ordinary => Some(inbox::item_id(record)?),
            },
        };
        let matched = crate::save::match_save(&candidates, &request);
        let mut taken: Vec<(Identity, Id)> = self.cache.values().filter(|item| is_entry(item)).map(|item| (identity(item), item.id)).collect();
        let generated = self.generated_matching(&payload.password)?;
        let old = activity::old_activities(self)?;
        let outcome = self.write(|batch| {
            batch.applying = row;
            let saved = save_in_batch(batch, &request, matched.entry, &mut taken, &candidates)?;
            if matches!(saved.outcome, SaveOutcome::Created { .. } | SaveOutcome::UpdatedPassword { .. }) {
                for id in &generated {
                    if let Ok(item) = batch.load(*id) {
                        batch.purge(item)?;
                    }
                }
            }
            let title = saved.outcome.title().to_owned();
            let text = match &saved.outcome {
                SaveOutcome::Created { .. } => format!("Saved \"{title}\""),
                SaveOutcome::UpdatedPassword { .. } => format!("Updated the password of \"{title}\""),
                SaveOutcome::AddedLogin { .. } => format!("Added the login to \"{title}\""),
                SaveOutcome::AlreadyHasPassword { .. } => format!("\"{title}\" already has this password"),
            };
            let mut action = Activity::new(Action::Inbox, now, device_name, "locked", &text, "");
            match &saved.outcome {
                SaveOutcome::Created { id, .. } => action.entries.push(*id),
                _ => {
                    if let Some(stamp) = saved.restore {
                        action.restores.push((saved.outcome.id(), stamp));
                    }
                }
            }
            activity::save(batch, action, &old)?;
            if !matches!(saved.outcome, SaveOutcome::Created { id, .. } if id == record) {
                batch.tombstone_inbox(record)?;
            }
            Ok(saved.outcome)
        })?;
        let id = outcome.id();
        let username = self.item(id).ok().and_then(|item| item.value(field::USERNAME).map(str::to_owned));
        Ok(LockedApplied { id, outcome, username })
    }

    fn identities(&mut self) -> Result<Vec<(Identity, Id)>> {
        Ok(self.entries()?.into_iter().map(|item| (identity(item), item.id)).collect())
    }

    fn group_name(&mut self, name: &str, except: Option<Id>) -> Result<String> {
        if name.contains('/') {
            return Err(invalid("group names cannot contain /"));
        }
        self.free_group_name(name, except)
    }

    fn free_group_name(&mut self, name: &str, except: Option<Id>) -> Result<String> {
        let name = name.trim();
        if name.is_empty() {
            return Err(invalid("the group needs a name"));
        }
        if name.chars().count() > MAX_GROUP_NAME {
            return Err(invalid(format!("group names are limited to {MAX_GROUP_NAME} characters")));
        }
        let taken = self
            .groups()?
            .iter()
            .any(|group| Some(group.id) != except && group.name.to_lowercase() == name.to_lowercase());
        if taken {
            return Err(invalid(format!("the group {name} already exists")));
        }
        Ok(name.to_owned())
    }

    fn mark_hidden_over(&mut self, now: u64) -> Result<()> {
        let Some(hidden) = self.hidden.clone() else { return Ok(()) };
        let outer = self.outer.as_ref().ok_or(Error::Corrupt)?.clone();
        self.refresh()?;
        let Some(mut item) = self.root.and_then(|root| self.cache.get(&root)).cloned() else { return Ok(()) };
        let device = self.device()?;
        let stamp = crate::clock::Stamp { millis: now.max(1), counter: 0, device };
        item.set("custom.over", Some("1".into()), false, stamp);
        let epoch = self.epoch_of()?;
        let blob = hidden::seal_hidden(&outer, &hidden, epoch, &item)?;
        let vector = own_vector(&self.keys, &hidden, &outer, replica::siblings(&self.db, item.id)?, device, false)?;
        self.write_opaque(item.id, epoch, blob, vector, true)?;
        self.invalidate();
        Ok(())
    }

    pub(crate) fn write<T>(&mut self, work: impl FnOnce(&mut Batch<'_>) -> Result<T>) -> Result<T> {
        self.refresh()?;
        if self.space == Space::Hidden && !self.opaque_allowed()? {
            let names = waiting_for(&self.header()?, &replica::statements(&self.db)?);
            return Err(invalid(format!("devices to update before the hidden space can change: {}", names.join(", "))));
        }
        let tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let header = replica::header(&tx)?.ok_or(Error::Corrupt)?;
        if header.epoch > self.keys.epoch() {
            return Err(Error::Rekeyed);
        }
        if let Some(newest) = self.newest {
            replica::observe(&tx, newest)?;
        }
        let stamp = replica::tick(&tx, now_millis())?;
        let before_entries = self.cache.values().filter(|item| is_entry(item)).count();
        let device = replica::device(&tx)?;
        let since = replica::seq(&tx)?;
        let (result, saved, grew) = {
            let mut batch = Batch {
                tx,
                keys: &self.keys,
                stamp,
                saved: BTreeMap::new(),
                space: self.space,
                hidden: self.hidden.clone(),
                outer: self.outer.clone(),
                rows: SpaceRows { freed: self.freed.iter().copied().collect(), free: self.chaff.iter().copied().collect(), dead: Vec::new() },
                device,
                records: (self.hidden_inbox.clone(), header.vault),
                applying: None,
                tag: self.born.map(hidden::space_tag).transpose()?,
                grew_opaque: false,
            };
            let result = work(&mut batch)?;
            let grew = batch.grew_opaque;
            let Batch { tx, saved, space, outer, .. } = batch;
            if space == Space::Hidden
                && let Some(outer) = outer.as_ref()
            {
                cover(&tx, outer, since, device)?;
            }
            tx.commit()?;
            (result, saved, grew)
        };
        self.seen = Some(replica::data_version(&self.db)?);
        self.cache.extend(saved);
        if self.space == Space::Hidden {
            self.invalidate();
        }
        let now = now_millis();
        if self.suppress {
            return Ok(result);
        }
        match self.space {
            Space::Ordinary => {
                let after_entries = self.cache.values().filter(|item| is_entry(item)).count();
                let new_entries = after_entries.saturating_sub(before_entries);
                self.maintain(now, new_entries)?;
                self.rewrap_with(hidden::REWRAP_PER_WRITE)?;
            }
            Space::Hidden => {
                if grew {
                    self.mark_hidden_over(now)?;
                }
                self.rewrap_with(hidden::REWRAP_PER_WRITE - 1)?;
                self.maintain(now, 0)?;
            }
        }
        Ok(result)
    }
}

fn reason_text(error: Error) -> String {
    match error {
        Error::Invalid(detail) => detail,
        _ => "the saved login cannot be decrypted".to_owned(),
    }
}

struct SavedLogin {
    outcome: SaveOutcome,
    restore: Option<Stamp>,
}

struct LockedApplied {
    id: Id,
    outcome: SaveOutcome,
    username: Option<String>,
}

fn candidate_of(item: &Item) -> Candidate {
    Candidate {
        id: item.id,
        title: item.value(field::TITLE).unwrap_or_default().to_owned(),
        username: item.value(field::USERNAME).map(str::to_owned),
        urls: item.value(field::URLS).map(|urls| urls.lines().map(str::to_owned).collect()).unwrap_or_default(),
        used: None,
        password: item.value(field::PASSWORD).map(|password| Zeroizing::new(password.to_owned())),
    }
}

fn next_item_id(batch: &mut Batch<'_>, request: &SaveRequest, attempt: usize, title: &str) -> Result<Id> {
    if attempt == 1 && let Some(id) = request.id {
        return Ok(id);
    }
    match request.id {
        Some(base) if batch.space == Space::Ordinary => {
            let mut input = b"tessera inbox item ".to_vec();
            input.extend_from_slice(base.as_bytes());
            input.extend_from_slice(title.as_bytes());
            let digest = digest::digest(&digest::SHA256, &input);
            Id::from_slice(&digest.as_ref()[..ID_LEN])
        }
        _ => batch.new_id(),
    }
}

fn save_in_batch(
    batch: &mut Batch<'_>,
    request: &SaveRequest,
    existing: Option<Id>,
    taken: &mut Vec<(Identity, Id)>,
    _candidates: &[Candidate],
) -> Result<SavedLogin> {
    let name = request.username.as_deref().map(str::trim).filter(|name| !name.is_empty());
    let group = request.group.filter(|id| batch.load(*id).is_ok_and(|target| target.kind == Kind::Group && target.trashed_at().is_none()));
    if let Some(id) = existing {
        let mut item = batch.entry(id)?;
        let title = item.value(field::TITLE).unwrap_or_default().trim().to_owned();
        let old = item.content();
        let password_changed = item.value(field::PASSWORD) != Some(request.password.as_str());
        let named = name.is_some() && item.value(field::USERNAME).is_none_or(str::is_empty);
        if !password_changed && !named {
            return Ok(SavedLogin { outcome: SaveOutcome::AlreadyHasPassword { id, title }, restore: None });
        }
        item.remember(batch.stamp);
        let mut changes = Vec::new();
        if password_changed {
            changes.push(Change::secret(field::PASSWORD, request.password.as_str()));
        }
        if named {
            changes.push(Change::set(field::USERNAME, name.unwrap_or_default()));
        }
        let changes = normalize(&changes)?;
        apply(&mut item, &changes, batch.stamp);
        let restore = restore_stamp(&item, &old, batch.stamp);
        batch.save(item)?;
        let outcome = if password_changed {
            SaveOutcome::UpdatedPassword { id, title }
        } else {
            SaveOutcome::AddedLogin { id, title }
        };
        return Ok(SavedLogin { outcome, restore });
    }
    let mut title = if request.title.trim().is_empty() { "Login".to_owned() } else { request.title.clone() };
    if name.is_none() && !request.signup {
        return Err(invalid("a login needs a username"));
    }
    let mut distinct = request.as_new;
    let url = request.target.url();
    for attempt in 1..=1000usize {
        let item_id = next_item_id(batch, request, attempt, &title)?;
        let mut item = Item::new(item_id, Kind::Login, batch.stamp);
        let mut changes = Vec::new();
        changes.push(Change::set(field::TITLE, title.as_str()));
        if let Some(name) = name {
            changes.push(Change::set(field::USERNAME, name));
        }
        changes.push(Change::secret(field::PASSWORD, request.password.as_str()));
        if !url.is_empty() {
            changes.push(Change::set(field::URLS, url.as_str()));
        }
        let changes = normalize(&changes)?;
        apply(&mut item, &changes, batch.stamp);
        if let Some(group) = group {
            item.set(field::GROUP, Some(group.to_string()), false, batch.stamp);
        }
        let clash = match check_unique(taken, &item) {
            Ok(()) => None,
            Err(Error::Duplicate { id }) => Some(id),
            Err(error) => return Err(error),
        };
        let Some(clash) = clash else {
            let id = item.id;
            taken.push((identity(&item), id));
            batch.save(item)?;
            return Ok(SavedLogin { outcome: SaveOutcome::Created { id, title }, restore: None });
        };
        let existing_item = batch.load(clash)?;
        let existing_candidate = candidate_of(&existing_item);
        let port = request.target.origin.as_deref().and_then(crate::site::port).map(|port| format!(":{port}")).unwrap_or_default();
        let place = request
            .target
            .domain
            .as_deref()
            .map(|domain| format!("{}{port}", domain.strip_prefix("www.").unwrap_or(domain)))
            .or_else(|| request.target.package.clone());
        let ours = crate::save::belongs(&existing_candidate, &request.target)
            || existing_item.value(field::URLS).is_none_or(|urls| urls.lines().all(|line| line.trim().is_empty()));
        let same_login = existing_item.value(field::USERNAME).is_none_or(str::is_empty)
            || name.is_none()
            || existing_item.value(field::USERNAME).is_some_and(|username| username.eq_ignore_ascii_case(name.unwrap_or_default()));
        let separate = place.as_ref().map(|place| format!("{title} ({place})"));
        if let Some(place) = &place
            && separate.as_deref() != Some(title.as_str())
            && (distinct || !ours || !same_login)
        {
            let _ = place;
            title = separate.unwrap_or_default();
            distinct = true;
            continue;
        }
        if distinct || !ours || !same_login {
            return Err(Error::Duplicate { id: clash });
        }
        let existing_title = existing_item.value(field::TITLE).unwrap_or_default().trim().to_owned();
        let existing_password = existing_item.value(field::PASSWORD).map(str::to_owned);
        let existing_urls: Vec<String> = existing_item.value(field::URLS).unwrap_or_default().lines().filter(|line| !line.trim().is_empty()).map(str::to_owned).collect();
        let password_changed = existing_password.as_deref() != Some(request.password.as_str());
        let add_name = existing_item.value(field::USERNAME).is_none_or(str::is_empty) && name.is_some();
        let add_url = !url.is_empty() && existing_urls.iter().all(|known| !known.trim().eq_ignore_ascii_case(url.trim()));
        if !password_changed && !add_name && !add_url {
            return Ok(SavedLogin { outcome: SaveOutcome::AlreadyHasPassword { id: clash, title: existing_title }, restore: None });
        }
        let mut item = existing_item;
        let old = item.content();
        item.remember(batch.stamp);
        let mut changes = Vec::new();
        if password_changed {
            changes.push(Change::secret(field::PASSWORD, request.password.as_str()));
        }
        if add_name {
            changes.push(Change::set(field::USERNAME, name.unwrap_or_default()));
        }
        if add_url {
            let mut urls = existing_urls;
            urls.push(url.clone());
            changes.push(Change::set(field::URLS, urls.join("\n")));
        }
        let changes = normalize(&changes)?;
        apply(&mut item, &changes, batch.stamp);
        let restore = restore_stamp(&item, &old, batch.stamp);
        batch.save(item)?;
        let outcome = if password_changed {
            SaveOutcome::UpdatedPassword { id: clash, title: existing_title }
        } else {
            SaveOutcome::AddedLogin { id: clash, title: existing_title }
        };
        return Ok(SavedLogin { outcome, restore });
    }
    Err(invalid("too many entries with the same name"))
}

fn restore_stamp(item: &Item, old: &BTreeMap<String, crate::item::Value>, stamp: Stamp) -> Option<Stamp> {
    if item.history.iter().any(|version| version.stamp == stamp && &version.fields == old) {
        Some(stamp)
    } else {
        item.history.iter().rev().find(|version| &version.fields == old).map(|version| version.stamp)
    }
}

pub(crate) struct Batch<'a> {
    pub tx: Transaction<'a>,
    pub keys: &'a Keys,
    pub stamp: Stamp,
    saved: BTreeMap<Id, Item>,
    space: Space,
    hidden: Option<HiddenKeys>,
    outer: Option<Key>,
    rows: SpaceRows,
    device: Id,
    records: (Vec<inbox::KeyPair>, Id),
    applying: Option<Vec<u8>>,
    tag: Option<String>,
    grew_opaque: bool,
}

impl Batch<'_> {
    fn merged(&self, rows: Vec<Row>) -> Merged {
        merge_rows_with(self.keys, self.space, self.hidden.as_ref(), self.outer.as_ref(), rows)
    }

    fn is_record(&self, row: &Row) -> bool {
        let (pairs, vault) = &self.records;
        self.outer.as_ref().is_some_and(|outer| {
            hidden::outer_open(outer, row.epoch, row.id, &row.blob).is_ok_and(|inner| {
                self.applying.as_ref().is_none_or(|hash| *hash == replica::hash(&inner)) && inbox::open_any_hidden_record(pairs, *vault, row.id, &inner).is_ok()
            })
        })
    }

    pub fn load(&self, id: Id) -> Result<Item> {
        if let Some(item) = self.saved.get(&id) {
            return Ok(item.clone());
        }
        let item = self.merged(replica::siblings(&self.tx, id)?).item.ok_or(Error::NotFound)?;
        if item.is_purged() {
            return Err(Error::NotFound);
        }
        Ok(item)
    }

    fn entry(&self, id: Id) -> Result<Item> {
        let item = self.load(id)?;
        if item.kind == Kind::Group || item.kind.is_record() {
            return Err(Error::NotFound);
        }
        Ok(item)
    }

    fn group(&self, id: Id) -> Result<Item> {
        let item = self.load(id)?;
        if item.kind != Kind::Group {
            return Err(Error::NotFound);
        }
        Ok(item)
    }

    fn insert(&mut self, kind: Kind) -> Result<Item> {
        let id = self.new_id()?;
        Ok(Item::new(id, kind, self.stamp))
    }

    pub(crate) fn new_id(&mut self) -> Result<Id> {
        if self.space == Space::Hidden {
            if let Some(id) = self.rows.take()? {
                return Ok(id);
            }
            self.grew_opaque = true;
        }
        Id::random()
    }

    fn seal(&self, item: &Item) -> Result<Vec<u8>> {
        match self.space {
            Space::Ordinary => self.keys.seal_item(item),
            Space::Hidden => {
                let hidden = self.hidden.as_ref().ok_or(Error::Corrupt)?;
                let outer = self.outer.as_ref().ok_or(Error::Corrupt)?;
                hidden::seal_hidden(outer, hidden, self.keys.epoch(), item)
            }
        }
    }

    pub fn save(&mut self, mut item: Item) -> Result<()> {
        item.forget_unchanged(self.stamp);
        if let Some(tag) = self.tag.as_ref().filter(|_| self.space == Space::Hidden && !hidden::is_root(&item) && !hidden::is_tombstone(&item))
            && item.value(field::SPACE) != Some(tag.as_str())
        {
            item.set(field::SPACE, Some(tag.clone()), false, self.stamp);
        }
        let rows = replica::siblings(&self.tx, item.id)?;
        let merged = self.merged(rows.clone());
        let records = self.space == Space::Hidden && merged.readable.is_empty() && merged.deleted.is_none();
        let replaced: Vec<&Row> = merged.readable.iter().chain(rows.iter().filter(|row| records && self.is_record(row))).collect();
        let vector = match self.space {
            Space::Ordinary => replica::stamp_vector(&self.tx, Vector::joined(merged.readable.iter().map(|row| &row.vector)), &rows)?,
            Space::Hidden if replaced.is_empty() => hidden::fresh(self.device)?,
            Space::Hidden => hidden::derive(replaced.iter().map(|row| &row.vector), self.device)?,
        };
        if merged.blocks(&vector) {
            return Err(invalid(LOCKED_ENTRY));
        }
        let blob = self.seal(&item)?;
        replica::store_version(&self.tx, &Version { id: item.id, vector, epoch: self.keys.epoch(), blob }, None)?;
        self.saved.insert(item.id, item);
        Ok(())
    }

    fn tombstone_inbox(&mut self, record: Id) -> Result<()> {
        let rows = replica::siblings(&self.tx, record)?;
        if self.space == Space::Hidden {
            let outer = self.outer.clone().ok_or(Error::Corrupt)?;
            let records: Vec<&Row> = rows.iter().filter(|row| self.is_record(row)).collect();
            let merged = self.merged(rows.clone());
            if let Some(item) = merged.item.filter(|_| !records.is_empty() && rows.len() - records.len() >= 2) {
                let vector = hidden::derive(merged.readable.iter().chain(records.iter().copied()).map(|row| &row.vector), self.device)?;
                let blob = self.seal(&item)?;
                replica::store_version(&self.tx, &Version { id: record, vector, epoch: self.keys.epoch(), blob }, None)?;
                return Ok(());
            }
            for row in records {
                let inner = hidden::outer_open(&outer, row.epoch, record, &row.blob)?;
                let mut noise = Zeroizing::new(vec![0u8; inner.len()]);
                crate::crypto::fill_random(&mut noise)?;
                let blob = hidden::outer_seal(&outer, row.epoch, record, &noise)?;
                let vector = hidden::derive([&row.vector], self.device)?;
                replica::store_version(&self.tx, &Version { id: record, vector, epoch: row.epoch, blob }, None)?;
            }
            return Ok(());
        }
        let vector = replica::stamp_vector(&self.tx, Vector::joined(rows.iter().map(|row| &row.vector)), &rows)?;
        let mut item = Item::new(record, Kind::Inbox, self.stamp);
        item.purge(self.stamp);
        let blob = self.seal(&item)?;
        replica::store_version(&self.tx, &Version { id: record, vector, epoch: self.keys.epoch(), blob }, None)?;
        self.saved.insert(record, item);
        Ok(())
    }

    pub fn purge(&mut self, mut item: Item) -> Result<()> {
        let attachments: Vec<Id> = item.live_attachments().map(|(id, _)| *id).collect();
        for attachment in attachments {
            self.drop_blob(attachment)?;
        }
        if self.space == Space::Hidden {
            let outer = self.outer.as_ref().ok_or(Error::Corrupt)?.clone();
            let hidden = self.hidden.as_ref().ok_or(Error::Corrupt)?.clone();
            let merged = self.merged(replica::siblings(&self.tx, item.id)?);
            let plain_len = plain_len_of(&outer, &merged.readable);
            let dead = if hidden::is_root(&item) { vec![hidden::space_tag(item.created)?] } else { Vec::new() };
            let blob = hidden.seal_tombstone(&outer, self.keys.epoch(), item.id, plain_len, hidden::is_root(&item), Some(item.created), &dead, self.stamp)?;
            let vector = if merged.readable.is_empty() { hidden::fresh(self.device)? } else { hidden::derive(merged.readable.iter().map(|row| &row.vector), self.device)? };
            replica::store_version(&self.tx, &Version { id: item.id, vector, epoch: self.keys.epoch(), blob }, None)?;
            self.saved.remove(&item.id);
            return Ok(());
        }
        item.purge(self.stamp);
        self.save(item)
    }

    fn put_blob(&mut self, id: Id, data: &[u8]) -> Result<()> {
        if data.len() > MAX_ATTACHMENT {
            return Err(invalid(format!("files are limited to {} MiB", MAX_ATTACHMENT / 1024 / 1024)));
        }
        let sealed = match self.space {
            Space::Ordinary => self.keys.seal_attachment(id, data)?,
            Space::Hidden => {
                let hidden = self.hidden.as_ref().ok_or(Error::Corrupt)?;
                hidden.seal_attachment(id, self.keys.epoch(), data)?
            }
        };
        replica::put_blob(&self.tx, id, self.keys.epoch(), sealed)
    }

    pub fn drop_blob(&mut self, id: Id) -> Result<()> {
        let epoch = replica::load_blob(&self.tx, id)?.map_or(self.keys.epoch(), |row| row.epoch);
        replica::drop_blob(&self.tx, id, epoch)
    }
}

struct PreviewEntry {
    id: Id,
    kind: Kind,
    title: String,
    group: String,
    fields: BTreeMap<String, (String, bool)>,
    content: Content,
}

struct PreviewIndex {
    entries: Vec<PreviewEntry>,
    by_match: HashMap<MatchKey, usize>,
    by_content: HashMap<Content, usize>,
    by_id: HashMap<Id, usize>,
    trashed: HashMap<Id, PreviewEntry>,
    gone: BTreeSet<Id>,
}

impl PreviewIndex {
    fn build(cache: &BTreeMap<Id, Item>) -> Self {
        let groups: HashMap<Id, String> = live_groups(cache)
            .map(|group| (group.id, group.value(field::TITLE).unwrap_or_default().to_owned()))
            .collect();
        let entry = |item: &Item| PreviewEntry {
            id: item.id,
            kind: item.kind,
            title: item.value(field::TITLE).unwrap_or_default().to_owned(),
            group: item.group().and_then(|id| groups.get(&id)).cloned().unwrap_or_default(),
            fields: item.content().into_iter().map(|(name, value)| (name.clone(), (value.value.clone(), value.protected || is_secret_field(&name)))).collect(),
            content: content(item),
        };
        let origin = |item: &Item| item.value(field::SOURCE).and_then(|source| source.parse().ok()).unwrap_or(item.id);
        let mut index = Self {
            entries: Vec::new(),
            by_match: HashMap::new(),
            by_content: HashMap::new(),
            by_id: HashMap::new(),
            trashed: HashMap::new(),
            gone: cache.values().filter(|item| item.is_purged()).map(|item| item.id).collect(),
        };
        for item in cache.values().filter(|item| item.kind != Kind::Group && !item.kind.is_record() && !item.is_purged()) {
            let entry = entry(item);
            if !is_entry(item) {
                index.trashed.insert(origin(item), entry);
                continue;
            }
            let slot = index.entries.len();
            for key in match_keys(entry.kind, &entry.fields) {
                index.by_match.entry(key).or_insert(slot);
            }
            index.by_content.entry(entry.content).or_insert(slot);
            index.by_id.insert(origin(item), slot);
            index.entries.push(entry);
        }
        index
    }

    fn by_id(&self, id: Id) -> Option<&PreviewEntry> {
        self.by_id.get(&living_id(id, &self.gone)).map(|index| &self.entries[*index])
    }

    fn in_trash(&self, id: Id) -> Option<&PreviewEntry> {
        self.trashed.get(&living_id(id, &self.gone))
    }
}

fn ordered_fields(fields: BTreeMap<String, (String, bool)>) -> Vec<RowField> {
    let order = crate::item::ORDERED_FIELDS;
    let mut names: Vec<&String> = fields.keys().collect();
    names.sort_by_key(|name| {
        let known = order.iter().position(|candidate| candidate == name);
        (known.unwrap_or(order.len()), name.strip_prefix(crate::item::CUSTOM_PREFIX).map(str::to_lowercase))
    });
    names
        .into_iter()
        .filter_map(|name| {
            let (value, protected) = fields.get(name)?;
            Some(RowField { name: name.clone(), value: value.clone(), protected: *protected })
        })
        .collect()
}

fn normalized_fields(changes: &[Change]) -> Result<BTreeMap<String, (String, bool)>> {
    let mut fields = BTreeMap::new();
    for change in normalize(changes)? {
        if change.name == field::GROUP || change.name == field::TRASHED || crate::item::option::known(&change.name) {
            continue;
        }
        if let Some(value) = change.value.as_deref().filter(|value| !value.is_empty()) {
            fields.insert(change.name.clone(), (value.to_owned(), change.protected || is_secret_field(&change.name)));
        }
    }
    Ok(fields)
}

fn has_option_change(changes: &[Change]) -> bool {
    changes.iter().any(|change| crate::item::option::known(&change.name))
}

fn without_foreign_options(kind: Kind, changes: &[Change]) -> Vec<Change> {
    changes
        .iter()
        .filter(|change| kind == Kind::Note || !crate::item::option::known(&change.name))
        .cloned()
        .collect()
}

fn normalized_options(kind: Kind, changes: &[Change]) -> Result<BTreeMap<String, String>> {
    let mut options = BTreeMap::new();
    if kind != Kind::Note {
        return Ok(options);
    }
    for change in normalize(changes)? {
        if crate::item::option::known(&change.name)
            && let Some(value) = change.value.as_deref().filter(|value| !value.is_empty())
        {
            options.insert(change.name.clone(), value.to_owned());
        }
    }
    Ok(options)
}

fn fields_content(kind: Kind, fields: &BTreeMap<String, (String, bool)>) -> Content {
    let values: BTreeMap<&str, &str> = fields.iter().map(|(name, (value, _))| (name.as_str(), value.as_str())).collect();
    let canonical = Zeroizing::new(serde_json::to_vec(&(kind, values)).unwrap_or_default());
    let mut out = [0; 32];
    out.copy_from_slice(digest::digest(&digest::SHA256, &canonical).as_ref());
    out
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum MatchKey {
    Login { username: String, title: String, site: String },
    LoginPlain { username: String, title: String },
    Note { title: String },
    CardNumber { digits: String },
    CardPlain { title: String, holder: String },
    Ssh { public: String },
}

fn match_keys(kind: Kind, fields: &BTreeMap<String, (String, bool)>) -> Vec<MatchKey> {
    let text = |name: &str| fields.get(name).map(|(value, _)| value.trim().to_lowercase()).unwrap_or_default();
    match kind {
        Kind::Login => {
            let username = text(field::USERNAME);
            let title = text(field::TITLE);
            let site_title = if username.is_empty() { title.clone() } else { String::new() };
            let urls = fields.get(field::URLS).map(|(value, _)| value.as_str()).unwrap_or_default();
            let mut tokens = BTreeSet::new();
            for line in urls.lines().map(str::trim).filter(|line| !line.is_empty()) {
                if let Some(package) = crate::site::app(line) {
                    tokens.insert(format!("app:{package}"));
                } else if let Some(site) = crate::site::site(line) {
                    tokens.insert(format!("web:{site}"));
                }
            }
            if tokens.is_empty() {
                vec![MatchKey::LoginPlain { username, title }]
            } else {
                tokens.into_iter().map(|site| MatchKey::Login { username: username.clone(), title: site_title.clone(), site }).collect()
            }
        }
        Kind::Note => vec![MatchKey::Note { title: text(field::TITLE) }],
        Kind::Card => {
            let digits: String = fields
                .get(field::CARD_NUMBER)
                .map(|(value, _)| value.chars().filter(char::is_ascii_digit).collect())
                .unwrap_or_default();
            if digits.is_empty() {
                vec![MatchKey::CardPlain { title: text(field::TITLE), holder: text(field::CARD_HOLDER) }]
            } else {
                vec![MatchKey::CardNumber { digits }]
            }
        }
        Kind::Ssh => {
            let public = fields.get(field::SSH_PUBLIC).map(|(value, _)| value.trim().to_owned()).unwrap_or_default();
            if public.is_empty() {
                Vec::new()
            } else {
                vec![MatchKey::Ssh { public }]
            }
        }
        _ => Vec::new(),
    }
}

fn oversized(draft: &import::Draft) -> bool {
    draft.warnings.iter().any(|warning| matches!(warning, import::Warning::TooLarge(_)))
}

fn changed_names(imported: &BTreeMap<String, (String, bool)>, existing: &BTreeMap<String, (String, bool)>) -> Vec<String> {
    let names: BTreeSet<&String> = imported.keys().chain(existing.keys()).collect();
    names
        .into_iter()
        .filter(|name| imported.get(*name) != existing.get(*name))
        .cloned()
        .collect()
}

fn import_host(url: &str) -> Option<String> {
    let without_scheme = url.split_once("://").map_or(url, |(_, rest)| rest);
    let host = without_scheme.split(['/', '?', '#']).next()?.trim_end_matches(':');
    let host = host.rsplit_once('@').map_or(host, |(_, host)| host);
    (!host.is_empty()).then(|| host.to_owned())
}

fn placement_group(
    batch: &mut Batch<'_>,
    placement: &Placement,
    path: Option<&str>,
    existing: &mut BTreeMap<String, Id>,
    created: &mut Vec<Id>,
    target: &mut Option<Option<Id>>,
) -> Result<Option<Id>> {
    match placement {
        Placement::General => Ok(None),
        Placement::Group(name) => {
            if target.is_none() {
                *target = Some(Some(ensure_group(batch, name, existing, created, true)?));
            }
            Ok(target.unwrap())
        }
        Placement::KeepFolders => match path.map(str::trim).filter(|path| !path.is_empty()) {
            Some(path) => Ok(Some(ensure_group(batch, path, existing, created, false)?)),
            None => Ok(None),
        },
    }
}

fn copy_backup_files(batch: &mut Batch<'_>, backup: &backup::Backup, item: &Item) -> Result<()> {
    for (id, _) in item.live_attachments() {
        if replica::load_blob(&batch.tx, *id)?.is_none()
            && let Some(data) = backup.file(*id)
        {
            batch.put_blob(*id, data)?;
        }
    }
    Ok(())
}

fn renew_backup_files(batch: &mut Batch<'_>, backup: &backup::Backup, item: &mut Item) -> Result<()> {
    let files: Vec<Id> = item.live_attachments().map(|(id, _)| *id).collect();
    for old in files {
        let mut id = old;
        while replica::load_blob(&batch.tx, id)?.is_some_and(|row| row.deleted) {
            id = next_life(id);
        }
        if let Some(attachment) = item.attachments.remove(&old) {
            item.attachments.insert(id, attachment);
        }
        if replica::load_blob(&batch.tx, id)?.is_none()
            && let Some(data) = backup.file(old)
        {
            batch.put_blob(id, data)?;
        }
    }
    Ok(())
}

fn next_life(id: Id) -> Id {
    let digest = digest::digest(&digest::SHA256, &[b"tessera restored".as_slice(), id.as_bytes()].concat());
    let mut next = Id::default();
    next.0.copy_from_slice(&digest.as_ref()[..ID_LEN]);
    next
}

fn living_id(mut id: Id, gone: &BTreeSet<Id>) -> Id {
    while gone.contains(&id) {
        id = next_life(id);
    }
    id
}

fn restore(item: &mut Item, fields: &BTreeMap<String, crate::item::Value>, options: Option<&BTreeMap<String, String>>, stamp: Stamp) {
    let names: Vec<String> = item.content().into_keys().chain(fields.keys().cloned()).collect();
    for name in names {
        let value = fields.get(&name);
        item.set(&name, value.map(|value| value.value.clone()), value.is_some_and(|value| value.protected), stamp);
    }
    if let Some(options) = options {
        for name in crate::item::option::ALL {
            item.set_option(name, options.get(name).cloned(), stamp);
        }
    }
}

fn replace_entry(batch: &mut Batch<'_>, id: Id, fields: &BTreeMap<String, (String, bool)>, options: &BTreeMap<String, String>, restores: &mut Vec<(Id, Stamp)>) -> Result<()> {
    let mut item = batch.entry(id)?;
    let stamp = batch.stamp;
    let old = item.content();
    item.remember(stamp);
    let restore = if item.history.iter().any(|version| version.stamp == stamp) {
        stamp
    } else {
        item.history.iter().rev().find(|version| version.fields == old).map(|version| version.stamp).unwrap_or(stamp)
    };
    for (name, (value, protected)) in fields {
        item.set(name, Some(value.clone()), *protected, stamp);
    }
    for name in crate::item::option::ALL {
        item.set_option(name, options.get(name).cloned(), stamp);
    }
    item.detect_markdown(stamp);
    batch.save(item)?;
    restores.push((id, restore));
    Ok(())
}

struct BackupState {
    groups: BTreeMap<String, Id>,
    present: BTreeSet<Content>,
    known: BTreeSet<Id>,
    gone: BTreeSet<Id>,
    sources: BTreeMap<Id, Id>,
}

fn without_space_marks(mut item: Item) -> Item {
    item.fields.remove(field::SPACE);
    item.fields.remove(field::SOURCE);
    item
}

fn localize(batch: &mut Batch<'_>, state: &BackupState, item: &mut Item) -> Result<()> {
    if batch.space != Space::Hidden || state.known.contains(&item.id) {
        return Ok(());
    }
    match state.sources.get(&item.id) {
        Some(local) => item.id = *local,
        None => {
            let source = item.id;
            item.id = batch.new_id()?;
            item.set(field::SOURCE, Some(source.to_string()), false, batch.stamp);
        }
    }
    Ok(())
}

fn attachments_fit(item: &Item, backup: &backup::Backup) -> bool {
    item.live_attachments().all(|(id, attachment)| {
        attachment.size <= MAX_ATTACHMENT as u64 && backup.file(*id).is_none_or(|data| data.len() <= MAX_ATTACHMENT)
    })
}

fn apply_backup(batch: &mut Batch<'_>, backup: &backup::Backup, state: &BackupState, group_override: Option<Option<Id>>) -> Result<(backup::Imported, Vec<Id>)> {
    let mut renamed: BTreeMap<String, Id> = BTreeMap::new();
    let mut added_ids = Vec::new();
    let mut imported = backup::Imported { skipped: backup.items.iter().filter(|item| state.gone.contains(&item.id)).count(), ..Default::default() };
    let usable = backup
        .items
        .iter()
        .filter(|item| {
            !item.is_purged()
                && !matches!(item.kind, Kind::Usage | Kind::Activity | Kind::Inbox | Kind::InboxKey | Kind::AppIcon | Kind::WebsiteIcon)
                && !state.gone.contains(&item.id)
        });
    let (folders, items): (Vec<&Item>, Vec<&Item>) = usable.partition(|item| item.kind == Kind::Group);
    for folder in folders {
        if crate::format::check_item(folder).is_err() {
            imported.skipped += 1;
            continue;
        }
        let name = folder.value(field::TITLE).unwrap_or_default();
        match state.groups.get(name) {
            Some(existing) if *existing != folder.id && !state.known.contains(&folder.id) => {
                renamed.insert(folder.id.to_string(), *existing);
            }
            _ => {
                let mut folder = without_space_marks(folder.clone());
                let original = folder.id;
                localize(batch, state, &mut folder)?;
                if folder.id != original {
                    renamed.insert(original.to_string(), folder.id);
                }
                merge_into(batch, folder, &state.known)?;
            }
        }
    }
    for original in items {
        let mut item = without_space_marks(original.clone());
        item.format = crate::format::CURRENT;
        if crate::format::check_item(&item).is_err() || !attachments_fit(&item, backup) {
            imported.skipped += 1;
            continue;
        }
        if let Some(group) = item.value(field::GROUP).and_then(|group| renamed.get(group)).copied()
            && let Some(current) = item.fields.get_mut(field::GROUP)
        {
            current.value = Some(group.to_string());
        }
        localize(batch, state, &mut item)?;
        let known = state.known.contains(&item.id);
        if !known && is_entry(&item) && state.present.contains(&content(&item)) {
            imported.skipped += 1;
            continue;
        }
        if !known && is_entry(&item) && let Some(target) = group_override {
            item.set(field::GROUP, target.map(|id| id.to_string()), false, batch.stamp);
        }
        for (id, _) in item.live_attachments() {
            if replica::load_blob(&batch.tx, *id)?.is_none()
                && let Some(data) = backup.file(*id)
            {
                batch.put_blob(*id, data)?;
            }
        }
        let id = item.id;
        match merge_into(batch, item, &state.known)? {
            Merge::Added => {
                imported.added += 1;
                added_ids.push(id);
            }
            Merge::Updated => imported.merged += 1,
            Merge::Same => imported.skipped += 1,
        }
    }
    Ok((imported, added_ids))
}

fn ensure_group(batch: &mut Batch<'_>, name: &str, existing: &mut BTreeMap<String, Id>, created: &mut Vec<Id>, strict: bool) -> Result<Id> {
    let name = name.trim();
    if name.is_empty() {
        return Err(invalid("the group needs a name"));
    }
    if strict {
        if name.contains('/') {
            return Err(invalid("group names cannot contain /"));
        }
        if name.chars().count() > MAX_GROUP_NAME {
            return Err(invalid(format!("group names are limited to {MAX_GROUP_NAME} characters")));
        }
    }
    let key = name.to_lowercase();
    if let Some(id) = existing.get(&key) {
        return Ok(*id);
    }
    let mut group = batch.insert(Kind::Group)?;
    group.set(field::TITLE, Some(name.to_owned()), false, batch.stamp);
    let id = group.id;
    batch.save(group)?;
    existing.insert(key, id);
    created.push(id);
    Ok(id)
}

fn rename_entry(item: &mut Item, taken: &[(Identity, Id)], source: &str, stamp: Stamp) -> Result<()> {
    let title = item.value(field::TITLE).unwrap_or_default().trim().to_owned();
    let base = if title.is_empty() { "Untitled".to_owned() } else { title };
    for index in 0..usize::MAX {
        let name = match index {
            0 => format!("{base} ({source})"),
            number => format!("{base} ({source} {})", number + 1),
        };
        item.fields.insert(field::TITLE.to_owned(), Field { value: Some(name), protected: false, stamp });
        let wanted = identity(item);
        if taken.iter().all(|(identity, id)| *id == item.id || *identity != wanted) {
            return Ok(());
        }
        if index > 10_000 {
            return Err(invalid("too many entries with the same name"));
        }
    }
    unreachable!()
}

fn placement_text(placement: &Placement) -> String {
    match placement {
        Placement::KeepFolders => "folders".to_owned(),
        Placement::Group(name) => format!("group {}", name.trim()),
        Placement::General => "no group".to_owned(),
    }
}

enum Merge {
    Added,
    Updated,
    Same,
}

fn merge_into(batch: &mut Batch<'_>, item: Item, known: &BTreeSet<Id>) -> Result<Merge> {
    if !known.contains(&item.id) {
        let mut item = item;
        item.keep_options_for_kind();
        batch.save(item)?;
        return Ok(Merge::Added);
    }
    let current = batch.load(item.id)?;
    let mut merged = current.clone();
    merged.merge(&item)?;
    if merged == current {
        return Ok(Merge::Same);
    }
    batch.save(merged)?;
    Ok(Merge::Updated)
}

type Content = [u8; 32];

fn content(item: &Item) -> Content {
    let values: BTreeMap<&str, &str> = item
        .fields
        .iter()
        .filter(|(name, _)| !crate::item::is_meta_field(name))
        .filter_map(|(name, value)| value.value.as_deref().map(|value| (name.as_str(), value)))
        .collect();
    let canonical = Zeroizing::new(serde_json::to_vec(&(item.kind, values)).unwrap_or_default());
    let mut out = [0; 32];
    out.copy_from_slice(digest::digest(&digest::SHA256, &canonical).as_ref());
    out
}

fn is_entry(item: &Item) -> bool {
    item.kind != Kind::Group && !item.kind.is_record() && !item.is_purged() && item.trashed_at().is_none()
}

fn usage_id(device: Id) -> Result<Id> {
    let digest = digest::digest(&digest::SHA256, &[b"tessera usage".as_slice(), device.as_bytes()].concat());
    Id::from_slice(&digest.as_ref()[..ID_LEN])
}

pub(crate) fn live_groups(items: &BTreeMap<Id, Item>) -> impl Iterator<Item = &Item> {
    items
        .values()
        .filter(|item| item.kind == Kind::Group && !item.is_purged() && item.trashed_at().is_none())
}

fn ordered_groups(items: &BTreeMap<Id, Item>) -> Vec<&Item> {
    let mut groups: Vec<&Item> = live_groups(items).collect();
    groups.sort_by_cached_key(|group| {
        let position = position(group);
        (position.is_none(), position.map(str::to_owned), natural(group.value(field::TITLE).unwrap_or_default()), group.id)
    });
    groups
}

fn position(group: &Item) -> Option<&str> {
    group.value(field::POSITION).filter(|key| order::is_position(key))
}

fn placed(order: &[(Id, Option<String>)], moved: usize) -> Vec<(Id, String)> {
    let mut placed = Vec::new();
    let mut last: Option<String> = None;
    for (index, (id, key)) in order.iter().enumerate() {
        let above = |key: &String| last.as_ref().is_none_or(|last| key > last);
        let kept = index != moved && key.as_ref().is_some_and(above);
        if index > moved && (kept || key.is_none()) {
            break;
        }
        if kept {
            last.clone_from(key);
            continue;
        }
        let upper = order
            .iter()
            .enumerate()
            .skip(index + 1)
            .filter(|(later, _)| *later != moved)
            .find_map(|(_, (_, key))| key.as_ref().filter(|key| above(key)));
        let key = order::between(last.as_deref(), upper.map(String::as_str));
        placed.push((*id, key.clone()));
        last = Some(key);
    }
    placed
}

type Identity = (Kind, String, String);

fn identity(item: &Item) -> Identity {
    let text = |name: &str| item.value(name).unwrap_or_default().trim().to_lowercase();
    let username = if item.kind == Kind::Login { text(field::USERNAME) } else { String::new() };
    (item.kind, text(field::TITLE), username)
}

fn check_unique(taken: &[(Identity, Id)], item: &Item) -> Result<()> {
    let wanted = identity(item);
    match taken.iter().find(|(identity, id)| *id != item.id && *identity == wanted) {
        Some((_, id)) => Err(Error::Duplicate { id: *id }),
        None => Ok(()),
    }
}

fn sort_key(item: &Item) -> (Vec<Chunk>, Id) {
    (natural(item.value(field::TITLE).unwrap_or_default()), item.id)
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Chunk {
    Number(usize, String, usize),
    Text(String),
}

fn natural(text: &str) -> Vec<Chunk> {
    let lowered = text.to_lowercase();
    let mut rest = lowered.as_str();
    let mut chunks = Vec::new();
    while let Some(first) = rest.chars().next() {
        let digits = first.is_ascii_digit();
        let end = rest.find(|other: char| other.is_ascii_digit() != digits).unwrap_or(rest.len());
        let (run, tail) = rest.split_at(end);
        chunks.push(if digits {
            let trimmed = run.trim_start_matches('0');
            Chunk::Number(trimmed.len(), trimmed.to_owned(), run.len())
        } else {
            Chunk::Text(run.to_owned())
        });
        rest = tail;
    }
    chunks
}

pub(crate) fn normalize(changes: &[Change]) -> Result<Vec<Change>> {
    changes
        .iter()
        .map(|change| {
            if crate::item::option::known(&change.name) {
                let mut change = change.clone();
                change.protected = false;
                if let Some(value) = change.value.as_deref().filter(|value| !value.is_empty())
                    && !crate::item::option::valid(&change.name, value)
                {
                    return Err(invalid(format!("unknown value for {}", change.name)));
                }
                return Ok(change);
            }
            if !is_known_field(&change.name) || [field::GROUP, field::TRASHED].contains(&change.name.as_str()) {
                return Err(invalid(format!("unknown field {}", change.name)));
            }
            let mut change = change.clone();
            if change.name == field::TOTP
                && let Some(value) = change.value.as_deref().filter(|value| !value.trim().is_empty())
            {
                change.value = Some(crate::totp::normalize(value)?);
                change.protected = true;
            }
            if change.name == field::URLS {
                change.value = change.value.as_deref().map(crate::format::websites).filter(|websites| !websites.is_empty());
            }
            Ok(change)
        })
        .collect()
}

fn apply(item: &mut Item, changes: &[Change], stamp: Stamp) {
    for change in changes {
        let protected = change.protected || crate::item::is_secret_field(&change.name);
        item.set(&change.name, change.value.clone(), protected, stamp);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::test_kdf;
    use crate::keys::legacy_header;
    use crate::members::DeviceKind;

    #[test]
    fn a_note_keeps_its_websites_like_a_login() {
        let directory = tempfile::tempdir().unwrap();
        let mut vault = Vault::create(&directory.path().join("replica.db"), b"password", test_kdf()).unwrap();
        let note = vault
            .create_item(Kind::Note, &[Change::set(field::TITLE, "Recovery codes"), Change::set(field::NOTES, "# Codes"), Change::set(field::URLS, "github.com\n https://github.com/settings \n")])
            .unwrap();
        assert_eq!(vault.item(note).unwrap().value(field::URLS), Some("https://github.com\nhttps://github.com/settings"), "the same website rules as a login");
        vault.update(note, &[Change::set(field::URLS, "https://github.com\nhttps://docs.github.com")]).unwrap();
        vault.update(note, &[Change::set(field::URLS, "")]).unwrap();
        let item = vault.item(note).unwrap();
        assert_eq!(item.value(field::URLS), None, "an empty list removes the field");
        let kinds: Vec<_> = item.version_changes().into_iter().flatten().flatten().map(|change| (change.name, change.kind)).collect();
        assert_eq!(kinds, [(field::URLS.to_string(), crate::item::FieldChangeKind::Changed)]);
        assert_eq!(item.current_changes().unwrap()[0].kind, crate::item::FieldChangeKind::Removed);
        assert_eq!(item.tags(), [crate::Tag::Note], "websites do not turn a note into a login");
    }

    #[test]
    fn a_legacy_vault_gets_a_signing_key_without_cutting_off_open_sessions() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("replica.db");
        let (header, keys) = legacy_header(b"password", test_kdf());
        let db = replica::open(&path).unwrap();
        replica::set_header(&db, &header).unwrap();
        drop(db);
        let mut old_session = Vault::with_keys(&path, keys.clone()).unwrap();
        let id = old_session.create_item(Kind::Login, &[Change::set(field::TITLE, "Mail")]).unwrap();
        assert!(old_session.sign_claim(Claim::Remove { fingerprint: "a".repeat(43) }).is_err());

        let mut unlocked = Vault::unlock(&path, b"password").unwrap();
        let device = Claim::Add { fingerprint: "b".repeat(43), name: "Pixel".into(), kind: DeviceKind::Mobile };
        assert!(unlocked.upgrade_header(b"password", std::slice::from_ref(&device)).unwrap());
        assert!(!unlocked.upgrade_header(b"password", &[device]).unwrap());
        assert!(unlocked.members().unwrap().contains(&"b".repeat(43)));

        old_session.invalidate();
        assert_eq!(old_session.item(id).unwrap().value(field::TITLE), Some("Mail"), "the same keys still read everything");
        let biometric = Vault::with_keys(&path, Keys::from_secret(&keys.to_secret()).unwrap()).unwrap();
        assert!(!biometric.keys().can_sign());
        assert!(unlocked.sign_claim(Claim::Remove { fingerprint: "c".repeat(43) }).is_ok());

        let rival = Vault::unlock(&path, b"password").unwrap();
        unlocked.change_password(b"another password", test_kdf()).unwrap();
        let mut stale = rival;
        stale.invalidate();
        assert!(matches!(stale.items().map(drop), Err(Error::Rekeyed)));
    }

    #[test]
    fn a_field_edit_changes_only_what_was_edited_and_never_what_changed_meanwhile() {
        let directory = tempfile::tempdir().unwrap();
        let mut vault = Vault::create(&directory.path().join("replica.db"), b"password", test_kdf()).unwrap();
        let fields = [Change::set(field::TITLE, "Mail"), Change::set(field::USERNAME, "alex"), Change::secret(field::PASSWORD, "old-Secret-1"), Change::set(field::URLS, "https://mail.example.com\nhttps://webmail.example.com")];
        let id = vault.create_item(Kind::Login, &fields).unwrap();
        let edit = |name: &str, before: &str, after: &str| FieldEdit {
            name: name.to_owned(),
            before: (!before.is_empty()).then(|| before.to_owned()),
            after: (!after.is_empty()).then(|| after.to_owned()),
            protected: name == field::PASSWORD,
        };
        vault.update(id, &[Change::secret(field::PASSWORD, "phone-Secret-2")]).unwrap();
        vault.edit_fields(id, &[edit(field::TITLE, "Mail", "Work mail")]).unwrap();
        let item = vault.item(id).unwrap();
        assert_eq!((item.value(field::TITLE), item.value(field::PASSWORD)), (Some("Work mail"), Some("phone-Secret-2")), "a title edit keeps the password changed on another device");
        assert!(matches!(vault.edit_fields(id, &[edit(field::PASSWORD, "old-Secret-1", "browser-Secret-3")]), Err(Error::Conflict)), "the same field changed on both sides is refused");
        assert_eq!(vault.item(id).unwrap().value(field::PASSWORD), Some("phone-Secret-2"));
        vault.edit_fields(id, &[edit(field::URLS, "https://webmail.example.com", "https://inbox.example.com")]).unwrap();
        assert_eq!(vault.item(id).unwrap().value(field::URLS), Some("https://mail.example.com\nhttps://inbox.example.com"), "only the edited website line changes");
        assert!(matches!(vault.edit_fields(id, &[edit(field::URLS, "https://webmail.example.com", "https://x.example.com")]), Err(Error::Conflict)), "a website line that is gone is a conflict");
        let history = vault.item(id).unwrap().history.len();
        vault.edit_fields(id, &[edit(field::TITLE, "Work mail", "Work mail")]).unwrap();
        assert_eq!(vault.item(id).unwrap().history.len(), history, "an edit that changes nothing writes nothing");
        vault.trash_item(id).unwrap();
        assert!(matches!(vault.edit_fields(id, &[edit(field::TITLE, "Work mail", "Mail")]), Err(Error::NotFound)), "a login trashed meanwhile is not edited");
    }

    #[test]
    fn groups_keep_the_order_they_are_moved_into() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("replica.db");
        let mut vault = Vault::create(&path, b"password", test_kdf()).unwrap();
        for name in ["delta", "Bravo", "alpha", "Charlie"] {
            vault.create_group(name).unwrap();
        }
        let names = |vault: &mut Vault| vault.groups().unwrap().into_iter().map(|group| group.name).collect::<Vec<_>>();
        let id = |vault: &mut Vault, name: &str| vault.groups().unwrap().into_iter().find(|group| group.name == name).unwrap().id;
        let positioned = |vault: &mut Vault| live_groups(&vault.cache).filter(|group| position(group).is_some()).count();
        assert_eq!(names(&mut vault), ["alpha", "Bravo", "Charlie", "delta"], "without positions groups sort by name");

        let delta = id(&mut vault, "delta");
        vault.move_group(delta, 0).unwrap();
        assert_eq!(names(&mut vault), ["delta", "alpha", "Bravo", "Charlie"]);
        assert_eq!(positioned(&mut vault), 1, "a move to the top writes only the moved group");

        let alpha = id(&mut vault, "alpha");
        vault.move_group(alpha, 2).unwrap();
        assert_eq!(names(&mut vault), ["delta", "Bravo", "alpha", "Charlie"]);
        assert_eq!(positioned(&mut vault), 3, "groups above the new place get a position too");

        let charlie = id(&mut vault, "Charlie");
        vault.move_group(charlie, 1).unwrap();
        vault.move_group(delta, 99).unwrap();
        assert_eq!(names(&mut vault), ["Charlie", "Bravo", "alpha", "delta"]);
        vault.create_group("Echo").unwrap();
        vault.create_group("Aardvark").unwrap();
        vault.rename_group(alpha, "Zulu").unwrap();
        assert_eq!(names(&mut vault), ["Charlie", "Bravo", "Zulu", "delta", "Aardvark", "Echo"], "new groups follow by name");
        assert_eq!(vault.groups().unwrap(), Vault::unlock(&path, b"password").unwrap().groups().unwrap(), "the order is stored in the vault");

        let echo = id(&mut vault, "Echo");
        vault.move_group(echo, 5).unwrap();
        assert_eq!(names(&mut vault), ["Charlie", "Bravo", "Zulu", "delta", "Aardvark", "Echo"]);
        assert!(matches!(vault.move_group(Id([9; ID_LEN]), 0), Err(Error::NotFound)));
        vault.delete_group(charlie, GroupTarget::Group(None)).unwrap();
        assert!(matches!(vault.move_group(charlie, 0), Err(Error::NotFound)));
    }

    #[test]
    fn entries_and_groups_sort_numbers_by_value() {
        let directory = tempfile::tempdir().unwrap();
        let mut vault = Vault::create(&directory.path().join("replica.db"), b"password", test_kdf()).unwrap();
        for title in ["Site 10", "site 2", "Site", "Site 02", "Site 1b", "2FA backup", "Alpha", "Site 100"] {
            vault.create_item(Kind::Login, &[Change::set(field::TITLE, title)]).unwrap();
        }
        let titles = vault.entries().unwrap().iter().map(|item| item.value(field::TITLE).unwrap_or_default().to_owned()).collect::<Vec<_>>();
        assert_eq!(titles, ["2FA backup", "Alpha", "Site", "Site 1b", "site 2", "Site 02", "Site 10", "Site 100"]);
        for name in ["Group 10", "Group 9", "group 1"] {
            vault.create_group(name).unwrap();
        }
        let names = vault.groups().unwrap().into_iter().map(|group| group.name).collect::<Vec<_>>();
        assert_eq!(names, ["group 1", "Group 9", "Group 10"]);
    }

    #[test]
    fn a_move_between_groups_with_the_same_position_separates_them() {
        let order = vec![(Id([1; ID_LEN]), Some("V".to_owned())), (Id([3; ID_LEN]), Some("V".to_owned())), (Id([2; ID_LEN]), Some("k".to_owned()))];
        let mut moved = order.clone();
        let third = moved.remove(2);
        moved.insert(1, third);
        let placed = placed(&moved, 1);
        assert_eq!(placed.iter().map(|(id, _)| *id).collect::<Vec<_>>(), [Id([2; ID_LEN]), Id([3; ID_LEN])]);
        assert!("V" < placed[0].1.as_str() && placed[0].1 < placed[1].1, "{placed:?}");
    }

    #[test]
    fn websites_are_stored_normalized() {
        let directory = tempfile::tempdir().unwrap();
        let mut vault = Vault::create(&directory.path().join("replica.db"), b"password", test_kdf()).unwrap();
        let id = vault.create_item(Kind::Login, &[Change::set(field::TITLE, "Git"), Change::set(field::URLS, " github.com\nGITHUB.COM\n")]).unwrap();
        assert_eq!(vault.item(id).unwrap().value(field::URLS), Some("https://github.com"));
        vault.update(id, &[Change::set(field::URLS, "  \n ")]).unwrap();
        assert_eq!(vault.item(id).unwrap().value(field::URLS), None);
    }

    #[test]
    fn ticking_a_task_saves_the_note_with_history_and_keeps_it_protected() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("replica.db");
        let mut vault = Vault::create(&path, b"password", test_kdf()).unwrap();
        let note = vault
            .create_item(Kind::Note, &[Change::set(field::TITLE, "Trip"), Change::secret(field::NOTES, "# Trip\n- [ ] Passport\n- [x] Tickets")])
            .unwrap();
        let revision = crate::item::revision(vault.item(note).unwrap());
        vault.mark_task(note, &revision, 1, true).unwrap();
        let item = vault.item(note).unwrap();
        assert_eq!(item.value(field::NOTES), Some("# Trip\n- [x] Passport\n- [x] Tickets"));
        assert!(item.fields[field::NOTES].protected, "a protected note stays protected");
        assert_eq!(item.history.len(), 1);
        assert_eq!(item.history[0].fields[field::NOTES].value, "# Trip\n- [ ] Passport\n- [x] Tickets", "the old text is in History");

        assert!(matches!(vault.mark_task(note, &revision, 2, false), Err(Error::Conflict)), "a stale view is refused");
        let revision = crate::item::revision(vault.item(note).unwrap());
        assert!(matches!(vault.mark_task(note, &revision, 0, true), Err(Error::Invalid(_))), "a heading is no task");
        vault.mark_task(note, &revision, 2, true).unwrap();
        assert_eq!(vault.item(note).unwrap().history.len(), 1, "a box already in that state changes nothing");
        assert!(matches!(vault.mark_task(note, "stale", 2, true), Err(Error::Conflict)), "even then a stale view is refused");
        vault.mark_task(note, &revision, 2, false).unwrap();
        assert_eq!(vault.item(note).unwrap().value(field::NOTES), Some("# Trip\n- [x] Passport\n- [ ] Tickets"));

        let plain = vault.create_item(Kind::Note, &[Change::set(field::TITLE, "Plain"), Change::set(field::NOTES, "- [ ] one"), Change::set(crate::item::option::MARKDOWN, "off")]).unwrap();
        let revision = crate::item::revision(vault.item(plain).unwrap());
        assert!(matches!(vault.mark_task(plain, &revision, 0, true), Err(Error::Invalid(_))), "a note shown as plain text has no boxes");
        let login = vault.create_item(Kind::Login, &[Change::set(field::TITLE, "Mail"), Change::set(field::NOTES, "- [ ] one")]).unwrap();
        let revision = crate::item::revision(vault.item(login).unwrap());
        assert!(matches!(vault.mark_task(login, &revision, 0, true), Err(Error::Invalid(_))));
    }

    #[test]
    fn billing_address_fields_are_saved_reopened_and_cleared_like_other_card_fields() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("replica.db");
        let mut vault = Vault::create(&path, b"password", test_kdf()).unwrap();
        let card = vault
            .create_item(
                Kind::Card,
                &[
                    Change::set(field::TITLE, "Visa"),
                    Change::secret(field::CARD_NUMBER, "4111111111111111"),
                    Change::set(field::BILLING_LINE1, "Unter den Linden 1"),
                    Change::set(field::BILLING_POSTAL, "10117"),
                    Change::set(field::BILLING_COUNTRY, "Germany"),
                    Change::set(field::BILLING_EMAIL, "anna@example.com"),
                ],
            )
            .unwrap();
        vault.update(card, &[Change::clear(field::BILLING_EMAIL), Change::set(field::BILLING_CITY, "Berlin")]).unwrap();
        drop(vault);
        let mut vault = Vault::unlock(&path, b"password").unwrap();
        let item = vault.item(card).unwrap();
        assert_eq!(item.value(field::BILLING_LINE1), Some("Unter den Linden 1"));
        assert_eq!(item.value(field::BILLING_CITY), Some("Berlin"));
        assert_eq!(item.value(field::BILLING_EMAIL), None);
        assert_eq!(item.history[0].fields[field::BILLING_EMAIL].value, "anna@example.com", "the cleared value is in History");
        assert!(!item.fields[field::BILLING_POSTAL].protected);
    }

    #[test]
    fn notes_detect_markdown_on_save_and_the_users_choice_wins() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("replica.db");
        let mut vault = Vault::create(&path, b"password", test_kdf()).unwrap();
        let option = crate::item::option::MARKDOWN;
        let plain = vault.create_item(Kind::Note, &[Change::set(field::TITLE, "Plain"), Change::set(field::NOTES, "Buy milk")]).unwrap();
        assert!(!vault.item(plain).unwrap().has_option(option));
        assert!(!vault.item(plain).unwrap().markdown());

        let note = vault
            .create_item(Kind::Note, &[Change::set(field::TITLE, "Plan"), Change::set(field::NOTES, "# Trip\n- tickets\n- [ ] hotel")])
            .unwrap();
        assert_eq!(vault.item(note).unwrap().option(option), Some("auto"));
        assert!(vault.item(note).unwrap().markdown());
        vault.update(note, &[Change::set(field::NOTES, "# Trip\n- tickets\n- [x] hotel")]).unwrap();
        assert!(vault.item(note).unwrap().markdown(), "a new detected on refreshes the stamp of a stale one");

        let refused = vault
            .create_item(Kind::Note, &[Change::set(field::TITLE, "Steps"), Change::set(field::NOTES, "1. one\n2. two"), Change::set(option, "off")])
            .unwrap();
        assert_eq!(vault.item(refused).unwrap().option(option), Some("off"), "a new note saved with the option off keeps it");

        vault.update(note, &[Change::set(option, "off")]).unwrap();
        assert!(!vault.item(note).unwrap().markdown());
        vault.update(note, &[Change::set(field::NOTES, "# Trip\n- tickets\n**soon**")]).unwrap();
        assert_eq!(vault.item(note).unwrap().option(option), Some("off"), "detection never overrides the user's off");
        vault.update(note, &[Change::set(option, "on")]).unwrap();
        vault.update(note, &[Change::set(field::NOTES, "plain words now")]).unwrap();
        assert!(vault.item(note).unwrap().markdown(), "an explicit on stays on for a note that no longer looks like markdown");

        vault.update(plain, &[Change::set(field::NOTES, "- now a list")]).unwrap();
        assert!(vault.item(plain).unwrap().markdown(), "editing an old plain note detects Markdown");

        let revision = crate::item::revision(vault.item(plain).unwrap());
        vault.update_loaded(plain, &revision, &[Change::set(field::NOTES, "plain again"), Change::set(option, "off")]).unwrap();
        assert_eq!(vault.item(plain).unwrap().option(option), Some("off"));

        let login = vault.create_item(Kind::Login, &[Change::set(field::TITLE, "Shop"), Change::set(field::NOTES, "- not a note")]).unwrap();
        assert!(!vault.item(login).unwrap().has_option(option), "logins have no note option");
        assert!(matches!(vault.create_item(Kind::Login, &[Change::set(option, "on")]), Err(Error::Invalid(_))), "options are rejected outside notes");
        assert!(matches!(vault.update(login, &[Change::set(option, "on")]), Err(Error::Invalid(_))), "a login never takes a note option");
        let login_revision = crate::item::revision(vault.item(login).unwrap());
        assert!(matches!(vault.update_loaded(login, &login_revision, &[Change::set(option, "on")]), Err(Error::Invalid(_))));
        assert!(!vault.item(login).unwrap().has_option(option));

        assert!(matches!(vault.create_item(Kind::Note, &[Change::set("option.markdown", "maybe")]), Err(Error::Invalid(_))));
        assert!(matches!(vault.create_item(Kind::Note, &[Change::set("option.future", "on")]), Err(Error::Invalid(_))), "the option namespace is closed");

        drop(vault);
        let mut reopened = Vault::unlock(&path, b"password").unwrap();
        assert_eq!(reopened.item(note).unwrap().option(option), Some("on"));
        assert_eq!(reopened.item(plain).unwrap().option(option), Some("off"));
    }

    #[test]
    fn detection_waits_for_the_note_text_and_restore_puts_the_option_back() {
        let directory = tempfile::tempdir().unwrap();
        let mut vault = Vault::create(&directory.path().join("replica.db"), b"password", test_kdf()).unwrap();
        let option = crate::item::option::MARKDOWN;
        let old = vault.create_item(Kind::Note, &[Change::set(field::TITLE, "Old")]).unwrap();
        vault
            .write(|batch| {
                let stamp = batch.stamp;
                let mut item = batch.entry(old)?;
                item.set(field::NOTES, Some("# Old\n- milk".into()), false, stamp);
                batch.save(item)
            })
            .unwrap();
        assert!(!vault.item(old).unwrap().markdown());
        vault.update(old, &[Change::set(field::TITLE, "Renamed")]).unwrap();
        assert!(!vault.item(old).unwrap().has_option(option), "renaming a note never turns Markdown on");
        vault.update(old, &[Change::set(field::TITLE, "Named again")]).unwrap();
        let version = vault.item(old).unwrap().history[0].stamp;
        vault.update(old, &[Change::set(field::NOTES, "plain words")]).unwrap();
        assert!(!vault.item(old).unwrap().markdown());
        vault.restore_version(old, version).unwrap();
        assert_eq!(vault.item(old).unwrap().value(field::NOTES), Some("# Old\n- milk"));
        assert!(!vault.item(old).unwrap().has_option(option), "restoring an old version never detects Markdown");

        let note = vault
            .create_item(Kind::Note, &[Change::set(field::TITLE, "Trip"), Change::set(field::NOTES, "# Plan\n- one")])
            .unwrap();
        assert_eq!(vault.item(note).unwrap().option(option), Some("auto"));
        vault.update(note, &[Change::set(field::NOTES, "plain words")]).unwrap();
        assert!(!vault.item(note).unwrap().markdown());
        vault.update(note, &[Change::set(option, "on")]).unwrap();
        let versions = vault.item(note).unwrap().history.clone();
        assert!(versions.len() >= 2);
        let markdown_version = versions.iter().rev().find(|version| version.fields.get(field::NOTES).is_some_and(|value| value.value == "# Plan\n- one")).unwrap().stamp;
        let plain_version = versions.iter().rev().find(|version| version.fields.get(field::NOTES).is_some_and(|value| value.value == "plain words")).unwrap().stamp;
        vault.restore_version(note, markdown_version).unwrap();
        assert_eq!(vault.item(note).unwrap().option(option), Some("auto"), "restore puts the option back as it was");
        assert!(vault.item(note).unwrap().markdown());
        vault.restore_version(note, plain_version).unwrap();
        assert_eq!(vault.item(note).unwrap().value(field::NOTES), Some("plain words"));
        assert_eq!(vault.item(note).unwrap().option(option), None, "restoring a version without an option clears it");
        assert!(!vault.item(note).unwrap().markdown());
    }

    #[test]
    fn an_old_client_edit_makes_detected_markdown_stale() {
        let directory = tempfile::tempdir().unwrap();
        let mut vault = Vault::create(&directory.path().join("replica.db"), b"password", test_kdf()).unwrap();
        let option = crate::item::option::MARKDOWN;
        let note = vault
            .create_item(Kind::Note, &[Change::set(field::TITLE, "Trip"), Change::set(field::NOTES, "# Trip\n- tickets")])
            .unwrap();
        assert!(vault.item(note).unwrap().markdown());
        vault
            .write(|batch| {
                let stamp = batch.stamp;
                let mut item = batch.entry(note)?;
                item.set(field::NOTES, Some("plain words from an old client".into()), false, stamp);
                batch.save(item)
            })
            .unwrap();
        let item = vault.item(note).unwrap();
        assert_eq!(item.option(option), Some("auto"), "the stored option is still there");
        assert!(!item.markdown(), "a detected option older than the note text is stale");
    }

    #[test]
    fn a_passkey_leaves_the_vault_only_with_the_master_password() {
        let directory = tempfile::tempdir().unwrap();
        let mut vault = Vault::create(&directory.path().join("replica.db"), b"password", test_kdf()).unwrap();
        let plain = vault.create_item(Kind::Login, &[Change::set(field::TITLE, "Shop")]).unwrap();
        let keyed = vault
            .create_item(
                Kind::Login,
                &[
                    Change::set(field::TITLE, "Keyed"),
                    Change::set(field::PASSKEY_RP, "shop.test"),
                    Change::set(field::PASSKEY_ID, "AAEC"),
                    Change::set(field::PASSKEY_KEY, "AQID"),
                ],
            )
            .unwrap();
        assert!(vault.export_passkey(keyed, None, b"wrong").is_err());
        assert!(matches!(vault.export_passkey(plain, None, b"password"), Err(Error::NotFound)));
        assert!(vault.export_passkey(keyed, None, b"password").unwrap().contains("\"relyingParty\": \"shop.test\""));
    }

    #[test]
    fn live_entries_are_unique_by_kind_title_and_username() {
        let directory = tempfile::tempdir().unwrap();
        let mut vault = Vault::create(&directory.path().join("replica.db"), b"password", test_kdf()).unwrap();
        let login = |title: &str, username: &str| vec![Change::set(field::TITLE, title), Change::set(field::USERNAME, username)];
        let duplicate = |result: Result<Id>| match result {
            Err(Error::Duplicate { id }) => id,
            other => panic!("expected a duplicate, got {other:?}"),
        };
        let mail = vault.create_item(Kind::Login, &login("Mail", "me@example.com")).unwrap();
        assert_eq!(duplicate(vault.create_item(Kind::Login, &login("Mail", "me@example.com"))), mail);
        assert_eq!(duplicate(vault.create_item(Kind::Login, &login("  MAIL ", "Me@Example.com "))), mail);
        let work = vault.create_item(Kind::Login, &login("Mail", "work@example.com")).unwrap();
        vault.create_item(Kind::Note, &[Change::set(field::TITLE, "Mail")]).unwrap();
        assert!(matches!(vault.create_item(Kind::Note, &[Change::set(field::TITLE, "mail")]), Err(Error::Duplicate { .. })));
        assert_eq!(vault.entries().unwrap().len(), 3, "refused entries leave nothing behind");

        assert_eq!(duplicate(vault.update(work, &[Change::set(field::USERNAME, "ME@example.com")]).map(|()| work)), mail);
        vault.update(work, &[Change::set(field::TITLE, "Work mail")]).unwrap();
        vault.update(mail, &[Change::set(field::TITLE, "mail "), Change::secret(field::PASSWORD, "new")]).unwrap();

        vault.trash_item(work).unwrap();
        let again = vault.create_item(Kind::Login, &login("Work mail", "work@example.com")).unwrap();
        vault.update(work, &[Change::set(field::NOTES, "in the trash")]).unwrap();
        assert_eq!(duplicate(vault.restore_item(work).map(|()| work)), again);
        assert!(vault.item(work).unwrap().trashed_at().is_some());

        vault.update(again, &[Change::set(field::TITLE, "Old work mail")]).unwrap();
        vault.restore_item(work).unwrap();
        let before = vault.item(again).unwrap().history.last().unwrap().stamp;
        vault.restore_version(again, before).unwrap();
        assert_eq!(vault.item(again).unwrap().value(field::TITLE), Some("Work mail"), "an older version comes back even as a duplicate");
        vault.update(again, &[Change::set(field::NOTES, "kept")]).unwrap();
        vault.update(work, &[Change::set(field::TITLE, "work mail")]).unwrap();
        let clash = duplicate(vault.update(mail, &[Change::set(field::TITLE, "Work Mail"), Change::set(field::USERNAME, "work@example.com")]).map(|()| mail));
        assert!(clash == work || clash == again);
    }

    fn foreign_record(vault: &mut Vault) -> Id {
        let device = vault.device().unwrap();
        let foreign = Id::random().unwrap();
        let plain = format!(r#"{{"id": "{foreign}", "kind": "Ticket", "created": {{"m": 1, "c": 0, "d": "{device}"}}}}"#);
        let blob = vault.keys().seal_plain(&foreign, plain.as_bytes()).unwrap();
        replica::store_version(
            &vault.db,
            &Version { id: foreign, vector: [(device, 1)].into_iter().collect(), epoch: vault.keys().epoch(), blob },
            None,
        )
        .unwrap();
        vault.invalidate();
        foreign
    }

    #[test]
    fn entries_over_the_limits_are_refused_and_a_newer_row_is_kept_untouched() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("replica.db");
        let mut vault = Vault::create(&path, b"password", test_kdf()).unwrap();
        let stamp = crate::clock::Stamp { millis: 1, counter: 0, device: Id([1; 16]) };
        let mut long = Item::new(Id::random().unwrap(), Kind::Note, stamp);
        let result = vault.create_item(Kind::Note, &[Change::set(field::TITLE, "Long"), Change::set(field::NOTES, "x".repeat(crate::protocol::MAX_FIELD + 1))]);
        assert!(matches!(result, Err(Error::Invalid(message)) if message == "fields are limited to 64 KB"));
        assert!(vault.entries().unwrap().is_empty(), "a refused edit leaves nothing behind");
        let mut crowded = vec![Change::set(field::TITLE, "Crowded")];
        for index in 0..20 {
            crowded.push(Change::set(&format!("custom.f{index}"), "x".repeat(crate::protocol::MAX_FIELD - 512)));
        }
        assert!(matches!(vault.create_item(Kind::Note, &crowded), Err(Error::Invalid(message)) if message == "entries are limited to 1 MiB"));
        assert!(matches!(vault.attach(Id([1; 16]), "file", &vec![0; crate::protocol::MAX_ATTACHMENT + 1]), Err(Error::Invalid(message)) if message.contains("MiB")));
        assert!(vault.create_item(Kind::Note, &[Change::set(field::TITLE, "Fine")]).is_ok());
        long.set(field::TITLE, Some("Future".into()), false, stamp);
        long.format = crate::format::NEWEST_ITEM + 1;
        let device = vault.device().unwrap();
        let blob = vault.keys().seal_item(&long).unwrap();
        replica::store_version(
            &vault.db,
            &Version { id: long.id, vector: [(device, 999)].into_iter().collect(), epoch: vault.keys().epoch(), blob: blob.clone() },
            None,
        )
        .unwrap();
        vault.invalidate();
        assert!(vault.newer_format().unwrap());
        assert_eq!(vault.entries().unwrap().len(), 1, "the entry with a newer row is not misread");
        assert!(matches!(vault.item(long.id), Err(Error::NotFound)));
        assert!(!vault.needs_recovery().unwrap(), "a newer row is not foreign data");
        let rows = replica::siblings(&vault.db, long.id).unwrap();
        assert!(rows.iter().any(|row| row.blob == blob), "the newer row stays byte for byte");
    }

    #[test]
    fn a_newer_inbox_row_is_not_misread_or_tombstoned() {
        let directory = tempfile::tempdir().unwrap();
        let mut vault = Vault::create(&directory.path().join("replica.db"), b"password", test_kdf()).unwrap();
        let device = vault.device().unwrap();
        let record = Id::random().unwrap();
        let blob = serde_json::to_vec(&serde_json::json!({ "tessera": "inbox", "format": 2, "id": record.to_string() })).unwrap();
        replica::store_version(
            &vault.db,
            &Version { id: record, vector: [(device, 1)].into_iter().collect(), epoch: vault.keys().epoch(), blob: blob.clone() },
            None,
        )
        .unwrap();
        vault.invalidate();
        assert!(vault.newer_format().unwrap());
        assert!(vault.apply_inbox(1, "phone").unwrap().is_empty());
        let rows = replica::siblings(&vault.db, record).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].blob, blob, "the newer inbox row stays untouched");
    }

    #[test]
    fn a_record_of_an_unknown_kind_stays_invisible_and_needs_no_recovery() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("replica.db");
        let mut vault = Vault::create(&path, b"password", test_kdf()).unwrap();
        vault.create_item(Kind::Login, &[Change::set(field::TITLE, "Mail")]).unwrap();
        let foreign = foreign_record(&mut vault);
        vault.remember_app("com.slack", "Slack", None).unwrap();

        vault.refresh().unwrap();
        assert_eq!(vault.entries().unwrap().len(), 1, "the unknown record stays out of the entry list");
        assert!(matches!(vault.item(foreign), Err(Error::NotFound)));
        assert_eq!(vault.app("com.slack").unwrap().unwrap().name, "Slack", "an app row is a separate record, not an entry");
        assert!(!vault.needs_recovery().unwrap(), "an unknown Kind alone does not open the recovery path");
        let envelope = inbox::seal(
            &vault.members().unwrap().inbox.unwrap(),
            vault.header().unwrap().vault,
            Id([8; 16]),
            &inbox::LockedLogin {
                title: "Shop".into(),
                username: None,
                password: "secret".into(),
                domain: Some("shop.example".into()),
                package: None,
                origin: None,
                created: 1,
                device: Id::default(),
                update: None,
                group: None,
                as_new: false,
                via_app: false,
            },
            vec![0; 32],
            |_| Ok(vec![1]),
        )
        .unwrap();
        replica::store_version(
            &vault.db,
            &Version { id: Id([8; 16]), vector: [(Id([2; 16]), 1)].into_iter().collect(), epoch: 1, blob: envelope },
            None,
        )
        .unwrap();
        vault.invalidate();
        vault.refresh().unwrap();
        assert_eq!(vault.entries().unwrap().len(), 1, "an old client keeps the inbox row out of the entry list");
        assert!(!vault.needs_recovery().unwrap());
        let replica = crate::sync::Replica::open(&path).unwrap();
        let count = replica.version_count().unwrap();
        assert!(count >= 69, "the rows are kept next to the inbox key, the app row and the opaque chaff, got {count}");
        assert_eq!(replica.serve_pull("peer", 0).unwrap().versions.len(), count, "and they are offered to other devices like any version");
    }

    #[test]
    fn an_unknown_kind_does_not_block_the_recovery_of_a_lost_password() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("replica.db");
        let mut vault = Vault::create(&path, b"password", test_kdf()).unwrap();
        vault.create_item(Kind::Login, &[Change::set(field::TITLE, "Mail")]).unwrap();
        let foreign = foreign_record(&mut vault);
        let base = vault.header().unwrap();
        let keys = vault.keys().clone();
        let (left, left_keys) = base.rekey(&keys, b"left", test_kdf()).unwrap();
        let (right, right_keys) = base.rekey(&keys, b"right", test_kdf()).unwrap();
        let left_wins = left.supersedes(&right);
        let loser_password: &[u8] = if left_wins { b"right" } else { b"left" };
        let (winner, loser, winner_keys) = if left_wins { (left, right, left_keys) } else { (right, left, right_keys) };
        replica::adopt_header(&vault.db, &loser).unwrap();
        replica::adopt_header(&vault.db, &winner).unwrap();
        let mut vault = Vault::with_keys(&path, winner_keys).unwrap();

        assert_eq!(vault.entries().unwrap().len(), 1);
        assert!(matches!(vault.item(foreign), Err(Error::NotFound)));
        assert!(vault.needs_recovery().unwrap(), "the lost password opens the recovery path");
        assert_eq!(vault.recover(loser_password).unwrap(), 0, "the unknown record recovers nothing and blocks nothing");
        assert!(!vault.needs_recovery().unwrap());
        assert_eq!(vault.entries().unwrap().len(), 1, "the login is still there");
    }

    #[test]
    fn the_monthly_cleaning_spares_an_entry_restored_while_it_waits() {
        let directory = tempfile::tempdir().unwrap();
        let mut vault = Vault::create(&directory.path().join("replica.db"), b"password", test_kdf()).unwrap();
        let id = login(&mut vault, "Restored", "secret");
        vault.trash_item(id).unwrap();
        vault.refresh().unwrap();
        let mut other = vault.fork().unwrap();
        let (ready, waiting) = std::sync::mpsc::channel();
        let restoring = std::thread::spawn(move || {
            other
                .write(|batch| {
                    let mut item = batch.load(id)?;
                    item.set(field::TRASHED, None, false, batch.stamp);
                    batch.save(item)?;
                    ready.send(()).unwrap();
                    std::thread::sleep(std::time::Duration::from_secs(2));
                    Ok(())
                })
                .unwrap();
        });
        waiting.recv().unwrap();
        assert_eq!(vault.purge_expired(now_millis() + 2 * TRASH_MILLIS).unwrap(), 0);
        restoring.join().unwrap();
        vault.invalidate();
        assert_eq!(vault.entries().unwrap().iter().map(|item| item.id).collect::<Vec<_>>(), [id]);
    }

    #[test]
    fn a_login_of_another_port_is_never_updated() {
        let directory = tempfile::tempdir().unwrap();
        let mut vault = Vault::create(&directory.path().join("replica.db"), b"password", test_kdf()).unwrap();
        let fields = [Change::set(field::TITLE, "Router"), Change::set(field::USERNAME, "admin"), Change::secret(field::PASSWORD, "router-secret"), Change::set(field::URLS, "http://192.168.1.5:9090")];
        let router = vault.create_item(Kind::Login, &fields).unwrap();
        let request = SaveRequest {
            target: save::Target { domain: Some("192.168.1.5".into()), origin: Some("http://192.168.1.5:8080".into()), ..save::Target::default() },
            title: "192.168.1.5".into(),
            username: Some("admin".into()),
            password: Zeroizing::new("camera-secret".into()),
            current: None,
            signup: false,
            changing: false,
            picked: None,
            as_new: false,
            group: None,
            update: None,
            id: None,
        };
        let outcome = vault.save_login(&request).unwrap();
        assert!(outcome.created(), "{outcome:?}");
        assert_eq!(vault.item(router).unwrap().value(field::PASSWORD), Some("router-secret"));
        assert!(!vault.save_login(&request).unwrap().created(), "the same page finds its own login again");
        for port in ["", ":8081", ":8082"] {
            let mut next = request.clone();
            next.target.origin = Some(format!("http://192.168.1.5{port}"));
            assert!(vault.save_login(&next).unwrap().created(), "every service of one computer gets its own login: {port}");
        }
        assert_eq!(vault.entries().unwrap().len(), 5);
        assert_eq!(vault.item(router).unwrap().value(field::PASSWORD), Some("router-secret"));
    }

    #[test]
    fn the_lost_password_is_kept_while_an_entry_still_waits_for_it() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("replica.db");
        let mut vault = Vault::create(&path, b"password", test_kdf()).unwrap();
        let id = login(&mut vault, "Mail", "first");
        let item = vault.item(id).unwrap().clone();
        let device = vault.device().unwrap();
        let base = vault.header().unwrap();
        let keys = vault.keys().clone();
        let (left, left_keys) = base.rekey(&keys, b"left", test_kdf()).unwrap();
        let (right, right_keys) = base.rekey(&keys, b"right", test_kdf()).unwrap();
        let left_wins = left.supersedes(&right);
        let loser_password: &[u8] = if left_wins { b"right" } else { b"left" };
        let (winner, loser, winner_keys, loser_keys) = if left_wins { (left, right, left_keys, right_keys) } else { (right, left, right_keys, left_keys) };
        replica::adopt_header(&vault.db, &loser).unwrap();
        replica::adopt_header(&vault.db, &winner).unwrap();
        let mine = replica::siblings(&vault.db, id).unwrap()[0].vector.get(device);
        let stamp = Stamp { millis: now_millis() + 1000, counter: 0, device: Id([5; ID_LEN]) };
        let mut lost = item.clone();
        lost.set(field::PASSWORD, Some("typed under the lost password".into()), true, stamp);
        let mut future = item.clone();
        future.format = crate::format::NEWEST_ITEM + 1;
        for (blob, author) in [(loser_keys.seal_item(&lost).unwrap(), 5u8), (winner_keys.seal_item(&future).unwrap(), 6)] {
            let vector = [(device, mine), (Id([author; ID_LEN]), 1)].into_iter().collect();
            replica::store_version(&vault.db, &Version { id, vector, epoch: winner.epoch, blob }, None).unwrap();
        }
        let mut vault = Vault::with_keys(&path, winner_keys).unwrap();
        assert!(vault.needs_recovery().unwrap());
        assert_eq!(vault.recover(loser_password).unwrap(), 0, "an entry with a newer version waits for the update");
        assert!(vault.needs_recovery().unwrap(), "what is still sealed keeps the way to open it");

        let newer = replica::siblings(&vault.db, id).unwrap().into_iter().find(|row| row.vector.get(Id([6; ID_LEN])) > 0).unwrap();
        vault.db.execute("DELETE FROM versions WHERE id = ?1 AND hash = ?2", rusqlite::params![id, newer.hash]).unwrap();
        vault.invalidate();
        assert_eq!(vault.recover(loser_password).unwrap(), 1);
        assert_eq!(vault.item(id).unwrap().value(field::PASSWORD), Some("typed under the lost password"));
        assert!(!vault.needs_recovery().unwrap());
    }

    #[test]
    fn a_loaded_save_changes_only_the_fields_it_sends() {
        let directory = tempfile::tempdir().unwrap();
        let mut vault = Vault::create(&directory.path().join("replica.db"), b"password", test_kdf()).unwrap();
        let id = vault
            .create_item(
                Kind::Login,
                &[
                    Change::set(field::TITLE, "Mail"),
                    Change::set(field::USERNAME, "me@example.com"),
                    Change::secret(field::PASSWORD, "secret"),
                    Change::secret(field::TOTP, "otpauth://totp/Mail?secret=JBSWY3DPEHPK3PXP"),
                    Change::set(field::NOTES, "note"),
                    Change::set("custom.Code", "1234"),
                ],
            )
            .unwrap();
        let revision = crate::item::revision(vault.item(id).unwrap());
        vault.update_loaded(id, &revision, &[Change::secret(field::PASSWORD, "changed")]).unwrap();
        let item = vault.item(id).unwrap();
        assert_eq!(item.value(field::PASSWORD), Some("changed"));
        assert_eq!(item.value(field::USERNAME), Some("me@example.com"));
        assert!(item.value(field::TOTP).is_some_and(|uri| uri.starts_with("otpauth://totp/Mail?secret=JBSWY3DPEHPK3PXP")));
        assert_eq!(item.value(field::NOTES), Some("note"));
        assert_eq!(item.value("custom.Code"), Some("1234"));
    }

    #[test]
    fn a_loaded_save_with_an_old_revision_is_refused_and_changes_nothing() {
        let directory = tempfile::tempdir().unwrap();
        let mut vault = Vault::create(&directory.path().join("replica.db"), b"password", test_kdf()).unwrap();
        let id = vault
            .create_item(Kind::Login, &[Change::set(field::TITLE, "Mail"), Change::secret(field::PASSWORD, "secret")])
            .unwrap();
        let revision = crate::item::revision(vault.item(id).unwrap());
        vault.update(id, &[Change::set(field::NOTES, "changed elsewhere")]).unwrap();
        let conflict = vault.update_loaded(id, &revision, &[Change::secret(field::PASSWORD, "mine")]).unwrap_err();
        assert!(matches!(conflict, Error::Conflict));
        let item = vault.item(id).unwrap();
        assert_eq!(item.value(field::PASSWORD), Some("secret"));
        assert_eq!(item.value(field::NOTES), Some("changed elsewhere"));
        let fresh = crate::item::revision(item);
        assert!(matches!(vault.update_loaded(id, "", &[Change::clear(field::NOTES)]), Err(Error::Invalid(_))));
        vault.update_loaded(id, &fresh, &[Change::clear(field::NOTES)]).unwrap();
        assert_eq!(vault.item(id).unwrap().value(field::NOTES), None);
        assert_eq!(vault.item(id).unwrap().value(field::PASSWORD), Some("secret"));
    }

    #[test]
    fn replacing_on_import_keeps_fields_the_import_does_not_have() {
        let directory = tempfile::tempdir().unwrap();
        let mut vault = Vault::create(&directory.path().join("replica.db"), b"password", test_kdf()).unwrap();
        let id = vault
            .create_item(
                Kind::Login,
                &[
                    Change::set(field::TITLE, "Shop"),
                    Change::set(field::USERNAME, "old"),
                    Change::secret(field::PASSWORD, "old-secret"),
                    Change::secret(field::TOTP, "otpauth://totp/Shop?secret=JBSWY3DPEHPK3PXP"),
                    Change::set(field::NOTES, "my note"),
                    Change::set("custom.Code", "1234"),
                ],
            )
            .unwrap();
        let mut fields = BTreeMap::new();
        fields.insert(field::TITLE.to_owned(), ("Shop".to_owned(), false));
        fields.insert(field::USERNAME.to_owned(), ("new".to_owned(), false));
        fields.insert(field::PASSWORD.to_owned(), ("new-secret".to_owned(), true));
        vault
            .write(|batch| {
                let mut restores = Vec::new();
                replace_entry(batch, id, &fields, &BTreeMap::new(), &mut restores)?;
                assert_eq!(restores.len(), 1);
                Ok(())
            })
            .unwrap();
        let item = vault.item(id).unwrap();
        assert_eq!(item.value(field::USERNAME), Some("new"));
        assert_eq!(item.value(field::PASSWORD), Some("new-secret"));
        assert!(item.value(field::TOTP).is_some_and(|uri| uri.starts_with("otpauth://totp/Shop?secret=JBSWY3DPEHPK3PXP")));
        assert_eq!(item.value(field::NOTES), Some("my note"));
        assert_eq!(item.value("custom.Code"), Some("1234"));
    }

    #[test]
    fn a_save_sheet_update_keeps_the_other_fields_of_the_login() {
        let directory = tempfile::tempdir().unwrap();
        let mut vault = Vault::create(&directory.path().join("replica.db"), b"password", test_kdf()).unwrap();
        let id = vault
            .create_item(
                Kind::Login,
                &[
                    Change::set(field::TITLE, "Shop"),
                    Change::set(field::USERNAME, "me"),
                    Change::secret(field::PASSWORD, "old"),
                    Change::secret(field::TOTP, "otpauth://totp/Shop?secret=JBSWY3DPEHPK3PXP"),
                    Change::set(field::NOTES, "keep me"),
                ],
            )
            .unwrap();
        let request = SaveRequest {
            target: crate::save::Target { domain: Some("shop.example".into()), ..Default::default() },
            title: "Shop".into(),
            username: Some("me".into()),
            password: Zeroizing::new("new".into()),
            current: None,
            signup: false,
            changing: false,
            picked: None,
            as_new: false,
            group: None,
            update: Some(id),
            id: None,
        };
        vault.save_login(&request).unwrap();
        let item = vault.item(id).unwrap();
        assert_eq!(item.value(field::PASSWORD), Some("new"));
        assert_eq!(item.value(field::USERNAME), Some("me"));
        assert!(item.value(field::TOTP).is_some_and(|uri| uri.starts_with("otpauth://totp/Shop?secret=JBSWY3DPEHPK3PXP")));
        assert_eq!(item.value(field::NOTES), Some("keep me"));
    }

    #[test]
    fn saving_an_entry_without_a_change_keeps_no_version() {
        let directory = tempfile::tempdir().unwrap();
        let mut vault = Vault::create(&directory.path().join("replica.db"), b"password", test_kdf()).unwrap();
        let id = vault.create_item(Kind::Login, &[Change::set(field::TITLE, "GitHub"), Change::secret(field::PASSWORD, "same")]).unwrap();
        vault.update(id, &[Change::secret(field::PASSWORD, "same")]).unwrap();
        vault.update(id, &[Change::set(field::TITLE, "GitHub")]).unwrap();
        assert!(vault.item(id).unwrap().history.is_empty(), "saving the same values is not a version");
        vault.update(id, &[Change::secret(field::PASSWORD, "other")]).unwrap();
        assert_eq!(vault.item(id).unwrap().history.len(), 1);
    }

    #[test]
    fn a_forgot_password_update_keeps_the_other_fields_and_history() {
        let directory = tempfile::tempdir().unwrap();
        let mut vault = Vault::create(&directory.path().join("replica.db"), b"password", test_kdf()).unwrap();
        let id = vault
            .create_item(
                Kind::Login,
                &[
                    Change::set(field::TITLE, "Tumblr"),
                    Change::set(field::USERNAME, "me@example.com"),
                    Change::secret(field::PASSWORD, "old-secret"),
                    Change::secret(field::TOTP, "otpauth://totp/Tumblr?secret=JBSWY3DPEHPK3PXP"),
                    Change::set(field::NOTES, "my note"),
                    Change::set("custom.Code", "1234"),
                    Change::set(field::URLS, "https://www.tumblr.com"),
                ],
            )
            .unwrap();
        let request = SaveRequest {
            target: crate::save::Target { domain: Some("www.tumblr.com".into()), ..Default::default() },
            title: "Tumblr".into(),
            username: Some("me@example.com".into()),
            password: Zeroizing::new("new-secret".into()),
            current: None,
            signup: true,
            changing: false,
            picked: None,
            as_new: false,
            group: None,
            update: None,
            id: None,
        };
        let outcome = vault.save_login(&request).unwrap();
        assert!(matches!(outcome, SaveOutcome::UpdatedPassword { .. }), "{outcome:?}");
        let item = vault.item(id).unwrap();
        assert_eq!(item.value(field::PASSWORD), Some("new-secret"));
        assert_eq!(item.value(field::USERNAME), Some("me@example.com"));
        assert!(item.value(field::TOTP).is_some_and(|uri| uri.starts_with("otpauth://totp/Tumblr?secret=JBSWY3DPEHPK3PXP")));
        assert_eq!(item.value(field::NOTES), Some("my note"));
        assert_eq!(item.value("custom.Code"), Some("1234"));
        assert!(
            item.history.iter().any(|version| version.fields.get(field::PASSWORD).is_some_and(|value| value.value == "old-secret")),
            "the old password stays in the history",
        );
        assert_eq!(vault.entries().unwrap().len(), 1);
    }

    #[test]
    fn a_save_sheet_update_adds_a_missing_username_and_keeps_the_other_fields() {
        let directory = tempfile::tempdir().unwrap();
        let mut vault = Vault::create(&directory.path().join("replica.db"), b"password", test_kdf()).unwrap();
        let id = vault
            .create_item(
                Kind::Login,
                &[
                    Change::set(field::TITLE, "Shop"),
                    Change::secret(field::PASSWORD, "old"),
                    Change::secret(field::TOTP, "otpauth://totp/Shop?secret=JBSWY3DPEHPK3PXP"),
                    Change::set(field::NOTES, "keep me"),
                    Change::set("custom.Code", "1234"),
                ],
            )
            .unwrap();
        let request = SaveRequest {
            target: crate::save::Target { domain: Some("shop.example".into()), ..Default::default() },
            title: "Shop".into(),
            username: Some("new@example.com".into()),
            password: Zeroizing::new("old".into()),
            current: None,
            signup: false,
            changing: false,
            picked: None,
            as_new: false,
            group: None,
            update: Some(id),
            id: None,
        };
        let outcome = vault.save_login(&request).unwrap();
        assert!(matches!(outcome, SaveOutcome::AddedLogin { .. }), "{outcome:?}");
        let item = vault.item(id).unwrap();
        assert_eq!(item.value(field::USERNAME), Some("new@example.com"));
        assert_eq!(item.value(field::PASSWORD), Some("old"));
        assert!(item.value(field::TOTP).is_some());
        assert_eq!(item.value(field::NOTES), Some("keep me"));
        assert_eq!(item.value("custom.Code"), Some("1234"));
        assert!(item.history.iter().any(|version| !version.fields.contains_key(field::USERNAME) && version.fields.get(field::PASSWORD).is_some_and(|value| value.value == "old")));
    }

    #[test]
    fn a_password_only_reset_updates_the_only_login_and_never_creates_without_a_username() {
        let directory = tempfile::tempdir().unwrap();
        let mut vault = Vault::create(&directory.path().join("replica.db"), b"password", test_kdf()).unwrap();
        let request = |password: &str, update: Option<Id>| SaveRequest {
            target: crate::save::Target { domain: Some("id.atlassian.com".into()), ..Default::default() },
            title: "Atlassian".into(),
            username: None,
            password: Zeroizing::new(password.into()),
            current: None,
            signup: false,
            changing: false,
            picked: None,
            as_new: false,
            group: None,
            update,
            id: None,
        };
        assert!(vault.save_login(&request("new-secret", None)).is_err());
        assert!(vault.entries().unwrap().is_empty(), "a login without a username is never created");

        let first = vault
            .create_item(
                Kind::Login,
                &[
                    Change::set(field::TITLE, "Atlassian"),
                    Change::set(field::USERNAME, "me@example.com"),
                    Change::secret(field::PASSWORD, "old-secret"),
                    Change::set(field::URLS, "https://id.atlassian.com"),
                ],
            )
            .unwrap();
        let outcome = vault.save_login(&request("only-secret", None)).unwrap();
        assert!(matches!(outcome, SaveOutcome::UpdatedPassword { id, .. } if id == first), "{outcome:?}");
        let item = vault.item(first).unwrap();
        assert_eq!(item.value(field::PASSWORD), Some("only-secret"));
        assert_eq!(item.value(field::USERNAME), Some("me@example.com"));
        assert!(item.history.iter().any(|version| version.fields.get(field::PASSWORD).is_some_and(|value| value.value == "old-secret")));
        assert_eq!(vault.entries().unwrap().len(), 1);

        let second = vault
            .create_item(
                Kind::Login,
                &[
                    Change::set(field::TITLE, "Atlassian work"),
                    Change::set(field::USERNAME, "work@example.com"),
                    Change::secret(field::PASSWORD, "work-secret"),
                    Change::set(field::URLS, "https://id.atlassian.com"),
                ],
            )
            .unwrap();
        let matched = vault.match_save(&request("later-secret", None)).unwrap();
        assert_eq!(matched.entry, None);
        assert!(matched.choice);
        assert_eq!(matched.related, 2);
        assert!(vault.save_login(&request("later-secret", None)).is_err());
        assert_eq!(vault.entries().unwrap().len(), 2);
        let outcome = vault.save_login(&request("later-secret", Some(second))).unwrap();
        assert!(matches!(outcome, SaveOutcome::UpdatedPassword { id, .. } if id == second), "{outcome:?}");
        assert_eq!(vault.item(second).unwrap().value(field::PASSWORD), Some("later-secret"));
        assert_eq!(vault.item(first).unwrap().value(field::PASSWORD), Some("only-secret"));
        assert_eq!(vault.entries().unwrap().len(), 2);
    }

    fn login(vault: &mut Vault, title: &str, password: &str) -> Id {
        vault
            .create_item(
                Kind::Login,
                &[
                    Change::set(field::TITLE, title),
                    Change::set(field::USERNAME, format!("{title}@example.com")),
                    Change::secret(field::PASSWORD, password),
                    Change::set(field::NOTES, "keep the note"),
                    Change::set(field::URLS, "https://example.com"),
                ],
            )
            .unwrap()
    }

    #[test]
    fn deleting_a_group_moves_its_entries_to_the_chosen_group_in_one_change() {
        let directory = tempfile::tempdir().unwrap();
        let mut vault = Vault::create(&directory.path().join("replica.db"), b"password", test_kdf()).unwrap();
        let work = vault.create_group("Work").unwrap();
        let home = vault.create_group("Home").unwrap();
        let first = login(&mut vault, "First", "secret-first");
        let second = login(&mut vault, "Second", "secret-second");
        let outside = login(&mut vault, "Outside", "secret-outside");
        vault.move_many(&[first, second], Some(work)).unwrap();
        let trashed = login(&mut vault, "Trashed", "secret-trashed");
        vault.move_to(trashed, Some(work)).unwrap();
        vault.trash_item(trashed).unwrap();
        let before_first = vault.item(first).unwrap().clone();
        let before_second = vault.item(second).unwrap().clone();
        let moved = vault.delete_group(work, GroupTarget::Group(Some(home))).unwrap();
        assert_eq!(moved, 2, "only live entries are counted");
        assert!(vault.groups().unwrap().iter().all(|group| group.id != work), "the group is gone");
        assert_eq!(vault.item(first).unwrap().group(), Some(home));
        assert_eq!(vault.item(second).unwrap().group(), Some(home));
        assert_eq!(vault.item(outside).unwrap().group(), None);
        assert_eq!(vault.item(trashed).unwrap().group(), Some(home), "trashed entries follow too");
        assert!(vault.item(trashed).unwrap().trashed_at().is_some());
        let after_first = vault.item(first).unwrap().clone();
        let after_second = vault.item(second).unwrap().clone();
        assert_eq!(after_first.content(), before_first.content(), "only the group field changes");
        assert_eq!(after_second.content(), before_second.content());
        assert_eq!(after_first.history, before_first.history);
        assert_eq!(after_second.history, before_second.history);
        assert_eq!(after_first.fields[field::GROUP].stamp, after_second.fields[field::GROUP].stamp, "the whole move shares one stamp");
        assert!(matches!(vault.delete_group(home, GroupTarget::Group(Some(home))), Err(Error::Invalid(_))));
        assert!(matches!(vault.delete_group(work, GroupTarget::Group(None)), Err(Error::NotFound)));
        assert_eq!(vault.item(first).unwrap().group(), Some(home), "a refused deletion changes nothing");
        assert!(matches!(vault.delete_group(home, GroupTarget::Group(Some(Id([9; ID_LEN])))), Err(Error::NotFound)));
        assert!(vault.groups().unwrap().iter().any(|group| group.id == home));
    }

    #[test]
    fn deleting_a_group_to_the_trash_keeps_its_entries_restorable_and_the_undo_recreates_the_group() {
        let directory = tempfile::tempdir().unwrap();
        let mut vault = Vault::create(&directory.path().join("replica.db"), b"password", test_kdf()).unwrap();
        let work = vault.create_group("Work").unwrap();
        let first = login(&mut vault, "First", "secret-first");
        let second = login(&mut vault, "Second", "secret-second");
        vault.move_many(&[first, second], Some(work)).unwrap();
        let moved = vault.delete_group(work, GroupTarget::Trash).unwrap();
        assert_eq!(moved, 2);
        assert!(vault.groups().unwrap().is_empty());
        assert!(vault.entries().unwrap().is_empty());
        let trashed = vault.trashed().unwrap();
        assert_eq!(trashed.len(), 2);
        assert!(trashed.iter().all(|item| item.group().is_none()));
        let trashed_at = vault.item(first).unwrap().trashed_at().unwrap();
        assert_eq!(Some(trashed_at), vault.item(second).unwrap().trashed_at());
        assert_eq!(vault.purge_expired(trashed_at + TRASH_MILLIS - 1).unwrap(), 0, "still restorable before 30 days");
        assert_eq!(vault.purge_expired(trashed_at + TRASH_MILLIS).unwrap(), 2, "gone after 30 days");

        let later = login(&mut vault, "Later", "secret-later");
        let other = vault.create_group("Later group").unwrap();
        vault.move_many(&[later], Some(other)).unwrap();
        let restored_id = vault.restore_group("Restored", &[later]).unwrap();
        let groups = vault.groups().unwrap();
        assert!(groups.iter().any(|group| group.id == restored_id && group.name == "Restored" && group.count == 1));
        assert_eq!(vault.item(later).unwrap().group(), Some(restored_id));
        assert_eq!(vault.entries().unwrap().len(), 1);

        let later_trashed = vault.trash_many(&[later]).unwrap();
        assert_eq!(later_trashed, 1);
        let after = vault.restore_group("Restored trash", &[later]).unwrap();
        assert_eq!(vault.item(later).unwrap().group(), Some(after), "undo restores from the trash as well");
        assert!(vault.item(later).unwrap().trashed_at().is_none());
        assert_eq!(vault.groups().unwrap().into_iter().find(|group| group.id == after).unwrap().count, 1);
    }

    #[test]
    fn emptying_the_trash_spares_an_entry_restored_since_the_list_was_read() {
        let directory = tempfile::tempdir().unwrap();
        let mut vault = Vault::create(&directory.path().join("replica.db"), b"password", test_kdf()).unwrap();
        let ids = ["Old", "Restored", "Gone"].map(|title| login(&mut vault, title, "secret"));
        let [old, restored, gone] = ids;
        assert_eq!(vault.trash_many(&ids).unwrap(), 3);
        vault.restore_item(restored).unwrap();
        vault.purge_item(gone).unwrap();
        assert_eq!(vault.purge_many(&[old, old, restored, gone]).unwrap(), 1);
        assert_eq!(vault.entries().unwrap().iter().map(|item| item.id).collect::<Vec<_>>(), [restored]);
        assert!(vault.trashed().unwrap().is_empty());
        assert_eq!(vault.purge_many(&ids).unwrap(), 0);
    }

    #[test]
    fn moving_trashing_and_restoring_many_entries_changes_one_field_per_entry_in_one_change() {
        let directory = tempfile::tempdir().unwrap();
        let mut vault = Vault::create(&directory.path().join("replica.db"), b"password", test_kdf()).unwrap();
        let work = vault.create_group("Work").unwrap();
        let first = login(&mut vault, "First", "secret-first");
        let second = login(&mut vault, "Second", "secret-second");
        let third = login(&mut vault, "Third", "secret-third");
        vault.update(first, &[Change::secret(field::PASSWORD, "secret-first-new")]).unwrap();
        let before: Vec<_> = [first, second, third].iter().map(|id| vault.item(*id).unwrap().clone()).collect();
        let moved = vault.move_many(&[first, second, third], Some(work)).unwrap();
        assert_eq!(moved, 3);
        for (id, old) in [first, second, third].iter().zip(&before) {
            let item = vault.item(*id).unwrap();
            assert_eq!(item.group(), Some(work));
            assert_eq!(item.content(), old.content(), "only the group field changes");
            assert_eq!(item.history, old.history);
        }
        let stamps: Vec<_> = [first, second, third].iter().map(|id| vault.item(*id).unwrap().fields[field::GROUP].stamp).collect();
        assert!(stamps.iter().all(|stamp| *stamp == stamps[0]), "one stamp for the whole batch");
        assert_eq!(vault.move_many(&[first, second], Some(work)).unwrap(), 0, "entries already in the group are not rewritten");

        let trashed = vault.trash_many(&[first, second]).unwrap();
        assert_eq!(trashed, 2);
        assert_eq!(vault.entries().unwrap().len(), 1);
        let trashed_at = vault.item(first).unwrap().trashed_at().unwrap();
        assert_eq!(Some(trashed_at), vault.item(second).unwrap().trashed_at());
        assert_eq!(vault.item(first).unwrap().group(), Some(work), "trashing keeps the group");
        assert_eq!(vault.trash_many(&[first]).unwrap(), 0, "an entry already in the trash is not trashed twice");

        let restored = vault.restore_many(&[first, second]).unwrap();
        assert_eq!(restored, 2);
        assert_eq!(vault.entries().unwrap().len(), 3);
        assert_eq!(vault.item(first).unwrap().group(), Some(work));
        assert_eq!(vault.item(second).unwrap().value(field::PASSWORD), Some("secret-second"));

        let other = vault.create_group("Other").unwrap();
        let back = vault.move_each(&[(first, None), (second, Some(other))]).unwrap();
        assert_eq!(back, 2);
        assert_eq!(vault.item(first).unwrap().group(), None);
        assert_eq!(vault.item(second).unwrap().group(), Some(other));
        assert!(matches!(vault.move_many(&[first, third], Some(Id([9; ID_LEN]))), Err(Error::NotFound)));
        assert_eq!(vault.item(first).unwrap().group(), None, "a refused batch leaves every entry as it was");
        assert_eq!(vault.item(third).unwrap().group(), Some(work));

        vault.trash_many(&[third]).unwrap();
        let _ = vault.delete_group(work, GroupTarget::Group(None)).unwrap();
        login(&mut vault, "Third", "secret-duplicate");
        assert!(matches!(vault.restore_many(&[third]), Err(Error::Duplicate { .. })));
        assert_eq!(vault.trashed().unwrap().len(), 1, "the refused restore leaves the entry in the trash");
    }

    #[test]
    fn import_row_details_shows_the_file_fields_the_existing_side_and_its_history() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("replica.db");
        let mut vault = Vault::create(&path, b"password", test_kdf()).unwrap();
        let existing = vault
            .create_item(
                Kind::Login,
                &[
                    Change::set(field::TITLE, "Mail"),
                    Change::set(field::USERNAME, "me@example.com"),
                    Change::secret(field::PASSWORD, "old-secret"),
                    Change::set(field::NOTES, "Old note"),
                    Change::set(field::URLS, "https://old.example.com"),
                ],
            )
            .unwrap();
        vault.update(existing, &[Change::secret(field::PASSWORD, "older-secret")]).unwrap();
        let xml = r#"<?xml version="1.0" encoding="utf-8"?>
            <KeePassFile><Root><Group><Name>Root</Name>
            <Entry><UUID>AAECAwQFBgcICQoLDA0ODw==</UUID>
              <String><Key>Title</Key><Value>Mail</Value></String>
              <String><Key>UserName</Key><Value>me@example.com</Value></String>
              <String><Key>Password</Key><Protected>True</Protected><Value>new-secret</Value></String>
              <String><Key>URL</Key><Value>https://old.example.com</Value></String>
              <String><Key>Notes</Key><Value>Imported note</Value></String>
              <String><Key>TimeOtp-Secret-Base32</Key><Value>JBSWY3DPEHPK3PXP</Value></String>
            </Entry>
            <Entry><UUID>AQEBAQEBAQEBAQEBAQEBAQ==</UUID>
              <String><Key>Title</Key><Value>Fresh</Value></String>
              <String><Key>UserName</Key><Value>fresh@example.com</Value></String>
              <String><Key>Password</Key><Protected>True</Protected><Value>fresh-secret</Value></String>
            </Entry>
            </Group></Root></KeePassFile>"#;
        let parsed = crate::import::read(Format::KeePassXml, xml.as_bytes(), None).unwrap();
        let conflict = vault.import_row_details(&parsed, "uuid:AAECAwQFBgcICQoLDA0ODw==").unwrap();
        assert_eq!(conflict.kind, Kind::Login);
        assert_eq!(conflict.title, "Mail");
        assert!(matches!(conflict.status, RowStatus::Conflict { existing_id, .. } if existing_id == existing));
        let names: Vec<&str> = conflict.fields.iter().map(|field| field.name.as_str()).collect();
        assert_eq!(names.first(), Some(&field::TITLE));
        assert_eq!(conflict.fields.iter().find(|field| field.name == field::PASSWORD).map(|field| field.value.as_str()), Some("new-secret"));
        assert!(conflict.fields.iter().find(|field| field.name == field::PASSWORD).unwrap().protected);
        let side = conflict.existing.unwrap();
        assert_eq!(side.id, existing);
        assert_eq!(side.title, "Mail");
        assert_eq!(side.fields.iter().find(|field| field.name == field::PASSWORD).map(|field| field.value.as_str()), Some("older-secret"));
        assert!(side.fields.iter().find(|field| field.name == field::PASSWORD).unwrap().protected);
        assert_eq!(side.fields.iter().find(|field| field.name == field::NOTES).map(|field| field.value.as_str()), Some("Old note"));
        assert!(conflict.history.is_empty(), "a KeePass export carries no imported history");

        let fresh = vault.import_row_details(&parsed, "uuid:AQEBAQEBAQEBAQEBAQEBAQ==").unwrap();
        assert_eq!(fresh.status, RowStatus::New);
        assert!(fresh.existing.is_none());
        assert_eq!(fresh.fields.iter().find(|field| field.name == field::PASSWORD).map(|field| field.value.as_str()), Some("fresh-secret"));
        assert!(matches!(vault.import_row_details(&parsed, "uuid:missing"), Err(Error::NotFound)));

        let sealed = vault.backup(b"password", test_kdf(), 10).unwrap();
        let mut restored_vault = Vault::create(&directory.path().join("other.db"), b"other password", test_kdf()).unwrap();
        let backup = crate::import::read(Format::TesseraBackup, &sealed, Some(&crate::import::Unlock { password: Some(b"password"), key_file: None })).unwrap();
        let key = backup.drafts[0].key.clone();
        let details = restored_vault.import_row_details(&backup, &key).unwrap();
        assert_eq!(details.status, RowStatus::New);
        assert!(!details.history.is_empty(), "our own backup keeps the entry history");
        assert!(details.history.iter().any(|version| version.fields.iter().any(|field| field.name == field::PASSWORD && field.value == "old-secret")));
        assert!(details.history.iter().all(|version| version.fields.iter().all(|field| field.name != field::TITLE || !field.value.is_empty())));
        let password = details.history.iter().flat_map(|version| &version.fields).find(|field| field.name == field::PASSWORD).unwrap();
        assert!(password.protected);
    }
}
