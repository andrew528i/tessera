use std::collections::BTreeSet;
use std::path::Path;
use std::time::Duration;

use aws_lc_rs::digest;
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};

use crate::clock::{Clock, Stamp};
use crate::error::{Error, Result, invalid};
use crate::id::Id;
use crate::keys::Header;
use crate::protocol::{Blob, BlobState, MAX_BATCH, MAX_BLOB, MAX_RECORD, MAX_SIBLINGS, MAX_STATEMENTS, PAGE, Page, Version};
use crate::vector::{MAX_DEVICES, Relation, Vector};

const SCHEMA: &str = "
    PRAGMA journal_mode = WAL;
    PRAGMA synchronous = FULL;
    CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value BLOB NOT NULL);
    CREATE TABLE IF NOT EXISTS generated (
        id BLOB PRIMARY KEY,
        epoch INTEGER NOT NULL,
        blob BLOB NOT NULL,
        created INTEGER NOT NULL
    );
";

const MESH: &str = "
    CREATE TABLE IF NOT EXISTS versions (
        id BLOB NOT NULL,
        hash BLOB NOT NULL,
        vector BLOB NOT NULL,
        epoch INTEGER NOT NULL,
        blob BLOB NOT NULL,
        seq INTEGER NOT NULL UNIQUE,
        source TEXT,
        PRIMARY KEY (id, hash)
    );
    CREATE TABLE IF NOT EXISTS blobs (
        id BLOB PRIMARY KEY,
        epoch INTEGER NOT NULL,
        data BLOB,
        deleted INTEGER NOT NULL,
        seq INTEGER NOT NULL UNIQUE,
        source TEXT
    );
    CREATE TABLE IF NOT EXISTS cursors (
        peer TEXT PRIMARY KEY,
        log BLOB NOT NULL,
        seq INTEGER NOT NULL,
        seen INTEGER NOT NULL
    );
    CREATE TABLE IF NOT EXISTS statements (digest BLOB PRIMARY KEY, body BLOB NOT NULL);
    CREATE TABLE IF NOT EXISTS orphans (digest BLOB PRIMARY KEY, header BLOB NOT NULL);
    CREATE TABLE IF NOT EXISTS authored (digest BLOB PRIMARY KEY, body BLOB NOT NULL, at INTEGER NOT NULL);
";

