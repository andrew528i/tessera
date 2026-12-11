use tessera_core::protocol::{Blob, BlobChange, Outcome, Pull, Record};
use tessera_core::{Error, Header, Id, Result};
use tonic::{Code, Status};

use crate::pb;

pub const CHUNK: usize = 1024 * 1024;
const STALE_EPOCH: &str = "stale-epoch";

pub fn id(bytes: &[u8]) -> Result<Id> {
    Id::from_slice(bytes)
}

pub fn header_to(header: &Header) -> pb::Header {
    pb::Header { json: header.to_bytes() }
}

pub fn header_from(header: &pb::Header) -> Result<Header> {
    Header::from_bytes(&header.json)
}

pub fn record_to(record: &Record) -> pb::Record {
    pb::Record { id: record.id.as_bytes().to_vec(), rev: record.rev, epoch: record.epoch, blob: record.blob.clone() }
}

pub fn record_from(record: pb::Record) -> Result<Record> {
    Ok(Record { id: id(&record.id)?, rev: record.rev, epoch: record.epoch, blob: record.blob })
}

pub fn pull_to(pull: Pull) -> pb::PullReply {
    pb::PullReply {
        hub: pull.hub.as_bytes().to_vec(),
        seq: pull.seq,
        header: pull.header.as_ref().map(header_to),
        records: pull.records.iter().map(record_to).collect(),
        blobs: pull
            .blobs
            .iter()
            .map(|blob| pb::BlobChange { id: blob.id.as_bytes().to_vec(), epoch: blob.epoch, deleted: blob.deleted })
            .collect(),
        next: pull.next,
        more: pull.more,
    }
}

pub fn pull_from(reply: pb::PullReply) -> Result<Pull> {
    Ok(Pull {
        hub: id(&reply.hub)?,
        seq: reply.seq,
        header: reply.header.as_ref().map(header_from).transpose()?,
        records: reply.records.into_iter().map(record_from).collect::<Result<_>>()?,
        blobs: reply
            .blobs
            .into_iter()
            .map(|blob| Ok(BlobChange { id: id(&blob.id)?, epoch: blob.epoch, deleted: blob.deleted }))
            .collect::<Result<_>>()?,
        next: reply.next,
        more: reply.more,
    })
}

pub fn outcome_to(outcome: &Outcome) -> pb::Outcome {
    pb::Outcome {
        result: Some(match outcome {
            Outcome::Accepted { rev } => pb::outcome::Result::Accepted(*rev),
            Outcome::Conflict(record) => pb::outcome::Result::Conflict(record_to(record)),
        }),
    }
}

pub fn outcome_from(outcome: pb::Outcome) -> Result<Outcome> {
    match outcome.result.ok_or(Error::Corrupt)? {
        pb::outcome::Result::Accepted(rev) => Ok(Outcome::Accepted { rev }),
        pb::outcome::Result::Conflict(record) => Ok(Outcome::Conflict(record_from(record)?)),
    }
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
        Error::StaleEpoch => Status::failed_precondition(STALE_EPOCH),
        Error::Invalid(message) => Status::invalid_argument(message),
        Error::NotFound => Status::not_found("not found"),
        Error::Corrupt => Status::data_loss("the data is damaged"),
        Error::WrongPassword | Error::Rekeyed | Error::Crypto | Error::Network(_) | Error::Storage(_) => {
            Status::internal("the hub failed")
        }
    }
}

pub fn error(status: Status) -> Error {
    match status.code() {
        Code::FailedPrecondition if status.message() == STALE_EPOCH => Error::StaleEpoch,
        Code::InvalidArgument => Error::Invalid(status.message().to_owned()),
        Code::Unauthenticated => Error::Invalid("this device is not paired with the hub".into()),
        Code::NotFound => Error::NotFound,
        Code::DataLoss => Error::Corrupt,
        _ => Error::Network(format!("the hub is not reachable: {}", status.message())),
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
    fn errors_cross_the_wire_intact() {
        assert!(matches!(error(status(Error::StaleEpoch)), Error::StaleEpoch));
        assert!(matches!(error(status(Error::Invalid("bad".into()))), Error::Invalid(message) if message == "bad"));
        assert!(matches!(error(status(Error::Corrupt)), Error::Corrupt));
        assert!(matches!(error(Status::unavailable("down")), Error::Network(_)));
    }
}
