use tessera_core::protocol::{Blob, BlobState, Hello, Page, Version, Welcome};
use tessera_core::sync::Applied;
use tessera_core::vector::Vector;
use tessera_core::{Error, Header, Id, Result};
use tonic::{Code, Status};

use crate::pb;

pub const CHUNK: usize = 1024 * 1024;

pub fn id(bytes: &[u8]) -> Result<Id> {
    Id::from_slice(bytes)
}

pub fn header_to(header: &Header) -> pb::Header {
    pb::Header { json: header.to_bytes() }
}

pub fn header_from(header: &pb::Header) -> Result<Header> {
    Header::from_bytes(&header.json)
}

pub fn hello_to(hello: &Hello) -> pb::HelloRequest {
    pb::HelloRequest {
        header: hello.header.as_ref().map(header_to),
        statements: hello.statements.clone(),
        log: hello.log.as_bytes().to_vec(),
        seq: hello.seq,
    }
}

pub fn hello_from(hello: pb::HelloRequest) -> Result<Hello> {
    Ok(Hello { header: hello.header.as_ref().map(header_from).transpose()?, statements: hello.statements, log: id(&hello.log)?, seq: hello.seq })
}

pub fn welcome_to(welcome: &Welcome) -> pb::Welcome {
    pb::Welcome {
        hello: Some(hello_to(&welcome.hello)),
        has_statements: welcome.statements.is_some(),
        statements: welcome.statements.clone().unwrap_or_default(),
        cursor: welcome.cursor,
    }
}

pub fn welcome_from(welcome: pb::Welcome) -> Result<Welcome> {
    Ok(Welcome {
        hello: hello_from(welcome.hello.ok_or(Error::Corrupt)?)?,
        statements: welcome.has_statements.then_some(welcome.statements),
        cursor: welcome.cursor,
    })
}

pub fn page_to(page: &Page) -> pb::Page {
    pb::Page {
        versions: page
            .versions
            .iter()
            .map(|version| pb::Version {
                id: version.id.as_bytes().to_vec(),
                vector: version.vector.to_bytes(),
                epoch: version.epoch,
                blob: version.blob.clone(),
            })
            .collect(),
        blobs: page
            .blobs
            .iter()
            .map(|state| pb::BlobState { id: state.id.as_bytes().to_vec(), epoch: state.epoch, deleted: state.deleted })
            .collect(),
        next: page.next,
        more: page.more,
    }
}

pub fn page_from(page: pb::Page) -> Result<Page> {
    Ok(Page {
        versions: page
            .versions
            .into_iter()
            .map(|version| Ok(Version { id: id(&version.id)?, vector: Vector::from_bytes(&version.vector)?, epoch: version.epoch, blob: version.blob }))
            .collect::<Result<_>>()?,
        blobs: page
            .blobs
            .into_iter()
            .map(|state| Ok(BlobState { id: id(&state.id)?, epoch: state.epoch, deleted: state.deleted }))
            .collect::<Result<_>>()?,
        next: page.next,
        more: page.more,
    })
}

pub fn applied_to(applied: Applied) -> pb::Applied {
    pb::Applied { versions: applied.versions as u64, blobs: applied.blobs as u64 }
}

pub fn applied_from(applied: pb::Applied) -> Applied {
    Applied { versions: applied.versions as usize, blobs: applied.blobs as usize, rejected: Vec::new() }
}

pub fn chunks(blob: &Blob) -> Vec<pb::BlobChunk> {
    let pieces: Vec<&[u8]> = if blob.data.is_empty() { vec![&[]] } else { blob.data.chunks(CHUNK).collect() };
    let count = pieces.len();
    pieces
        .into_iter()
        .enumerate()
        .map(|(index, data)| pb::BlobChunk {
            id: blob.id.as_bytes().to_vec(),
            epoch: blob.epoch,
            data: data.to_vec(),
            last: index + 1 == count,
        })
        .collect()
}

pub struct Assembler {
    limit: usize,
    current: Option<Blob>,
}

impl Assembler {
    pub fn new(limit: usize) -> Self {
        Self { limit, current: None }
    }

    pub fn add(&mut self, chunk: pb::BlobChunk) -> Result<Option<Blob>> {
        let id = id(&chunk.id)?;
        let blob = self.current.get_or_insert_with(|| Blob { id, epoch: chunk.epoch, data: Vec::new() });
        if blob.id != id || blob.epoch != chunk.epoch {
            return Err(Error::Invalid("file chunks are mixed up".into()));
        }
        if blob.data.len() + chunk.data.len() > self.limit {
            return Err(Error::Invalid("the file is too large".into()));
        }
        blob.data.extend_from_slice(&chunk.data);
        Ok(if chunk.last { self.current.take() } else { None })
    }