const SCHEMA_VERSION: u64 = 3;
const MAX_AUTHORED: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Row {
    pub id: Id,
    pub hash: Vec<u8>,
    pub vector: Vector,
    pub epoch: u32,
    pub blob: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BlobRow {
    pub id: Id,
    pub epoch: u32,
    pub data: Option<Vec<u8>>,
    pub deleted: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Applied {
    pub versions: usize,
    pub blobs: usize,
    pub rejected: Vec<String>,
}

pub(crate) fn open(path: &Path) -> Result<Connection> {
    let mut db = Connection::open(path)?;
    db.busy_timeout(Duration::from_secs(10))?;
    db.execute_batch(SCHEMA)?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if meta(&tx, "device")?.is_none() {
        set_meta(&tx, "device", Id::random()?.as_bytes())?;
    }
    if number(&tx, "schema")? < SCHEMA_VERSION {
        migrate(&tx)?;
    }
    tx.commit()?;
    Ok(db)
}

fn migrate(tx: &Transaction<'_>) -> Result<()> {
    let legacy = has_table(tx, "records")?;
    if legacy {
        if has_table(tx, "blobs")? {
            tx.execute_batch("ALTER TABLE blobs RENAME TO legacy_blobs;")?;
        } else {
            tx.execute_batch("CREATE TABLE legacy_blobs (id BLOB PRIMARY KEY, epoch INTEGER, data BLOB, deleted INTEGER);")?;
        }
    }
    tx.execute_batch(MESH)?;
    if meta(tx, "log")?.is_none() {
        set_meta(tx, "log", Id::random()?.as_bytes())?;
    }
    if legacy {
        let hub = meta(tx, "hub")?.map(|bytes| Id::from_slice(&bytes)).transpose()?;
        let me = device(tx)?;
        let rows: Vec<(Id, i64, u32, Vec<u8>, bool)> = {
            let mut statement = tx.prepare("SELECT id, rev, epoch, blob, dirty FROM records")?;
            let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        for (id, rev, epoch, blob, dirty) in rows {
            let mut vector = Vector::default();
            if let (Some(hub), true) = (hub, rev > 0) {
                vector = [(hub, rev as u64)].into_iter().collect();
            }
            if dirty || vector.is_empty() {
                vector.advance(me)?;
                set_number(tx, "counter", 1)?;
            }
            store_version(tx, &Version { id, vector, epoch, blob }, None)?;
        }
        let blobs: Vec<(Id, u32, Option<Vec<u8>>, bool)> = {
            let mut statement = tx.prepare("SELECT id, epoch, data, deleted FROM legacy_blobs")?;
            let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        for (id, epoch, data, deleted) in blobs {
            let seq = next_seq(tx)?;
            tx.execute(
                "INSERT INTO blobs (id, epoch, data, deleted, seq, source) VALUES (?1, ?2, ?3, ?4, ?5, NULL)",
                params![id, epoch, if deleted { None } else { data }, deleted, seq as i64],
            )?;
        }
        tx.execute_batch("DROP TABLE records; DROP TABLE legacy_blobs; DROP TABLE IF EXISTS fetched;")?;
        for key in ["cursor", "hub"] {
            tx.execute("DELETE FROM meta WHERE key = ?1", [key])?;
        }
    }
    set_number(tx, "schema", SCHEMA_VERSION)
}

fn has_table(db: &Connection, name: &str) -> Result<bool> {
    let found: Option<i64> =
        db.query_row("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1", [name], |row| row.get(0)).optional()?;
    Ok(found.is_some())
}

pub(crate) fn meta(db: &Connection, key: &str) -> Result<Option<Vec<u8>>> {
    Ok(db.query_row("SELECT value FROM meta WHERE key = ?1", [key], |row| row.get(0)).optional()?)
}

pub(crate) fn set_meta(db: &Connection, key: &str, value: &[u8]) -> Result<()> {
    db.execute("INSERT OR REPLACE INTO meta (key, value) VALUES (?1, ?2)", params![key, value])?;
    Ok(())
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

pub(crate) fn header(db: &Connection) -> Result<Option<Header>> {
    meta(db, "header")?.map(|bytes| Header::from_bytes(&bytes)).transpose()
}

pub(crate) fn set_header(db: &Connection, header: &Header) -> Result<()> {
    set_meta(db, "header", &header.to_bytes())
}

pub(crate) fn device(db: &Connection) -> Result<Id> {
    Id::from_slice(&meta(db, "device")?.ok_or(Error::Corrupt)?)
}

pub(crate) fn log(db: &Connection) -> Result<Id> {
    Id::from_slice(&meta(db, "log")?.ok_or(Error::Corrupt)?)
}

pub(crate) fn seq(db: &Connection) -> Result<u64> {
    number(db, "seq")
}

pub(crate) fn stamp_vector(db: &Connection, mut vector: Vector, siblings: &[Row]) -> Result<Vector> {
    let device = device(db)?;
    let seen = siblings.iter().map(|row| row.vector.get(device)).chain([vector.get(device), number(db, "counter")?]).max().unwrap_or(0);
    let counter = seen.checked_add(1).ok_or(Error::Corrupt)?;
    set_number(db, "counter", counter)?;
    vector.set(device, counter);
    Ok(vector)
}

fn next_seq(db: &Connection) -> Result<u64> {
    let seq = number(db, "seq")?.checked_add(1).ok_or(Error::Corrupt)?;
    set_number(db, "seq", seq)?;
    Ok(seq)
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

pub(crate) fn hash(blob: &[u8]) -> Vec<u8> {
    digest::digest(&digest::SHA256, blob).as_ref().to_vec()
}

type Stored = (Id, Vec<u8>, Vec<u8>, u32, Vec<u8>);

fn row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Stored> {
    Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?))
}

fn decode((id, hash, vector, epoch, blob): Stored) -> Result<Row> {
    Ok(Row { id, hash, vector: Vector::from_bytes(&vector)?, epoch, blob })
}

pub(crate) fn siblings(db: &Connection, id: Id) -> Result<Vec<Row>> {
    let mut statement = db.prepare("SELECT id, hash, vector, epoch, blob FROM versions WHERE id = ?1 ORDER BY hash")?;
    let rows = statement.query_map([id], row)?.collect::<rusqlite::Result<Vec<_>>>()?;
    rows.into_iter().map(decode).collect()
}

pub(crate) fn all_rows(db: &Connection) -> Result<Vec<Row>> {
    let mut statement = db.prepare("SELECT id, hash, vector, epoch, blob FROM versions ORDER BY id, hash")?;
    let rows = statement.query_map([], row)?.collect::<rusqlite::Result<Vec<_>>>()?;
    rows.into_iter().map(decode).collect()
}

fn insert_version(db: &Connection, version: &Version, source: Option<&str>) -> Result<()> {
    let seq = next_seq(db)?;
    db.execute(
        "INSERT INTO versions (id, hash, vector, epoch, blob, seq, source) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![version.id, hash(&version.blob), version.vector.to_bytes(), version.epoch, version.blob, seq as i64, source],
    )?;
    Ok(())
}

pub(crate) fn check_version(version: &Version) -> Result<()> {
    if version.vector.is_empty() || version.epoch == 0 || version.blob.is_empty() || version.blob.len() > MAX_RECORD {
        return Err(invalid("a malformed version was offered"));
    }
    Ok(())
}

fn delete_version(db: &Connection, id: Id, hash: &[u8]) -> Result<()> {
    db.execute("DELETE FROM versions WHERE id = ?1 AND hash = ?2", params![id, hash])?;
    Ok(())
}

pub(crate) fn newest_hash(db: &Connection, id: Id) -> Result<Option<Vec<u8>>> {
    Ok(db.query_row("SELECT hash FROM versions WHERE id = ?1 ORDER BY seq DESC LIMIT 1", [id], |row| row.get(0)).optional()?)
}

pub(crate) fn ids_since(db: &Connection, since: u64) -> Result<BTreeSet<Id>> {
    let mut statement = db.prepare("SELECT DISTINCT id FROM versions WHERE seq > ?1")?;
    let rows = statement.query_map([since as i64], |row| row.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub(crate) fn count_since(db: &Connection, since: u64) -> Result<usize> {
    let count: i64 = db.query_row("SELECT COUNT(*) FROM versions WHERE seq > ?1", [since as i64], |row| row.get(0))?;
    Ok(count as usize)
}

pub(crate) fn shuffle_since(db: &Connection, since: u64) -> Result<()> {
    let rows: Vec<(Id, Vec<u8>, i64)> = {
        let mut statement = db.prepare("SELECT id, hash, seq FROM versions WHERE seq > ?1")?;
        let rows = statement.query_map([since as i64], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    let mut seqs: Vec<i64> = rows.iter().map(|(_, _, seq)| *seq).collect();
    for index in (1..seqs.len()).rev() {
        seqs.swap(index, crate::hidden::random_below(index + 1)?);
    }
    for (id, hash, seq) in &rows {
        db.execute("UPDATE versions SET seq = ?3 WHERE id = ?1 AND hash = ?2", params![id, hash, -seq])?;
    }
    for ((id, hash, _), seq) in rows.iter().zip(seqs) {
        db.execute("UPDATE versions SET seq = ?3 WHERE id = ?1 AND hash = ?2", params![id, hash, seq])?;
    }
    Ok(())
}

pub(crate) fn collapse_copies(db: &Connection, outer: &crate::crypto::Key, id: Id) -> Result<()> {
    let rows = siblings(db, id)?;
    if rows.len() < 2 {
        return Ok(());
    }
    let mut kept: Vec<zeroize::Zeroizing<Vec<u8>>> = Vec::new();
    for row in rows {
        let Ok(inner) = crate::hidden::outer_open(outer, row.epoch, row.id, &row.blob) else { continue };
        if kept.iter().any(|known| known.as_slice() == inner.as_slice()) {
            delete_version(db, id, &row.hash)?;
        } else {
            kept.push(inner);
        }
    }
    Ok(())
}

pub(crate) fn store_version(db: &Connection, version: &Version, source: Option<&str>) -> Result<bool> {
    check_version(version)?;
    let incoming = hash(&version.blob);
    let siblings = siblings(db, version.id)?;
    let mut joined;
    let version = match siblings.iter().find(|sibling| sibling.hash == incoming) {
        Some(twin) if !twin.vector.covers(&version.vector) => {
            joined = version.clone();
            joined.vector.join(&twin.vector);
            &joined
        }
        _ => version,
    };
    if version.vector.len() > MAX_DEVICES {
        return Err(invalid("an entry was edited on more devices than a vault can hold"));
    }
    let mut dominated = Vec::new();
    let mut kept = 0;
    for sibling in siblings {
        match sibling.vector.relation(&version.vector) {
            Relation::Newer => return Ok(false),
            Relation::Equal if sibling.hash <= incoming => return Ok(false),
            Relation::Equal | Relation::Older => dominated.push(sibling.hash),
            Relation::Concurrent => kept += 1,
        }
    }
    if kept >= MAX_SIBLINGS {
        return Err(invalid("an entry has too many concurrent versions"));
    }
    for hash in dominated {
        db.execute("DELETE FROM versions WHERE id = ?1 AND hash = ?2", params![version.id, hash])?;
    }
    insert_version(db, version, source)?;
    Ok(true)
}

fn blob_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<BlobRow> {
    Ok(BlobRow { id: row.get(0)?, epoch: row.get(1)?, data: row.get(2)?, deleted: row.get(3)? })
}

pub(crate) fn load_blob(db: &Connection, id: Id) -> Result<Option<BlobRow>> {
    Ok(db.query_row("SELECT id, epoch, data, deleted FROM blobs WHERE id = ?1", [id], blob_row).optional()?)
}

pub(crate) fn blobs(db: &Connection, condition: &str) -> Result<Vec<BlobRow>> {
    let mut statement = db.prepare(&format!("SELECT id, epoch, data, deleted FROM blobs WHERE {condition} ORDER BY id"))?;
    let rows = statement.query_map([], blob_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub(crate) fn put_blob(db: &Connection, id: Id, epoch: u32, data: Vec<u8>) -> Result<()> {
    let seq = next_seq(db)?;
    db.execute(
        "INSERT OR REPLACE INTO blobs (id, epoch, data, deleted, seq, source) VALUES (?1, ?2, ?3, 0, ?4, NULL)",
        params![id, epoch, data, seq as i64],
    )?;
    Ok(())
}

pub(crate) fn drop_blob(db: &Connection, id: Id, epoch: u32) -> Result<()> {
    if load_blob(db, id)?.is_some_and(|row| row.deleted) {
        return Ok(());
    }
    let seq = next_seq(db)?;
    db.execute(
        "INSERT OR REPLACE INTO blobs (id, epoch, data, deleted, seq, source) VALUES (?1, ?2, NULL, 1, ?3, NULL)",
        params![id, epoch, seq as i64],
    )?;
    Ok(())
}

pub(crate) fn store_blob_state(db: &Connection, state: &BlobState, source: Option<&str>) -> Result<bool> {
    if state.epoch == 0 {
        return Err(invalid("a malformed file state was offered"));
    }
    let local = load_blob(db, state.id)?;
    let (epoch, deleted) = match &local {
        Some(local) if local.deleted => return Ok(false),
        Some(_) if state.deleted => (state.epoch, true),
        Some(local) if state.epoch <= local.epoch => return Ok(false),
        _ => (state.epoch, state.deleted),
    };
    let seq = next_seq(db)?;
    db.execute(
        "INSERT OR REPLACE INTO blobs (id, epoch, data, deleted, seq, source) VALUES (?1, ?2, NULL, ?3, ?4, ?5)",
        params![state.id, epoch, deleted, seq as i64, source],
    )?;
    Ok(true)
}

pub(crate) fn store_blob_data(db: &Connection, blob: &Blob) -> Result<bool> {
    if blob.data.is_empty() || blob.data.len() > MAX_BLOB {
        return Err(invalid("a malformed file was offered"));
    }
    let changed = db.execute(
        "UPDATE blobs SET data = ?3 WHERE id = ?1 AND epoch = ?2 AND deleted = 0 AND data IS NULL",
        params![blob.id, blob.epoch, blob.data],
    )?;
    Ok(changed > 0)
}

pub(crate) fn blob_data(db: &Connection, id: Id) -> Result<Option<Blob>> {
    Ok(load_blob(db, id)?.and_then(|row| row.data.filter(|_| !row.deleted).map(|data| Blob { id: row.id, epoch: row.epoch, data })))
}

pub(crate) fn missing_blobs(db: &Connection) -> Result<Vec<Id>> {
    Ok(blobs(db, MISSING_BLOBS)?.into_iter().map(|row| row.id).collect())
}

pub(crate) fn page(db: &Connection, since: u64, peer: &str) -> Result<Page> {
    let mut changes: Vec<(u64, Option<Version>, Option<BlobState>)> = Vec::new();
    {
        let mut statement = db.prepare(
            "SELECT seq, id, vector, epoch, blob FROM versions WHERE seq > ?1 AND source IS NOT ?2 ORDER BY seq LIMIT ?3",
        )?;
        let rows = statement.query_map(params![since as i64, peer, (PAGE + 1) as i64], |row| {
            Ok((row.get::<_, i64>(0)? as u64, row.get::<_, Id>(1)?, row.get::<_, Vec<u8>>(2)?, row.get::<_, u32>(3)?, row.get::<_, Vec<u8>>(4)?))
        })?;
        for row in rows {
            let (seq, id, vector, epoch, blob) = row?;
            changes.push((seq, Some(Version { id, vector: Vector::from_bytes(&vector)?, epoch, blob }), None));
        }
    }
    {
        let mut statement =
            db.prepare("SELECT seq, id, epoch, deleted FROM blobs WHERE seq > ?1 AND source IS NOT ?2 ORDER BY seq LIMIT ?3")?;
        let rows = statement.query_map(params![since as i64, peer, (PAGE + 1) as i64], |row| {
            Ok((row.get::<_, i64>(0)? as u64, BlobState { id: row.get(1)?, epoch: row.get(2)?, deleted: row.get(3)? }))
        })?;
        for row in rows {
            let (seq, state) = row?;
            changes.push((seq, None, Some(state)));
        }
    }
    changes.sort_by_key(|(seq, _, _)| *seq);
    let current = seq(db)?;
    let mut page = Page { next: since, ..Page::default() };
    let mut bytes = 0;
    for (index, (seq, version, state)) in changes.into_iter().enumerate() {
        let size = version.as_ref().map_or(0, |version| version.blob.len());
        if index == PAGE || (index > 0 && bytes + size > MAX_BATCH) {
            page.more = true;
            return Ok(page);
        }
        bytes += size;
        page.next = seq;
        page.versions.extend(version);
        page.blobs.extend(state);
    }
    page.next = current.max(since);
    Ok(page)
}

pub(crate) fn check_page(page: &Page) -> Result<()> {
    let too_many = page.versions.len().saturating_add(page.blobs.len()) > PAGE;
    let bytes = page
        .versions
        .iter()
        .try_fold(0usize, |total, version| total.checked_add(version.blob.len()))
        .ok_or_else(|| invalid("an oversized sync batch was offered"))?;
    if too_many || bytes > MAX_BATCH {
        return Err(invalid("an oversized sync batch was offered"));
    }
    Ok(())
}

pub(crate) fn apply_page(db: &Connection, page: &Page, source: &str) -> Result<Applied> {
    let mut applied = Applied::default();
    let outer = header(db)?.map(|header| crate::hidden::outer_key_for(&header)).transpose()?;
    let mut stored = BTreeSet::new();
    for version in &page.versions {
        match store_version(db, version, Some(source)) {
            Ok(true) => {
                applied.versions += 1;
                stored.insert(version.id);
            }
            Ok(false) => {}
            Err(Error::Invalid(message)) => applied.rejected.push(message),
            Err(error) => return Err(error),
        }
    }
    if let Some(outer) = outer {
        for id in stored {
            collapse_copies(db, &outer, id)?;
        }
    }
    for state in &page.blobs {
        match store_blob_state(db, state, Some(source)) {
            Ok(true) => applied.blobs += 1,
            Ok(false) => {}
            Err(Error::Invalid(message)) => applied.rejected.push(message),
            Err(error) => return Err(error),
        }
    }
    Ok(applied)
}

pub(crate) fn cursor(db: &Connection, peer: &str) -> Result<Option<(Id, u64)>> {
    Ok(db
        .query_row("SELECT log, seq FROM cursors WHERE peer = ?1", [peer], |row| Ok((row.get::<_, Id>(0)?, row.get::<_, i64>(1)? as u64)))
        .optional()?)
}

pub(crate) fn set_cursor(db: &Connection, peer: &str, log: Id, seq: u64, now: u64) -> Result<()> {
    db.execute(
        "INSERT OR REPLACE INTO cursors (peer, log, seq, seen) VALUES (?1, ?2, ?3, ?4)",
        params![peer, log, seq as i64, now as i64],
    )?;
    Ok(())
}

pub(crate) fn seen(db: &Connection) -> Result<Vec<(String, u64)>> {
    let mut statement = db.prepare("SELECT peer, seen FROM cursors ORDER BY peer")?;
    let rows = statement.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)? as u64)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub(crate) fn position(db: &Connection, peer: &str, log: Id, seq: u64) -> Result<u64> {
    match cursor(db, peer)? {
        Some((known, at)) if known == log && at <= seq => Ok(at),
        _ => {
            db.execute("UPDATE versions SET source = NULL WHERE source = ?1", [peer])?;
            db.execute("UPDATE blobs SET source = NULL WHERE source = ?1", [peer])?;
            db.execute("DELETE FROM cursors WHERE peer = ?1", [peer])?;
            Ok(0)
        }
    }
}

pub(crate) fn adopt_header(db: &Connection, offered: &Header) -> Result<bool> {
    let Some(local) = header(db)? else {
        set_header(db, offered)?;
        return Ok(true);
    };
    if offered.vault != local.vault {
        return Err(invalid("that device holds a different vault"));
    }
    if !offered.supersedes(&local) {
        return Ok(false);
    }
    if !offered.follows(&local) {
        return Err(invalid("that device offers a vault header no key of this vault signed"));
    }
    if !offered.descends_from(&local) {
        db.execute("INSERT OR IGNORE INTO orphans (digest, header) VALUES (?1, ?2)", params![local.digest(), local.to_bytes()])?;
    }
    set_header(db, offered)?;
    Ok(true)
}

pub(crate) fn author(db: &Connection, statement: &[u8]) -> Result<()> {
    let Some((_, at)) = crate::members::claim_of(statement) else {
        return Ok(());
    };
    db.execute("INSERT OR IGNORE INTO authored (digest, body, at) VALUES (?1, ?2, ?3)", params![hash(statement), statement, at as i64])?;
    db.execute(
        "DELETE FROM authored WHERE digest NOT IN (SELECT digest FROM authored ORDER BY at DESC, digest LIMIT ?1)",
        [MAX_AUTHORED as i64],
    )?;
    Ok(())
}

pub(crate) fn authored(db: &Connection) -> Result<Vec<Vec<u8>>> {
    let mut statement = db.prepare("SELECT body FROM authored ORDER BY at, digest")?;
    let rows = statement.query_map([], |row| row.get(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

pub(crate) fn forget_authored(db: &Connection, statement: &[u8]) -> Result<()> {
    db.execute("DELETE FROM authored WHERE digest = ?1", [hash(statement)])?;
    Ok(())
}

pub(crate) fn orphans(db: &Connection) -> Result<Vec<Header>> {
    let mut statement = db.prepare("SELECT header FROM orphans ORDER BY digest")?;
    let rows = statement.query_map([], |row| row.get::<_, Vec<u8>>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
    rows.iter().map(|bytes| Header::from_bytes(bytes)).collect()
}

pub(crate) fn forget_orphan(db: &Connection, orphan: &Header) -> Result<()> {
    db.execute("DELETE FROM orphans WHERE digest = ?1", [orphan.digest()])?;
    Ok(())
}

pub(crate) fn statements(db: &Connection) -> Result<Vec<Vec<u8>>> {
    let mut statement = db.prepare("SELECT body FROM statements ORDER BY digest")?;
    let rows = statement.query_map([], |row| row.get::<_, Vec<u8>>(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub(crate) fn add_statement(db: &Connection, body: &[u8]) -> Result<bool> {
    let count: i64 = db.query_row("SELECT count(*) FROM statements", [], |row| row.get(0))?;
    if count as usize >= MAX_STATEMENTS {
        return Err(invalid("the device list is full"));
    }
    Ok(db.execute("INSERT OR IGNORE INTO statements (digest, body) VALUES (?1, ?2)", params![hash(body), body])? > 0)
}

pub(crate) fn remove_statements(db: &Connection, digests: &BTreeSet<Vec<u8>>) -> Result<()> {
    for digest in digests {
        db.execute("DELETE FROM statements WHERE digest = ?1", [digest])?;
    }
    Ok(())
}

pub(crate) fn collect_statements(db: &Connection) -> Result<()> {
    let header = header(db)?;
    if header.as_ref().is_none_or(Header::is_legacy) {
        return Ok(());
    }
    let statements = statements(db)?;
    let keep = crate::members::Members::compute(header.as_ref(), &statements).keep;
    let stale = statements
        .iter()
        .filter(|statement| crate::members::version(statement).is_none_or(|version| version <= crate::format::CURRENT))
        .map(|statement| hash(statement))
        .filter(|digest| !keep.contains(digest))
        .collect();
    remove_statements(db, &stale)
}

pub(crate) const MISSING_BLOBS: &str = "deleted = 0 AND data IS NULL";
pub(crate) const LIVE_BLOBS: &str = "deleted = 0 AND data IS NOT NULL";

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    fn db() -> (tempfile::TempDir, Connection) {
        let directory = tempfile::tempdir().unwrap();
        let db = open(&directory.path().join("replica.db")).unwrap();
        (directory, db)
    }

    fn vector(entries: &[(u8, u64)]) -> Vector {
        entries.iter().map(|(device, counter)| (Id([*device; 16]), *counter)).collect()
    }

    fn version(item: u8, entries: &[(u8, u64)], blob: &[u8]) -> Version {
        Version { id: Id([item; 16]), vector: vector(entries), epoch: 1, blob: blob.to_vec() }
    }

    fn blobs_of(db: &Connection, item: u8) -> Vec<Vec<u8>> {
        siblings(db, Id([item; 16])).unwrap().into_iter().map(|row| row.blob).collect()
    }

    #[test]
    fn newer_versions_replace_older_and_concurrent_ones_live_side_by_side() {
        let (_directory, db) = db();
        assert!(store_version(&db, &version(1, &[(1, 1)], b"first"), None).unwrap());
        assert!(store_version(&db, &version(1, &[(1, 2)], b"second"), None).unwrap());
        assert!(!store_version(&db, &version(1, &[(1, 1)], b"first"), None).unwrap(), "an older version is dropped");
        assert_eq!(blobs_of(&db, 1), [b"second".to_vec()]);
        assert!(store_version(&db, &version(1, &[(1, 1), (2, 1)], b"theirs"), None).unwrap());
        let mut both = blobs_of(&db, 1);
        both.sort();
        assert_eq!(both, [b"second".to_vec(), b"theirs".to_vec()]);
        assert!(store_version(&db, &version(1, &[(1, 2), (2, 1)], b"merged"), None).unwrap());
        assert_eq!(blobs_of(&db, 1), [b"merged".to_vec()]);
    }

    #[test]
    fn equal_vectors_keep_the_smaller_hash_on_every_device() {
        let (_directory, left) = db();
        let (_other, right) = db();
        let (a, b) = (version(2, &[(1, 1), (2, 1)], b"settled here"), version(2, &[(1, 1), (2, 1)], b"settled there"));
        store_version(&left, &a, None).unwrap();
        store_version(&left, &b, None).unwrap();
        store_version(&right, &b, None).unwrap();
        store_version(&right, &a, None).unwrap();
        assert_eq!(blobs_of(&left, 2), blobs_of(&right, 2));
        assert_eq!(blobs_of(&left, 2).len(), 1);
        let winner = if hash(&a.blob) < hash(&b.blob) { &a.blob } else { &b.blob };
        assert_eq!(&blobs_of(&left, 2)[0], winner);
    }

    #[test]
    fn identical_content_under_concurrent_vectors_becomes_one_version() {
        let (_directory, db) = db();
        assert!(store_version(&db, &version(4, &[(1, 1)], b"same"), None).unwrap());
        assert!(store_version(&db, &version(4, &[(2, 1)], b"same"), None).unwrap());
        let rows = siblings(&db, Id([4; 16])).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].vector, vector(&[(1, 1), (2, 1)]));
        assert!(!store_version(&db, &version(4, &[(2, 1)], b"same"), None).unwrap());

        let crowd = |offset: usize| -> Vector { (0..MAX_DEVICES).map(|device| (Id(((device + offset) as u128).to_be_bytes()), 1)).collect() };
        let first = Version { id: Id([5; 16]), vector: crowd(0), epoch: 1, blob: b"crowded".to_vec() };
        assert!(store_version(&db, &first, None).unwrap());
        assert!(store_version(&db, &Version { vector: crowd(MAX_DEVICES), ..first.clone() }, None).is_err(), "a join never outgrows a vector");
        assert_eq!(siblings(&db, first.id).unwrap()[0].vector, first.vector);
    }

    #[test]
    fn a_mesh_replica_from_the_previous_schema_gains_the_new_table() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("replica.db");
        {
            let db = open(&path).unwrap();
            store_version(&db, &version(1, &[(1, 1)], b"kept"), None).unwrap();
            db.execute_batch("DROP TABLE authored;").unwrap();
            set_number(&db, "schema", 2).unwrap();
        }
        let db = open(&path).unwrap();
        assert_eq!(number(&db, "schema").unwrap(), SCHEMA_VERSION);
        assert!(has_table(&db, "authored").unwrap());
        assert_eq!(blobs_of(&db, 1), [b"kept".to_vec()]);
    }

    #[test]
    fn oversized_rows_and_whole_batches_are_refused_without_losing_the_rest() {
        let (_directory, db) = db();
        let huge = Version { id: Id([7; 16]), vector: vector(&[(1, 1)]), epoch: 1, blob: vec![1; MAX_RECORD + 1] };
        let fine = version(8, &[(1, 1)], b"fine");
        let page = Page { versions: vec![huge, fine], blobs: Vec::new(), next: 1, more: false };
        assert!(check_page(&page).is_ok());
        let applied = apply_page(&db, &page, "peer").unwrap();
        assert_eq!(applied.versions, 1, "the valid row still lands");
        assert_eq!(applied.rejected.len(), 1, "the huge row is reported as rejected");
        assert_eq!(blobs_of(&db, 8), [b"fine".to_vec()]);
        assert!(blobs_of(&db, 7).is_empty());

        let many = Page {
            versions: (0..PAGE + 1).map(|index| version((index % 250) as u8, &[((index / 250) as u8 + 1, 1)], b"x")).collect(),
            blobs: Vec::new(),
            next: 1,
            more: false,
        };
        assert!(matches!(check_page(&many), Err(Error::Invalid(message)) if message.contains("batch")));
        let big = Page {
            versions: (0..3).map(|_| Version { id: Id([9; 16]), vector: vector(&[(1, 1)]), epoch: 1, blob: vec![0; MAX_RECORD] }).collect(),
            blobs: Vec::new(),
            next: 1,
            more: false,
        };
        assert!(matches!(check_page(&big), Err(Error::Invalid(message)) if message.contains("batch")));
    }

    #[test]
    fn malformed_and_runaway_versions_are_refused() {
        let (_directory, db) = db();
        assert!(store_version(&db, &Version { id: Id([1; 16]), vector: Vector::default(), epoch: 1, blob: b"x".to_vec() }, None).is_err());
        assert!(store_version(&db, &version(1, &[(1, 1)], b""), None).is_err());
        let mut zero = version(1, &[(1, 1)], b"x");
        zero.epoch = 0;
        assert!(store_version(&db, &zero, None).is_err());
        for device in 0..MAX_SIBLINGS as u8 {
            store_version(&db, &version(3, &[(device + 1, 1)], &[device]), None).unwrap();
        }
        assert!(store_version(&db, &version(3, &[(200, 1)], b"one too many"), None).is_err());
        let page = Page { versions: vec![version(3, &[(201, 1)], b"refused"), version(4, &[(1, 1)], b"fine")], blobs: Vec::new(), next: 2, more: false };
        let applied = apply_page(&db, &page, "peer").unwrap();
        assert_eq!(applied.versions, 1, "one refused version never blocks the rest of a page");
        assert_eq!(blobs_of(&db, 4), [b"fine".to_vec()]);
    }

    #[test]
    fn pages_skip_what_came_from_the_asking_device_and_keep_order() {
        let (_directory, db) = db();
        store_version(&db, &version(1, &[(1, 1)], b"local"), None).unwrap();
        store_version(&db, &version(2, &[(2, 1)], b"from peer"), Some("peer")).unwrap();
        store_blob_state(&db, &BlobState { id: Id([9; 16]), epoch: 1, deleted: false }, None).unwrap();
        let page = page(&db, 0, "peer").unwrap();
        assert_eq!(page.versions.iter().map(|version| version.blob.clone()).collect::<Vec<_>>(), [b"local".to_vec()]);
        assert_eq!(page.blobs.len(), 1);
        assert_eq!((page.next, page.more), (3, false), "the cursor moves past skipped rows too");
        let other = super::page(&db, 0, "other").unwrap();
        assert_eq!(other.versions.len(), 2);
        assert_eq!(super::page(&db, 3, "other").unwrap(), Page { next: 3, ..Page::default() });
    }

    #[test]
    fn pages_are_bounded() {
        let (_directory, db) = db();
        for index in 0..(PAGE + 3) {
            store_version(&db, &version((index % 250) as u8, &[((index / 250) as u8 + 1, 1)], &index.to_be_bytes()), None).unwrap();
        }
        let first = page(&db, 0, "peer").unwrap();
        assert!(first.more);
        assert_eq!(first.versions.len(), PAGE);
        assert_eq!(first.next, PAGE as u64);
        let rest = page(&db, first.next, "peer").unwrap();
        assert_eq!((rest.versions.len(), rest.more), (3, false));
    }

    #[test]
    fn file_states_only_move_forward() {
        let (_directory, db) = db();
        let id = Id([5; 16]);
        put_blob(&db, id, 1, b"sealed".to_vec()).unwrap();
        assert!(!store_blob_state(&db, &BlobState { id, epoch: 1, deleted: false }, None).unwrap());
        assert!(store_blob_state(&db, &BlobState { id, epoch: 2, deleted: false }, None).unwrap());
        assert_eq!(load_blob(&db, id).unwrap().unwrap().data, None, "a re-encrypted file is fetched again");
        assert_eq!(missing_blobs(&db).unwrap(), [id]);
        assert!(!store_blob_data(&db, &Blob { id, epoch: 1, data: b"old".to_vec() }).unwrap());
        assert!(store_blob_data(&db, &Blob { id, epoch: 2, data: b"new".to_vec() }).unwrap());
        assert!(store_blob_state(&db, &BlobState { id, epoch: 1, deleted: true }, None).unwrap());
        assert!(!store_blob_state(&db, &BlobState { id, epoch: 3, deleted: false }, None).unwrap(), "deleted is final");
        assert!(blob_data(&db, id).unwrap().is_none());
    }

    #[test]
    fn a_device_that_restarted_its_history_is_resent_everything() {
        let (_directory, db) = db();
        let log = Id([7; 16]);
        store_version(&db, &version(1, &[(1, 1)], b"from peer"), Some("peer")).unwrap();
        set_cursor(&db, "peer", log, 10, 1).unwrap();
        assert_eq!(position(&db, "peer", log, 12).unwrap(), 10);
        assert_eq!(page(&db, 0, "peer").unwrap().versions.len(), 0);
        assert_eq!(position(&db, "peer", log, 5).unwrap(), 0, "going back in history resets the cursor");
        assert_eq!(page(&db, 0, "peer").unwrap().versions.len(), 1, "and what came from it is offered again");
        set_cursor(&db, "peer", log, 10, 1).unwrap();
        assert_eq!(position(&db, "peer", Id([8; 16]), 50).unwrap(), 0);
    }

    #[test]
    fn headers_move_forward_and_losers_of_a_tie_are_kept() {
        let (_directory, db) = db();
        let (header, keys) = Header::create(b"pw", crate::crypto::test_kdf()).unwrap();
        assert!(adopt_header(&db, &header).unwrap());
        let (left, _) = header.rekey(&keys, b"left", crate::crypto::test_kdf()).unwrap();
        let (right, _) = header.rekey(&keys, b"right", crate::crypto::test_kdf()).unwrap();
        let (winner, loser) = if left.supersedes(&right) { (left, right) } else { (right, left) };
        assert!(adopt_header(&db, &loser).unwrap());
        assert!(!adopt_header(&db, &header).unwrap());
        assert!(adopt_header(&db, &winner).unwrap());
        assert_eq!(orphans(&db).unwrap(), std::slice::from_ref(&loser));
        assert_eq!(super::header(&db).unwrap(), Some(winner));
        let (stranger, _) = Header::create(b"pw", crate::crypto::test_kdf()).unwrap();
        assert!(adopt_header(&db, &stranger).is_err());
        forget_orphan(&db, &loser).unwrap();
        assert!(orphans(&db).unwrap().is_empty());
    }

    #[test]
    fn legacy_replicas_become_versions() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("replica.db");
        let me = Id([1; 16]);
        let hub = Id([2; 16]);
        {
            let db = Connection::open(&path).unwrap();
            db.execute_batch(
                "CREATE TABLE meta (key TEXT PRIMARY KEY, value BLOB NOT NULL);
                 CREATE TABLE records (id BLOB PRIMARY KEY, rev INTEGER NOT NULL, epoch INTEGER NOT NULL, blob BLOB NOT NULL, dirty INTEGER NOT NULL);
                 CREATE TABLE blobs (id BLOB PRIMARY KEY, epoch INTEGER NOT NULL, data BLOB, dirty INTEGER NOT NULL, deleted INTEGER NOT NULL);
                 CREATE TABLE fetched (id BLOB PRIMARY KEY, rev INTEGER NOT NULL, epoch INTEGER NOT NULL, blob BLOB NOT NULL);",
            )
            .unwrap();
            set_meta(&db, "device", me.as_bytes()).unwrap();
            set_meta(&db, "hub", hub.as_bytes()).unwrap();
            set_number(&db, "cursor", 40).unwrap();
            for (id, rev, dirty) in [(1u8, 7i64, false), (2, 9, true), (3, 0, true)] {
                db.execute("INSERT INTO records VALUES (?1, ?2, 1, ?3, ?4)", params![Id([id; 16]), rev, vec![id], dirty]).unwrap();
            }
            db.execute("INSERT INTO blobs VALUES (?1, 1, ?2, 0, 0)", params![Id([4; 16]), b"file".to_vec()]).unwrap();
            db.execute("INSERT INTO blobs VALUES (?1, 1, NULL, 0, 1)", params![Id([5; 16])]).unwrap();
            db.execute("INSERT INTO blobs VALUES (?1, 1, NULL, 0, 0)", params![Id([6; 16])]).unwrap();
        }
        let db = open(&path).unwrap();
        let vectors: BTreeMap<Id, Vector> = all_rows(&db).unwrap().into_iter().map(|row| (row.id, row.vector)).collect();
        assert_eq!(vectors[&Id([1; 16])], [(hub, 7)].into_iter().collect());
        assert_eq!(vectors[&Id([2; 16])], [(hub, 9), (me, 1)].into_iter().collect());
        assert_eq!(vectors[&Id([3; 16])], [(me, 1)].into_iter().collect());
        assert_eq!(blob_data(&db, Id([4; 16])).unwrap().unwrap().data, b"file");
        assert!(load_blob(&db, Id([5; 16])).unwrap().unwrap().deleted);
        assert_eq!(missing_blobs(&db).unwrap(), [Id([6; 16])]);
        assert!(meta(&db, "cursor").unwrap().is_none() && meta(&db, "hub").unwrap().is_none());
        assert!(!has_table(&db, "records").unwrap() && !has_table(&db, "fetched").unwrap());
        assert_eq!(device(&db).unwrap(), me);
        drop(db);
        let reopened = open(&path).unwrap();
        assert_eq!(all_rows(&reopened).unwrap().len(), 3, "migration runs once");
    }
}
