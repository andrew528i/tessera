use std::collections::BTreeSet;
use std::path::Path;
use std::time::Duration;

use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};

use crate::error::{Error, Result, invalid};
use crate::id::Id;
use crate::keys::Header;
use crate::protocol::{
    Blob, BlobChange, MAX_BLOB, MAX_RECORD, Outcome, PAGE, PAGE_BYTES, Pull, Record, Rekey, RekeyOutcome,
};

const SCHEMA: &str = "
    PRAGMA journal_mode = WAL;
    PRAGMA synchronous = FULL;
    CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value BLOB NOT NULL);
    CREATE TABLE IF NOT EXISTS records (
        id BLOB PRIMARY KEY,
        rev INTEGER NOT NULL,
        epoch INTEGER NOT NULL,
        blob BLOB NOT NULL,
        seq INTEGER NOT NULL UNIQUE
    );
    CREATE TABLE IF NOT EXISTS blobs (
        id BLOB PRIMARY KEY,
        epoch INTEGER NOT NULL,
        data BLOB,
        seq INTEGER NOT NULL UNIQUE
    );
";

pub struct Hub {
    db: Connection,
    id: Id,
}

impl Hub {
    pub fn open(path: &Path) -> Result<Self> {
        let mut db = Connection::open(path)?;
        db.busy_timeout(Duration::from_secs(10))?;
        db.execute_batch(SCHEMA)?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let id = match meta(&tx, "hub")? {
            Some(bytes) => Id::from_slice(&bytes)?,
            None => {
                let id = Id::random()?;
                set_meta(&tx, "hub", id.as_bytes())?;
                id
            }
        };
        tx.commit()?;
        Ok(Self { db, id })
    }

    pub fn id(&self) -> Id {
        self.id
    }

    pub fn header(&self) -> Result<Option<Header>> {
        stored_header(&self.db)
    }

    pub fn init(&mut self, header: &Header) -> Result<()> {
        let tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        match stored_header(&tx)? {
            Some(current) if current == *header => return Ok(()),
            Some(_) => return Err(invalid("the hub already holds a vault")),
            None => set_meta(&tx, "header", &header.to_bytes())?,
        }
        tx.commit()?;
        Ok(())
    }

