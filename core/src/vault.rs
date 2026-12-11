use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, Transaction, TransactionBehavior};
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

use crate::clock::{Stamp, now_millis};
use crate::crypto::KdfParams;
use crate::error::{Error, Result, invalid};
use crate::id::Id;
use crate::item::{Attachment, Item, Kind, field, is_known_field};
use crate::keys::{Header, Keys};
use crate::protocol::MAX_ATTACHMENT;
use crate::replica::{self, BlobRow, Row};
use crate::totp::Totp;

pub const TRASH_MILLIS: u64 = 30 * 24 * 60 * 60 * 1000;
pub const MAX_GROUP_NAME: usize = 64;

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
pub struct Group {
    pub id: Id,
    pub name: String,
    pub count: usize,
}

pub struct Vault {
    pub(crate) db: Connection,
    path: PathBuf,
    pub(crate) keys: Keys,
    cache: BTreeMap<Id, Item>,
    seen: Option<i64>,
}

impl Vault {
    pub fn is_set_up(path: &Path) -> Result<bool> {
        Ok(replica::header(&replica::open(path)?)?.is_some())
    }

    pub fn create(path: &Path, password: &[u8], kdf: KdfParams) -> Result<Self> {
        let db = replica::open(path)?;
        if replica::header(&db)?.is_some() {
            return Err(invalid("this device already holds a vault"));
        }
        let (header, keys) = Header::create(password, kdf)?;
        replica::set_header(&db, &header)?;
        Self::with(db, path, keys)
    }

    pub fn unlock(path: &Path, password: &[u8]) -> Result<Self> {
        let db = replica::open(path)?;
        let header = replica::header(&db)?.ok_or_else(|| invalid("this device holds no vault yet"))?;
        let keys = header.unlock(password)?;
        Self::with(db, path, keys)
    }

    pub fn with_keys(path: &Path, keys: Keys) -> Result<Self> {
        let db = replica::open(path)?;
        Self::with(db, path, keys)
    }

    pub fn fork(&self) -> Result<Self> {
        Self::with_keys(&self.path, self.keys.clone())
    }

