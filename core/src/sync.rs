use std::collections::BTreeMap;
use std::future::Future;
use std::path::Path;

use rusqlite::{Connection, TransactionBehavior};

use crate::clock::now_millis;
use crate::crypto::KdfParams;
use crate::error::{Error, Result, invalid};
use crate::hub::Hub;
use crate::id::Id;
use crate::item::{Item, Kind, field};
use crate::keys::{Header, Keys};
use crate::protocol::{Blob, BlobChange, Outcome, PAGE, PAGE_BYTES, Pull, Record, Rekey, RekeyOutcome};
use crate::replica::{self, BlobRow, DIRTY_BLOBS, DROPPED_BLOBS, LIVE_BLOBS, MISSING_BLOBS, Row};
use crate::vault::{Vault, live_groups};

const MAX_ROUNDS: usize = 8;
const MAX_REKEY_ATTEMPTS: usize = 5;

pub trait Remote {
    fn pull(&mut self, since: u64) -> impl Future<Output = Result<Pull>> + Send;
    fn init(&mut self, header: Header) -> impl Future<Output = Result<()>> + Send;
    fn push(&mut self, epoch: u32, records: Vec<Record>) -> impl Future<Output = Result<Vec<Outcome>>> + Send;
    fn put_blob(&mut self, blob: Blob) -> impl Future<Output = Result<()>> + Send;
    fn drop_blobs(&mut self, ids: Vec<Id>) -> impl Future<Output = Result<()>> + Send;
    fn blob(&mut self, id: Id) -> impl Future<Output = Result<Option<Blob>>> + Send;
    fn rekey(&mut self, rekey: Rekey) -> impl Future<Output = Result<RekeyOutcome>> + Send;
}

impl Remote for Hub {
    async fn pull(&mut self, since: u64) -> Result<Pull> {
        Hub::pull(self, since)
    }

    async fn init(&mut self, header: Header) -> Result<()> {
        Hub::init(self, &header)
    }

    async fn push(&mut self, epoch: u32, records: Vec<Record>) -> Result<Vec<Outcome>> {
        Hub::push(self, epoch, &records)
    }

    async fn put_blob(&mut self, blob: Blob) -> Result<()> {
        Hub::put_blob(self, &blob)
    }

    async fn drop_blobs(&mut self, ids: Vec<Id>) -> Result<()> {
        Hub::drop_blobs(self, &ids)
    }

    async fn blob(&mut self, id: Id) -> Result<Option<Blob>> {
        Hub::blob(self, id)
    }

