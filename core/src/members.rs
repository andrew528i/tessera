use std::collections::{BTreeMap, BTreeSet};

use aws_lc_rs::digest;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result, invalid};
use crate::id::Id;
use crate::keys::{Header, Keys, verify};
use crate::protocol::MAX_DEVICE_NAME;
use crate::RELEASE;

const NEWCOMER_MILLIS: u64 = 24 * 60 * 60 * 1000;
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
    Profile {
        fingerprint: String,
        kind: DeviceKind,
        addresses: Vec<String>,
        push: Option<String>,
        #[serde(default = "legacy_version")]
        version: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        release: Option<String>,
    },
    Inbox { #[serde(with = "crate::encoding::base64")] key: Vec<u8> },
}

pub const APP_VERSION: u32 = 2;
pub const REPORT_MILLIS: u64 = crate::hidden::DAY_MILLIS;
pub const SILENT_DAYS: u64 = 30;
pub const MAX_SKEW_MILLIS: u64 = 10 * 60 * 1000;
const MAX_RELEASE: usize = 32;

fn release_parts(release: &str) -> Vec<u64> {
    release.split(['-', '+']).next().unwrap_or_default().split('.').map(|part| part.parse().unwrap_or(0)).collect()
}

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
            Self::Profile { addresses, push, version, release, .. } => {
                let bad_address = addresses.iter().any(|address| {
                    address.is_empty()
                        || address.len() > MAX_ADDRESS
                        || !address.chars().all(|character| character.is_ascii_alphanumeric() || ".-:[]".contains(character))
                });
                if addresses.len() > MAX_ADDRESSES
                    || bad_address
                    || *version == 0
                    || push.as_ref().is_some_and(|push| push.is_empty() || push.len() > MAX_PUSH)
                    || release.as_ref().is_some_and(|release| {
                        release.is_empty() || release.len() > MAX_RELEASE || !release.chars().all(|character| character.is_ascii_alphanumeric() || ".-+".contains(character))
                    })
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
    if keys.epoch() == header.epoch && header.signer.is_some() && !keys.can_sign() {
        return Err(invalid("unlock with the master password once to sign for the vault"));
    }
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
        Claim::Profile { fingerprint, kind, addresses, push, .. } => {
            Claim::Profile { fingerprint, kind, addresses, push, version: APP_VERSION, release: Some(RELEASE.to_owned()) }
        }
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
    pub given: String,
    pub kind: DeviceKind,
    pub addresses: Vec<String>,
    pub push: Option<String>,
    pub added: u64,
    pub version: u32,
    pub release: Option<String>,
    pub reported: Option<u64>,
}

impl Member {
    pub fn behind(&self) -> bool {
        self.version < APP_VERSION
    }

    pub fn profile_current(&self, now: u64) -> bool {
        self.version == APP_VERSION && self.release.as_deref() == Some(RELEASE) && self.reported.is_some_and(|at| now.saturating_sub(at) < REPORT_MILLIS)
    }

    pub fn outdated(&self) -> bool {
        self.release.as_deref().is_none_or(|release| release_parts(release) < release_parts(RELEASE))
    }

    pub fn last_seen(&self, seen: Option<u64>, now: u64) -> Option<u64> {
        self.reported.max(seen).map(|at| at.min(now))
    }

    pub fn silent(&self, seen: Option<u64>, now: u64) -> bool {
        now.saturating_sub(self.last_seen(seen, now).unwrap_or(self.added)) >= SILENT_DAYS * crate::hidden::DAY_MILLIS
    }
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

fn same_name(name: &str) -> String {
    name.trim().to_lowercase()
}

impl Members {
    pub fn compute(header: Option<&Header>, statements: &[Vec<u8>]) -> Members {
        Self::compute_at(header, statements, crate::clock::now_millis())
    }

