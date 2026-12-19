use std::path::Path;

use aws_lc_rs::digest;
use aws_lc_rs::kem::{Ciphertext, DecapsulationKey, EncapsulationKey, ML_KEM_1024};
use rusqlite::TransactionBehavior;
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::crypto::Key;
use crate::error::{Error, Result, invalid};
use crate::generated::Origin;
use crate::id::{ID_LEN, Id};
use crate::keys;
use crate::members::{self, Members};
use crate::protocol::Version;
use crate::replica;
use crate::vector::Vector;

pub const FORMAT: u32 = 1;
pub const PUBLIC_KEY_LEN: usize = 1568;
pub const SECRET_KEY_LEN: usize = 3168;
pub const CIPHERTEXT_LEN: usize = 1568;
pub const MAX_TITLE: usize = 1024;
pub const MAX_LOGIN: usize = 1024;
pub const MAX_PASSWORD: usize = 1024;
pub const MAX_TARGET: usize = 256;
const MAGIC: &str = "inbox";
const DOMAIN: &[u8] = b"tessera/inbox/v1";
const KEY_PURPOSE: &[u8] = b"tessera/inbox/payload/v1";
const AAD_DOMAIN: &[u8] = b"tessera/inbox/aad/v1";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockedLogin {
    pub title: String,
    pub username: Option<String>,
    pub password: String,
    pub domain: Option<String>,
    pub package: Option<String>,
    pub origin: Option<Origin>,
    pub created: u64,
    pub device: Id,
    #[serde(default)]
    pub update: Option<Id>,
    #[serde(default)]
    pub group: Option<Id>,
    #[serde(default)]
    pub as_new: bool,
    #[serde(default)]
    pub via_app: bool,
}

impl LockedLogin {
    fn normalize(mut self) -> Self {
        self.username = self.username.map(|name| name.trim().to_owned()).filter(|name| !name.is_empty());
        self.domain = self.domain.map(|domain| domain.trim().to_owned()).filter(|domain| !domain.is_empty());
        self.package = self.package.map(|package| package.trim().to_owned()).filter(|package| !package.is_empty());
        self
    }