    fn with(db: Connection, path: &Path, keys: Keys) -> Result<Self> {
        let mut vault = Self { db, path: path.to_owned(), keys, cache: BTreeMap::new(), seen: None };
        vault.refresh()?;
        Ok(vault)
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

    pub fn refresh(&mut self) -> Result<()> {
        let version = replica::data_version(&self.db)?;
        if self.seen == Some(version) {
            return Ok(());
        }
        let header = self.header()?;
        if header.epoch > self.keys.epoch() {
            return Err(Error::Rekeyed);
        }
        self.apply_fetched()?;
        let mut cache = BTreeMap::new();
        for row in replica::rows(&self.db, false)? {
            cache.insert(row.id, self.keys.open_item(row.id, row.epoch, &row.blob)?);
        }
        self.cache = cache;
        self.seen = Some(version);
        Ok(())
    }

    pub(crate) fn invalidate(&mut self) {
        self.seen = None;
    }

    pub fn items(&mut self) -> Result<impl Iterator<Item = &Item>> {
        self.refresh()?;
        Ok(self.cache.values().filter(|item| !item.is_purged()))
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
        let mut trashed: Vec<&Item> = self.items()?.filter(|item| item.trashed_at().is_some()).collect();
        trashed.sort_by_key(|item| std::cmp::Reverse(item.trashed_at()));
        Ok(trashed)
    }

    pub fn item(&mut self, id: Id) -> Result<&Item> {
        self.refresh()?;
        self.cache.get(&id).filter(|item| !item.is_purged()).ok_or(Error::NotFound)
    }

    pub fn groups(&mut self) -> Result<Vec<Group>> {
        self.refresh()?;
        let mut groups: Vec<Group> = live_groups(&self.cache)
            .map(|group| Group { id: group.id, name: group.value(field::TITLE).unwrap_or_default().to_owned(), count: 0 })
            .collect();
        for item in self.cache.values() {
            if item.kind == Kind::Group || item.is_purged() || item.trashed_at().is_some() {
                continue;
            }
            if let Some(group) = item.group().and_then(|id| groups.iter_mut().find(|group| group.id == id)) {
                group.count += 1;
            }
        }
        groups.sort_by_cached_key(|group| (group.name.to_lowercase(), group.id));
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
        let id = self.write(|batch| {
            let mut item = batch.insert(kind)?;
            apply(&mut item, &changes, batch.stamp);
            let id = item.id;
            batch.save(item)?;
            Ok(id)
        })?;
        self.forget_saved_passwords(&changes)?;
        Ok(id)
    }

    pub fn update(&mut self, id: Id, changes: &[Change]) -> Result<()> {
        let changes = normalize(changes)?;
        self.write(|batch| {
            let mut item = batch.entry(id)?;
            item.remember(batch.stamp);
            apply(&mut item, &changes, batch.stamp);
            batch.save(item)
        })?;
        self.forget_saved_passwords(&changes)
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
            let fields = item
                .history
                .iter()
                .find(|candidate| candidate.stamp == version)
                .ok_or(Error::NotFound)?
                .fields
                .clone();
            item.remember(batch.stamp);
            let names: Vec<String> = item.content().into_keys().chain(fields.keys().cloned()).collect();
            for name in names {
                let value = fields.get(&name);
                item.set(&name, value.map(|value| value.value.clone()), value.is_some_and(|value| value.protected), batch.stamp);
            }
            batch.save(item)
        })
    }

    pub fn move_to(&mut self, id: Id, group: Option<Id>) -> Result<()> {
        self.write(|batch| {
            if let Some(group) = group {
                let target = batch.load(group)?;
                if target.kind != Kind::Group || target.trashed_at().is_some() {
                    return Err(Error::NotFound);
                }
            }
            let mut item = batch.entry(id)?;
            item.set(field::GROUP, group.map(|group| group.to_string()), false, batch.stamp);
            batch.save(item)
        })
    }

    pub fn trash_item(&mut self, id: Id) -> Result<()> {
        self.write(|batch| {
            let mut item = batch.entry(id)?;
            if item.trashed_at().is_none() {
                item.set(field::TRASHED, Some(batch.stamp.millis.to_string()), false, batch.stamp);
            }
            batch.save(item)
        })
    }

    pub fn restore_item(&mut self, id: Id) -> Result<()> {
        self.write(|batch| {
            let mut item = batch.entry(id)?;
            item.set(field::TRASHED, None, false, batch.stamp);
            batch.save(item)
        })
    }

    pub fn purge_item(&mut self, id: Id) -> Result<()> {
        self.write(|batch| {
            let item = batch.entry(id)?;
            batch.purge(item)
        })
    }

    pub fn purge_expired(&mut self, now: u64) -> Result<usize> {
        let expired: Vec<Id> = self
            .trashed()?
            .into_iter()
            .filter(|item| item.trashed_at().is_some_and(|at| now.saturating_sub(at) >= TRASH_MILLIS))
            .map(|item| item.id)
            .collect();
        if expired.is_empty() {
            return Ok(0);
        }
        self.write(|batch| {
            for id in &expired {
                let item = batch.load(*id)?;
                batch.purge(item)?;
            }
            Ok(expired.len())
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

    pub fn delete_group(&mut self, id: Id) -> Result<()> {
        self.refresh()?;
        let members: Vec<Id> = self
            .cache
            .values()
            .filter(|item| item.kind != Kind::Group && !item.is_purged() && item.group() == Some(id))
            .map(|item| item.id)
            .collect();
        self.write(|batch| {
            let group = batch.group(id)?;
            for member in &members {
                let mut item = batch.load(*member)?;
                item.set(field::GROUP, None, false, batch.stamp);
                batch.save(item)?;
            }
            batch.purge(group)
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
            Some(BlobRow { data: Some(data), epoch, deleted: false, .. }) => {
                self.keys.open_attachment(attachment, epoch, &data)
            }
            _ => Err(invalid("the file is not downloaded yet, sync this device at home")),
        }
    }

    fn group_name(&mut self, name: &str, except: Option<Id>) -> Result<String> {
        let name = name.trim();
        if name.is_empty() {
            return Err(invalid("the group needs a name"));
        }
        if name.contains('/') {
            return Err(invalid("group names cannot contain /"));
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

    pub(crate) fn write<T>(&mut self, work: impl FnOnce(&mut Batch<'_>) -> Result<T>) -> Result<T> {
        self.refresh()?;
        let tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let header = replica::header(&tx)?.ok_or(Error::Corrupt)?;
        if header.epoch > self.keys.epoch() {
            return Err(Error::Rekeyed);
        }
        let stamp = replica::tick(&tx, now_millis())?;
        let (result, saved) = {
            let mut batch = Batch { tx, keys: &self.keys, stamp, saved: BTreeMap::new() };
            let result = work(&mut batch)?;
            let Batch { tx, saved, .. } = batch;
            tx.commit()?;
            (result, saved)
        };
        self.seen = Some(replica::data_version(&self.db)?);
        self.cache.extend(saved);
        Ok(result)
    }
}

pub(crate) struct Batch<'a> {
    pub tx: Transaction<'a>,
    pub keys: &'a Keys,
    pub stamp: Stamp,
    saved: BTreeMap<Id, Item>,
}

impl Batch<'_> {
    pub fn load(&self, id: Id) -> Result<Item> {
        if let Some(item) = self.saved.get(&id) {
            return Ok(item.clone());
        }
        let row = replica::load(&self.tx, id)?.ok_or(Error::NotFound)?;
        let item = self.keys.open_item(id, row.epoch, &row.blob)?;
        if item.is_purged() {
            return Err(Error::NotFound);
        }
        Ok(item)
    }

    fn entry(&self, id: Id) -> Result<Item> {
        let item = self.load(id)?;
        if item.kind == Kind::Group {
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
        Ok(Item::new(Id::random()?, kind, self.stamp))
    }

    pub fn save(&mut self, item: Item) -> Result<()> {
        let rev = replica::load(&self.tx, item.id)?.map_or(0, |row| row.rev);
        let blob = self.keys.seal_item(&item)?;
        replica::store(&self.tx, &Row { id: item.id, rev, epoch: self.keys.epoch(), blob, dirty: true })?;
        self.saved.insert(item.id, item);
        Ok(())
    }

    pub fn purge(&mut self, mut item: Item) -> Result<()> {
        let attachments: Vec<Id> = item.live_attachments().map(|(id, _)| *id).collect();
        for attachment in attachments {
            self.drop_blob(attachment)?;
        }
        item.purge(self.stamp);
        self.save(item)
    }

    fn put_blob(&mut self, id: Id, data: &[u8]) -> Result<()> {
        let sealed = self.keys.seal_attachment(id, data)?;
        replica::store_blob(
            &self.tx,
            &BlobRow { id, epoch: self.keys.epoch(), data: Some(sealed), dirty: true, deleted: false },
        )
    }

    pub fn drop_blob(&mut self, id: Id) -> Result<()> {
        let epoch = replica::load_blob(&self.tx, id)?.map_or(self.keys.epoch(), |row| row.epoch);
        replica::store_blob(&self.tx, &BlobRow { id, epoch, data: None, dirty: true, deleted: true })
    }
}

pub(crate) fn live_groups(items: &BTreeMap<Id, Item>) -> impl Iterator<Item = &Item> {
    items
        .values()
        .filter(|item| item.kind == Kind::Group && !item.is_purged() && item.trashed_at().is_none())
}

fn sort_key(item: &Item) -> (String, Id) {
    (item.value(field::TITLE).unwrap_or_default().to_lowercase(), item.id)
}

fn normalize(changes: &[Change]) -> Result<Vec<Change>> {
    changes
        .iter()
        .map(|change| {
            if !is_known_field(&change.name) || [field::GROUP, field::TRASHED].contains(&change.name.as_str()) {
                return Err(invalid(format!("unknown field {}", change.name)));
            }
            let mut change = change.clone();
            if change.name == field::TOTP
                && let Some(value) = change.value.as_deref().filter(|value| !value.trim().is_empty())
            {
                change.value = Some(Totp::parse(value)?.uri());
                change.protected = true;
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
