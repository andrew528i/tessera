use std::path::Path;

use aws_lc_rs::digest;
use aws_lc_rs::kem::{Ciphertext, DecapsulationKey, EncapsulationKey, ML_KEM_1024};
use rusqlite::TransactionBehavior;
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::crypto::{Key, SEAL_OVERHEAD};
use crate::error::{Error, Result, invalid};
use crate::hidden;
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
const HIDDEN_DOMAIN: &[u8] = b"tessera/hidden-inbox/v1";
const HIDDEN_PAYLOAD_PURPOSE: &[u8] = b"tessera/hidden-inbox/payload/v1";
const HIDDEN_AAD_DOMAIN: &[u8] = b"tessera/hidden-inbox/aad/v1";
pub const HIDDEN_CHUNK: usize = 640;
pub const HIDDEN_FIELD: &str = "custom.hiddenInbox";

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

#[derive(Clone)]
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

pub fn discard_locked(path: &Path, record: Id, row: Option<&[u8]>) -> Result<()> {
    let mut db = replica::open(path)?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let rows = replica::siblings(&tx, record)?;
    if let (Some(row), Some(header)) = (row, replica::header(&tx)?) {
        let outer = hidden::outer_key_for(&header)?;
        for candidate in &rows {
            let Ok(inner) = hidden::outer_open(&outer, candidate.epoch, record, &candidate.blob) else { continue };
            if replica::hash(&inner) != row {
                continue;
            }
            let mut noise = Zeroizing::new(vec![0u8; inner.len()]);
            crate::crypto::fill_random(&mut noise)?;
            let blob = hidden::outer_seal(&outer, candidate.epoch, record, &noise)?;
            let vector = hidden::derive([&candidate.vector], replica::device(&tx)?)?;
            replica::store_version(&tx, &Version { id: record, vector, epoch: candidate.epoch, blob }, None)?;
        }
    }
    for row in rows.iter().filter(|row| looks_like(&row.blob)) {
        tx.execute("DELETE FROM versions WHERE id = ?1 AND hash = ?2", rusqlite::params![record, row.hash])?;
    }
    tx.commit()?;
    Ok(())
}