    pub fn finish(self) -> Result<()> {
        match self.current {
            None => Ok(()),
            Some(_) => Err(Error::Invalid("the file ended early".into())),
        }
    }
}

pub fn status(error: Error) -> Status {
    match error {
        Error::Invalid(message) => Status::invalid_argument(message),
        Error::Newer => Status::invalid_argument("the data comes from a newer Tessera"),
        Error::NotFound => Status::not_found("not found"),
        Error::Duplicate { .. } => Status::already_exists("the entry already exists"),
        Error::Conflict => Status::failed_precondition("the entry changed while it was being edited"),
        Error::Corrupt => Status::data_loss("the data is damaged"),
        Error::WrongPassword | Error::Rekeyed | Error::Crypto | Error::Network(_) | Error::Storage(_) | Error::Throttled { .. } | Error::Refused(_) => {
            Status::internal("the other device failed")
        }
    }
}

pub fn error(status: Status) -> Error {
    match status.code() {
        Code::InvalidArgument => Error::Invalid(status.message().to_owned()),
        Code::Unauthenticated => Error::Invalid("the other device does not know this one".into()),
        Code::NotFound => Error::NotFound,
        Code::DataLoss => Error::Corrupt,
        _ => Error::Network(format!("the other device is not reachable: {}", status.message())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blob(size: usize) -> Blob {
        Blob { id: Id([1; 16]), epoch: 3, data: (0..size).map(|index| index as u8).collect() }
    }

    #[test]
    fn blobs_survive_chunking() {
        for size in [0, 1, CHUNK, CHUNK + 1, 3 * CHUNK - 1] {
            let original = blob(size);
            let mut assembler = Assembler::new(4 * CHUNK);
            let mut assembled = None;
            for chunk in chunks(&original) {
                assert!(assembled.is_none());
                assembled = assembler.add(chunk).unwrap();
            }
            assembler.finish().unwrap();
            assert_eq!(assembled.unwrap(), original);
        }
    }

    #[test]
    fn oversized_and_mixed_chunks_are_refused() {
        let mut assembler = Assembler::new(CHUNK);
        let mut parts = chunks(&blob(CHUNK + 1)).into_iter();
        assert!(assembler.add(parts.next().unwrap()).unwrap().is_none());
        assert!(assembler.add(parts.next().unwrap()).is_err());
        let mut assembler = Assembler::new(4 * CHUNK);
        let mut parts = chunks(&blob(CHUNK + 1));
        parts[1].epoch = 4;
        assert!(assembler.add(parts[0].clone()).unwrap().is_none());
        assert!(assembler.add(parts[1].clone()).is_err());
        let mut assembler = Assembler::new(4 * CHUNK);
        assembler.add(chunks(&blob(CHUNK + 1)).remove(0)).unwrap();
        assert!(assembler.finish().is_err());
    }

    #[test]
    fn pages_and_greetings_survive_the_wire() {
        let page = Page {
            versions: vec![Version { id: Id([1; 16]), vector: [(Id([2; 16]), 3)].into_iter().collect(), epoch: 1, blob: b"sealed".to_vec() }],
            blobs: vec![BlobState { id: Id([4; 16]), epoch: 2, deleted: true }],
            next: 9,
            more: true,
        };
        assert_eq!(page_from(page_to(&page)).unwrap(), page);
        let hello = Hello { header: None, statements: vec![7; 32], log: Id([5; 16]), seq: 12 };
        let welcome = Welcome { hello: hello.clone(), statements: Some(vec![b"one".to_vec()]), cursor: 4 };
        assert_eq!(welcome_from(welcome_to(&welcome)).unwrap(), welcome);
        let silent = Welcome { statements: None, ..welcome };
        assert_eq!(welcome_from(welcome_to(&silent)).unwrap(), silent);
        let mut broken = page_to(&page);
        broken.versions[0].vector = vec![0; 3];
        assert!(page_from(broken).is_err());
    }

    #[test]
    fn errors_cross_the_wire_intact() {
        assert!(matches!(error(status(Error::Invalid("bad".into()))), Error::Invalid(message) if message == "bad"));
        assert!(matches!(error(status(Error::Corrupt)), Error::Corrupt));
        assert!(matches!(error(Status::unavailable("down")), Error::Network(_)));
    }
}
