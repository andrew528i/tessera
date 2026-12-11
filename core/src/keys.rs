use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::crypto::{KEY_LEN, KdfParams, Key};
use crate::error::{Error, Result, invalid};
use crate::id::Id;
use crate::item::Item;

pub const FORMAT: u32 = 1;
const HEADER_AAD: &[u8] = b"tessera/header/v1";
const ITEM_PURPOSE: &[u8] = b"tessera/item/v1";
const ATTACHMENT_PURPOSE: &[u8] = b"tessera/attachment/v1";
const GENERATED_PURPOSE: &[u8] = b"tessera/generated/v1";
const ENTRY_LEN: usize = 4 + KEY_LEN;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Header {
    pub format: u32,
    pub vault: Id,
    pub epoch: u32,
    pub kdf: KdfParams,
    #[serde(with = "crate::encoding::base64")]
    pub wrapped: Vec<u8>,
}

impl Header {
    pub fn create(password: &[u8], kdf: KdfParams) -> Result<(Self, Keys)> {
        let mut roots = BTreeMap::new();
        roots.insert(1, Key::random()?);
        Self::wrap(password, kdf, Id::random()?, 1, roots)
    }

    pub fn unlock(&self, password: &[u8]) -> Result<Keys> {
        if self.format != FORMAT {
            return Err(invalid(format!("unsupported vault format {}", self.format)));
        }
        let kek = self.kdf.stretch(password)?;
        let plain = kek
            .open(&Self::aad(self.format, self.vault, self.epoch, &self.kdf), &self.wrapped)
            .map_err(|_| Error::WrongPassword)?;
        if plain.is_empty() || plain.len() % ENTRY_LEN != 0 {
            return Err(Error::Corrupt);
        }
        let mut roots = BTreeMap::new();
        for entry in plain.chunks_exact(ENTRY_LEN) {
            let epoch = u32::from_be_bytes(entry[..4].try_into().map_err(|_| Error::Corrupt)?);
            roots.insert(epoch, Key::from_slice(&entry[4..])?);
        }
        if roots.keys().next_back() != Some(&self.epoch) {
            return Err(Error::Corrupt);
        }
        Keys::new(self.epoch, roots)
    }

    pub fn rekey(&self, keys: &Keys, password: &[u8], kdf: KdfParams) -> Result<(Self, Keys)> {
        if keys.epoch != self.epoch {
            return Err(Error::Rekeyed);
        }
        let epoch = keys.epoch.checked_add(1).ok_or(Error::Crypto)?;
        let mut roots: BTreeMap<u32, Key> = keys.epochs.iter().map(|(epoch, keys)| (*epoch, keys.root.clone())).collect();
        roots.insert(epoch, Key::random()?);
        Self::wrap(password, kdf, self.vault, epoch, roots)
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        serde_json::to_vec(self).expect("a header always serializes")
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let header: Self = serde_json::from_slice(bytes).map_err(|_| Error::Corrupt)?;
        header.kdf.check()?;
        Ok(header)
    }

    fn wrap(password: &[u8], kdf: KdfParams, vault: Id, epoch: u32, roots: BTreeMap<u32, Key>) -> Result<(Self, Keys)> {
        let kek = kdf.stretch(password)?;
        let mut plain = Zeroizing::new(Vec::with_capacity(roots.len() * ENTRY_LEN));
        for (epoch, root) in &roots {
            plain.extend_from_slice(&epoch.to_be_bytes());
            plain.extend_from_slice(root.as_bytes());
        }
        let wrapped = kek.seal(&Self::aad(FORMAT, vault, epoch, &kdf), &plain)?;
        let header = Self { format: FORMAT, vault, epoch, kdf, wrapped };
        Ok((header, Keys::new(epoch, roots)?))
    }

    fn aad(format: u32, vault: Id, epoch: u32, kdf: &KdfParams) -> Vec<u8> {
        let mut aad = HEADER_AAD.to_vec();
        aad.extend_from_slice(&format.to_be_bytes());
        aad.extend_from_slice(vault.as_bytes());
        aad.extend_from_slice(&epoch.to_be_bytes());
        aad.extend_from_slice(&kdf.canonical());
        aad
    }
}

#[derive(Clone)]
struct EpochKeys {
    root: Key,
    item: Key,
    attachment: Key,
    generated: Key,
}

#[derive(Clone)]
pub struct Keys {
    epoch: u32,
    epochs: BTreeMap<u32, EpochKeys>,
}