    fn check(&self) -> Result<()> {
        if self.title.is_empty() || self.title.len() > MAX_TITLE || self.title.chars().any(char::is_control) {
            return Err(invalid("the saved login has a bad title"));
        }
        if self.username.as_ref().is_some_and(|name| name.len() > MAX_LOGIN || name.chars().any(char::is_control)) {
            return Err(invalid("the saved login has a bad username"));
        }
        if self.password.is_empty() || self.password.len() > MAX_PASSWORD {
            return Err(invalid("the saved login has a bad password"));
        }
        for (label, value) in [("domain", &self.domain), ("package", &self.package)] {
            if value.as_ref().is_some_and(|text| text.len() > MAX_TARGET || text.chars().any(|character| character.is_control() || character.is_whitespace())) {
                return Err(invalid(format!("the saved login has a bad {label}")));
            }
        }
        if self.domain.is_none() && self.package.is_none() {
            return Err(invalid("the saved login has no target"));
        }
        if self.as_new && self.update.is_some() {
            return Err(invalid("the saved login is malformed"));
        }
        if let Some(origin) = &self.origin {
            for text in [origin.place.as_deref(), origin.domain.as_deref(), origin.package.as_deref(), origin.username.as_deref()].into_iter().flatten() {
                if text.len() > MAX_TARGET || text.chars().any(char::is_control) {
                    return Err(invalid("the saved login has a bad origin"));
                }
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Unsigned {
    #[serde(rename = "tessera")]
    magic: String,
    format: u32,
    id: Id,
    vault: Id,
    #[serde(with = "crate::encoding::base64")]
    signer: Vec<u8>,
    #[serde(with = "crate::encoding::base64")]
    kem: Vec<u8>,
    #[serde(with = "crate::encoding::base64")]
    sealed: Vec<u8>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Envelope {
    #[serde(flatten)]
    body: Unsigned,
    #[serde(with = "crate::encoding::base64")]
    signature: Vec<u8>,
}

impl Envelope {
    pub fn id(&self) -> Id {
        self.body.id
    }

    pub fn vault(&self) -> Id {
        self.body.vault
    }

    pub fn signer(&self) -> &[u8] {
        &self.body.signer
    }

    pub fn check_field(&self, vault: Id, id: Id) -> Result<()> {
        if self.body.magic != MAGIC || self.body.format != FORMAT {
            return Err(invalid("the saved login has an unknown format"));
        }
        if self.body.vault != vault || self.body.id != id {
            return Err(invalid("the saved login belongs to another vault"));
        }
        if self.body.signer.is_empty() || self.body.kem.len() != CIPHERTEXT_LEN {
            return Err(invalid("the saved login is malformed"));
        }
        Ok(())
    }

    pub fn verify(&self) -> bool {
        let Ok(body) = serde_json::to_vec(&self.body) else {
            return false;
        };
        let mut message = DOMAIN.to_vec();
        message.extend_from_slice(&body);
        keys::verify(&self.body.signer, &message, &self.signature)
    }

    pub fn open(&self, secret: &[u8]) -> Result<LockedLogin> {
        if self.body.magic != MAGIC || self.body.format != FORMAT {
            return Err(invalid("the saved login has an unknown format"));
        }
        if secret.len() != SECRET_KEY_LEN || self.body.kem.len() != CIPHERTEXT_LEN {
            return Err(invalid("the saved login cannot be decrypted"));
        }
        let key = DecapsulationKey::new(&ML_KEM_1024, secret).map_err(|_| Error::Corrupt)?;
        let shared = key.decapsulate(Ciphertext::from(self.body.kem.as_slice())).map_err(|_| Error::Corrupt)?;
        let seal = Key::from_slice(shared.as_ref())?.derive(KEY_PURPOSE)?;
        let plain = seal.open(&aad(self.body.format, self.body.vault, &self.body.id), &self.body.sealed)?;
        let payload: LockedLogin = serde_json::from_slice(&plain).map_err(|_| Error::Corrupt)?;
        payload.check()?;
        Ok(payload.normalize())
    }
}

pub fn looks_like(blob: &[u8]) -> bool {
    serde_json::from_slice::<serde_json::Value>(blob)
        .ok()
        .and_then(|value| value.get("tessera").and_then(|magic| magic.as_str()).map(|magic| magic == MAGIC))
        .unwrap_or(false)
}

pub fn newer(blob: &[u8]) -> bool {
    crate::format::version_of(blob).is_some_and(|version| version > FORMAT)
}

pub fn parse(blob: &[u8]) -> Result<Envelope> {
    let envelope: Envelope = serde_json::from_slice(blob).map_err(|_| invalid("the saved login is malformed"))?;
    if envelope.body.magic != MAGIC || envelope.body.format != FORMAT {
        return Err(invalid("the saved login has an unknown format"));
    }
    Ok(envelope)
}

fn message(body: &Unsigned) -> Result<Vec<u8>> {
    let bytes = serde_json::to_vec(body).map_err(|_| Error::Corrupt)?;
    let mut message = DOMAIN.to_vec();
    message.extend_from_slice(&bytes);
    Ok(message)
}

fn aad(format: u32, vault: Id, id: &Id) -> Vec<u8> {
    let mut aad = AAD_DOMAIN.to_vec();
    aad.extend_from_slice(&format.to_be_bytes());
    aad.extend_from_slice(vault.as_bytes());
    aad.extend_from_slice(id.as_bytes());
    aad
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppliedRecord {
    pub record: Id,
    pub item: Option<Id>,
    pub applied: bool,
    pub reason: String,
    pub title: Option<String>,
    pub username: Option<String>,
    pub result: Option<crate::save::SaveOutcome>,
}

pub struct KeyPair {
    pub public: Vec<u8>,
    pub secret: Zeroizing<Vec<u8>>,
}

pub fn generate() -> Result<KeyPair> {
    let key = DecapsulationKey::generate(&ML_KEM_1024).map_err(|_| Error::Crypto)?;
    let public = key.encapsulation_key().map_err(|_| Error::Crypto)?.key_bytes().map_err(|_| Error::Crypto)?.as_ref().to_vec();
    let secret = key.key_bytes().map_err(|_| Error::Crypto)?.as_ref().to_vec();
    if public.len() != PUBLIC_KEY_LEN || secret.len() != SECRET_KEY_LEN {
        return Err(Error::Crypto);
    }
    Ok(KeyPair { public, secret: Zeroizing::new(secret) })
}

pub fn key_id(public: &[u8]) -> Result<Id> {
    let mut digest_input = b"tessera inbox key ".to_vec();
    digest_input.extend_from_slice(public);
    let digest = digest::digest(&digest::SHA256, &digest_input);
    Id::from_slice(&digest.as_ref()[..ID_LEN])
}

pub fn item_id(record: Id) -> Result<Id> {
    let mut digest_input = b"tessera inbox item ".to_vec();
    digest_input.extend_from_slice(record.as_bytes());
    let digest = digest::digest(&digest::SHA256, &digest_input);
    Id::from_slice(&digest.as_ref()[..ID_LEN])
}

pub fn seal(public: &[u8], vault: Id, record: Id, payload: &LockedLogin, signer: Vec<u8>, sign: impl FnOnce(&[u8]) -> Result<Vec<u8>>) -> Result<Vec<u8>> {
    let payload = payload.clone().normalize();
    payload.check()?;
    let key = EncapsulationKey::new(&ML_KEM_1024, public).map_err(|_| Error::Crypto)?;
    let (ciphertext, shared) = key.encapsulate().map_err(|_| Error::Crypto)?;
    if ciphertext.as_ref().len() != CIPHERTEXT_LEN {
        return Err(Error::Crypto);
    }
    let seal_key = Key::from_slice(shared.as_ref())?.derive(KEY_PURPOSE)?;
    let plain = Zeroizing::new(serde_json::to_vec(&payload).map_err(|_| Error::Corrupt)?);
    let sealed = seal_key.seal(&aad(FORMAT, vault, &record), &plain)?;
    let body = Unsigned { magic: MAGIC.to_owned(), format: FORMAT, id: record, vault, signer, kem: ciphertext.as_ref().to_vec(), sealed };
    let signature = sign(&message(&body)?)?;
    serde_json::to_vec(&Envelope { body, signature }).map_err(|_| Error::Corrupt)
}

pub fn discard_locked(path: &Path, record: Id) -> Result<()> {
    let mut db = replica::open(path)?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute("DELETE FROM versions WHERE id = ?1", [record])?;
    tx.commit()?;
    Ok(())
}

pub fn save_locked(path: &Path, payload: &LockedLogin, signer: Vec<u8>, sign: impl FnOnce(&[u8]) -> Result<Vec<u8>>) -> Result<Id> {
    let mut db = replica::open(path)?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let header = replica::header(&tx)?.ok_or_else(|| invalid("this device holds no vault yet"))?;
    let members = Members::compute(Some(&header), &replica::statements(&tx)?);
    if !members.contains(&members::fingerprint(&signer)) {
        return Err(invalid("this device is not in the vault"));
    }
    let public = members.inbox.ok_or_else(|| invalid("the vault has no inbox key yet"))?;
    let record = Id::random()?;
    let payload = LockedLogin { device: replica::device(&tx)?, ..payload.clone() };
    let blob = seal(&public, header.vault, record, &payload, signer, sign)?;
    let vector = replica::stamp_vector(&tx, Vector::default(), &[])?;
    replica::store_version(&tx, &Version { id: record, vector, epoch: header.epoch, blob }, None)?;
    tx.commit()?;
    Ok(record)
}
