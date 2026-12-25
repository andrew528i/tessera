use std::future::Future;
use std::path::Path;

use rusqlite::{Connection, TransactionBehavior};

use crate::clock::now_millis;
use crate::error::{Error, Result, invalid};
use crate::id::Id;
use crate::journal;
use crate::keys::Header;
use crate::members::{Members, digest_of};
use crate::protocol::{Blob, Hello, Page, Welcome, MAX_BATCH, MAX_STATEMENT};
pub use crate::replica::Applied;
use crate::replica;

pub trait Remote {
    fn hello(&mut self, hello: Hello) -> impl Future<Output = Result<Welcome>> + Send;
    fn statements(&mut self, header: Option<Header>, statements: Vec<Vec<u8>>) -> impl Future<Output = Result<()>> + Send;
    fn pull(&mut self, since: u64) -> impl Future<Output = Result<Page>> + Send;
    fn push(&mut self, log: Id, page: Page) -> impl Future<Output = Result<Applied>> + Send;
    fn blob(&mut self, id: Id) -> impl Future<Output = Result<Option<Blob>>> + Send;
    fn put_blob(&mut self, blob: Blob) -> impl Future<Output = Result<()>> + Send;
    fn missing(&mut self) -> impl Future<Output = Result<Vec<Id>>> + Send;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub received: usize,
    pub sent: usize,
    pub files: usize,
}

pub struct Replica {
    db: Connection,
    journal: journal::Journal,
}

impl Replica {
    pub fn open(path: &Path) -> Result<Self> {
        Self::open_with_logs(path, None)
    }

    pub fn open_with_logs(path: &Path, logs: Option<&Path>) -> Result<Self> {
        let folder = match logs {
            Some(folder) => folder.to_owned(),
            None => path
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
                .unwrap_or_else(|| Path::new("."))
                .join("logs"),
        };
        Ok(Self { db: replica::open(path)?, journal: journal::Journal::new(folder, journal::LIMIT) })
    }

    pub fn release(&mut self) -> Result<()> {
        self.db = replica::open(Path::new(":memory:"))?;
        Ok(())
    }

    pub fn note(&self, area: &str, message: &str) {
        let _ = self.journal.write(area, message);
    }

    pub fn header(&self) -> Result<Option<Header>> {
        replica::header(&self.db)
    }

    pub fn log(&self) -> Result<Id> {
        replica::log(&self.db)
    }

    pub fn statements(&self) -> Result<Vec<Vec<u8>>> {
        replica::statements(&self.db)
    }

    pub fn members(&self) -> Result<Members> {
        Ok(Members::compute(self.header()?.as_ref(), &self.statements()?))
    }

    pub fn version_count(&self) -> Result<usize> {
        Ok(replica::all_rows(&self.db)?.len())
    }

    pub fn seen(&self) -> Result<Vec<(String, u64)>> {
        replica::seen(&self.db)
    }

    pub fn hello(&self) -> Result<Hello> {
        Ok(Hello {
            header: self.header()?,
            statements: digest_of(&self.statements()?),
            log: self.log()?,
            seq: replica::seq(&self.db)?,
        })
    }

    pub fn join(&mut self, header: &Header, statements: &[Vec<u8>]) -> Result<()> {
        if self.header()?.is_some() {
            return Err(invalid("this device already holds a vault"));
        }
        self.accept(Some(header), statements, None).map(drop)
    }

    pub fn adopt(&mut self, header: Option<&Header>, statements: &[Vec<u8>]) -> Result<usize> {
        self.accept(header, statements, None)
    }

    pub fn merge_statements(&mut self, statements: &[Vec<u8>]) -> Result<usize> {
        self.accept(None, statements, None)
    }

    pub fn accept_statements(&mut self, caller: &str, header: Option<&Header>, statements: &[Vec<u8>]) -> Result<usize> {
        self.accept(header, statements, Some(caller))
    }

    fn accept(&mut self, offered: Option<&Header>, statements: &[Vec<u8>], caller: Option<&str>) -> Result<usize> {
        let total = statements
            .iter()
            .try_fold(0usize, |sum, statement| sum.checked_add(statement.len()))
            .unwrap_or(usize::MAX);
        if total > MAX_BATCH {
            self.note("sync", "an oversized device list was offered");
            return Err(invalid("an oversized device list was offered"));
        }
        let tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let adopted = offered.map(|header| replica::adopt_header(&tx, header)).transpose()?.unwrap_or(false);
        let Some(header) = replica::header(&tx)? else {
            return Ok(0);
        };
        let mut added = usize::from(adopted);
        let mut rejected = Vec::new();
        for statement in statements {
            if statement.len() > MAX_STATEMENT {
                rejected.push("a statement was too large".to_owned());
                continue;
            }
            let keep = crate::members::read(statement, &header).is_some()
                || crate::members::version(statement).is_some_and(|version| version > crate::format::CURRENT);
            if keep && replica::add_statement(&tx, statement)? {
                added += 1;
            }
        }
        if added > 0 {
            replica::collect_statements(&tx)?;
        }
        if adopted
            && let Some(caller) = caller
            && !Members::compute(Some(&header), &replica::statements(&tx)?).contains(caller)
        {
            return Err(invalid("the other device is not part of the vault under its new master password"));
        }
        tx.commit()?;
        for message in rejected {
            self.note("sync", &format!("rejected an oversized statement from a peer: {message}"));
        }
        Ok(added)
    }