impl Keys {
    fn new(epoch: u32, roots: BTreeMap<u32, Key>) -> Result<Self> {
        let mut epochs = BTreeMap::new();
        for (epoch, root) in roots {
            let item = root.derive(ITEM_PURPOSE)?;
            let attachment = root.derive(ATTACHMENT_PURPOSE)?;
            let generated = root.derive(GENERATED_PURPOSE)?;
            epochs.insert(epoch, EpochKeys { root, item, attachment, generated });
        }
        Ok(Self { epoch, epochs })
    }

    pub fn epoch(&self) -> u32 {
        self.epoch
    }

    pub fn to_secret(&self) -> Zeroizing<Vec<u8>> {
        let mut out = Zeroizing::new(Vec::with_capacity(4 + self.epochs.len() * ENTRY_LEN));
        out.extend_from_slice(&self.epoch.to_be_bytes());
        for (epoch, keys) in &self.epochs {
            out.extend_from_slice(&epoch.to_be_bytes());
            out.extend_from_slice(keys.root.as_bytes());
        }
        out
    }

    pub fn from_secret(bytes: &[u8]) -> Result<Self> {
        if bytes.len() < 4 + ENTRY_LEN || !(bytes.len() - 4).is_multiple_of(ENTRY_LEN) {
            return Err(Error::Corrupt);
        }
        let epoch = u32::from_be_bytes(bytes[..4].try_into().map_err(|_| Error::Corrupt)?);
        let mut roots = BTreeMap::new();
        for entry in bytes[4..].chunks_exact(ENTRY_LEN) {
            let at = u32::from_be_bytes(entry[..4].try_into().map_err(|_| Error::Corrupt)?);
            roots.insert(at, Key::from_slice(&entry[4..])?);
        }
        if roots.keys().next_back() != Some(&epoch) {
            return Err(Error::Corrupt);
        }
        Keys::new(epoch, roots)
    }

    fn at(&self, epoch: u32) -> Result<&EpochKeys> {
        match self.epochs.get(&epoch) {
            Some(keys) => Ok(keys),
            None if epoch > self.epoch => Err(Error::Rekeyed),
            None => Err(Error::Corrupt),
        }
    }

    pub fn seal_item(&self, item: &Item) -> Result<Vec<u8>> {
        let plain = Zeroizing::new(serde_json::to_vec(item).map_err(|_| Error::Corrupt)?);
        self.at(self.epoch)?.item.seal(&aad(ITEM_PURPOSE, self.epoch, &item.id), &plain)
    }

    pub fn open_item(&self, id: Id, epoch: u32, blob: &[u8]) -> Result<Item> {
        let plain = self.at(epoch)?.item.open(&aad(ITEM_PURPOSE, epoch, &id), blob)?;
        let item: Item = serde_json::from_slice(&plain).map_err(|_| Error::Corrupt)?;
        if item.id != id {
            return Err(Error::Corrupt);
        }
        Ok(item)
    }

    pub fn seal_attachment(&self, id: Id, data: &[u8]) -> Result<Vec<u8>> {
        self.at(self.epoch)?.attachment.seal(&aad(ATTACHMENT_PURPOSE, self.epoch, &id), data)
    }

    pub fn open_attachment(&self, id: Id, epoch: u32, data: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
        self.at(epoch)?.attachment.open(&aad(ATTACHMENT_PURPOSE, epoch, &id), data)
    }

    pub fn seal_generated(&self, id: Id, data: &[u8]) -> Result<Vec<u8>> {
        self.at(self.epoch)?.generated.seal(&aad(GENERATED_PURPOSE, self.epoch, &id), data)
    }

    pub fn open_generated(&self, id: Id, epoch: u32, data: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
        self.at(epoch)?.generated.open(&aad(GENERATED_PURPOSE, epoch, &id), data)
    }
}