    pub fn pull(&self, since: u64) -> Result<Pull> {
        let tx = self.db.unchecked_transaction()?;
        let seq = current_seq(&tx)?;
        let mut sizes: Vec<(u64, usize)> = {
            let mut statement =
                tx.prepare("SELECT seq, length(blob) FROM records WHERE seq > ?1 ORDER BY seq LIMIT ?2")?;
            let rows = statement.query_map(params![since as i64, PAGE], |row| {
                Ok((row.get::<_, i64>(0)? as u64, row.get::<_, i64>(1)? as usize))
            })?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        let blobs: Vec<(u64, BlobChange)> = {
            let mut statement =
                tx.prepare("SELECT seq, id, epoch, data IS NULL FROM blobs WHERE seq > ?1 ORDER BY seq LIMIT ?2")?;
            let rows = statement.query_map(params![since as i64, PAGE], |row| {
                Ok((
                    row.get::<_, i64>(0)? as u64,
                    BlobChange { id: row.get(1)?, epoch: row.get::<_, i64>(2)? as u32, deleted: row.get(3)? },
                ))
            })?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        sizes.extend(blobs.iter().map(|(seq, _)| (*seq, 0)));
        sizes.sort_unstable();
        let mut next = since;
        let mut bytes = 0;
        for (index, (change, size)) in sizes.iter().enumerate() {
            if index == PAGE as usize || (index > 0 && bytes + size > PAGE_BYTES) {
                break;
            }
            bytes += size;
            next = *change;
        }
        if sizes.is_empty() {
            next = seq.max(since);
        }
        let records: Vec<Record> = {
            let mut statement =
                tx.prepare("SELECT id, rev, epoch, blob FROM records WHERE seq > ?1 AND seq <= ?2 ORDER BY seq")?;
            let rows = statement.query_map(params![since as i64, next as i64], |row| {
                Ok(Record {
                    id: row.get(0)?,
                    rev: row.get::<_, i64>(1)? as u64,
                    epoch: row.get::<_, i64>(2)? as u32,
                    blob: row.get(3)?,
                })
            })?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        Ok(Pull {
            hub: self.id,
            seq,
            header: stored_header(&tx)?,
            records,
            blobs: blobs.into_iter().filter(|(change, _)| *change <= next).map(|(_, blob)| blob).collect(),
            next,
            more: next < seq,
        })
    }

    pub fn push(&mut self, epoch: u32, records: &[Record]) -> Result<Vec<Outcome>> {
        let tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        check_epoch(&tx, epoch)?;
        let mut seen = BTreeSet::new();
        for record in records {
            if record.epoch != epoch || record.blob.len() > MAX_RECORD || !seen.insert(record.id) {
                return Err(invalid("malformed push"));
            }
        }
        let mut outcomes = Vec::with_capacity(records.len());
        for record in records {
            match load_record(&tx, record.id)? {
                Some(current) if current.rev != record.rev => outcomes.push(Outcome::Conflict(current)),
                current => {
                    let rev = current.map_or(0, |current| current.rev) + 1;
                    let seq = next_seq(&tx)?;
                    tx.execute(
                        "INSERT OR REPLACE INTO records (id, rev, epoch, blob, seq) VALUES (?1, ?2, ?3, ?4, ?5)",
                        params![record.id, rev as i64, epoch, record.blob, seq as i64],
                    )?;
                    outcomes.push(Outcome::Accepted { rev });
                }
            }
        }
        tx.commit()?;
        Ok(outcomes)
    }

    pub fn put_blob(&mut self, blob: &Blob) -> Result<()> {
        let tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        check_epoch(&tx, blob.epoch)?;
        if blob.data.len() > MAX_BLOB {
            return Err(invalid("the file is too large"));
        }
        let current: Option<(Option<Vec<u8>>, i64)> = tx
            .query_row("SELECT data, epoch FROM blobs WHERE id = ?1", [blob.id], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .optional()?;
        match current {
            Some((None, _)) => {}
            Some((Some(data), epoch)) if data == blob.data && epoch as u32 == blob.epoch => {}
            _ => {
                let seq = next_seq(&tx)?;
                tx.execute(
                    "INSERT OR REPLACE INTO blobs (id, epoch, data, seq) VALUES (?1, ?2, ?3, ?4)",
                    params![blob.id, blob.epoch, blob.data, seq as i64],
                )?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn drop_blobs(&mut self, ids: &[Id]) -> Result<()> {
        let tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let epoch = stored_header(&tx)?.ok_or_else(|| invalid("the hub holds no vault yet"))?.epoch;
        for id in ids {
            let deleted: Option<bool> = tx
                .query_row("SELECT data IS NULL FROM blobs WHERE id = ?1", [id], |row| row.get(0))
                .optional()?;
            if deleted != Some(true) {
                let seq = next_seq(&tx)?;
                tx.execute(
                    "INSERT OR REPLACE INTO blobs (id, epoch, data, seq) VALUES (?1, ?2, NULL, ?3)",
                    params![id, epoch, seq as i64],
                )?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn blob(&self, id: Id) -> Result<Option<Blob>> {
        let row: Option<(i64, Option<Vec<u8>>)> = self
            .db
            .query_row("SELECT epoch, data FROM blobs WHERE id = ?1", [id], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .optional()?;
        Ok(row.and_then(|(epoch, data)| data.map(|data| Blob { id, epoch: epoch as u32, data })))
    }

    pub fn rekey(&mut self, rekey: &Rekey) -> Result<RekeyOutcome> {
        let tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let current = stored_header(&tx)?.ok_or_else(|| invalid("the hub holds no vault yet"))?;
        if current_seq(&tx)? != rekey.base {
            return Ok(RekeyOutcome::Behind);
        }
        let epoch = rekey.header.epoch;
        if current.epoch.checked_add(1) != Some(epoch) {
            return Err(invalid("the new key epoch does not follow the current one"));
        }
        let stored: BTreeSet<Id> = ids(&tx, "SELECT id FROM records")?;
        let sent: BTreeSet<Id> = rekey.records.iter().map(|record| record.id).collect();
        let stored_blobs: BTreeSet<Id> = ids(&tx, "SELECT id FROM blobs WHERE data IS NOT NULL")?;
        let sent_blobs: BTreeSet<Id> = rekey.blobs.iter().map(|blob| blob.id).collect();
        if stored != sent
            || sent.len() != rekey.records.len()
            || stored_blobs != sent_blobs
            || sent_blobs.len() != rekey.blobs.len()
            || rekey.records.iter().any(|record| record.epoch != epoch || record.blob.len() > MAX_RECORD)
            || rekey.blobs.iter().any(|blob| blob.epoch != epoch || blob.data.len() > MAX_BLOB)
        {
            return Err(invalid("the re-encrypted vault does not match the hub"));
        }
        set_meta(&tx, "header", &rekey.header.to_bytes())?;
        let mut revs = Vec::with_capacity(rekey.records.len());
        for record in &rekey.records {
            let rev: i64 = tx.query_row("SELECT rev FROM records WHERE id = ?1", [record.id], |row| row.get(0))?;
            let rev = rev as u64 + 1;
            let seq = next_seq(&tx)?;
            tx.execute(
                "UPDATE records SET rev = ?2, epoch = ?3, blob = ?4, seq = ?5 WHERE id = ?1",
                params![record.id, rev as i64, epoch, record.blob, seq as i64],
            )?;
            revs.push((record.id, rev));
        }
        for blob in &rekey.blobs {
            let seq = next_seq(&tx)?;
            tx.execute(
                "UPDATE blobs SET epoch = ?2, data = ?3, seq = ?4 WHERE id = ?1",
                params![blob.id, epoch, blob.data, seq as i64],
            )?;
        }
        tx.execute("UPDATE blobs SET epoch = ?1 WHERE data IS NULL", [epoch])?;
        let seq = current_seq(&tx)?;
        tx.commit()?;
        Ok(RekeyOutcome::Done { seq, revs })
    }
}

fn meta(db: &Connection, key: &str) -> Result<Option<Vec<u8>>> {
    Ok(db.query_row("SELECT value FROM meta WHERE key = ?1", [key], |row| row.get(0)).optional()?)
}

fn set_meta(db: &Connection, key: &str, value: &[u8]) -> Result<()> {
    db.execute("INSERT OR REPLACE INTO meta (key, value) VALUES (?1, ?2)", params![key, value])?;
    Ok(())
}

fn stored_header(db: &Connection) -> Result<Option<Header>> {
    meta(db, "header")?.map(|bytes| Header::from_bytes(&bytes)).transpose()
}

fn check_epoch(tx: &Transaction<'_>, epoch: u32) -> Result<()> {
    match stored_header(tx)? {
        None => Err(invalid("the hub holds no vault yet")),
        Some(header) if header.epoch != epoch => Err(Error::StaleEpoch),
        Some(_) => Ok(()),
    }
}

fn current_seq(db: &Connection) -> Result<u64> {
    Ok(meta(db, "seq")?
        .map(|bytes| bytes.try_into().map(u64::from_be_bytes).map_err(|_| Error::Corrupt))
        .transpose()?
        .unwrap_or(0))
}

fn next_seq(tx: &Transaction<'_>) -> Result<u64> {
    let seq = current_seq(tx)? + 1;
    set_meta(tx, "seq", &seq.to_be_bytes())?;
    Ok(seq)
}

fn load_record(db: &Connection, id: Id) -> Result<Option<Record>> {
    db.query_row("SELECT rev, epoch, blob FROM records WHERE id = ?1", [id], |row| {
        Ok(Record { id, rev: row.get::<_, i64>(0)? as u64, epoch: row.get::<_, i64>(1)? as u32, blob: row.get(2)? })
    })
    .optional()
    .map_err(Error::from)
}

fn ids(db: &Connection, query: &str) -> Result<BTreeSet<Id>> {
    let mut statement = db.prepare(query)?;
    let rows = statement.query_map([], |row| row.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}
