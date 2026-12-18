use crate::crypto::SEAL_OVERHEAD;
use crate::id::Id;
use crate::keys::Header;
use crate::vector::Vector;

pub const MAX_FIELD: usize = 64 * 1024;
pub const MAX_ENTRY: usize = 1024 * 1024;
pub const MAX_RECORD: usize = 4 * 1024 * 1024;
pub const MAX_ATTACHMENT: usize = 10 * 1024 * 1024;
pub const MAX_DEVICE_NAME: usize = 64;
pub const MAX_BLOB: usize = MAX_ATTACHMENT + SEAL_OVERHEAD;
pub const MAX_STATEMENT: usize = 16 * 1024;
pub const MAX_SIBLINGS: usize = 32;
pub const MAX_STATEMENTS: usize = 4096;
pub const PAGE: usize = 500;
pub const MAX_BATCH: usize = 8 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    pub id: Id,
    pub vector: Vector,
    pub epoch: u32,
    pub blob: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlobState {
    pub id: Id,
    pub epoch: u32,
    pub deleted: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Blob {
    pub id: Id,
    pub epoch: u32,
    pub data: Vec<u8>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Page {
    pub versions: Vec<Version>,
    pub blobs: Vec<BlobState>,
    pub next: u64,
    pub more: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hello {
    pub header: Option<Header>,
    pub statements: Vec<u8>,
    pub log: Id,
    pub seq: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Welcome {
    pub hello: Hello,
    pub statements: Option<Vec<Vec<u8>>>,
    pub cursor: u64,
}
