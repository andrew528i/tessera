use std::path::Path;
use std::time::Duration;

use rusqlite::{Connection, OptionalExtension, params};

use crate::clock::{Clock, Stamp};
use crate::error::{Error, Result};
use crate::id::Id;
use crate::keys::Header;
use crate::protocol::Record;

const SCHEMA: &str = "
    PRAGMA journal_mode = WAL;
    PRAGMA synchronous = FULL;
    CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value BLOB NOT NULL);
    CREATE TABLE IF NOT EXISTS records (
        id BLOB PRIMARY KEY,
        rev INTEGER NOT NULL,
        epoch INTEGER NOT NULL,
        blob BLOB NOT NULL,
        dirty INTEGER NOT NULL
    );
    CREATE TABLE IF NOT EXISTS blobs (
        id BLOB PRIMARY KEY,
        epoch INTEGER NOT NULL,
        data BLOB,
        dirty INTEGER NOT NULL,
        deleted INTEGER NOT NULL
    );
    CREATE TABLE IF NOT EXISTS fetched (
        id BLOB PRIMARY KEY,
        rev INTEGER NOT NULL,
        epoch INTEGER NOT NULL,
        blob BLOB NOT NULL
    );
    CREATE TABLE IF NOT EXISTS generated (
        id BLOB PRIMARY KEY,
        epoch INTEGER NOT NULL,
        blob BLOB NOT NULL,
        created INTEGER NOT NULL
    );
";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Row {
    pub id: Id,
    pub rev: u64,
    pub epoch: u32,
    pub blob: Vec<u8>,
    pub dirty: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BlobRow {
    pub id: Id,
    pub epoch: u32,
    pub data: Option<Vec<u8>>,
    pub dirty: bool,
    pub deleted: bool,
}

pub(crate) fn open(path: &Path) -> Result<Connection> {
    let db = Connection::open(path)?;
    db.busy_timeout(Duration::from_secs(10))?;
    db.execute_batch(SCHEMA)?;
    if meta(&db, "device")?.is_none() {
        db.execute(
            "INSERT OR IGNORE INTO meta (key, value) VALUES ('device', ?1)",
            [Id::random()?],
        )?;
    }
    Ok(db)
}

pub(crate) fn meta(db: &Connection, key: &str) -> Result<Option<Vec<u8>>> {
    Ok(db.query_row("SELECT value FROM meta WHERE key = ?1", [key], |row| row.get(0)).optional()?)
}

pub(crate) fn set_meta(db: &Connection, key: &str, value: &[u8]) -> Result<()> {
    db.execute("INSERT OR REPLACE INTO meta (key, value) VALUES (?1, ?2)", params![key, value])?;
    Ok(())
}

pub(crate) fn header(db: &Connection) -> Result<Option<Header>> {
    meta(db, "header")?.map(|bytes| Header::from_bytes(&bytes)).transpose()
}

pub(crate) fn set_header(db: &Connection, header: &Header) -> Result<()> {
    set_meta(db, "header", &header.to_bytes())
}

pub(crate) fn device(db: &Connection) -> Result<Id> {
    Id::from_slice(&meta(db, "device")?.ok_or(Error::Corrupt)?)
}

pub(crate) fn number(db: &Connection, key: &str) -> Result<u64> {
    Ok(meta(db, key)?
        .map(|bytes| bytes.try_into().map(u64::from_be_bytes).map_err(|_| Error::Corrupt))
        .transpose()?
        .unwrap_or(0))
}

pub(crate) fn set_number(db: &Connection, key: &str, value: u64) -> Result<()> {
    set_meta(db, key, &value.to_be_bytes())
}

pub(crate) fn tick(db: &Connection, now: u64) -> Result<Stamp> {
    let mut clock = clock(db)?;
    let stamp = clock.tick(now);
    store_clock(db, &clock)?;
    Ok(stamp)
}

pub(crate) fn observe(db: &Connection, stamp: Stamp) -> Result<()> {
    let mut clock = clock(db)?;
    let before = clock;
    clock.observe(stamp);
    if clock != before {
        store_clock(db, &clock)?;
    }
    Ok(())
}

fn clock(db: &Connection) -> Result<Clock> {
    let mut clock = Clock::new(device(db)?);
    clock.millis = number(db, "clock.millis")?;
    clock.counter = u32::try_from(number(db, "clock.counter")?).map_err(|_| Error::Corrupt)?;
    Ok(clock)
}

