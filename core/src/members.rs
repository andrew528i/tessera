use std::collections::{BTreeMap, BTreeSet};

use aws_lc_rs::digest;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result, invalid};
use crate::id::Id;
use crate::keys::{Header, Keys, verify};
use crate::protocol::MAX_DEVICE_NAME;

const DOMAIN: &[u8] = b"tessera/statement/v1";
pub const MAX_ADDRESSES: usize = 8;
const MAX_ADDRESS: usize = 255;
const MAX_PUSH: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DeviceKind {
    Desktop,
    Mobile,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "claim", rename_all = "lowercase")]
pub enum Claim {
    Add { fingerprint: String, name: String, kind: DeviceKind },
    Rename { fingerprint: String, name: String },
    Remove { fingerprint: String },
    Profile { fingerprint: String, kind: DeviceKind, addresses: Vec<String>, push: Option<String>, #[serde(default = "legacy_version")] version: u32 },
    Inbox { #[serde(with = "crate::encoding::base64")] key: Vec<u8> },
}

pub const APP_VERSION: u32 = 3;

fn legacy_version() -> u32 {
    1
}

impl Claim {
    pub fn fingerprint(&self) -> &str {
        match self {
            Self::Add { fingerprint, .. }
            | Self::Rename { fingerprint, .. }
            | Self::Remove { fingerprint }
            | Self::Profile { fingerprint, .. } => fingerprint,
            Self::Inbox { .. } => "",
        }
    }

    fn check(&self) -> Result<()> {
        if let Self::Inbox { key } = self {
            if key.len() != crate::inbox::PUBLIC_KEY_LEN {
                return Err(invalid("the inbox key is malformed"));
            }
            return Ok(());
        }
        if !is_fingerprint(self.fingerprint()) {
            return Err(invalid("a device fingerprint is malformed"));
        }
        match self {
            Self::Add { name, .. } | Self::Rename { name, .. } => device_name(name).map(drop),
            Self::Remove { .. } | Self::Inbox { .. } => Ok(()),
            Self::Profile { addresses, push, version, .. } => {
                let bad_address = addresses.iter().any(|address| {
                    address.is_empty()
                        || address.len() > MAX_ADDRESS
                        || !address.chars().all(|character| character.is_ascii_alphanumeric() || ".-:[]".contains(character))
                });
                if addresses.len() > MAX_ADDRESSES
                    || bad_address
                    || *version == 0
                    || push.as_ref().is_some_and(|push| push.is_empty() || push.len() > MAX_PUSH)
                {
                    return Err(invalid("a device profile is malformed"));
                }
                Ok(())
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "signer", rename_all = "lowercase")]
enum Signer {
    Vault {
        vault: Id,
        epoch: u32,
    },
    Device {
        #[serde(with = "crate::encoding::base64")]
        key: Vec<u8>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Body {
    #[serde(default = "crate::format::default_version")]
    format: u32,
    #[serde(flatten)]
    claim: Claim,
    at: u64,
    #[serde(flatten)]
    signer: Signer,
}

#[derive(Serialize, Deserialize)]
struct Envelope {
    #[serde(with = "crate::encoding::base64")]
    body: Vec<u8>,
    #[serde(with = "crate::encoding::base64")]
    signature: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Statement {
    pub claim: Claim,
    pub at: u64,
    pub digest: Vec<u8>,
    pub(crate) by_vault: bool,
}

pub fn fingerprint(key: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(digest::digest(&digest::SHA256, key))
}

pub fn is_fingerprint(text: &str) -> bool {
    text.len() == 43 && text.chars().all(|character| character.is_ascii_alphanumeric() || "-_".contains(character))
}

pub fn device_name(name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > MAX_DEVICE_NAME || name.chars().any(char::is_control) {
        return Err(invalid(format!("device names have 1 to {MAX_DEVICE_NAME} printable characters")));
    }
    Ok(name.to_owned())
}

fn message(body: &[u8]) -> Vec<u8> {
    let mut message = DOMAIN.to_vec();
    message.extend_from_slice(body);
    message
}

fn seal(body: &Body, sign: impl FnOnce(&[u8]) -> Result<Vec<u8>>) -> Result<Vec<u8>> {
    body.claim.check()?;
    let body = serde_json::to_vec(body).map_err(|_| Error::Corrupt)?;
    let signature = sign(&message(&body))?;
    serde_json::to_vec(&Envelope { body, signature }).map_err(|_| Error::Corrupt)
}

pub fn sign_vault(claim: Claim, at: u64, header: &Header, keys: &Keys) -> Result<Vec<u8>> {
    if keys.signer_public() != header.signer.as_deref() || keys.epoch() != header.epoch {
        return Err(Error::Rekeyed);
    }
    if matches!(claim, Claim::Profile { .. }) {
        return Err(invalid("a device signs its own profile"));
    }
    seal(&Body { format: crate::format::CURRENT, claim, at, signer: Signer::Vault { vault: header.vault, epoch: header.epoch } }, |message| keys.sign(message))
}

pub fn sign_device(claim: Claim, at: u64, key: &[u8], sign: impl FnOnce(&[u8]) -> Result<Vec<u8>>) -> Result<Vec<u8>> {
    if !matches!(claim, Claim::Profile { .. }) || claim.fingerprint() != fingerprint(key) {
        return Err(invalid("a device signs only its own profile"));
    }
    let claim = match claim {
        Claim::Profile { fingerprint, kind, addresses, push, .. } => Claim::Profile { fingerprint, kind, addresses, push, version: APP_VERSION },
        other => other,
    };
    seal(
        &Body {
            format: crate::format::CURRENT,
            claim,
            at,
            signer: Signer::Device { key: key.to_vec() },
        },
        sign,
    )
}

pub fn version(statement: &[u8]) -> Option<u32> {
    let envelope: Envelope = serde_json::from_slice(statement).ok()?;
    crate::format::version_of(&envelope.body)
}

pub fn read(statement: &[u8], header: &Header) -> Option<Statement> {
    let envelope: Envelope = serde_json::from_slice(statement).ok()?;
    let version = crate::format::version_of(&envelope.body)?;
    if version == 0 || version > crate::format::CURRENT {
        return None;
    }
    let body: Body = serde_json::from_slice(&envelope.body).ok()?;
    body.claim.check().ok()?;
    let message = message(&envelope.body);
    let by_vault = match &body.signer {
        Signer::Vault { vault, epoch } => {
            if *vault != header.vault || *epoch != header.epoch || !header.verify(&message, &envelope.signature) {
                return None;
            }
            if matches!(body.claim, Claim::Profile { .. }) {
                return None;
            }
            true
        }
        Signer::Device { key } => {
            if !matches!(body.claim, Claim::Profile { .. }) || fingerprint(key) != body.claim.fingerprint() {
                return None;
            }
            if !verify(key, &message, &envelope.signature) {
                return None;
            }
            false
        }
    };
    Some(Statement { claim: body.claim, at: body.at, digest: crate::replica::hash(statement), by_vault })
}

pub(crate) fn claim_of(statement: &[u8]) -> Option<(Claim, u64)> {
    let envelope: Envelope = serde_json::from_slice(statement).ok()?;
    let body: Body = serde_json::from_slice(&envelope.body).ok()?;
    matches!(body.signer, Signer::Vault { .. }).then_some((body.claim, body.at))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    pub fingerprint: String,
    pub name: String,
    pub kind: DeviceKind,
    pub addresses: Vec<String>,
    pub push: Option<String>,
    pub added: u64,
    pub version: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Members {
    pub devices: BTreeMap<String, Member>,
    pub removed: BTreeSet<String>,
    pub keep: BTreeSet<Vec<u8>>,
    pub inbox: Option<Vec<u8>>,
}

fn rank(claim: &Claim) -> u8 {
    match claim {
        Claim::Add { .. } => 0,
        Claim::Rename { .. } => 1,
        Claim::Remove { .. } => 2,
        Claim::Inbox { .. } => 3,
        Claim::Profile { .. } => 4,
    }
}

impl Members {
    pub fn compute(header: Option<&Header>, statements: &[Vec<u8>]) -> Members {
        let Some(header) = header else {
            return Members::default();
        };
        let mut valid: Vec<Statement> = statements.iter().filter_map(|statement| read(statement, header)).collect();
        valid.sort_by(|left, right| (left.at, rank(&left.claim), &left.digest).cmp(&(right.at, rank(&right.claim), &right.digest)));
        let mut members = Members::default();
        let mut latest: BTreeMap<(String, u8), Vec<u8>> = BTreeMap::new();
        for statement in valid.iter().filter(|statement| statement.by_vault) {
            match &statement.claim {
                Claim::Inbox { key } => {
                    if members.inbox.is_none() {
                        members.inbox = Some(key.clone());
                        latest.insert(("inbox".to_owned(), 4), statement.digest.clone());
                    }
                }
                Claim::Remove { fingerprint } => {
                    members.removed.insert(fingerprint.clone());
                    latest.insert((fingerprint.clone(), 0), statement.digest.clone());
                }
                Claim::Add { fingerprint, name, kind } => {
                    let member = members.devices.entry(fingerprint.clone()).or_insert_with(|| Member {
                        fingerprint: fingerprint.clone(),
                        name: name.clone(),
                        kind: *kind,
                        addresses: Vec::new(),
                        push: None,
                        added: statement.at,
                        version: legacy_version(),
                    });
                    member.name = name.clone();
                    member.kind = *kind;
                    member.added = member.added.min(statement.at);
                    latest.insert((fingerprint.clone(), 1), statement.digest.clone());
                    latest.remove(&(fingerprint.clone(), 2));
                }
                Claim::Rename { fingerprint, name } => {
                    if let Some(member) = members.devices.get_mut(fingerprint) {
                        member.name = name.clone();
                        latest.insert((fingerprint.clone(), 2), statement.digest.clone());
                    }
                }
                Claim::Profile { .. } => {}
            }
        }
        for fingerprint in &members.removed {
            members.devices.remove(fingerprint);
            latest.retain(|(owner, slot), _| owner != fingerprint || *slot == 0);
        }
        for statement in valid.iter().filter(|statement| !statement.by_vault) {
            if let Claim::Profile { fingerprint, kind, addresses, push, version } = &statement.claim
                && let Some(member) = members.devices.get_mut(fingerprint)
            {
                member.kind = *kind;
                member.addresses = addresses.clone();
                member.push = push.clone();
                member.version = *version;
                latest.insert((fingerprint.clone(), 3), statement.digest.clone());
            }
        }
        members.keep = latest.into_values().collect();
        members
    }

    pub fn contains(&self, fingerprint: &str) -> bool {
        self.devices.contains_key(fingerprint)
    }

    pub fn admits(&self, version: u32) -> bool {
        version >= APP_VERSION || self.devices.values().any(|member| member.version < APP_VERSION)
    }

    pub fn get(&self, fingerprint: &str) -> Option<&Member> {
        self.devices.get(fingerprint)
    }
}

pub fn digest_of(statements: &[Vec<u8>]) -> Vec<u8> {
    let mut digests: Vec<Vec<u8>> = statements.iter().map(|statement| crate::replica::hash(statement)).collect();
    digests.sort();
    let mut context = digest::Context::new(&digest::SHA256);
    for digest in &digests {
        context.update(digest);
    }
    context.finish().as_ref().to_vec()
}

pub fn resign(statements: &[Vec<u8>], old: &Header, new: &Header, keys: &Keys) -> Result<Vec<Vec<u8>>> {
    let mut signed = Vec::new();
    for statement in statements {
        if let Some(read) = read(statement, old).filter(|read| read.by_vault) {
            signed.push(sign_vault(read.claim, read.at, new, keys)?);
        }
    }
    Ok(signed)
}

#[cfg(test)]
mod tests {
    use aws_lc_rs::encoding::AsDer;
    use aws_lc_rs::signature::{KeyPair, ML_DSA_87_SIGNING, PqdsaKeyPair};

    use super::*;
    use crate::crypto::test_kdf;

    struct Device {
        pair: PqdsaKeyPair,
        key: Vec<u8>,
    }

    impl Device {
        fn new() -> Self {
            let pair = PqdsaKeyPair::generate(&ML_DSA_87_SIGNING).unwrap();
            let key = pair.public_key().as_der().unwrap().as_ref().to_vec();
            Self { pair, key }
        }

        fn fingerprint(&self) -> String {
            fingerprint(&self.key)
        }

        fn profile(&self, at: u64, addresses: &[&str], push: Option<&str>) -> Vec<u8> {
            let claim = Claim::Profile {
                fingerprint: self.fingerprint(),
                kind: DeviceKind::Mobile,
                addresses: addresses.iter().map(|address| address.to_string()).collect(),
                push: push.map(str::to_owned),
                version: APP_VERSION,
            };
            sign_device(claim, at, &self.key, |message| {
                let mut signature = vec![0; 4627];
                let length = self.pair.sign(message, &mut signature).map_err(|_| Error::Crypto)?;
                signature.truncate(length);
                Ok(signature)
            })
            .unwrap()
        }
    }

    fn add(device: &Device, name: &str, at: u64, header: &Header, keys: &Keys) -> Vec<u8> {
        sign_vault(Claim::Add { fingerprint: device.fingerprint(), name: name.into(), kind: DeviceKind::Desktop }, at, header, keys)
            .unwrap()
    }

    #[test]
    fn vault_signed_adds_make_members_and_removes_are_final() {
        let (header, keys) = Header::create(b"pw", test_kdf()).unwrap();
        let (desk, phone) = (Device::new(), Device::new());
        let rename = sign_vault(Claim::Rename { fingerprint: phone.fingerprint(), name: "Pixel, work".into() }, 30, &header, &keys).unwrap();
        let mut statements = vec![add(&desk, "panzer", 10, &header, &keys), add(&phone, "Pixel", 20, &header, &keys), rename];
        statements.push(phone.profile(25, &["192.168.1.160:7700"], Some("token")));
        let members = Members::compute(Some(&header), &statements);
        assert!(members.contains(&desk.fingerprint()));
        let pixel = members.get(&phone.fingerprint()).unwrap();
        assert_eq!(pixel.name, "Pixel, work");
        assert_eq!((pixel.kind, pixel.push.as_deref(), pixel.added), (DeviceKind::Mobile, Some("token"), 20));
        assert_eq!(pixel.addresses, ["192.168.1.160:7700"]);
        assert_eq!(members.keep.len(), 4);

        let removal = sign_vault(Claim::Remove { fingerprint: phone.fingerprint() }, 5, &header, &keys).unwrap();
        statements.push(removal.clone());
        statements.push(add(&phone, "Pixel again", 40, &header, &keys));
        let members = Members::compute(Some(&header), &statements);
        assert!(!members.contains(&phone.fingerprint()), "a removed device never comes back, whatever the clocks say");
        assert!(members.removed.contains(&phone.fingerprint()));
        assert!(members.keep.contains(&crate::replica::hash(&removal)));
        assert_eq!(members.keep.len(), 2);
    }

    #[test]
    fn a_rename_at_the_same_time_as_its_add_applies_after_it() {
        let (header, keys) = Header::create(b"pw", test_kdf()).unwrap();
        let phone = Device::new();
        let add = add(&phone, "old", 5, &header, &keys);
        let rename = sign_vault(Claim::Rename { fingerprint: phone.fingerprint(), name: "new".into() }, 5, &header, &keys).unwrap();
        for pair in [[add.clone(), rename.clone()], [rename, add]] {
            let members = Members::compute(Some(&header), &pair);
            let member = members.get(&phone.fingerprint()).unwrap();
            assert_eq!((member.name.as_str(), member.added), ("new", 5));
        }
    }

    #[test]
    fn forged_and_stale_statements_are_ignored() {
        let (header, keys) = Header::create(b"pw", test_kdf()).unwrap();
        let (other, other_keys) = Header::create(b"pw", test_kdf()).unwrap();
        let (desk, intruder) = (Device::new(), Device::new());
        let foreign = add(&intruder, "intruder", 10, &other, &other_keys);
        let profile_only = intruder.profile(10, &[], None);
        let members = Members::compute(Some(&header), &[foreign.clone(), profile_only]);
        assert!(members.devices.is_empty(), "another vault or a bare profile adds nobody");

        let mut tampered: Envelope = serde_json::from_slice(&add(&desk, "desk", 10, &header, &keys)).unwrap();
        tampered.body = String::from_utf8(tampered.body).unwrap().replace("desk", "evil").into_bytes();
        let tampered = serde_json::to_vec(&tampered).unwrap();
        assert!(read(&tampered, &header).is_none());

        let (rekeyed, new_keys) = header.rekey(&keys, b"new", test_kdf()).unwrap();
        let old = vec![add(&desk, "desk", 10, &header, &keys), desk.profile(11, &["panzer.local:7700"], None)];
        assert!(Members::compute(Some(&rekeyed), &old).devices.is_empty(), "the new password brings a new signer");
        let mut renewed = resign(&old, &header, &rekeyed, &new_keys).unwrap();
        assert_eq!(renewed.len(), 1);
        renewed.push(old[1].clone());
        let members = Members::compute(Some(&rekeyed), &renewed);
        assert_eq!(members.get(&desk.fingerprint()).unwrap().addresses, ["panzer.local:7700"]);
        assert!(sign_vault(Claim::Remove { fingerprint: desk.fingerprint() }, 1, &rekeyed, &keys).is_err());
        assert!(Members::compute(None, &renewed).devices.is_empty());
    }

    #[test]
    fn a_profile_from_release_1_2_counts_as_not_updated() {
        let (header, keys) = Header::create(b"pw", test_kdf()).unwrap();
        let phone = Device::new();
        let claim = Claim::Profile { fingerprint: phone.fingerprint(), kind: DeviceKind::Mobile, addresses: Vec::new(), push: None, version: 2 };
        let old = seal(&Body { format: crate::format::CURRENT, claim, at: 30, signer: Signer::Device { key: phone.key.clone() } }, |message| {
            let mut signature = vec![0; 4627];
            let length = phone.pair.sign(message, &mut signature).map_err(|_| Error::Crypto)?;
            signature.truncate(length);
            Ok(signature)
        })
        .unwrap();
        let mut statements = vec![add(&phone, "Pixel", 20, &header, &keys), old];
        let version = |statements: &[Vec<u8>]| Members::compute(Some(&header), statements).get(&phone.fingerprint()).unwrap().version;
        assert_eq!(version(&statements), 2);
        assert!(version(&statements) < APP_VERSION, "1.2 does not understand paired rows, tombstones or several spaces");
        assert!(Members::compute(Some(&header), &statements).admits(2), "a vault that still has a 1.2 device takes another one");
        statements.push(phone.profile(40, &[], None));
        assert_eq!(version(&statements), APP_VERSION);
        let members = Members::compute(Some(&header), &statements);
        assert!(!members.admits(2) && !members.admits(0), "once every device runs version {APP_VERSION}, a 1.2 device is not added");
        assert!(members.admits(APP_VERSION));
    }

    #[test]
    fn claims_are_validated() {
        let (header, keys) = Header::create(b"pw", test_kdf()).unwrap();
        let desk = Device::new();
        let long = "x".repeat(MAX_DEVICE_NAME + 1);
        assert!(sign_vault(Claim::Add { fingerprint: desk.fingerprint(), name: long, kind: DeviceKind::Desktop }, 1, &header, &keys).is_err());
        assert!(sign_vault(Claim::Remove { fingerprint: "short".into() }, 1, &header, &keys).is_err());
        let profile = Claim::Profile { fingerprint: desk.fingerprint(), kind: DeviceKind::Desktop, addresses: vec!["a b".into()], push: None, version: APP_VERSION };
        assert!(sign_device(profile, 1, &desk.key, |_| Ok(vec![])).is_err());
        let stolen = Claim::Profile { fingerprint: Device::new().fingerprint(), kind: DeviceKind::Desktop, addresses: vec![], push: None, version: APP_VERSION };
        assert!(sign_device(stolen, 1, &desk.key, |_| Ok(vec![])).is_err());
        assert_eq!(device_name("  Pixel  ").unwrap(), "Pixel");
        assert!(device_name("tab\there").is_err());
    }

    #[test]
    fn the_set_digest_ignores_order() {
        let statements = vec![b"one".to_vec(), b"two".to_vec()];
        let reversed: Vec<Vec<u8>> = statements.iter().rev().cloned().collect();
        assert_eq!(digest_of(&statements), digest_of(&reversed));
        assert_ne!(digest_of(&statements), digest_of(&statements[..1]));
    }

    #[test]
    fn old_statements_without_a_format_still_verify_and_future_ones_are_not_read() {
        use serde::Serialize;

        #[derive(Serialize)]
        struct OldBody<'a> {
            #[serde(flatten)]
            claim: &'a Claim,
            at: u64,
            #[serde(flatten)]
            signer: &'a Signer,
        }

        let (header, keys) = Header::create(b"pw", test_kdf()).unwrap();
        let desk = Device::new();
        let claim = Claim::Add { fingerprint: desk.fingerprint(), name: "desk".into(), kind: DeviceKind::Desktop };
        let signer = Signer::Vault { vault: header.vault, epoch: header.epoch };
        let body = serde_json::to_vec(&OldBody { claim: &claim, at: 10, signer: &signer }).unwrap();
        let signature = keys.sign(&message(&body)).unwrap();
        let old = serde_json::to_vec(&Envelope { body, signature }).unwrap();
        assert_eq!(version(&old), Some(1));
        assert_eq!(read(&old, &header).unwrap().claim, claim, "older statements keep working");

        let fresh = add(&desk, "desk", 10, &header, &keys);
        assert_eq!(version(&fresh), Some(crate::format::CURRENT));
        let envelope: Envelope = serde_json::from_slice(&fresh).unwrap();
        let mut value: serde_json::Value = serde_json::from_slice(&envelope.body).unwrap();
        assert_eq!(value["format"], crate::format::CURRENT);
        value["format"] = serde_json::json!(crate::format::CURRENT + 1);
        let newer = serde_json::to_vec(&Envelope { body: serde_json::to_vec(&value).unwrap(), signature: envelope.signature }).unwrap();
        assert_eq!(version(&newer), Some(crate::format::CURRENT + 1));
        assert!(read(&newer, &header).is_none());
        assert!(Members::compute(Some(&header), &[newer]).devices.is_empty());
    }
}