    pub fn add_statement(&mut self, statement: &[u8]) -> Result<()> {
        if self.merge_statements(&[statement.to_vec()])? == 0 && !self.statements()?.iter().any(|known| known == statement) {
            return Err(invalid("the statement is not valid for this vault"));
        }
        replica::author(&self.db, statement)
    }

    pub fn welcome(&mut self, peer: &str, hello: Hello) -> Result<Welcome> {
        let tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let cursor = replica::position(&tx, peer, hello.log, hello.seq)?;
        tx.commit()?;
        let mine = self.hello()?;
        let statements = (mine.statements != hello.statements).then(|| self.statements()).transpose()?;
        Ok(Welcome { hello: mine, statements, cursor })
    }

    pub fn serve_pull(&self, peer: &str, since: u64) -> Result<Page> {
        let tx = self.db.unchecked_transaction()?;
        let page = replica::page(&tx, since, peer)?;
        tx.finish()?;
        Ok(page)
    }

    pub fn accept_push(&mut self, peer: &str, log: Id, page: &Page) -> Result<Applied> {
        if let Err(error) = replica::check_page(page) {
            self.note("sync", &format!("rejected oversized input from {peer}: {error}"));
            return Err(error);
        }
        let tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let at = match replica::cursor(&tx, peer)? {
            Some((known, at)) if known == log => at,
            Some(_) => return Err(invalid("the sending device restarted its history, sync again")),
            None => 0,
        };
        let applied = replica::apply_page(&tx, page, peer)?;
        replica::set_cursor(&tx, peer, log, page.next.max(at), now_millis())?;
        tx.commit()?;
        for message in &applied.rejected {
            self.note("sync", &format!("rejected a change from {peer}: {message}"));
        }
        Ok(applied)
    }

    pub fn blob(&self, id: Id) -> Result<Option<Blob>> {
        replica::blob_data(&self.db, id)
    }

    pub fn accept_blob(&mut self, blob: &Blob) -> Result<bool> {
        match replica::store_blob_data(&self.db, blob) {
            Ok(changed) => Ok(changed),
            Err(Error::Invalid(message)) => {
                self.note("sync", &format!("rejected a file from a peer: {message}"));
                Err(Error::Invalid(message))
            }
            Err(error) => Err(error),
        }
    }

    pub fn missing(&self) -> Result<Vec<Id>> {
        replica::missing_blobs(&self.db)
    }

    fn take_page(&mut self, peer: &str, log: Id, page: &Page) -> Result<Applied> {
        if let Err(error) = replica::check_page(page) {
            self.note("sync", &format!("rejected oversized input from {peer}: {error}"));
            return Err(error);
        }
        let tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let at = replica::cursor(&tx, peer)?.filter(|(known, _)| *known == log).map_or(0, |(_, at)| at);
        let applied = replica::apply_page(&tx, page, peer)?;
        replica::set_cursor(&tx, peer, log, page.next.max(at), now_millis())?;
        tx.commit()?;
        for message in &applied.rejected {
            self.note("sync", &format!("rejected a change from {peer}: {message}"));
        }
        Ok(applied)
    }

    fn position(&mut self, peer: &str, log: Id, seq: u64) -> Result<u64> {
        let tx = self.db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let at = replica::position(&tx, peer, log, seq)?;
        tx.commit()?;
        Ok(at)
    }
}

enum Files {
    None,
    All,
    Only(Vec<Id>),
}

pub async fn sync<R: Remote>(replica: &mut Replica, peer: &str, remote: &mut R) -> Result<Report> {
    sync_files(replica, peer, remote, Files::All).await
}

pub async fn sync_with<R: Remote>(replica: &mut Replica, peer: &str, remote: &mut R, files: bool) -> Result<Report> {
    sync_files(replica, peer, remote, if files { Files::All } else { Files::None }).await
}

pub async fn sync_file<R: Remote>(replica: &mut Replica, peer: &str, remote: &mut R, file: Id) -> Result<Report> {
    sync_files(replica, peer, remote, Files::Only(vec![file])).await
}