fn aad(purpose: &[u8], epoch: u32, id: &Id) -> Vec<u8> {
    let mut aad = purpose.to_vec();
    aad.extend_from_slice(&epoch.to_be_bytes());
    aad.extend_from_slice(id.as_bytes());
    aad
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::Stamp;
    use crate::crypto::test_kdf;
    use crate::item::{Kind, field};

    fn item() -> Item {
        let stamp = Stamp { millis: 1, counter: 0, device: Id([1; 16]) };
        let mut item = Item::new(Id([7; 16]), Kind::Login, stamp);
        item.set(field::PASSWORD, Some("hunter2".into()), true, stamp);
        item
    }

    #[test]
    fn unlock_needs_the_right_password() {
        let (header, keys) = Header::create(b"correct horse", test_kdf()).unwrap();
        let header = Header::from_bytes(&header.to_bytes()).unwrap();
        let sealed = keys.seal_item(&item()).unwrap();
        let unlocked = header.unlock(b"correct horse").unwrap();
        assert_eq!(unlocked.open_item(item().id, 1, &sealed).unwrap(), item());
        assert!(matches!(header.unlock(b"wrong"), Err(Error::WrongPassword)));
    }

    #[test]
    fn header_parameters_cannot_be_swapped() {
        let (header, _) = Header::create(b"pw", test_kdf()).unwrap();
        let mut epoch = header.clone();
        epoch.epoch = 2;
        assert!(matches!(epoch.unlock(b"pw"), Err(Error::WrongPassword)));
        let mut kdf = header.clone();
        kdf.kdf.iterations += 1;
        assert!(matches!(kdf.unlock(b"pw"), Err(Error::WrongPassword)));
        let mut vault = header.clone();
        vault.vault = Id([0; 16]);
        assert!(matches!(vault.unlock(b"pw"), Err(Error::WrongPassword)));
        let mut format = header;
        format.format = 2;
        assert!(matches!(format.unlock(b"pw"), Err(Error::Invalid(_))));
    }

    #[test]
    fn items_are_bound_to_their_id_and_epoch() {
        let (_, keys) = Header::create(b"pw", test_kdf()).unwrap();
        let sealed = keys.seal_item(&item()).unwrap();
        assert!(matches!(keys.open_item(Id([6; 16]), 1, &sealed), Err(Error::Corrupt)));
        assert!(matches!(keys.open_item(item().id, 2, &sealed), Err(Error::Rekeyed)));
        assert!(matches!(keys.open_item(item().id, 0, &sealed), Err(Error::Corrupt)));
    }

    #[test]
    fn rekey_keeps_old_epochs_readable_only_with_the_new_password() {
        let (old_header, keys) = Header::create(b"old", test_kdf()).unwrap();
        let old_sealed = keys.seal_item(&item()).unwrap();
        let old_attachment = keys.seal_attachment(Id([5; 16]), b"file").unwrap();
        let (header, rekeyed) = old_header.rekey(&keys, b"new", test_kdf()).unwrap();
        assert_eq!((header.epoch, header.vault), (2, old_header.vault));
        assert!(matches!(header.unlock(b"old"), Err(Error::WrongPassword)));
        let unlocked = header.unlock(b"new").unwrap();
        assert_eq!(unlocked.open_item(item().id, 1, &old_sealed).unwrap(), item());
        assert_eq!(unlocked.open_attachment(Id([5; 16]), 1, &old_attachment).unwrap().as_slice(), b"file");
        let new_sealed = rekeyed.seal_item(&item()).unwrap();
        assert_eq!(unlocked.open_item(item().id, 2, &new_sealed).unwrap(), item());
        let old_keys = old_header.unlock(b"old").unwrap();
        assert!(matches!(old_keys.open_item(item().id, 2, &new_sealed), Err(Error::Rekeyed)));
    }

    #[test]
    fn item_and_attachment_keys_are_separate() {
        let (_, keys) = Header::create(b"pw", test_kdf()).unwrap();
        let id = Id([4; 16]);
        let sealed = keys.seal_attachment(id, b"data").unwrap();
        assert!(keys.open_item(id, 1, &sealed).is_err());
    }

    #[test]
    fn keys_survive_a_secret_round_trip() {
        let (header, keys) = Header::create(b"pw", test_kdf()).unwrap();
        let (_, rekeyed) = header.rekey(&keys, b"new", test_kdf()).unwrap();
        let sealed = keys.seal_item(&item()).unwrap();
        let restored = Keys::from_secret(&rekeyed.to_secret()).unwrap();
        assert_eq!(restored.epoch(), 2);
        assert_eq!(restored.open_item(item().id, 1, &sealed).unwrap(), item());
        assert!(Keys::from_secret(&rekeyed.to_secret()[..10]).is_err());
        let mut wrong_epoch = rekeyed.to_secret().to_vec();
        wrong_epoch[3] = 9;
        assert!(Keys::from_secret(&wrong_epoch).is_err());
    }

    #[test]
    fn malformed_headers_are_rejected() {
        assert!(Header::from_bytes(b"{}").is_err());
        assert!(Header::from_bytes(b"not json").is_err());
    }
}