pub fn encode_keypair(pair: &KeyPair) -> String {
    let mut bytes = Vec::with_capacity(pair.public.len() + pair.secret.len());
    bytes.extend_from_slice(&pair.public);
    bytes.extend_from_slice(&pair.secret);
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

pub fn decode_keypair(text: &str) -> Result<KeyPair> {
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD.decode(text).map_err(|_| Error::Corrupt)?;
    if bytes.len() != PUBLIC_KEY_LEN + SECRET_KEY_LEN {
        return Err(Error::Corrupt);
    }
    let public = bytes[..PUBLIC_KEY_LEN].to_vec();
    let secret = Zeroizing::new(bytes[PUBLIC_KEY_LEN..].to_vec());
    let key = DecapsulationKey::new(&ML_KEM_1024, &secret).map_err(|_| Error::Corrupt)?;
    drop(key);
    Ok(KeyPair { public, secret })
}

pub fn keypair_parts(pair: &KeyPair) -> Vec<String> {
    let encoded = encode_keypair(pair);
    encoded
        .as_bytes()
        .chunks(HIDDEN_CHUNK)
        .enumerate()
        .map(|(index, chunk)| format!("{index:03}:{}", std::str::from_utf8(chunk).expect("base64 is ascii")))
        .collect()
}

pub fn join_keypair_parts(parts: &[String]) -> Result<String> {
    let mut sorted: Vec<&String> = parts.iter().collect();
    sorted.sort();
    let mut encoded = String::new();
    for (index, part) in sorted.iter().enumerate() {
        let (prefix, chunk) = part.split_once(':').ok_or(Error::Corrupt)?;
        if prefix.parse::<usize>().map_err(|_| Error::Corrupt)? != index {
            return Err(Error::Corrupt);
        }
        encoded.push_str(chunk);
    }
    Ok(encoded)
}

pub struct HiddenRecord {
    pub signer: Vec<u8>,
    pub payload: LockedLogin,
}

fn hidden_aad(format: u32, vault: Id, id: &Id) -> Vec<u8> {
    let mut aad = HIDDEN_AAD_DOMAIN.to_vec();
    aad.extend_from_slice(&format.to_be_bytes());
    aad.extend_from_slice(vault.as_bytes());
    aad.extend_from_slice(id.as_bytes());
    aad
}

fn hidden_bucket(payload_len: usize, signer_len: usize, signature_len: usize) -> usize {
    hidden::bucket_len(CIPHERTEXT_LEN + 12 + signer_len + payload_len + signature_len)
}

pub fn hidden_record_len(payload: &LockedLogin, signer_len: usize, signature_len: usize) -> Result<usize> {
    let payload = payload.clone().normalize();
    payload.check()?;
    let payload_json = serde_json::to_vec(&payload).map_err(|_| Error::Corrupt)?;
    Ok(hidden_bucket(payload_json.len(), signer_len, signature_len) + 2 * SEAL_OVERHEAD)
}

pub fn save_locked_hidden(
    path: &Path,
    payload: &LockedLogin,
    hidden_public: &[u8],
    signer: Vec<u8>,
    sign: impl FnOnce(&[u8]) -> Result<Vec<u8>>,
) -> Result<Id> {
    Ok(save_locked_hidden_row(path, payload, hidden_public, signer, sign)?.0)
}

pub fn save_locked_hidden_row(
    path: &Path,
    payload: &LockedLogin,
    hidden_public: &[u8],
    signer: Vec<u8>,
    sign: impl FnOnce(&[u8]) -> Result<Vec<u8>>,
) -> Result<(Id, Vec<u8>)> {
    let mut db = replica::open(path)?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let header = replica::header(&tx)?.ok_or_else(|| invalid("this device holds no vault yet"))?;
    let members = Members::compute(Some(&header), &replica::statements(&tx)?);
    if !members.contains(&members::fingerprint(&signer)) {
        return Err(invalid("this device is not in the vault"));
    }
    if hidden_public.len() != PUBLIC_KEY_LEN {
        return Err(invalid("the hidden inbox key is malformed"));
    }
    let outer = hidden::outer_key_for(&header)?;
    spend_budget(&tx)?;
    let record = free_single(&tx, &outer)?;
    let payload = LockedLogin { device: replica::device(&tx)?, ..payload.clone() }.normalize();
    payload.check()?;
    let payload_json = serde_json::to_vec(&payload).map_err(|_| Error::Corrupt)?;
    let mut message = HIDDEN_DOMAIN.to_vec();
    message.extend_from_slice(header.vault.as_bytes());
    message.extend_from_slice(record.as_bytes());
    message.extend_from_slice(&payload_json);
    let signature = sign(&message)?;
    let bucket = hidden_bucket(payload_json.len(), signer.len(), signature.len());
    let inner_len = bucket + SEAL_OVERHEAD;
    let plain_len = bucket - CIPHERTEXT_LEN;
    let mut plain = Vec::with_capacity(plain_len);
    plain.extend_from_slice(&(signer.len() as u32).to_be_bytes());
    plain.extend_from_slice(&signer);
    plain.extend_from_slice(&(payload_json.len() as u32).to_be_bytes());
    plain.extend_from_slice(&payload_json);
    plain.extend_from_slice(&(signature.len() as u32).to_be_bytes());
    plain.extend_from_slice(&signature);
    plain.resize(plain_len, b' ');
    let key = EncapsulationKey::new(&ML_KEM_1024, hidden_public).map_err(|_| Error::Crypto)?;
    let (ciphertext, shared) = key.encapsulate().map_err(|_| Error::Crypto)?;
    if ciphertext.as_ref().len() != CIPHERTEXT_LEN {
        return Err(Error::Crypto);
    }
    let seal_key = Key::from_slice(shared.as_ref())?.derive(HIDDEN_PAYLOAD_PURPOSE)?;
    let sealed = seal_key.seal(&hidden_aad(FORMAT, header.vault, &record), &plain)?;
    let mut inner = Vec::with_capacity(ciphertext.as_ref().len() + sealed.len());
    inner.extend_from_slice(ciphertext.as_ref());
    inner.extend_from_slice(&sealed);
    if inner.len() != inner_len {
        return Err(Error::Corrupt);
    }
    let row = replica::hash(&inner);
    let blob = hidden::outer_seal(&outer, header.epoch, record, &inner)?;
    replica::store_version(&tx, &Version { id: record, vector: hidden::lineage()?, epoch: header.epoch, blob }, None)?;
    tx.commit()?;
    Ok((record, row))
}

fn free_single(db: &rusqlite::Connection, outer: &Key) -> Result<Id> {
    match pick_single(db, outer)? {
        Some(id) => Ok(id),
        None => Id::random(),
    }
}

fn pick_single(db: &rusqlite::Connection, outer: &Key) -> Result<Option<Id>> {
    let mut counts: std::collections::BTreeMap<Id, (usize, bool)> = std::collections::BTreeMap::new();
    for row in replica::all_rows(db)? {
        let free = hidden::bucket_of_blob(row.blob.len()).is_some() && hidden::outer_open(outer, row.epoch, row.id, &row.blob).is_ok();
        let entry = counts.entry(row.id).or_insert((0, true));
        entry.0 += 1;
        entry.1 &= free;
    }
    let singles: Vec<Id> = counts.into_iter().filter(|(_, (rows, free))| *rows == 1 && *free).map(|(id, _)| id).collect();
    if singles.is_empty() {
        return Ok(None);
    }
    Ok(Some(singles[hidden::random_below(singles.len())?]))
}

fn spend_budget(db: &rusqlite::Connection) -> Result<bool> {
    let day = crate::clock::now_millis() / hidden::DAY_MILLIS;
    let spent = if replica::number(db, "decoy.day")? == day { replica::number(db, "decoy.count")? } else { 0 };
    replica::set_number(db, "decoy.day", day)?;
    replica::set_number(db, "decoy.count", spent + 1)?;
    Ok(spent < hidden::DAILY_CAP as u64)
}

fn within_ceiling(db: &rusqlite::Connection, outer: &Key, adding: usize) -> Result<bool> {
    let mut ordinary = 0usize;
    let mut opaque = 0usize;
    for row in replica::all_rows(db)? {
        if hidden::outer_open(outer, row.epoch, row.id, &row.blob).is_ok() {
            opaque += row.blob.len();
        } else {
            ordinary += row.blob.len();
        }
    }
    Ok(opaque.saturating_add(adding) <= ordinary.saturating_mul(2).saturating_add(4 * 1024 * 1024))
}

pub fn open_any_hidden_record(pairs: &[KeyPair], vault: Id, record: Id, inner: &[u8]) -> Result<HiddenRecord> {
    let mut failure = Error::Corrupt;
    for pair in pairs {
        match open_hidden_record(&pair.secret, vault, record, inner) {
            Ok(opened) => return Ok(opened),
            Err(Error::Invalid(message)) => failure = Error::Invalid(message),
            Err(_) => {}
        }
    }
    Err(failure)
}

pub fn open_hidden_record(secret: &[u8], vault: Id, record: Id, inner: &[u8]) -> Result<HiddenRecord> {
    if secret.len() != SECRET_KEY_LEN || inner.len() < CIPHERTEXT_LEN + SEAL_OVERHEAD {
        return Err(invalid("the saved login cannot be decrypted"));
    }
    let ciphertext = &inner[..CIPHERTEXT_LEN];
    let sealed = &inner[CIPHERTEXT_LEN..];
    let key = DecapsulationKey::new(&ML_KEM_1024, secret).map_err(|_| Error::Corrupt)?;
    let shared = key.decapsulate(Ciphertext::from(ciphertext)).map_err(|_| Error::Corrupt)?;
    let seal_key = Key::from_slice(shared.as_ref())?.derive(HIDDEN_PAYLOAD_PURPOSE)?;
    let plain = seal_key.open(&hidden_aad(FORMAT, vault, &record), sealed)?;
    let read_u32 = |offset: &mut usize| -> Result<usize> {
        let bytes = plain.get(*offset..*offset + 4).ok_or(Error::Corrupt)?;
        *offset += 4;
        Ok(u32::from_be_bytes(bytes.try_into().map_err(|_| Error::Corrupt)?) as usize)
    };
    let mut offset = 0usize;
    let signer_len = read_u32(&mut offset)?;
    let signer = plain.get(offset..offset + signer_len).ok_or(Error::Corrupt)?.to_vec();
    offset += signer_len;
    let payload_len = read_u32(&mut offset)?;
    let payload_json = plain.get(offset..offset + payload_len).ok_or(Error::Corrupt)?.to_vec();
    offset += payload_len;
    let signature_len = read_u32(&mut offset)?;
    let signature = plain.get(offset..offset + signature_len).ok_or(Error::Corrupt)?;
    offset += signature_len;
    if plain.get(offset..).is_none_or(|padding| padding.iter().any(|byte| *byte != b' ')) {
        return Err(Error::Corrupt);
    }
    let payload: LockedLogin = serde_json::from_slice(&payload_json).map_err(|_| Error::Corrupt)?;
    payload.check()?;
    let mut message = HIDDEN_DOMAIN.to_vec();
    message.extend_from_slice(vault.as_bytes());
    message.extend_from_slice(record.as_bytes());
    message.extend_from_slice(&payload_json);
    if !crate::keys::verify(&signer, &message, signature) {
        return Err(invalid("the signature is wrong"));
    }
    Ok(HiddenRecord { signer, payload: payload.normalize() })
}

pub fn save_locked(path: &Path, payload: &LockedLogin, signer: Vec<u8>, sign: impl FnOnce(&[u8]) -> Result<Vec<u8>>) -> Result<Id> {
    Ok(save_locked_row(path, payload, signer, sign)?.0)
}

pub fn save_locked_row(path: &Path, payload: &LockedLogin, signer: Vec<u8>, sign: impl FnOnce(&[u8]) -> Result<Vec<u8>>) -> Result<(Id, Vec<u8>)> {
    let mut db = replica::open(path)?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let header = replica::header(&tx)?.ok_or_else(|| invalid("this device holds no vault yet"))?;
    let members = Members::compute(Some(&header), &replica::statements(&tx)?);
    if !members.contains(&members::fingerprint(&signer)) {
        return Err(invalid("this device is not in the vault"));
    }
    let public = members.inbox.clone().ok_or_else(|| invalid("the vault has no inbox key yet"))?;
    let record = Id::random()?;
    let payload = LockedLogin { device: replica::device(&tx)?, ..payload.clone() };
    let signer_len = signer.len();
    let blob = seal(&public, header.vault, record, &payload, signer, sign)?;
    let vector = replica::stamp_vector(&tx, Vector::default(), &[])?;
    let mut row = replica::hash(&blob);
    replica::store_version(&tx, &Version { id: record, vector, epoch: header.epoch, blob }, None)?;
    if members.devices.values().all(|member| member.version >= members::APP_VERSION) {
        let payload_json = serde_json::to_vec(&payload.clone().normalize()).map_err(|_| Error::Corrupt)?;
        if let Some(decoy) = write_decoy(&tx, &header, hidden_bucket(payload_json.len(), signer_len, keys::SIGNATURE_LEN))? {
            row = decoy;
        }
    }
    tx.commit()?;
    Ok((record, row))
}

fn write_decoy(db: &rusqlite::Connection, header: &keys::Header, bucket: usize) -> Result<Option<Vec<u8>>> {
    let outer = hidden::outer_key_for(header)?;
    if !spend_budget(db)? || !within_ceiling(db, &outer, bucket + 2 * SEAL_OVERHEAD)? {
        return Ok(None);
    }
    let Some(decoy) = pick_single(db, &outer)? else { return Ok(None) };
    let mut noise = Zeroizing::new(vec![0u8; bucket + SEAL_OVERHEAD]);
    crate::crypto::fill_random(&mut noise)?;
    let row = replica::hash(&noise);
    let blob = hidden::outer_seal(&outer, header.epoch, decoy, &noise)?;
    replica::store_version(db, &Version { id: decoy, vector: hidden::lineage()?, epoch: header.epoch, blob }, None)?;
    Ok(Some(row))
}

pub fn maybe_decoys(path: &Path, chance: f64) -> Result<usize> {
    let mut written = 0;
    while maybe_decoy(path, chance)? {
        written += 1;
    }
    Ok(written)
}

pub fn maybe_decoy(path: &Path, chance: f64) -> Result<bool> {
    if hidden::random_unit()? >= chance {
        return Ok(false);
    }
    let mut db = replica::open(path)?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let Some(header) = replica::header(&tx)? else { return Ok(false) };
    let members = Members::compute(Some(&header), &replica::statements(&tx)?);
    if members.inbox.is_none() || !members.devices.values().all(|member| member.version >= members::APP_VERSION) {
        return Ok(false);
    }
    let written = write_decoy(&tx, &header, hidden::RECORD_BUCKET)?.is_some();
    tx.commit()?;
    Ok(written)
}
