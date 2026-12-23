use std::collections::BTreeMap;

use aws_lc_rs::digest;
use aws_lc_rs::signature::{KeyPair, ML_DSA_87, ML_DSA_87_SIGNING, PqdsaKeyPair, UnparsedPublicKey};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::crypto::{KEY_LEN, KdfParams, Key};
use crate::error::{Error, Result, invalid};
use crate::id::Id;
use crate::item::Item;

pub const FORMAT: u32 = 2;
const LEGACY_FORMAT: u32 = 1;
const SECRET_MAGIC: &[u8] = b"TS2";
pub(crate) const SIGNATURE_LEN: usize = 4627;
const HEADER_AAD: &[u8] = b"tessera/header/v1";
const ITEM_PURPOSE: &[u8] = b"tessera/item/v1";
const ATTACHMENT_PURPOSE: &[u8] = b"tessera/attachment/v1";
const GENERATED_PURPOSE: &[u8] = b"tessera/generated/v1";
pub(crate) const HIDDEN_LABEL: &[u8] = b"tessera/hidden/v1";
pub(crate) const HIDDEN_ROOT_LABEL: &[u8] = b"tessera/hidden/root/v1";
pub(crate) const OUTER_PURPOSE: &[u8] = b"tessera/outer/v1";
pub(crate) const HIDDEN_ITEM_PURPOSE: &[u8] = b"tessera/hidden/item/v1";
pub(crate) const HIDDEN_ATTACHMENT_PURPOSE: &[u8] = b"tessera/hidden/attachment/v1";
const ENTRY_LEN: usize = 4 + KEY_LEN;
const LINK_DOMAIN: &[u8] = b"tessera/header/link/v1";
const SEAL_DOMAIN: &[u8] = b"tessera/header/seal/v1";
pub const MAX_LINEAGE: usize = 8;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Header {
    pub format: u32,
    pub vault: Id,
    pub epoch: u32,
    pub kdf: KdfParams,
    #[serde(with = "crate::encoding::base64")]
    pub wrapped: Vec<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none", with = "crate::encoding::base64_option")]
    pub signer: Option<Vec<u8>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lineage: Vec<Link>,
    #[serde(default, skip_serializing_if = "Option::is_none", with = "crate::encoding::base64_option")]
    pub seal: Option<Vec<u8>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Link {
    pub epoch: u32,
    #[serde(with = "crate::encoding::base64")]
    pub signer: Vec<u8>,
    #[serde(with = "crate::encoding::base64")]
    pub signature: Vec<u8>,
}

impl Header {
    pub fn create(password: &[u8], kdf: KdfParams) -> Result<(Self, Keys)> {
        let mut roots = BTreeMap::new();
        roots.insert(1, Key::random()?);
        Self::wrap(password, kdf, Id::random()?, 1, roots, Signer::generate()?, Vec::new())
    }

    pub fn check_format(&self) -> Result<()> {
        if self.format != FORMAT && self.format != LEGACY_FORMAT {
            return Err(invalid(format!("unsupported vault format {}", self.format)));
        }
        Ok(())
    }

    pub fn master(&self, password: &[u8]) -> Result<Key> {
        self.check_format()?;
        self.kdf.stretch(password)
    }

    pub fn unlock(&self, password: &[u8]) -> Result<Keys> {
        let kek = self.master(password)?;
        self.unlock_with(&kek)
    }

    pub fn unlock_with(&self, kek: &Key) -> Result<Keys> {
        self.check_format()?;
        let plain = kek
            .open(&Self::aad(self.format, self.vault, self.epoch, &self.kdf, self.signer.as_deref()), &self.wrapped)
            .map_err(|_| Error::WrongPassword)?;
        let (roots, signer) = if self.format == LEGACY_FORMAT {
            if self.signer.is_some() {
                return Err(Error::Corrupt);
            }
            (roots(&plain)?, None)
        } else {
            let count = plain.get(..4).ok_or(Error::Corrupt)?;
            let count = u32::from_be_bytes(count.try_into().map_err(|_| Error::Corrupt)?) as usize;
            let split = count.checked_mul(ENTRY_LEN).and_then(|length| length.checked_add(4)).ok_or(Error::Corrupt)?;
            let entries = plain.get(4..split).ok_or(Error::Corrupt)?;
            let signer = Signer::from_pkcs8(plain.get(split..).ok_or(Error::Corrupt)?)?;
            if Some(signer.public.as_slice()) != self.signer.as_deref() {
                return Err(Error::Corrupt);
            }
            (roots(entries)?, Some(signer))
        };
        if roots.keys().next_back() != Some(&self.epoch) {
            return Err(Error::Corrupt);
        }
        Keys::new(self.epoch, roots, signer)
    }

    pub fn rekey(&self, keys: &Keys, password: &[u8], kdf: KdfParams) -> Result<(Self, Keys)> {
        if keys.epoch != self.epoch {
            return Err(Error::Rekeyed);
        }
        let kdf = KdfParams { salt: self.kdf.salt.clone(), ..kdf };
        let epoch = keys.epoch.checked_add(1).ok_or(Error::Crypto)?;
        let mut roots = keys.roots();
        roots.insert(epoch, Key::random()?);
        let next = Signer::generate()?;
        let mut lineage = self.lineage.clone();
        if let Some(signer) = &self.signer {
            let signature = keys.sign(&link_message(self.vault, epoch, &next.public))?;
            lineage.push(Link { epoch: self.epoch, signer: signer.clone(), signature });
        }
        if lineage.len() > MAX_LINEAGE {
            lineage.drain(..lineage.len() - MAX_LINEAGE);
        }
        Self::wrap(password, kdf, self.vault, epoch, roots, next, lineage)
    }

    pub fn upgrade(&self, keys: &Keys, password: &[u8]) -> Result<(Self, Keys)> {
        if self.format != LEGACY_FORMAT {
            return Err(invalid("the vault already has a signing key"));
        }
        if keys.epoch != self.epoch {
            return Err(Error::Rekeyed);
        }
        Self::wrap(password, self.kdf.clone(), self.vault, self.epoch, keys.roots(), Signer::generate()?, Vec::new())
    }

    pub fn is_legacy(&self) -> bool {
        self.format == LEGACY_FORMAT
    }

    pub fn supersedes(&self, other: &Header) -> bool {
        (self.format, self.epoch, self.digest()) > (other.format, other.epoch, other.digest())
    }

    pub fn follows(&self, local: &Header) -> bool {
        if self.vault != local.vault || !self.supersedes(local) {
            return false;
        }
        if self.is_legacy() || !self.is_sealed() {
            return false;
        }
        if local.is_legacy() {
            return true;
        }
        let start = if self.epoch > local.epoch {
            self.position(local.epoch, local.signer.as_deref())
        } else {
            local
                .lineage
                .last()
                .filter(|parent| self.lineage.len() == local.lineage.len() && self.lineage.last().is_some_and(|ours| ours.epoch == parent.epoch && ours.signer == parent.signer))
                .map(|_| self.lineage.len() - 1)
        };
        start.is_some_and(|start| self.lineage_holds(start))
    }

    pub fn descends_from(&self, other: &Header) -> bool {
        self.position(other.epoch, other.signer.as_deref()).is_some()
    }

    fn position(&self, epoch: u32, signer: Option<&[u8]>) -> Option<usize> {
        self.lineage.iter().position(|link| link.epoch == epoch && Some(link.signer.as_slice()) == signer)
    }

    fn lineage_holds(&self, start: usize) -> bool {
        let Some(own) = &self.signer else {
            return false;
        };
        self.lineage[start..].iter().enumerate().all(|(offset, link)| {
            let (epoch, signer) = match self.lineage.get(start + offset + 1) {
                Some(next) => (next.epoch, &next.signer),
                None => (self.epoch, own),
            };
            epoch > link.epoch && verify(&link.signer, &link_message(self.vault, epoch, signer), &link.signature)
        })
    }

    fn is_sealed(&self) -> bool {
        self.seal.as_deref().is_some_and(|seal| self.verify(&self.seal_message(), seal))
    }

    fn seal_message(&self) -> Vec<u8> {
        let unsealed = Self { seal: None, ..self.clone() };
        let mut message = SEAL_DOMAIN.to_vec();
        message.extend_from_slice(&unsealed.digest());
        message
    }

    pub fn digest(&self) -> Vec<u8> {
        digest::digest(&digest::SHA256, &self.to_bytes()).as_ref().to_vec()
    }

    pub fn verify(&self, message: &[u8], signature: &[u8]) -> bool {
        self.signer.as_deref().is_some_and(|public| verify(public, message, signature))
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        serde_json::to_vec(self).expect("a header always serializes")
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let header: Self = serde_json::from_slice(bytes).map_err(|_| Error::Corrupt)?;
        header.kdf.check()?;
        if (header.format == FORMAT) != header.signer.is_some() || header.lineage.len() > MAX_LINEAGE {
            return Err(Error::Corrupt);
        }
        if header.format != FORMAT && (!header.lineage.is_empty() || header.seal.is_some()) {
            return Err(Error::Corrupt);
        }
        Ok(header)
    }

    fn wrap(password: &[u8], kdf: KdfParams, vault: Id, epoch: u32, roots: BTreeMap<u32, Key>, signer: Signer, lineage: Vec<Link>) -> Result<(Self, Keys)> {
        let kek = kdf.stretch(password)?;
        let mut plain = Zeroizing::new(Vec::with_capacity(4 + roots.len() * ENTRY_LEN + signer.pkcs8.len()));
        plain.extend_from_slice(&(roots.len() as u32).to_be_bytes());
        for (epoch, root) in &roots {
            plain.extend_from_slice(&epoch.to_be_bytes());
            plain.extend_from_slice(root.as_bytes());
        }
        plain.extend_from_slice(&signer.pkcs8);
        let public = signer.public.clone();
        let wrapped = kek.seal(&Self::aad(FORMAT, vault, epoch, &kdf, Some(&public)), &plain)?;
        let mut header = Self { format: FORMAT, vault, epoch, kdf, wrapped, signer: Some(public), lineage, seal: None };
        let keys = Keys::new(epoch, roots, Some(signer))?;
        header.seal = Some(keys.sign(&header.seal_message())?);
        Ok((header, keys))
    }

    fn aad(format: u32, vault: Id, epoch: u32, kdf: &KdfParams, signer: Option<&[u8]>) -> Vec<u8> {
        let mut aad = HEADER_AAD.to_vec();
        aad.extend_from_slice(&format.to_be_bytes());
        aad.extend_from_slice(vault.as_bytes());
        aad.extend_from_slice(&epoch.to_be_bytes());
        aad.extend_from_slice(&kdf.canonical());
        if let Some(signer) = signer {
            aad.extend_from_slice(signer);
        }
        aad
    }
}

fn roots(entries: &[u8]) -> Result<BTreeMap<u32, Key>> {
    if entries.is_empty() || !entries.len().is_multiple_of(ENTRY_LEN) {
        return Err(Error::Corrupt);
    }
    let mut roots = BTreeMap::new();
    for entry in entries.as_chunks::<ENTRY_LEN>().0 {
        let epoch = u32::from_be_bytes(entry[..4].try_into().map_err(|_| Error::Corrupt)?);
        if roots.insert(epoch, Key::from_slice(&entry[4..])?).is_some() {
            return Err(Error::Corrupt);
        }
    }
    Ok(roots)
}

fn link_message(vault: Id, epoch: u32, signer: &[u8]) -> Vec<u8> {
    let mut message = LINK_DOMAIN.to_vec();
    message.extend_from_slice(vault.as_bytes());
    message.extend_from_slice(&epoch.to_be_bytes());
    message.extend_from_slice(signer);
    message
}

pub fn verify(public: &[u8], message: &[u8], signature: &[u8]) -> bool {
    UnparsedPublicKey::new(&ML_DSA_87, public).verify(message, signature).is_ok()
}

#[derive(Clone)]
struct Signer {
    pkcs8: Zeroizing<Vec<u8>>,
    public: Vec<u8>,
}

impl Signer {
    fn generate() -> Result<Self> {
        let pair = PqdsaKeyPair::generate(&ML_DSA_87_SIGNING).map_err(|_| Error::Crypto)?;
        let pkcs8 = pair.to_pkcs8v1().map_err(|_| Error::Crypto)?;
        Self::from_pkcs8(pkcs8.as_ref())
    }

    fn from_pkcs8(pkcs8: &[u8]) -> Result<Self> {
        let pair = PqdsaKeyPair::from_pkcs8(&ML_DSA_87_SIGNING, pkcs8).map_err(|_| Error::Corrupt)?;
        Ok(Self { pkcs8: Zeroizing::new(pkcs8.to_vec()), public: pair.public_key().as_ref().to_vec() })
    }

    fn sign(&self, message: &[u8]) -> Result<Vec<u8>> {
        let pair = PqdsaKeyPair::from_pkcs8(&ML_DSA_87_SIGNING, &self.pkcs8).map_err(|_| Error::Corrupt)?;
        let mut signature = vec![0u8; SIGNATURE_LEN];
        let length = pair.sign(message, &mut signature).map_err(|_| Error::Crypto)?;
        signature.truncate(length);
        Ok(signature)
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
    signer: Option<Signer>,
}

impl Keys {
    fn new(epoch: u32, roots: BTreeMap<u32, Key>, signer: Option<Signer>) -> Result<Self> {
        let mut epochs = BTreeMap::new();
        for (epoch, root) in roots {
            let item = root.derive(ITEM_PURPOSE)?;
            let attachment = root.derive(ATTACHMENT_PURPOSE)?;
            let generated = root.derive(GENERATED_PURPOSE)?;
            epochs.insert(epoch, EpochKeys { root, item, attachment, generated });
        }
        Ok(Self { epoch, epochs, signer })
    }

    fn roots(&self) -> BTreeMap<u32, Key> {
        self.epochs.iter().map(|(epoch, keys)| (*epoch, keys.root.clone())).collect()
    }

    pub fn can_sign(&self) -> bool {
        self.signer.is_some()
    }

    pub fn signer_public(&self) -> Option<&[u8]> {
        self.signer.as_ref().map(|signer| signer.public.as_slice())
    }

    pub fn sign(&self, message: &[u8]) -> Result<Vec<u8>> {
        self.signer.as_ref().ok_or_else(|| invalid("unlock with the master password once to sign for the vault"))?.sign(message)
    }

    pub fn epoch(&self) -> u32 {
        self.epoch
    }

    pub fn to_secret(&self) -> Zeroizing<Vec<u8>> {
        let signer = self.signer.as_ref().map_or(&[][..], |signer| signer.pkcs8.as_slice());
        let mut out = Zeroizing::new(Vec::with_capacity(SECRET_MAGIC.len() + 8 + self.epochs.len() * ENTRY_LEN + signer.len()));
        out.extend_from_slice(SECRET_MAGIC);
        out.extend_from_slice(&self.epoch.to_be_bytes());
        out.extend_from_slice(&(self.epochs.len() as u32).to_be_bytes());
        for (epoch, keys) in &self.epochs {
            out.extend_from_slice(&epoch.to_be_bytes());
            out.extend_from_slice(keys.root.as_bytes());
        }
        out.extend_from_slice(signer);
        out
    }

    pub fn from_secret(bytes: &[u8]) -> Result<Self> {
        let (epoch, roots, signer) = match bytes.strip_prefix(SECRET_MAGIC) {
            Some(rest) => {
                let epoch = u32::from_be_bytes(rest.get(..4).ok_or(Error::Corrupt)?.try_into().map_err(|_| Error::Corrupt)?);
                let count = u32::from_be_bytes(rest.get(4..8).ok_or(Error::Corrupt)?.try_into().map_err(|_| Error::Corrupt)?) as usize;
                let split = count.checked_mul(ENTRY_LEN).and_then(|length| length.checked_add(8)).ok_or(Error::Corrupt)?;
                let roots = roots(rest.get(8..split).ok_or(Error::Corrupt)?)?;
                let signer = Some(&rest[split..]).filter(|pkcs8| !pkcs8.is_empty()).map(Signer::from_pkcs8).transpose()?;
                (epoch, roots, signer)
            }
            None => {
                let epoch = u32::from_be_bytes(bytes.get(..4).ok_or(Error::Corrupt)?.try_into().map_err(|_| Error::Corrupt)?);
                (epoch, roots(&bytes[4..])?, None)
            }
        };
        if roots.keys().next_back() != Some(&epoch) {
            return Err(Error::Corrupt);
        }
        Keys::new(epoch, roots, signer)
    }

    fn at(&self, epoch: u32) -> Result<&EpochKeys> {
        match self.epochs.get(&epoch) {
            Some(keys) => Ok(keys),
            None if epoch > self.epoch => Err(Error::Rekeyed),
            None => Err(Error::Corrupt),
        }
    }

    pub fn seal_item(&self, item: &Item) -> Result<Vec<u8>> {
        crate::format::check_item(item)?;
        let plain = Zeroizing::new(crate::hidden::pad(serde_json::to_vec(item).map_err(|_| Error::Corrupt)?));
        self.at(self.epoch)?.item.seal(&aad(ITEM_PURPOSE, self.epoch, &item.id), &plain)
    }

    #[cfg(test)]
    pub(crate) fn seal_plain(&self, id: &Id, plain: &[u8]) -> Result<Vec<u8>> {
        self.at(self.epoch)?.item.seal(&aad(ITEM_PURPOSE, self.epoch, id), plain)
    }

    pub fn open_item(&self, id: Id, epoch: u32, blob: &[u8]) -> Result<Item> {
        let plain = self.at(epoch)?.item.open(&aad(ITEM_PURPOSE, epoch, &id), blob)?;
        let version = crate::format::version_of(&plain).ok_or(Error::Corrupt)?;
        if version > crate::format::NEWEST_ITEM {
            return Err(Error::Newer);
        }
        let mut item: Item = serde_json::from_slice(&plain).map_err(|_| Error::Corrupt)?;
        if item.id != id {
            return Err(Error::Corrupt);
        }
        item.format = crate::format::CURRENT;
        Ok(item)
    }

    pub fn for_hidden(epoch: u32, master: &Key) -> Result<Self> {
        let item = master.derive(ITEM_PURPOSE)?;
        let attachment = master.derive(ATTACHMENT_PURPOSE)?;
        let generated = master.derive(GENERATED_PURPOSE)?;
        let mut epochs = BTreeMap::new();
        epochs.insert(epoch, EpochKeys { root: master.clone(), item, attachment, generated });
        Ok(Self { epoch, epochs, signer: None })
    }

    pub fn outer_key(&self) -> Result<Key> {
        let oldest = self.epochs.values().next().ok_or(Error::Corrupt)?;
        oldest.root.derive(OUTER_PURPOSE)
    }

    pub fn vault_seed(&self) -> Result<u64> {
        let oldest = self.epochs.values().next().ok_or(Error::Corrupt)?;
        let key = oldest.root.derive(b"tessera/chaff/seed/v1")?;
        let bytes: [u8; 8] = key.as_bytes()[..8].try_into().map_err(|_| Error::Corrupt)?;
        let seed = u64::from_be_bytes(bytes);
        Ok(if seed == 0 { 1 } else { seed })
    }

    pub fn item_key(&self, epoch: u32) -> Result<&Key> {
        match self.epochs.get(&epoch) {
            Some(keys) => Ok(&keys.item),
            None if epoch > self.epoch => Err(Error::Rekeyed),
            None => Err(Error::Corrupt),
        }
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

pub(crate) fn aad(purpose: &[u8], epoch: u32, id: &Id) -> Vec<u8> {
    let mut aad = purpose.to_vec();
    aad.extend_from_slice(&epoch.to_be_bytes());
    aad.extend_from_slice(id.as_bytes());
    aad
}

#[cfg(test)]
pub(crate) fn legacy_header(password: &[u8], kdf: KdfParams) -> (Header, Keys) {
    let vault = Id::random().unwrap();
    let mut roots: BTreeMap<u32, Key> = BTreeMap::new();
    roots.insert(1, Key::random().unwrap());
    let mut plain = Vec::new();
    for (epoch, root) in &roots {
        plain.extend_from_slice(&epoch.to_be_bytes());
        plain.extend_from_slice(root.as_bytes());
    }
    let wrapped = kdf.stretch(password).unwrap().seal(&Header::aad(LEGACY_FORMAT, vault, 1, &kdf, None), &plain).unwrap();
    let header = Header { format: LEGACY_FORMAT, vault, epoch: 1, kdf, wrapped, signer: None, lineage: Vec::new(), seal: None };
    let keys = header.unlock(password).unwrap();
    (header, keys)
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
    fn rows_carry_their_format_and_unknown_newer_ones_are_left_alone() {
        let (_, keys) = Header::create(b"pw", test_kdf()).unwrap();
        let current = item();
        let sealed = keys.seal_item(&current).unwrap();
        let plain = keys.at(1).unwrap().item.open(&aad(ITEM_PURPOSE, 1, &current.id), &sealed).unwrap();
        assert_eq!(crate::format::version_of(&plain), Some(crate::format::CURRENT));

        let legacy = format!(r#"{{"id":"{}","kind":"login","created":{{"m":1,"c":0,"d":"{}"}},"fields":{{}}}}"#, current.id, current.created.device);
        let old_sealed = keys.seal_plain(&current.id, legacy.as_bytes()).unwrap();
        let opened = keys.open_item(current.id, 1, &old_sealed).unwrap();
        assert_eq!(opened, Item::new(current.id, Kind::Login, current.created), "an older row reads as the current model");
        assert_eq!(opened.format, crate::format::CURRENT);

        let same = format!(r#"{{"format":0,"id":"{}","kind":"login","created":{{"m":1,"c":0,"d":"{}"}},"fields":{{}}}}"#, current.id, current.created.device);
        let same_sealed = keys.seal_plain(&current.id, same.as_bytes()).unwrap();
        assert_eq!(keys.open_item(current.id, 1, &same_sealed).unwrap(), Item::new(current.id, Kind::Login, current.created), "a zero format marker still opens");

        let mut future = current.clone();
        future.format = crate::format::NEWEST_ITEM + 1;
        let future_sealed = keys.seal_item(&future).unwrap();
        assert!(matches!(keys.open_item(future.id, 1, &future_sealed), Err(Error::Newer)));
        let intact = keys.at(1).unwrap().item.open(&aad(ITEM_PURPOSE, 1, &future.id), &future_sealed).unwrap();
        assert_eq!(intact.trim_ascii_end(), serde_json::to_vec(&future).unwrap().as_slice(), "the newer row stays intact");
    }

    #[test]
    fn entries_over_the_limits_are_refused_before_sealing() {
        let (_, keys) = Header::create(b"pw", test_kdf()).unwrap();
        let stamp = Stamp { millis: 1, counter: 0, device: Id([1; 16]) };
        let mut long = Item::new(Id([2; 16]), Kind::Note, stamp);
        long.set(field::NOTES, Some("x".repeat(crate::protocol::MAX_FIELD + 1)), false, stamp);
        assert!(matches!(keys.seal_item(&long), Err(Error::Invalid(message)) if message.contains("64 KB")));
        let mut big = Item::new(Id([3; 16]), Kind::Note, stamp);
        for index in 0..20 {
            big.set(&format!("custom.f{index}"), Some("x".repeat(crate::protocol::MAX_FIELD - 512)), false, stamp);
        }
        assert!(matches!(keys.seal_item(&big), Err(Error::Invalid(message)) if message.contains("1 MiB")));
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
        let mut signer = header.clone();
        signer.signer = Some(Signer::generate().unwrap().public);
        assert!(matches!(signer.unlock(b"pw"), Err(Error::WrongPassword)));
        let mut format = header;
        format.format = 3;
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
        assert_eq!(restored.signer_public(), rekeyed.signer_public());
        assert_eq!(restored.open_item(item().id, 1, &sealed).unwrap(), item());
        assert!(Keys::from_secret(&rekeyed.to_secret()[..10]).is_err());
        let mut wrong_epoch = rekeyed.to_secret().to_vec();
        wrong_epoch[SECRET_MAGIC.len() + 3] = 9;
        assert!(Keys::from_secret(&wrong_epoch).is_err());
    }

    #[test]
    fn malformed_headers_are_rejected() {
        assert!(Header::from_bytes(b"{}").is_err());
        assert!(Header::from_bytes(b"not json").is_err());
        let (header, _) = Header::create(b"pw", test_kdf()).unwrap();
        let unsigned = Header { signer: None, ..header };
        assert!(Header::from_bytes(&unsigned.to_bytes()).is_err());
    }

    #[test]
    fn a_new_header_is_followed_only_along_a_signed_lineage() {
        let (first, keys) = Header::create(b"pw", test_kdf()).unwrap();
        let (second, second_keys) = first.rekey(&keys, b"pw2", test_kdf()).unwrap();
        let (third, _) = second.rekey(&second_keys, b"pw3", test_kdf()).unwrap();
        assert!(second.follows(&first));
        assert!(third.follows(&second));
        assert!(third.follows(&first), "a device that slept through two changes still follows");
        assert!(!first.follows(&second), "never back to an older header");
        let (sibling, _) = first.rekey(&keys, b"other", test_kdf()).unwrap();
        let (low, high) = if sibling.supersedes(&second) { (&second, &sibling) } else { (&sibling, &second) };
        assert!(high.follows(low), "two changes at the same moment settle on one header");

        let mut swapped = third.clone();
        swapped.wrapped = vec![0; swapped.wrapped.len()];
        assert!(!swapped.follows(&second), "the seal covers the wrapped keys");
        let (stranger, stranger_keys) = Header::create(b"x", test_kdf()).unwrap();
        let mut forged = Header { vault: first.vault, epoch: 9, ..stranger };
        forged.seal = Some(stranger_keys.sign(&forged.seal_message()).unwrap());
        assert!(!forged.follows(&second), "a header signed by nobody the vault knows is refused");

        let (branch, branch_keys) = first.rekey(&keys, b"elsewhere", test_kdf()).unwrap();
        let (branch, _) = branch.rekey(&branch_keys, b"again", test_kdf()).unwrap();
        assert!(!branch.follows(&second), "the parent key cannot build a longer chain past a newer header");
        assert!(!sibling.descends_from(&second) && third.descends_from(&second));
        let (taken, taken_keys) = second.rekey(&second_keys, b"leaked", test_kdf()).unwrap();
        let (taken, _) = taken.rekey(&taken_keys, b"stolen", test_kdf()).unwrap();
        assert!(!taken.follows(&third), "the key of the previous password cannot take over");
        let (fork, fork_keys) = first.rekey(&keys, b"old password", test_kdf()).unwrap();
        let (fork, fork_keys) = fork.rekey(&fork_keys, b"leaked", test_kdf()).unwrap();
        let (fork, _) = fork.rekey(&fork_keys, b"stolen", test_kdf()).unwrap();
        assert!(!fork.follows(&third), "a key older than the parent cannot fork past a newer header");
        assert_eq!(Header::from_bytes(&third.to_bytes()).unwrap(), third);
    }

    fn legacy(password: &[u8]) -> (Header, BTreeMap<u32, Key>) {
        let kdf = test_kdf();
        let vault = Id([3; 16]);
        let mut roots: BTreeMap<u32, Key> = BTreeMap::new();
        roots.insert(1, Key::random().unwrap());
        let mut plain = Vec::new();
        for (epoch, root) in &roots {
            plain.extend_from_slice(&epoch.to_be_bytes());
            plain.extend_from_slice(root.as_bytes());
        }
        let wrapped = kdf.stretch(password).unwrap().seal(&Header::aad(LEGACY_FORMAT, vault, 1, &kdf, None), &plain).unwrap();
        (Header { format: LEGACY_FORMAT, vault, epoch: 1, kdf, wrapped, signer: None, lineage: Vec::new(), seal: None }, roots)
    }

    #[test]
    fn legacy_headers_open_and_upgrade_to_a_signing_key() {
        let (old, roots) = legacy(b"pw");
        let old = Header::from_bytes(&old.to_bytes()).unwrap();
        assert!(old.is_legacy());
        let keys = old.unlock(b"pw").unwrap();
        assert!(!keys.can_sign());
        assert!(keys.sign(b"message").is_err());
        let sealed = keys.seal_item(&item()).unwrap();
        assert_eq!(keys.roots().len(), roots.len());

        let (upgraded, signing) = old.upgrade(&keys, b"pw").unwrap();
        assert_eq!((upgraded.format, upgraded.epoch, upgraded.vault), (FORMAT, 1, old.vault));
        assert!(upgraded.supersedes(&old) && !old.supersedes(&upgraded));
        assert!(upgraded.upgrade(&signing, b"pw").is_err());
        let reopened = upgraded.unlock(b"pw").unwrap();
        assert_eq!(reopened.open_item(item().id, 1, &sealed).unwrap(), item());
        let signature = reopened.sign(b"add device").unwrap();
        assert!(upgraded.verify(b"add device", &signature));
        assert!(!upgraded.verify(b"remove device", &signature));
        assert!(!old.verify(b"add device", &signature));
        assert_eq!(reopened.signer_public(), upgraded.signer.as_deref());
    }

    #[test]
    fn newer_headers_supersede_older_ones() {
        let (header, keys) = Header::create(b"pw", test_kdf()).unwrap();
        let (rekeyed, _) = header.rekey(&keys, b"new", test_kdf()).unwrap();
        assert!(rekeyed.supersedes(&header));
        assert!(!header.supersedes(&rekeyed));
        assert!(!header.supersedes(&header));
        let (rival, _) = header.rekey(&keys, b"other", test_kdf()).unwrap();
        assert_ne!(rival.supersedes(&rekeyed), rekeyed.supersedes(&rival), "same epoch is broken by the digest");
        let signature = keys.sign(b"statement").unwrap();
        assert!(header.verify(b"statement", &signature));
        assert!(!rekeyed.verify(b"statement", &signature), "a new password brings a new signer");
    }

    #[test]
    fn legacy_secrets_still_unlock() {
        let (header, roots) = legacy(b"pw");
        let keys = header.unlock(b"pw").unwrap();
        let mut secret = 1u32.to_be_bytes().to_vec();
        for (epoch, root) in &roots {
            secret.extend_from_slice(&epoch.to_be_bytes());
            secret.extend_from_slice(root.as_bytes());
        }
        let restored = Keys::from_secret(&secret).unwrap();
        let sealed = keys.seal_item(&item()).unwrap();
        assert_eq!(restored.open_item(item().id, 1, &sealed).unwrap(), item());
        assert!(!restored.can_sign());
        let (_, signing) = header.upgrade(&keys, b"pw").unwrap();
        let carried = Keys::from_secret(&signing.to_secret()).unwrap();
        assert_eq!(carried.signer_public(), signing.signer_public());
    }
}