    async fn rekey(&mut self, rekey: Rekey) -> Result<RekeyOutcome> {
        Hub::rekey(self, &rekey)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub received: usize,
    pub sent: usize,
    pub merged: usize,
}

enum Applied {
    Done { more: bool },
    Restart,
    NeedsInit(Header),
}

pub async fn sync<R: Remote>(vault: &mut Vault, remote: &mut R) -> Result<Report> {
    let mut report = Report::default();
    for _ in 0..MAX_ROUNDS {
        loop {
            let pull = remote.pull(replica::number(&vault.db, "cursor")?).await?;
            let applied = vault.apply_pull(&pull, &mut report);
            vault.invalidate();
            match applied? {
                Applied::Done { more: true } | Applied::Restart => {}
                Applied::Done { more: false } => break,
                Applied::NeedsInit(header) => remote.init(header).await?,
            }
        }
        for id in vault.blob_ids(MISSING_BLOBS)? {
            if let Some(blob) = remote.blob(id).await? {
                vault.store_downloaded(blob)?;
            }
        }
        vault.housekeeping()?;
        match push(vault, remote, &mut report).await {
            Ok(true) => return Ok(report),
            Ok(false) | Err(Error::StaleEpoch) => {}
            Err(error) => return Err(error),
        }
    }
    Err(invalid("the hub kept changing during sync, try again"))
}

async fn push<R: Remote>(vault: &mut Vault, remote: &mut R, report: &mut Report) -> Result<bool> {
    for blob in vault.outgoing_blobs()? {
        remote.put_blob(blob.clone()).await?;
        vault.blob_sent(&blob)?;
    }
    let dropped = vault.blob_ids(DROPPED_BLOBS)?;
    if !dropped.is_empty() {
        remote.drop_blobs(dropped.clone()).await?;
        vault.drops_sent(&dropped)?;
    }
    let records = vault.outgoing_records()?;
    let mut settled = true;
    for batch in batches(records) {
        let outcomes = remote.push(vault.keys.epoch(), batch.clone()).await?;
        if outcomes.len() != batch.len() {
            return Err(Error::Network("the hub answered a different number of records".into()));
        }
        let applied = vault.apply_outcomes(&batch, &outcomes, report);
        vault.invalidate();
        settled &= applied?;
    }
    Ok(settled)
}

fn batches(records: Vec<Record>) -> Vec<Vec<Record>> {
    let mut batches: Vec<Vec<Record>> = Vec::new();
    let mut bytes = 0;
    for record in records {
        match batches.last_mut() {
            Some(batch) if batch.len() < PAGE as usize && bytes + record.blob.len() <= PAGE_BYTES => {
                bytes += record.blob.len();
                batch.push(record);
            }
            _ => {
                bytes = record.blob.len();
                batches.push(vec![record]);
            }
        }
    }
    batches
}

pub async fn fetch<R: Remote>(path: &Path, remote: &mut R) -> Result<usize> {
    let mut db = replica::open(path)?;
    let mut fetched = 0;
    loop {
        let pull = remote.pull(replica::number(&db, "cursor")?).await?;
        match stage_pull(&mut db, &pull)? {
            Some(staged) => fetched += staged,
            None => return Ok(fetched),
        }
        if !pull.more {
            return Ok(fetched);
        }
    }
}

fn stage_pull(db: &mut Connection, pull: &Pull) -> Result<Option<usize>> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let cursor = replica::number(&tx, "cursor")?;
    let hub = replica::meta(&tx, "hub")?.map(|bytes| Id::from_slice(&bytes)).transpose()?;
    let local = replica::header(&tx)?;
    if hub != Some(pull.hub) || pull.seq < cursor || local.is_none() || pull.header != local {
        return Ok(None);
    }
    let mut staged = 0;
    for record in &pull.records {
        let known = replica::load(&tx, record.id)?.map(|row| row.rev).max(replica::fetched_rev(&tx, record.id)?);
        if known.is_some_and(|rev| rev >= record.rev) {
            continue;
        }
        replica::stage(&tx, record)?;
        staged += 1;
    }
    for change in &pull.blobs {
        apply_blob_change(&tx, change)?;
    }
    replica::set_number(&tx, "cursor", pull.next)?;
    tx.commit()?;
    Ok(Some(staged))
}

fn apply_record(tx: &Connection, keys: &Keys, record: &Record, report: &mut Report) -> Result<()> {
    let theirs = keys.open_item(record.id, record.epoch, &record.blob)?;
    observe(tx, &theirs)?;
    match replica::load(tx, record.id)? {
        Some(local) if local.rev >= record.rev => {}
        Some(local) if local.dirty => {
            let mut ours = keys.open_item(local.id, local.epoch, &local.blob)?;
            ours.merge(&theirs)?;
            let blob = keys.seal_item(&ours)?;
            replica::store(tx, &Row { id: record.id, rev: record.rev, epoch: keys.epoch(), blob, dirty: true })?;
            report.merged += 1;
        }
        _ => {
            replica::store(
                tx,
                &Row { id: record.id, rev: record.rev, epoch: record.epoch, blob: record.blob.clone(), dirty: false },
            )?;
            report.received += 1;
        }
    }
    Ok(())
}

