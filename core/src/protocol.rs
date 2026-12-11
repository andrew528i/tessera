use crate::crypto::SEAL_OVERHEAD;
use crate::id::Id;
use crate::keys::Header;

pub const MAX_RECORD: usize = 4 * 1024 * 1024;
pub const MAX_ATTACHMENT: usize = 10 * 1024 * 1024;
pub const MAX_DEVICE_NAME: usize = 64;
pub const MAX_BLOB: usize = MAX_ATTACHMENT + SEAL_OVERHEAD;
pub const PAGE: u32 = 500;
pub const PAGE_BYTES: usize = 8 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub id: Id,
    pub rev: u64,
    pub epoch: u32,
    pub blob: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlobChange {
    pub id: Id,
    pub epoch: u32,
    pub deleted: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pull {
    pub hub: Id,
    pub seq: u64,
    pub header: Option<Header>,
    pub records: Vec<Record>,
    pub blobs: Vec<BlobChange>,
    pub next: u64,
    pub more: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Accepted { rev: u64 },
    Conflict(Record),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Blob {
    pub id: Id,
    pub epoch: u32,
    pub data: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rekey {
    pub base: u64,
    pub header: Header,
    pub records: Vec<Record>,
    pub blobs: Vec<Blob>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RekeyOutcome {
    Done { seq: u64, revs: Vec<(Id, u64)> },
    Behind,
}
