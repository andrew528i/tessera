use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use aws_lc_rs::digest;
use rusqlite::{Connection, Transaction, TransactionBehavior};
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

use crate::backup;
use crate::clock::{Stamp, now_millis};
use crate::crypto::KdfParams;
use crate::error::{Error, Result, invalid};
use crate::id::{ID_LEN, Id};
use crate::item::{Attachment, Field, Item, Kind, field, is_known_field};
use crate::keys::{Header, Keys};
use crate::members::{Claim, Members, resign, sign_vault};
use crate::order;
use crate::protocol::{MAX_ATTACHMENT, Version};
use crate::replica::{self, BlobRow, LIVE_BLOBS, Row};
use crate::totp::Totp;
use crate::vector::Vector;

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
    split: BTreeSet<Id>,
    foreign: BTreeSet<Id>,
    newest: Option<Stamp>,
    seen: Option<i64>,
}

struct Merged {
    item: Option<Item>,
    readable: Vec<Row>,
    unreadable: Vec<Row>,
}

fn merge_rows(keys: &Keys, rows: Vec<Row>) -> Merged {
    let mut merged = Merged { item: None, readable: Vec::new(), unreadable: Vec::new() };
    for row in rows {
        let Ok(opened) = keys.open_item(row.id, row.epoch, &row.blob) else {
            merged.unreadable.push(row);
            continue;
        };
        let joined = match merged.item.take() {
            None => Ok(opened),
            Some(mut item) => {
                let previous = item.clone();
                item.merge(&opened).map(|_| item).map_err(|_| previous)
            }
        };
        match joined {
            Ok(item) => {
                merged.item = Some(item);
                merged.readable.push(row);
            }
            Err(previous) => {
                merged.item = Some(previous);
                merged.unreadable.push(row);
            }
        }
    }
    merged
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
        let mut vault = Self {
            db,
            path: path.to_owned(),
            keys,
            cache: BTreeMap::new(),
            split: BTreeSet::new(),
            foreign: BTreeSet::new(),
            newest: None,
            seen: None,
        };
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
        let rival = self.keys.can_sign() && header.signer.as_deref() != self.keys.signer_public();
        if header.epoch > self.keys.epoch() || (header.epoch == self.keys.epoch() && rival) {
            return Err(Error::Rekeyed);
        }
        let mut groups: BTreeMap<Id, Vec<Row>> = BTreeMap::new();
        for row in replica::all_rows(&self.db)? {
            groups.entry(row.id).or_default().push(row);
        }
        let mut cache = BTreeMap::new();
        let mut split = BTreeSet::new();
        let mut foreign = BTreeSet::new();
        for (id, rows) in groups {
            let merged = merge_rows(&self.keys, rows);
            if merged.readable.len() > 1 {
                split.insert(id);
            }
            if !merged.unreadable.is_empty() {
                foreign.insert(id);
            }
            if let Some(item) = merged.item {
                cache.insert(id, item);
            }
        }
        self.newest = cache.values().filter_map(newest).max();
        self.cache = cache;
        self.split = split;
        self.foreign = foreign;
        self.seen = Some(version);
        Ok(())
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
        let mut trashed: Vec<&Item> = self.items()?.filter(|item| item.trashed_at().is_some()).collect();
        trashed.sort_by_key(|item| std::cmp::Reverse(item.trashed_at()));
        Ok(trashed)
    }

    pub fn item(&mut self, id: Id) -> Result<&Item> {
        self.refresh()?;
        self.cache.get(&id).filter(|item| !item.is_purged() && !item.kind.is_record()).ok_or(Error::NotFound)
    }

    pub fn export_passkey(&mut self, id: Id, password: &[u8]) -> Result<Zeroizing<String>> {
        self.header()?.unlock(password)?;
        crate::format::passkey_file(self.item(id)?).ok_or(Error::NotFound)
    }

    pub fn mark_used(&mut self, id: Id) -> Result<()> {
        self.refresh()?;
        let live: BTreeSet<Id> = self.cache.values().filter(|item| is_entry(item)).map(|item| item.id).collect();
        if !live.contains(&id) {
            return Err(Error::NotFound);
        }
        let record = usage_id(self.device()?)?;
        let name = id.to_string();
        let now = now_millis();
        let recent = self.cache.get(&record).filter(|usage| !usage.is_purged()).and_then(|usage| usage.fields.get(&name));
        if recent.is_some_and(|field| now.saturating_sub(field.stamp.millis) < USED_AGAIN_MILLIS) {
            return Ok(());
        }
        self.write(|batch| {
            let mut usage = match batch.load(record) {
                Ok(usage) => usage,
                Err(Error::NotFound) => Item::new(record, Kind::Usage, batch.stamp),
                Err(error) => return Err(error),
            };
            usage.fields.insert(name, Field { value: None, protected: false, stamp: batch.stamp });
            usage.fields.retain(|name, _| name.parse::<Id>().is_ok_and(|id| live.contains(&id)));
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
        self.refresh()?;
        let mut used = BTreeMap::new();
        for usage in self.cache.values().filter(|item| item.kind == Kind::Usage && !item.is_purged()) {
            for (name, field) in &usage.fields {
                if let Ok(id) = name.parse::<Id>() {
                    let at = used.entry(id).or_insert(0);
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
        let taken = self.identities()?;
        let id = self.write(|batch| {
            let mut item = batch.insert(kind)?;
            apply(&mut item, &changes, batch.stamp);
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
            let before = identity(&item);
            item.remember(batch.stamp);
            apply(&mut item, &changes, batch.stamp);
            if item.trashed_at().is_none() && identity(&item) != before {
                check_unique(&taken, &item)?;
            }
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
        let taken = self.identities()?;
        self.write(|batch| {
            let mut item = batch.entry(id)?;
            if item.trashed_at().is_some() {
                check_unique(&taken, &item)?;
            }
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
            _ => Err(invalid("the file is not downloaded yet, sync this device with another one")),
        }
    }

    pub fn backup(&mut self, password: &[u8], kdf: KdfParams, now: u64) -> Result<Vec<u8>> {
        self.header()?.unlock(password)?;
        self.refresh()?;
        let items: Vec<Item> = self.cache.values().filter(|item| !item.is_purged() && item.kind != Kind::Usage).cloned().collect();
        let mut files = Vec::new();
        for item in &items {
            for (id, _) in item.live_attachments() {
                if let Some(BlobRow { data: Some(data), epoch, deleted: false, .. }) = replica::load_blob(&self.db, *id)? {
                    files.push(backup::File { id: *id, data: self.keys.open_attachment(*id, epoch, &data)?.to_vec() });
                }
            }
        }
        backup::seal(&backup::Backup { items, files }, password, kdf, now)
    }

    pub fn import(&mut self, backup: &backup::Backup) -> Result<backup::Imported> {
        self.refresh()?;
        let groups: BTreeMap<String, Id> =
            live_groups(&self.cache).map(|group| (group.value(field::TITLE).unwrap_or_default().to_owned(), group.id)).collect();
        let present: BTreeSet<Content> = self.cache.values().filter(|item| is_entry(item)).map(content).collect();
        let known: BTreeSet<Id> = self.cache.values().filter(|item| !item.is_purged()).map(|item| item.id).collect();
        let gone: BTreeSet<Id> = self.cache.values().filter(|item| item.is_purged()).map(|item| item.id).collect();
        let mut renamed: BTreeMap<String, Id> = BTreeMap::new();
        let mut imported = backup::Imported { skipped: backup.items.iter().filter(|item| gone.contains(&item.id)).count(), ..Default::default() };
        self.write(|batch| {
            let usable = backup.items.iter().filter(|item| !item.is_purged() && item.kind != Kind::Usage && !gone.contains(&item.id));
            let (folders, items): (Vec<&Item>, Vec<&Item>) = usable.partition(|item| item.kind == Kind::Group);
            for folder in folders {
                let name = folder.value(field::TITLE).unwrap_or_default();
                match groups.get(name) {
                    Some(existing) if *existing != folder.id && !known.contains(&folder.id) => {
                        renamed.insert(folder.id.to_string(), *existing);
                    }
                    _ => {
                        merge_into(batch, folder.clone(), &known)?;
                    }
                }
            }
            for original in items {
                let mut item = original.clone();
                if let Some(group) = item.value(field::GROUP).and_then(|group| renamed.get(group)).copied()
                    && let Some(current) = item.fields.get_mut(field::GROUP)
                {
                    current.value = Some(group.to_string());
                }
                if !known.contains(&item.id) && is_entry(&item) && present.contains(&content(&item)) {
                    imported.skipped += 1;
                    continue;
                }
                for (id, _) in item.live_attachments() {
                    if replica::load_blob(&batch.tx, *id)?.is_none()
                        && let Some(data) = backup.file(*id)
                    {
                        batch.put_blob(*id, data)?;
                    }
                }
                match merge_into(batch, item, &known)? {
                    Merge::Added => imported.added += 1,
                    Merge::Updated => imported.merged += 1,
                    Merge::Same => imported.skipped += 1,
                }
            }
            Ok(())
        })?;
        Ok(imported)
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
        let mut settled = 0;
        for id in split {
            let merged = merge_rows(&self.keys, replica::siblings(&tx, id)?);
            let Some(item) = merged.item.filter(|_| merged.readable.len() > 1) else {
                continue;
            };
            let vector = Vector::joined(merged.readable.iter().map(|row| &row.vector));
            if merged.unreadable.iter().any(|row| vector.covers(&row.vector)) {
                continue;
            }
            let blob = self.keys.seal_item(&item)?;
            if replica::store_version(&tx, &Version { id, vector, epoch: self.keys.epoch(), blob }, None)? {
                settled += 1;
            }
        }
        tx.commit()?;
        self.invalidate();
        Ok(settled)
    }

    pub fn tidy(&mut self) -> Result<()> {
        self.settle()?;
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
            let Some(item) = merged.item else {
                continue;
            };
            let vector = replica::stamp_vector(&tx, Vector::joined(merged.readable.iter().map(|row| &row.vector)), &rows)?;
            if merged.unreadable.iter().any(|row| vector.covers(&row.vector)) {
                continue;
            }
            replica::store_version(&tx, &Version { id, vector, epoch: keys.epoch(), blob: keys.seal_item(&item)? }, None)?;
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
        self.refresh()?;
        let orphans: Vec<(Header, Keys)> = replica::orphans(&self.db)?
            .into_iter()
            .filter_map(|orphan| orphan.unlock(password).ok().map(|keys| (orphan, keys)))
            .collect();
        if orphans.is_empty() {
            return Err(Error::WrongPassword);
        }
        let foreign: Vec<Id> = self.foreign.iter().copied().collect();
        let tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut recovered = 0;
        for id in foreign {
            let rows = replica::siblings(&tx, id)?;
            let mut merged = merge_rows(&self.keys, rows.clone());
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
            replica::store_version(&tx, &Version { id, vector, epoch: self.keys.epoch(), blob: self.keys.seal_item(&item)? }, None)?;
            recovered += 1;
        }
        for (orphan, _) in &orphans {
            replica::forget_orphan(&tx, orphan)?;
        }
        tx.commit()?;
        self.invalidate();
        Ok(recovered)
    }

    fn identities(&mut self) -> Result<Vec<(Identity, Id)>> {
        Ok(self.entries()?.into_iter().map(|item| (identity(item), item.id)).collect())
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
        if let Some(newest) = self.newest {
            replica::observe(&tx, newest)?;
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
        let item = merge_rows(self.keys, replica::siblings(&self.tx, id)?).item.ok_or(Error::NotFound)?;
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
        Ok(Item::new(Id::random()?, kind, self.stamp))
    }

    pub fn save(&mut self, item: Item) -> Result<()> {
        let rows = replica::siblings(&self.tx, item.id)?;
        let merged = merge_rows(self.keys, rows.clone());
        let vector = replica::stamp_vector(&self.tx, Vector::joined(merged.readable.iter().map(|row| &row.vector)), &rows)?;
        if merged.unreadable.iter().any(|row| vector.covers(&row.vector)) {
            return Err(invalid(LOCKED_ENTRY));
        }
        let blob = self.keys.seal_item(&item)?;
        replica::store_version(&self.tx, &Version { id: item.id, vector, epoch: self.keys.epoch(), blob }, None)?;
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
        replica::put_blob(&self.tx, id, self.keys.epoch(), sealed)
    }

    pub fn drop_blob(&mut self, id: Id) -> Result<()> {
        let epoch = replica::load_blob(&self.tx, id)?.map_or(self.keys.epoch(), |row| row.epoch);
        replica::drop_blob(&self.tx, id, epoch)
    }
}

enum Merge {
    Added,
    Updated,
    Same,
}

fn merge_into(batch: &mut Batch<'_>, item: Item, known: &BTreeSet<Id>) -> Result<Merge> {
    if !known.contains(&item.id) {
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
        .filter(|(name, _)| name.as_str() != field::GROUP && name.as_str() != field::TRASHED)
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
        (position.is_none(), position.map(str::to_owned), group.value(field::TITLE).unwrap_or_default().to_lowercase(), group.id)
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
        vault.delete_group(charlie).unwrap();
        assert!(matches!(vault.move_group(charlie, 0), Err(Error::NotFound)));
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
        assert!(vault.export_passkey(keyed, b"wrong").is_err());
        assert!(matches!(vault.export_passkey(plain, b"password"), Err(Error::NotFound)));
        assert!(vault.export_passkey(keyed, b"password").unwrap().contains("\"relyingParty\": \"shop.test\""));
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
}