fn apply_blob_change(tx: &Connection, change: &BlobChange) -> Result<()> {
    let local = replica::load_blob(tx, change.id)?;
    let row = if change.deleted {
        BlobRow { id: change.id, epoch: change.epoch, data: None, dirty: false, deleted: true }
    } else {
        match local {
            Some(local) if local.deleted => return Ok(()),
            Some(local) if local.epoch == change.epoch && local.data.is_some() => BlobRow { dirty: false, ..local },
            _ => BlobRow { id: change.id, epoch: change.epoch, data: None, dirty: false, deleted: false },
        }
    };
    replica::store_blob(tx, &row)
}

pub async fn join<R: Remote>(path: &Path, remote: &mut R) -> Result<()> {
    let db = replica::open(path)?;
    if replica::header(&db)?.is_some() {
        return Err(invalid("this device already holds a vault"));
    }
    let pull = remote.pull(0).await?;
    let header = pull.header.ok_or_else(|| invalid("the hub holds no vault yet"))?;
    replica::set_header(&db, &header)?;
    Ok(())
}

pub async fn change_password<R: Remote>(
    vault: &mut Vault,
    remote: &mut R,
    password: &[u8],
    kdf: KdfParams,
) -> Result<()> {
    let (header, keys) = vault.header()?.rekey(&vault.keys, password, kdf)?;
    for _ in 0..MAX_REKEY_ATTEMPTS {
        sync(vault, remote).await?;
        if !vault.blob_ids(MISSING_BLOBS)?.is_empty() {
            return Err(invalid("some files could not be downloaded from the hub, try again"));
        }
        let (records, blobs) = vault.reencrypt(&keys)?;
        let base = replica::number(&vault.db, "cursor")?;
        let rekey = Rekey { base, header: header.clone(), records, blobs };
        match remote.rekey(rekey.clone()).await? {
            RekeyOutcome::Behind => continue,
            RekeyOutcome::Done { seq, revs } => {
                vault.commit_rekey(&rekey, keys, seq, &revs)?;
                return Ok(());
            }
        }
    }
    Err(invalid("the vault kept changing during the password change, try again"))
}

impl Vault {
    pub(crate) fn apply_fetched(&mut self) -> Result<()> {
        let tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let fetched = replica::fetched(&tx)?;
        if fetched.is_empty() {
            return Ok(());
        }
        let mut report = Report::default();
        let applied: Result<()> = fetched.iter().try_for_each(|record| apply_record(&tx, &self.keys, record, &mut report));
        if applied.is_err() {
            drop(tx);
            let tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
            replica::set_number(&tx, "cursor", 0)?;
            replica::clear_fetched(&tx)?;
            tx.commit()?;
            return Ok(());
        }
        replica::clear_fetched(&tx)?;
        tx.commit()?;
        Ok(())
    }

    fn apply_pull(&mut self, pull: &Pull, report: &mut Report) -> Result<Applied> {
        let tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let cursor = replica::number(&tx, "cursor")?;
        let hub = replica::meta(&tx, "hub")?.map(|bytes| Id::from_slice(&bytes)).transpose()?;
        if hub != Some(pull.hub) || pull.seq < cursor {
            if hub.is_some() {
                tx.execute("UPDATE records SET dirty = 1, rev = 0", [])?;
                tx.execute("UPDATE blobs SET dirty = 1 WHERE deleted = 1 OR data IS NOT NULL", [])?;
            }
            replica::set_meta(&tx, "hub", pull.hub.as_bytes())?;
            replica::set_number(&tx, "cursor", 0)?;
            replica::clear_fetched(&tx)?;
            tx.commit()?;
            return Ok(Applied::Restart);
        }
        let Some(header) = &pull.header else {
            let local = replica::header(&tx)?.ok_or_else(|| invalid("neither this device nor the hub holds a vault"))?;
            return Ok(Applied::NeedsInit(local));
        };
        let local = replica::header(&tx)?.ok_or(Error::Corrupt)?;
        if header.vault != local.vault || (header.epoch == local.epoch && *header != local) {
            return Err(invalid("the hub holds a different vault"));
        }
        if header.epoch > self.keys.epoch() {
            replica::set_header(&tx, header)?;
            tx.commit()?;
            return Err(Error::Rekeyed);
        }
        if header.epoch < self.keys.epoch() {
            return Err(invalid("the hub holds an older vault key, it may have been restored from a backup"));
        }
        replica::set_header(&tx, header)?;
        for record in &pull.records {
            apply_record(&tx, &self.keys, record, report)?;
        }
        for change in &pull.blobs {
            apply_blob_change(&tx, change)?;
        }
        replica::set_number(&tx, "cursor", pull.next)?;
        tx.commit()?;
        Ok(Applied::Done { more: pull.more })
    }