    pub fn compute_at(header: Option<&Header>, statements: &[Vec<u8>], now: u64) -> Members {
        let Some(header) = header else {
            return Members::default();
        };
        let future = |statement: &Statement| !statement.by_vault && statement.at > now.saturating_add(MAX_SKEW_MILLIS);
        let order = |statement: &Statement| if future(statement) { 0 } else { statement.at };
        let mut valid: Vec<Statement> = statements.iter().filter_map(|statement| read(statement, header)).collect();
        valid.sort_by(|left, right| (order(left), rank(&left.claim), &left.digest).cmp(&(order(right), rank(&right.claim), &right.digest)));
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
                        given: name.clone(),
                        kind: *kind,
                        addresses: Vec::new(),
                        push: None,
                        added: statement.at,
                        version: legacy_version(),
                        release: None,
                        reported: None,
                    });
                    member.given = name.clone();
                    member.kind = *kind;
                    member.added = member.added.min(statement.at);
                    latest.insert((fingerprint.clone(), 1), statement.digest.clone());
                    latest.remove(&(fingerprint.clone(), 2));
                }
                Claim::Rename { fingerprint, name } => {
                    if let Some(member) = members.devices.get_mut(fingerprint) {
                        member.given = name.clone();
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
            if let Claim::Profile { fingerprint, kind, addresses, push, version, release } = &statement.claim
                && let Some(member) = members.devices.get_mut(fingerprint)
            {
                member.kind = *kind;
                member.addresses = addresses.clone();
                member.push = push.clone();
                member.version = *version;
                member.release = release.clone();
                member.reported = (!future(statement)).then_some(statement.at);
                latest.insert((fingerprint.clone(), 3), statement.digest.clone());
            }
        }
        members.keep = latest.into_values().collect();
        members.tell_apart();
        members
    }

    fn tell_apart(&mut self) {
        let given: BTreeSet<String> = self.devices.values().map(|member| same_name(&member.given)).collect();
        let mut taken = BTreeSet::new();
        let mut order: Vec<(u64, String)> = self.devices.values().map(|member| (member.added, member.fingerprint.clone())).collect();
        order.sort();
        for (_, fingerprint) in order {
            let Some(member) = self.devices.get_mut(&fingerprint) else { continue };
            member.name = member.given.clone();
            let mut number = 2;
            while taken.contains(&same_name(&member.name)) || (number > 2 && given.contains(&same_name(&member.name))) {
                member.name = format!("{} {number}", member.given.trim());
                number += 1;
            }
            taken.insert(same_name(&member.name));
        }
    }

    pub fn contains(&self, fingerprint: &str) -> bool {
        self.devices.contains_key(fingerprint)
    }

    pub fn get(&self, fingerprint: &str) -> Option<&Member> {
        self.devices.get(fingerprint)
    }

    pub fn is_newcomer(&self, fingerprint: &str, now: u64) -> bool {
        self.get(fingerprint).is_some_and(|member| now.saturating_sub(member.added) < NEWCOMER_MILLIS)
    }

    pub fn older_twin(&self, fingerprint: &str) -> Option<&Member> {
        let member = self.devices.get(fingerprint)?;
        self.devices
            .values()
            .filter(|other| other.added < member.added && other.kind == member.kind && same_name(&other.given) == same_name(&member.given))
            .max_by_key(|other| other.added)
    }

    pub fn behind(&self) -> Vec<&Member> {
        let mut behind: Vec<&Member> = self.devices.values().filter(|member| member.behind()).collect();
        behind.sort_by_key(|member| (member.name.to_lowercase(), member.fingerprint.clone()));
        behind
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
                release: None,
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
    fn a_device_set_up_again_points_at_its_older_entry_of_the_same_name() {
        let (header, keys) = Header::create(b"pw", test_kdf()).unwrap();
        let (first, second, other, phone) = (Device::new(), Device::new(), Device::new(), Device::new());
        let mobile = sign_vault(Claim::Add { fingerprint: phone.fingerprint(), name: "laptop".into(), kind: DeviceKind::Mobile }, 5, &header, &keys).unwrap();
        let statements = [mobile, add(&first, "Laptop", 10, &header, &keys), add(&second, "laptop ", 20, &header, &keys), add(&other, "Desk", 30, &header, &keys)];
        let members = Members::compute(Some(&header), &statements);
        assert_eq!(members.older_twin(&second.fingerprint()).map(|twin| twin.fingerprint.clone()), Some(first.fingerprint()));
        for alone in [&first, &other, &phone] {
            assert!(members.older_twin(&alone.fingerprint()).is_none(), "only the newer one of the same kind asks about the older");
        }
    }

    #[test]
    fn devices_of_one_name_are_told_apart_and_get_the_name_back() {
        let (header, keys) = Header::create(b"pw", test_kdf()).unwrap();
        let (first, second, third, numbered) = (Device::new(), Device::new(), Device::new(), Device::new());
        let mut statements = vec![
            add(&first, "Laptop", 10, &header, &keys),
            add(&second, "laptop", 20, &header, &keys),
            add(&numbered, "Laptop 2", 30, &header, &keys),
            add(&third, "Laptop", 40, &header, &keys),
        ];
        let name = |members: &Members, device: &Device| members.get(&device.fingerprint()).unwrap().name.clone();
        let members = Members::compute(Some(&header), &statements);
        assert_eq!([&first, &second, &numbered, &third].map(|device| name(&members, device)), ["Laptop", "laptop 3", "Laptop 2", "Laptop 4"]);
        statements.reverse();
        assert_eq!(Members::compute(Some(&header), &statements), members, "every device shows the same names");
        statements.push(sign_vault(Claim::Remove { fingerprint: first.fingerprint() }, 50, &header, &keys).unwrap());
        assert_eq!(name(&Members::compute(Some(&header), &statements), &second), "laptop", "the name is free again once the old device is removed");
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
    fn claims_are_validated() {
        let (header, keys) = Header::create(b"pw", test_kdf()).unwrap();
        let desk = Device::new();
        let long = "x".repeat(MAX_DEVICE_NAME + 1);
        assert!(sign_vault(Claim::Add { fingerprint: desk.fingerprint(), name: long, kind: DeviceKind::Desktop }, 1, &header, &keys).is_err());
        assert!(sign_vault(Claim::Remove { fingerprint: "short".into() }, 1, &header, &keys).is_err());
        let profile = Claim::Profile { fingerprint: desk.fingerprint(), kind: DeviceKind::Desktop, addresses: vec!["a b".into()], push: None, version: APP_VERSION, release: None };
        assert!(sign_device(profile, 1, &desk.key, |_| Ok(vec![])).is_err());
        let stolen = Claim::Profile { fingerprint: Device::new().fingerprint(), kind: DeviceKind::Desktop, addresses: vec![], push: None, version: APP_VERSION, release: None };
        assert!(sign_device(stolen, 1, &desk.key, |_| Ok(vec![])).is_err());
        assert_eq!(device_name("  Pixel  ").unwrap(), "Pixel");
        assert!(device_name("tab\there").is_err());
    }

    #[test]
    fn a_profile_reports_the_release_and_when_the_device_was_last_heard_from() {
        let (header, keys) = Header::create(b"pw", test_kdf()).unwrap();
        let (desk, phone, silent) = (Device::new(), Device::new(), Device::new());
        let day = REPORT_MILLIS;
        let mut statements = vec![add(&desk, "desk", 10, &header, &keys), add(&phone, "Pixel", 20, &header, &keys), add(&silent, "Old laptop", 30, &header, &keys)];
        statements.push(phone.profile(40 * day, &[], None));
        statements.push(phone.profile(45 * day, &[], Some("token")));
        let members = Members::compute(Some(&header), &statements);
        let pixel = members.get(&phone.fingerprint()).unwrap();
        assert_eq!((pixel.version, pixel.release.as_deref(), pixel.reported), (APP_VERSION, Some(RELEASE), Some(45 * day)), "the newest profile wins");
        assert!(!pixel.behind() && !pixel.outdated());
        assert!(pixel.profile_current(45 * day + day - 1));
        assert!(!pixel.profile_current(45 * day + day), "a device reports again once a day");
        assert_eq!(pixel.last_seen(Some(44 * day), 50 * day), Some(45 * day));
        assert_eq!(pixel.last_seen(Some(47 * day), 50 * day), Some(47 * day), "a direct exchange counts too");
        assert_eq!(pixel.last_seen(None, 44 * day), Some(44 * day), "a clock ahead never shows a time in the future");
        assert!(!pixel.silent(None, 45 * day + SILENT_DAYS * day - 1));
        assert!(pixel.silent(None, 45 * day + SILENT_DAYS * day));

        let laptop = members.get(&silent.fingerprint()).unwrap();
        assert_eq!((laptop.version, laptop.release.as_deref(), laptop.reported), (1, None, None), "a device that never sent a profile counts as the oldest version");
        assert!(laptop.behind() && laptop.outdated() && !laptop.profile_current(30));
        assert_eq!(laptop.last_seen(None, 50 * day), None);
        assert!(laptop.silent(None, 50 * day), "silence counts from the day it was added");
        let names: Vec<&str> = members.behind().into_iter().map(|member| member.name.as_str()).collect();
        assert_eq!(names, ["desk", "Old laptop"], "every device without a current profile blocks the hidden space, sorted by name");
    }

    #[test]
    fn a_profile_from_a_clock_far_ahead_keeps_its_versions_but_neither_its_time_nor_its_place() {
        let (header, keys) = Header::create(b"pw", test_kdf()).unwrap();
        let phone = Device::new();
        let now = 100 * REPORT_MILLIS;
        let add = add(&phone, "Pixel", 10, &header, &keys);
        let ahead = phone.profile(now + 365 * REPORT_MILLIS, &["10.0.0.2:7700"], None);
        let members = Members::compute_at(Some(&header), &[add.clone(), ahead.clone()], now);
        let pixel = members.get(&phone.fingerprint()).unwrap();
        assert_eq!((pixel.version, pixel.release.as_deref(), pixel.reported), (APP_VERSION, Some(RELEASE), None), "the versions count, the time does not");
        assert!(!pixel.behind());
        assert!(pixel.silent(None, now), "a device that only ever reported from the future is silent like one that never reported");
        let skewed = phone.profile(now + MAX_SKEW_MILLIS, &[], None);
        assert_eq!(Members::compute_at(Some(&header), &[add.clone(), skewed], now).get(&phone.fingerprint()).unwrap().reported, Some(now + MAX_SKEW_MILLIS), "a small skew is fine");

        let corrected = phone.profile(now - 1, &["10.0.0.3:7700"], None);
        let members = Members::compute_at(Some(&header), &[add, ahead.clone(), corrected.clone()], now);
        let pixel = members.get(&phone.fingerprint()).unwrap();
        assert_eq!((pixel.addresses.as_slice(), pixel.reported), (&["10.0.0.3:7700".to_owned()][..], Some(now - 1)), "the profile signed after the clock was fixed wins");
        assert!(members.keep.contains(&crate::replica::hash(&corrected)) && !members.keep.contains(&crate::replica::hash(&ahead)), "the future profile is collected");
    }

    #[test]
    fn releases_compare_by_number_and_a_profile_without_one_still_reads() {
        let older = |release: &str| Member {
            fingerprint: String::new(),
            name: String::new(),
            given: String::new(),
            kind: DeviceKind::Mobile,
            addresses: Vec::new(),
            push: None,
            added: 0,
            version: APP_VERSION,
            release: Some(release.to_owned()),
            reported: None,
        }
        .outdated();
        let parts = release_parts(RELEASE);
        let next = format!("{}.{}.{}", parts[0], parts[1], parts[2] + 1);
        let before = format!("{}.{}.{}", parts[0], parts[1].saturating_sub(1), 99);
        assert!(!older(RELEASE) && !older(&next) && !older(&format!("{next}-rc1")));
        assert!(parts[1] == 0 || older(&before), "{before} is older than {RELEASE}");
        assert!(older("0.9.10"));

        let (header, keys) = Header::create(b"pw", test_kdf()).unwrap();
        let desk = Device::new();
        let signed = desk.profile(5, &[], None);
        let envelope: Envelope = serde_json::from_slice(&signed).unwrap();
        let body = String::from_utf8(envelope.body).unwrap();
        assert!(body.contains(&format!("\"release\":\"{RELEASE}\"")), "{body}");
        let mut value: serde_json::Value = serde_json::from_str(&body).unwrap();
        value.as_object_mut().unwrap().remove("release");
        let body = serde_json::to_vec(&value).unwrap();
        let signature = {
            let mut signature = vec![0; 4627];
            let length = desk.pair.sign(&message(&body), &mut signature).unwrap();
            signature.truncate(length);
            signature
        };
        let old = serde_json::to_vec(&Envelope { body, signature }).unwrap();
        let members = Members::compute(Some(&header), &[add(&desk, "desk", 1, &header, &keys), old]);
        let member = members.get(&desk.fingerprint()).unwrap();
        assert_eq!((member.release.as_deref(), member.reported), (None, Some(5)), "a profile from before releases were published still counts");
        let bad = Claim::Profile { fingerprint: desk.fingerprint(), kind: DeviceKind::Desktop, addresses: vec![], push: None, version: APP_VERSION, release: Some("1.3 beta".into()) };
        assert!(bad.check().is_err());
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