async fn sync_files<R: Remote>(replica: &mut Replica, peer: &str, remote: &mut R, files: Files) -> Result<Report> {
    let mut report = Report::default();
    let hello = replica.hello()?;
    let log = hello.log;
    let welcome = remote.hello(hello).await?;
    replica.adopt(welcome.hello.header.as_ref(), welcome.statements.as_deref().unwrap_or_default())?;
    let Some(header) = replica.header()? else {
        return Err(invalid("neither device holds a vault yet"));
    };
    let newer = welcome.hello.header.as_ref().is_none_or(|theirs| header.supersedes(theirs));
    if newer || digest_of(&replica.statements()?) != welcome.hello.statements {
        remote.statements(newer.then_some(header), replica.statements()?).await?;
    }

    let mut since = replica.position(peer, welcome.hello.log, welcome.hello.seq)?;
    loop {
        let page = remote.pull(since).await?;
        if page.next < since {
            return Err(Error::Network("the other device answered with an older position".into()));
        }
        if page.more && page.next == since {
            replica.note("sync", &format!("stopped pulling from {peer}: the page does not advance"));
            return Err(Error::Network("the other device answered with a page that does not advance".into()));
        }
        let applied = replica.take_page(peer, welcome.hello.log, &page)?;
        report.received += applied.versions + applied.blobs;
        since = page.next;
        if !page.more {
            break;
        }
    }

    let mut since = welcome.cursor;
    loop {
        let page = replica.serve_pull(peer, since)?;
        if page.next == since && page.versions.is_empty() && page.blobs.is_empty() {
            break;
        }
        let more = page.more;
        since = page.next;
        let applied = remote.push(log, page).await?;
        report.sent += applied.versions + applied.blobs;
        if !more {
            break;
        }
    }

    match files {
        Files::None => {}
        Files::All => {
            for id in replica.missing()? {
                pull_blob(replica, peer, remote, id, &mut report).await?;
            }
            for id in remote.missing().await? {
                if let Some(blob) = replica.blob(id)? {
                    remote.put_blob(blob).await?;
                    report.files += 1;
                }
            }
        }
        Files::Only(ids) => {
            let missing = replica.missing()?;
            for id in ids {
                if missing.contains(&id) {
                    pull_blob(replica, peer, remote, id, &mut report).await?;
                }
            }
        }
    }
    Ok(report)
}

async fn pull_blob<R: Remote>(replica: &mut Replica, peer: &str, remote: &mut R, id: Id, report: &mut Report) -> Result<()> {
    match remote.blob(id).await {
        Ok(Some(blob)) => match replica.accept_blob(&blob) {
            Ok(true) => report.files += 1,
            Ok(false) => {}
            Err(Error::Invalid(message)) => replica.note("sync", &format!("rejected a file from {peer}: {message}")),
            Err(error) => return Err(error),
        },
        Ok(None) => {}
        Err(Error::Invalid(message)) => replica.note("sync", &format!("rejected a file from {peer}: {message}")),
        Err(error) => return Err(error),
    }
    Ok(())
}

pub fn import_hub(replica: &Path, hub: &Path) -> Result<usize> {
    let mut db = replica::open(replica)?;
    let source = Connection::open_with_flags(hub, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let hub_id = replica::meta(&source, "hub")?.map(|bytes| Id::from_slice(&bytes)).transpose()?.ok_or(Error::Corrupt)?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some(header) = replica::header(&source)? {
        replica::adopt_header(&tx, &header)?;
    }
    let mut imported = 0;
    {
        let mut statement = source.prepare("SELECT id, rev, epoch, blob FROM records")?;
        let rows = statement.query_map([], |row| {
            Ok((row.get::<_, Id>(0)?, row.get::<_, i64>(1)?, row.get::<_, u32>(2)?, row.get::<_, Vec<u8>>(3)?))
        })?;
        for row in rows {
            let (id, rev, epoch, blob) = row?;
            let vector = [(hub_id, u64::try_from(rev).map_err(|_| Error::Corrupt)?)].into_iter().collect();
            if replica::store_version(&tx, &crate::protocol::Version { id, vector, epoch, blob }, None)? {
                imported += 1;
            }
        }
    }
    {
        let mut statement = source.prepare("SELECT id, epoch, data FROM blobs")?;
        let rows = statement.query_map([], |row| Ok((row.get::<_, Id>(0)?, row.get::<_, u32>(1)?, row.get::<_, Option<Vec<u8>>>(2)?)))?;
        for row in rows {
            let (id, epoch, data) = row?;
            let state = crate::protocol::BlobState { id, epoch, deleted: data.is_none() };
            replica::store_blob_state(&tx, &state, None)?;
            if let Some(data) = data {
                replica::store_blob_data(&tx, &Blob { id, epoch, data })?;
            }
        }
    }
    tx.commit()?;
    Ok(imported)
}