    fn blob_ids(&self, condition: &str) -> Result<Vec<Id>> {
        Ok(replica::blobs(&self.db, condition)?.into_iter().map(|row| row.id).collect())
    }

    fn store_downloaded(&mut self, blob: Blob) -> Result<()> {
        self.keys.open_attachment(blob.id, blob.epoch, &blob.data)?;
        let tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if let Some(local) = replica::load_blob(&tx, blob.id)?
            && !local.deleted
            && local.data.is_none()
        {
            replica::store_blob(
                &tx,
                &BlobRow { id: blob.id, epoch: blob.epoch, data: Some(blob.data), dirty: false, deleted: false },
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    fn housekeeping(&mut self) -> Result<()> {
        self.purge_expired(now_millis())?;
        self.merge_duplicate_groups()
    }

    fn merge_duplicate_groups(&mut self) -> Result<()> {
        self.refresh()?;
        let mut items = BTreeMap::new();
        for item in self.items()? {
            items.insert(item.id, item.clone());
        }
        let mut winners: BTreeMap<String, Id> = BTreeMap::new();
        let mut moves: BTreeMap<Id, Id> = BTreeMap::new();
        for group in live_groups(&items) {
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
        let members: Vec<(Id, Id)> = items
            .values()
            .filter(|item| item.kind != Kind::Group)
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

    fn outgoing_blobs(&mut self) -> Result<Vec<Blob>> {
        let tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut blobs = Vec::new();
        for mut row in replica::blobs(&tx, DIRTY_BLOBS)? {
            let data = row.data.take().ok_or(Error::Corrupt)?;
            let data = if row.epoch == self.keys.epoch() {
                data
            } else {
                let plain = self.keys.open_attachment(row.id, row.epoch, &data)?;
                let sealed = self.keys.seal_attachment(row.id, &plain)?;
                row.epoch = self.keys.epoch();
                replica::store_blob(&tx, &BlobRow { data: Some(sealed.clone()), ..row.clone() })?;
                sealed
            };
            blobs.push(Blob { id: row.id, epoch: row.epoch, data });
        }
        tx.commit()?;
        Ok(blobs)
    }

    fn blob_sent(&mut self, blob: &Blob) -> Result<()> {
        let tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if let Some(local) = replica::load_blob(&tx, blob.id)?
            && !local.deleted
            && local.data.as_deref() == Some(blob.data.as_slice())
        {
            replica::store_blob(&tx, &BlobRow { dirty: false, ..local })?;
        }
        tx.commit()?;
        Ok(())
    }

    fn drops_sent(&mut self, ids: &[Id]) -> Result<()> {
        let tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        for id in ids {
            tx.execute("UPDATE blobs SET dirty = 0 WHERE id = ?1 AND deleted = 1", [id])?;
        }
        tx.commit()?;
        Ok(())
    }

    fn outgoing_records(&mut self) -> Result<Vec<Record>> {
        let tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut records = Vec::new();
        for mut row in replica::rows(&tx, true)? {
            if row.epoch != self.keys.epoch() {
                let item = self.keys.open_item(row.id, row.epoch, &row.blob)?;
                row.blob = self.keys.seal_item(&item)?;
                row.epoch = self.keys.epoch();
                replica::store(&tx, &row)?;
            }
            records.push(Record { id: row.id, rev: row.rev, epoch: row.epoch, blob: row.blob });
        }
        tx.commit()?;
        Ok(records)
    }

    fn apply_outcomes(&mut self, sent: &[Record], outcomes: &[Outcome], report: &mut Report) -> Result<bool> {
        let tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut settled = true;
        for (record, outcome) in sent.iter().zip(outcomes) {
            let Some(mut local) = replica::load(&tx, record.id)? else {
                return Err(Error::Corrupt);
            };
            match outcome {
                Outcome::Accepted { rev } => {
                    local.dirty = local.blob != record.blob;
                    local.rev = *rev;
                    settled &= !local.dirty;
                    replica::store(&tx, &local)?;
                    report.sent += 1;
                }
                Outcome::Conflict(theirs) => {
                    if theirs.id != record.id {
                        return Err(Error::Network("the hub answered a conflict for another record".into()));
                    }
                    let remote = self.keys.open_item(theirs.id, theirs.epoch, &theirs.blob)?;
                    observe(&tx, &remote)?;
                    let mut ours = self.keys.open_item(local.id, local.epoch, &local.blob)?;
                    ours.merge(&remote)?;
                    let blob = self.keys.seal_item(&ours)?;
                    replica::store(&tx, &Row { id: local.id, rev: theirs.rev, epoch: self.keys.epoch(), blob, dirty: true })?;
                    report.merged += 1;
                    settled = false;
                }
            }
        }
        tx.commit()?;
        Ok(settled)
    }

    fn reencrypt(&self, keys: &Keys) -> Result<(Vec<Record>, Vec<Blob>)> {
        let mut records = Vec::new();
        for row in replica::rows(&self.db, false)? {
            let item = self.keys.open_item(row.id, row.epoch, &row.blob)?;
            records.push(Record { id: row.id, rev: row.rev, epoch: keys.epoch(), blob: keys.seal_item(&item)? });
        }
        let mut blobs = Vec::new();
        for row in replica::blobs(&self.db, LIVE_BLOBS)? {
            let plain = self.keys.open_attachment(row.id, row.epoch, row.data.as_deref().ok_or(Error::Corrupt)?)?;
            blobs.push(Blob { id: row.id, epoch: keys.epoch(), data: keys.seal_attachment(row.id, &plain)? });
        }
        Ok((records, blobs))
    }

    fn commit_rekey(&mut self, rekey: &Rekey, keys: Keys, seq: u64, revs: &[(Id, u64)]) -> Result<()> {
        let revs: BTreeMap<Id, u64> = revs.iter().copied().collect();
        let tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        replica::set_header(&tx, &rekey.header)?;
        for record in &rekey.records {
            let rev = *revs.get(&record.id).ok_or(Error::Corrupt)?;
            replica::store(&tx, &Row { id: record.id, rev, epoch: record.epoch, blob: record.blob.clone(), dirty: false })?;
        }
        for blob in &rekey.blobs {
            replica::store_blob(
                &tx,
                &BlobRow { id: blob.id, epoch: blob.epoch, data: Some(blob.data.clone()), dirty: false, deleted: false },
            )?;
        }
        tx.execute("UPDATE blobs SET epoch = ?1 WHERE deleted = 1", [keys.epoch()])?;
        replica::clear_fetched(&tx)?;
        replica::set_number(&tx, "cursor", seq)?;
        tx.commit()?;
        self.keys = keys;
        self.invalidate();
        self.refresh()
    }
}

fn observe(db: &rusqlite::Connection, item: &Item) -> Result<()> {
    let newest = item
        .fields
        .values()
        .map(|field| field.stamp)
        .chain(item.attachments.values().map(|attachment| attachment.stamp))
        .chain(item.history.iter().map(|version| version.stamp))
        .chain(item.purged)
        .chain([item.created])
        .max();
    match newest {
        Some(stamp) => replica::observe(db, stamp),
        None => Ok(()),
    }
}