fn store_clock(db: &Connection, clock: &Clock) -> Result<()> {
    set_number(db, "clock.millis", clock.millis)?;
    set_number(db, "clock.counter", u64::from(clock.counter))
}

pub(crate) fn data_version(db: &Connection) -> Result<i64> {
    Ok(db.query_row("PRAGMA data_version", [], |row| row.get(0))?)
}

fn row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Row> {
    Ok(Row {
        id: row.get(0)?,
        rev: row.get::<_, i64>(1)? as u64,
        epoch: row.get::<_, i64>(2)? as u32,
        blob: row.get(3)?,
        dirty: row.get(4)?,
    })
}

pub(crate) fn load(db: &Connection, id: Id) -> Result<Option<Row>> {
    Ok(db.query_row("SELECT id, rev, epoch, blob, dirty FROM records WHERE id = ?1", [id], row).optional()?)
}

pub(crate) fn rows(db: &Connection, dirty_only: bool) -> Result<Vec<Row>> {
    let query = if dirty_only {
        "SELECT id, rev, epoch, blob, dirty FROM records WHERE dirty = 1"
    } else {
        "SELECT id, rev, epoch, blob, dirty FROM records"
    };
    let mut statement = db.prepare(query)?;
    let rows = statement.query_map([], row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub(crate) fn store(db: &Connection, row: &Row) -> Result<()> {
    db.execute(
        "INSERT OR REPLACE INTO records (id, rev, epoch, blob, dirty) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![row.id, row.rev as i64, row.epoch, row.blob, row.dirty],
    )?;
    Ok(())
}

fn record(row: &rusqlite::Row<'_>) -> rusqlite::Result<Record> {
    Ok(Record {
        id: row.get(0)?,
        rev: row.get::<_, i64>(1)? as u64,
        epoch: row.get::<_, i64>(2)? as u32,
        blob: row.get(3)?,
    })
}

pub(crate) fn fetched(db: &Connection) -> Result<Vec<Record>> {
    let mut statement = db.prepare("SELECT id, rev, epoch, blob FROM fetched")?;
    let records = statement.query_map([], record)?;
    Ok(records.collect::<rusqlite::Result<_>>()?)
}

pub(crate) fn fetched_rev(db: &Connection, id: Id) -> Result<Option<u64>> {
    Ok(db
        .query_row("SELECT rev FROM fetched WHERE id = ?1", [id], |row| row.get::<_, i64>(0))
        .optional()?
        .map(|rev| rev as u64))
}

pub(crate) fn stage(db: &Connection, record: &Record) -> Result<()> {
    db.execute(
        "INSERT OR REPLACE INTO fetched (id, rev, epoch, blob) VALUES (?1, ?2, ?3, ?4)",
        params![record.id, record.rev as i64, record.epoch, record.blob],
    )?;
    Ok(())
}

pub(crate) fn clear_fetched(db: &Connection) -> Result<()> {
    db.execute("DELETE FROM fetched", [])?;
    Ok(())
}

fn blob_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<BlobRow> {
    Ok(BlobRow {
        id: row.get(0)?,
        epoch: row.get::<_, i64>(1)? as u32,
        data: row.get(2)?,
        dirty: row.get(3)?,
        deleted: row.get(4)?,
    })
}

pub(crate) fn load_blob(db: &Connection, id: Id) -> Result<Option<BlobRow>> {
    Ok(db.query_row("SELECT id, epoch, data, dirty, deleted FROM blobs WHERE id = ?1", [id], blob_row).optional()?)
}

pub(crate) fn blobs(db: &Connection, condition: &str) -> Result<Vec<BlobRow>> {
    let mut statement = db.prepare(&format!("SELECT id, epoch, data, dirty, deleted FROM blobs WHERE {condition}"))?;
    let rows = statement.query_map([], blob_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub(crate) fn store_blob(db: &Connection, blob: &BlobRow) -> Result<()> {
    db.execute(
        "INSERT OR REPLACE INTO blobs (id, epoch, data, dirty, deleted) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![blob.id, blob.epoch, blob.data, blob.dirty, blob.deleted],
    )?;
    Ok(())
}

pub(crate) const DIRTY_BLOBS: &str = "dirty = 1 AND deleted = 0 AND data IS NOT NULL";
pub(crate) const DROPPED_BLOBS: &str = "dirty = 1 AND deleted = 1";
pub(crate) const MISSING_BLOBS: &str = "deleted = 0 AND data IS NULL";
pub(crate) const LIVE_BLOBS: &str = "deleted = 0 AND data IS NOT NULL";
