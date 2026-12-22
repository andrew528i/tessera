use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::crypto::KdfParams;
use crate::error::{Error, Result, invalid};
use crate::id::Id;
use crate::item::Item;

pub(crate) const MAGIC: &[u8; 8] = b"TESSERA\x1a";
const FORMAT: u8 = 1;
const BILLING_FORMAT: u8 = 2;
const PURPOSE: &[u8] = b"tessera backup";
const CHECK: &[u8] = b"tessera backup check";
const MAX_HEADER: usize = 4096;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Info {
    pub created: u64,
    pub kdf: KdfParams,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check: Option<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Backup {
    pub items: Vec<Item>,
    pub files: Vec<File>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub opaque: Vec<Opaque>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vault: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub header_kdf: Option<KdfParams>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Opaque {
    pub id: Id,
    pub epoch: u32,
    #[serde(with = "crate::encoding::base64")]
    pub vector: Vec<u8>,
    #[serde(with = "crate::encoding::base64")]
    pub blob: Vec<u8>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct File {
    pub id: Id,
    #[serde(with = "crate::encoding::base64")]
    pub data: Vec<u8>,
}

impl Drop for File {
    fn drop(&mut self) {
        zeroize::Zeroize::zeroize(&mut self.data);
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Imported {
    pub added: usize,
    pub merged: usize,
    pub skipped: usize,
}

impl Backup {
    pub fn file(&self, id: Id) -> Option<&[u8]> {
        self.files.iter().find(|file| file.id == id).map(|file| file.data.as_slice())
    }
}

pub fn seal(backup: &Backup, password: &[u8], kdf: KdfParams, created: u64) -> Result<Vec<u8>> {
    let key = kdf.stretch(password)?.derive(PURPOSE)?;
    let check = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, key_check(&key)?);
    let header = serde_json::to_vec(&Info { created, kdf, check: Some(check) }).map_err(|_| Error::Corrupt)?;
    let mut out = Vec::with_capacity(header.len() + 64);
    out.extend_from_slice(MAGIC);
    out.push(if backup.items.iter().any(|item| item.stored_format() >= crate::format::BILLING) { BILLING_FORMAT } else { FORMAT });
    out.extend_from_slice(&(header.len() as u32).to_le_bytes());
    out.extend_from_slice(&header);
    let plain = Zeroizing::new(serde_json::to_vec(backup).map_err(|_| Error::Corrupt)?);
    let sealed = key.seal(&out, &plain)?;
    out.extend_from_slice(&sealed);
    Ok(out)
}

pub fn info(bytes: &[u8]) -> Result<Info> {
    split(bytes).map(|(info, _, _)| info)
}

fn key_check(key: &crate::crypto::Key) -> Result<[u8; 16]> {
    let derived = key.derive(CHECK)?;
    let mut out = [0u8; 16];
    out.copy_from_slice(&derived.as_bytes()[..16]);
    Ok(out)
}

pub fn open(bytes: &[u8], password: &[u8]) -> Result<(Info, Backup)> {
    let (info, aad, sealed) = split(bytes)?;
    let key = info.kdf.stretch(password)?.derive(PURPOSE)?;
    if let Some(check) = &info.check {
        let expected = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, check).map_err(|_| Error::Corrupt)?;
        if expected.as_slice() != key_check(&key)?.as_slice() {
            return Err(Error::WrongPassword);
        }
    }
    let plain = match key.open(aad, sealed) {
        Ok(plain) => plain,
        Err(_) if info.check.is_some() => return Err(Error::Corrupt),
        Err(_) => return Err(Error::WrongPassword),
    };
    let backup = serde_json::from_slice(&plain).map_err(|_| Error::Corrupt)?;
    Ok((info, backup))
}

fn split(bytes: &[u8]) -> Result<(Info, &[u8], &[u8])> {
    if bytes.get(..MAGIC.len()) != Some(MAGIC.as_slice()) {
        return Err(invalid("this is not a Tessera backup"));
    }
    let format = *bytes.get(MAGIC.len()).ok_or(Error::Corrupt)?;
    if !(FORMAT..=BILLING_FORMAT).contains(&format) {
        return Err(invalid(format!("this backup was made by a newer Tessera (format {format})")));
    }
    let start = MAGIC.len() + 1 + 4;
    let length = bytes.get(MAGIC.len() + 1..start).ok_or(Error::Corrupt)?;
    let length = u32::from_le_bytes(length.try_into().map_err(|_| Error::Corrupt)?) as usize;
    if length > MAX_HEADER {
        return Err(Error::Corrupt);
    }
    let header = bytes.get(start..start + length).ok_or(Error::Corrupt)?;
    let info = Info::from_slice(header)?;
    let (aad, sealed) = bytes.split_at(start + length);
    Ok((info, aad, sealed))
}

impl Info {
    fn from_slice(bytes: &[u8]) -> Result<Self> {
        let info: Self = serde_json::from_slice(bytes).map_err(|_| Error::Corrupt)?;
        info.kdf.check()?;
        Ok(info)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::Stamp;
    use crate::item::{Kind, field};

    fn kdf() -> KdfParams {
        KdfParams::with_cost(KdfParams::MIN_MEMORY_KIB, KdfParams::MIN_ITERATIONS, 1).unwrap()
    }

    fn sample() -> Backup {
        let mut item = Item::new(Id([1; 16]), Kind::Login, Stamp { millis: 1, counter: 0, device: Id([2; 16]) });
        item.set(field::TITLE, Some("Mail".into()), false, Stamp { millis: 2, counter: 0, device: Id([2; 16]) });
        item.set(field::PASSWORD, Some("secret".into()), true, Stamp { millis: 2, counter: 0, device: Id([2; 16]) });
        Backup { items: vec![item], files: vec![File { id: Id([3; 16]), data: b"file".to_vec() }], opaque: Vec::new(), vault: None, header_kdf: None }
    }

    #[test]
    fn a_backup_opens_only_with_its_password_and_keeps_everything() {
        let sealed = seal(&sample(), b"correct horse battery", kdf(), 42).unwrap();
        assert_eq!(info(&sealed).unwrap().created, 42);
        assert!(!sealed.windows(6).any(|window| window == b"secret"), "nothing readable leaks into the file");
        assert!(matches!(open(&sealed, b"wrong horse battery"), Err(Error::WrongPassword)));
        let (opened, backup) = open(&sealed, b"correct horse battery").unwrap();
        assert_eq!(opened.created, 42);
        assert_eq!(backup.items, sample().items);
        assert_eq!(backup.file(Id([3; 16])), Some(b"file".as_slice()));
        assert_eq!(backup.file(Id([4; 16])), None);
    }

    #[test]
    fn only_a_backup_with_a_billing_address_is_marked_for_newer_readers() {
        let plain = seal(&sample(), b"correct horse battery", kdf(), 42).unwrap();
        assert_eq!(plain[MAGIC.len()], FORMAT, "older readers still open a backup without an address");
        let stamp = Stamp { millis: 3, counter: 0, device: Id([2; 16]) };
        let mut card = Item::new(Id([4; 16]), Kind::Card, stamp);
        card.set(field::BILLING_CITY, Some("Berlin".into()), false, stamp);
        let mut billed = sample();
        billed.items.push(card);
        let sealed = seal(&billed, b"correct horse battery", kdf(), 42).unwrap();
        assert_eq!(sealed[MAGIC.len()], BILLING_FORMAT, "older readers refuse it instead of dropping the address");
        let (_, opened) = open(&sealed, b"correct horse battery").unwrap();
        assert_eq!(opened.items[1].value(field::BILLING_CITY), Some("Berlin"));
    }

    #[test]
    fn damaged_or_foreign_files_are_refused() {
        let sealed = seal(&sample(), b"correct horse battery", kdf(), 42).unwrap();
        let mut flipped = sealed.clone();
        *flipped.last_mut().unwrap() ^= 1;
        assert!(matches!(open(&flipped, b"correct horse battery"), Err(Error::Corrupt)));
        assert!(matches!(open(&flipped, b"wrong horse battery"), Err(Error::WrongPassword)));
        assert!(matches!(open(&sealed[..sealed.len() - 300], b"correct horse battery"), Err(Error::Corrupt)));
        let mut dated = sealed.clone();
        let at = dated.windows(2).position(|window| window == b"42").unwrap();
        dated[at] = b'7';
        assert!(open(&dated, b"correct horse battery").is_err(), "the plain header is bound to the sealed part");
        assert!(matches!(info(b"PK\x03\x04 a zip file"), Err(Error::Invalid(_))));
        assert!(matches!(info(&sealed[..10]), Err(Error::Corrupt)));
        let mut newer = sealed.clone();
        newer[MAGIC.len()] = BILLING_FORMAT + 1;
        assert!(matches!(info(&newer), Err(Error::Invalid(message)) if message.contains("newer")));
        let mut huge = sealed;
        huge[MAGIC.len() + 1..MAGIC.len() + 5].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(matches!(info(&huge), Err(Error::Corrupt)));
    }
}
