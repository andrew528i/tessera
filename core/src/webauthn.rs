use aws_lc_rs::digest;
use aws_lc_rs::rand::{SecureRandom, SystemRandom};
use aws_lc_rs::signature::{ECDSA_P256_SHA256_ASN1_SIGNING, EcdsaKeyPair, KeyPair};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use zeroize::Zeroizing;

use crate::id::Id;
use crate::item::{Item, Kind, PASSKEY_PARTS, field, passkey_field, passkey_field_name};
use crate::site;
use crate::vault::Change;

pub const ES256: i64 = -7;
const USER_PRESENT: u8 = 0x01;
const USER_VERIFIED: u8 = 0x04;
const BACKUP_ELIGIBLE: u8 = 0x08;
const BACKED_UP: u8 = 0x10;
const ATTESTED: u8 = 0x40;
const SIGNED_FLAGS: u8 = USER_PRESENT | USER_VERIFIED | BACKUP_ELIGIBLE | BACKED_UP;
const ID_BYTES: usize = 16;
const SPKI_P256: [u8; 26] = [
    0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Reason {
    NotAllowed,
    InvalidState,
    NotSupported,
    Security,
    Data,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct Refusal {
    pub reason: Reason,
    pub message: String,
}

fn refuse(reason: Reason, message: impl Into<String>) -> Refusal {
    Refusal { reason, message: message.into() }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Caller {
    pub origin: String,
    pub package: Option<String>,
    pub client_data_hash: Option<Vec<u8>>,
    pub top_origin: Option<String>,
    pub related: Option<String>,
}

impl Caller {
    pub fn web(origin: &str) -> Self {
        Self { origin: origin.to_owned(), package: None, client_data_hash: None, top_origin: None, related: None }
    }

    pub fn related(self, well_known: Option<String>) -> Self {
        Self { related: well_known, ..self }
    }

    pub fn framed(origin: &str, top_origin: &str) -> Self {
        Self { top_origin: Some(top_origin.to_owned()), ..Self::web(origin) }
    }
}

#[derive(Clone)]
pub struct Passkey {
    pub rp_id: String,
    pub credential_id: Vec<u8>,
    pub user_handle: Vec<u8>,
    pub user_name: String,
    pub discoverable: bool,
    pub label: String,
    private_key: Zeroizing<Vec<u8>>,
}

impl std::fmt::Debug for Passkey {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Passkey").field("rp_id", &self.rp_id).field("user_name", &self.user_name).finish_non_exhaustive()
    }
}

fn part<'a>(item: &'a Item, slot: Option<&str>, part: &str) -> Option<&'a str> {
    item.value(&passkey_field_name(slot, part))
}

fn slots(item: &Item) -> std::collections::BTreeSet<&str> {
    item.fields.keys().filter_map(|name| passkey_field(name).and_then(|(slot, _)| slot)).collect()
}

impl Passkey {
    fn read(item: &Item, slot: Option<&str>) -> Option<Self> {
        let rp_id = part(item, slot, "rp").filter(|rp| !rp.is_empty())?;
        let credential_id = part(item, slot, "id").filter(|id| !id.is_empty()).and_then(decode)?;
        let user_handle = part(item, slot, "user").and_then(decode)?;
        let private_key = Zeroizing::new(part(item, slot, "key").filter(|key| !key.is_empty()).and_then(decode)?);
        Some(Self {
            rp_id: rp_id.to_owned(),
            credential_id,
            user_handle,
            user_name: part(item, slot, "name").unwrap_or_default().to_owned(),
            discoverable: part(item, slot, "discoverable") != Some("false"),
            label: part(item, slot, "label").unwrap_or_default().to_owned(),
            private_key,
        })
    }

    pub fn all(item: &Item) -> Vec<Self> {
        let dropped = dropped_first(item);
        let mut found: Vec<(u64, Self)> = slots(item)
            .into_iter()
            .filter(|slot| dropped.as_ref().is_none_or(|(id, cleared)| id != slot || key_stamp(item, Some(slot)).is_some_and(|stamp| stamp > *cleared)))
            .filter_map(|slot| Some((key_stamp(item, Some(slot))?, Self::read(item, Some(slot))?)))
            .collect();
        if let Some(first) = Self::read(item, None)
            && !found.iter().any(|(_, kept)| kept.credential_id == first.credential_id)
        {
            found.push((key_stamp(item, None).unwrap_or_default(), first));
        }
        found.sort_by_key(|(stamp, _)| *stamp);
        found.into_iter().map(|(_, passkey)| passkey).collect()
    }

    pub fn of(item: &Item) -> Option<Self> {
        Self::all(item).into_iter().next()
    }

    pub fn find(item: &Item, credential_id: &[u8]) -> Option<Self> {
        Self::all(item).into_iter().find(|passkey| passkey.credential_id == credential_id)
    }

    fn fields(&self, slot: Option<&str>) -> Vec<Change> {
        let name = |part: &str| passkey_field_name(slot, part);
        vec![
            Change::set(&name("rp"), self.rp_id.as_str()),
            Change::set(&name("id"), encode(&self.credential_id)),
            Change::set(&name("user"), encode(&self.user_handle)),
            Change::set(&name("name"), self.user_name.as_str()),
            Change::secret(&name("key"), encode(&self.private_key)),
            if self.discoverable { Change::clear(&name("discoverable")) } else { Change::set(&name("discoverable"), "false") },
            if self.label.is_empty() { Change::clear(&name("label")) } else { Change::set(&name("label"), self.label.as_str()) },
        ]
    }

    pub fn replaces(&self, kept: &Passkey) -> bool {
        kept.credential_id == self.credential_id || (kept.discoverable && self.discoverable && kept.rp_id == self.rp_id && kept.user_handle == self.user_handle)
    }

    pub fn changes(&self, into: &Item) -> Vec<Change> {
        let slot = encode(&self.credential_id);
        let replaced = Self::all(into).into_iter().find(|kept| self.replaces(kept));
        let first = part(into, None, "key").is_none_or(str::is_empty)
            || [Some(slot.clone()), replaced.as_ref().map(|kept| encode(&kept.credential_id))].iter().flatten().any(|id| part(into, None, "id") == Some(id.as_str()));
        let mut changes = self.fields(Some(&slot));
        if first {
            changes.extend(self.fields(None));
        }
        if let Some(kept) = replaced.filter(|kept| kept.credential_id != self.credential_id) {
            changes.extend(Self::removal(into, &kept.credential_id).into_iter().filter(|clear| !changes.iter().any(|change| change.name == clear.name)).collect::<Vec<_>>());
        }
        changes
    }

    pub fn first_changes(&self) -> Vec<Change> {
        let slot = encode(&self.credential_id);
        [self.fields(Some(&slot)), self.fields(None)].concat()
    }

    pub fn removal(item: &Item, credential_id: &[u8]) -> Vec<Change> {
        let slot = encode(credential_id);
        let mut targets = vec![Some(slot.as_str())];
        if part(item, None, "id") == Some(slot.as_str()) {
            targets.push(None);
        }
        targets
            .into_iter()
            .flat_map(|target| PASSKEY_PARTS.iter().map(move |part| passkey_field_name(target, part)))
            .filter(|name| item.value(name).is_some())
            .map(|name| Change::clear(&name))
            .collect()
    }

    pub fn naming(item: &Item, credential_id: &[u8], label: &str) -> Vec<Change> {
        let slot = encode(credential_id);
        let mut targets = Vec::new();
        if slots(item).contains(slot.as_str()) {
            targets.push(Some(slot.as_str()));
        }
        if part(item, None, "id") == Some(slot.as_str()) {
            targets.push(None);
        }
        let label = label.trim();
        targets
            .into_iter()
            .map(|target| if label.is_empty() { Change::clear(&passkey_field_name(target, "label")) } else { Change::set(&passkey_field_name(target, "label"), label) })
            .collect()
    }
}

fn dropped_first(item: &Item) -> Option<(String, u64)> {
    let cleared = item.fields.get(field::PASSKEY_KEY).filter(|key| key.value.is_none())?.stamp.millis;
    let id = item.history.iter().rev().find_map(|version| version.fields.get(field::PASSKEY_ID).filter(|_| version.fields.contains_key(field::PASSKEY_KEY)))?;
    Some((id.value.clone(), cleared))
}

fn key_stamp(item: &Item, slot: Option<&str>) -> Option<u64> {
    item.fields.get(&passkey_field_name(slot, "key")).filter(|key| key.value.as_deref().is_some_and(|value| !value.is_empty())).map(|key| key.stamp.millis)
}

pub fn keys_in(changes: &[Change]) -> usize {
    let slotted = changes.iter().filter(|change| change.value.is_some() && matches!(passkey_field(&change.name), Some((Some(_), "key")))).count();
    let first = changes.iter().any(|change| change.value.is_some() && change.name == field::PASSKEY_KEY);
    slotted.max(usize::from(first))
}

pub fn discoverable(item: &Item) -> bool {
    Passkey::of(item).is_none_or(|passkey| passkey.discoverable)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredPasskey {
    pub id: Id,
    pub title: String,
    pub rp_id: String,
    pub credential_id: Vec<u8>,
    pub user_name: String,
    pub discoverable: bool,
    pub label: String,
    pub added: Added,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Added {
    pub millis: u64,
    pub updated: bool,
}

impl StoredPasskey {
    pub fn offered(&self, allowed: &[Vec<u8>]) -> bool {
        if allowed.is_empty() { self.discoverable } else { allowed.contains(&self.credential_id) }
    }
}

pub fn added_for(item: &Item, credential_id: &[u8]) -> Option<Added> {
    let slot = encode(credential_id);
    let slot = slots(item).contains(slot.as_str()).then_some(slot);
    let key = item.fields.get(&passkey_field_name(slot.as_deref(), "key")).filter(|key| key.value.as_deref().is_some_and(|value| !value.is_empty()))?;
    let user = part(item, slot.as_deref(), "user").unwrap_or_default();
    let live: std::collections::BTreeSet<&str> = item.fields.iter().filter(|(name, _)| passkey_field(name).is_some_and(|(_, part)| part == "key")).filter_map(|(_, field)| field.value.as_deref()).collect();
    let updated = item.history.iter().any(|version| {
        version.fields.iter().any(|(name, old)| match passkey_field(name) {
            Some((kept, "key")) => !live.contains(old.value.as_str()) && version.fields.get(&passkey_field_name(kept, "user")).map_or("", |user| user.value.as_str()) == user,
            _ => false,
        })
    });
    Some(Added { millis: key.stamp.millis, updated })
}

pub fn added(item: &Item) -> Option<Added> {
    added_for(item, &Passkey::of(item)?.credential_id)
}

pub fn stored<'a>(items: impl IntoIterator<Item = &'a Item>) -> Vec<StoredPasskey> {
    items
        .into_iter()
        .filter(|item| item.kind == Kind::Login && item.trashed_at().is_none())
        .flat_map(|item| {
            Passkey::all(item).into_iter().filter_map(move |passkey| {
                Some(StoredPasskey {
                    id: item.id,
                    title: item.value(field::TITLE).unwrap_or_default().to_owned(),
                    added: added_for(item, &passkey.credential_id)?,
                    rp_id: passkey.rp_id,
                    credential_id: passkey.credential_id,
                    user_name: passkey.user_name,
                    discoverable: passkey.discoverable,
                    label: passkey.label,
                })
            })
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PasskeySaved {
    Created,
    Added,
    Replaced,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CreatedPasskey {
    pub json: String,
    pub id: Id,
    pub title: String,
    pub saved: PasskeySaved,
}

#[derive(Debug)]
pub struct Registered {
    pub passkey: Passkey,
    pub json: String,
}

#[derive(Serialize)]
struct ClientData<'a> {
    #[serde(rename = "type")]
    kind: &'a str,
    challenge: &'a str,
    origin: &'a str,
    #[serde(rename = "crossOrigin")]
    cross_origin: bool,
    #[serde(rename = "topOrigin", skip_serializing_if = "Option::is_none")]
    top_origin: Option<&'a str>,
    #[serde(rename = "androidPackageName", skip_serializing_if = "Option::is_none")]
    package: Option<&'a str>,
}

pub fn encode(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

pub fn decode(text: &str) -> Option<Vec<u8>> {
    URL_SAFE_NO_PAD.decode(text.trim_end_matches('=')).ok()
}

pub fn sha256(bytes: &[u8]) -> Vec<u8> {
    digest::digest(&digest::SHA256, bytes).as_ref().to_vec()
}

pub fn web_host(origin: &str) -> Option<String> {
    let parsed = site::origin(origin)?;
    let local = parsed.host == "localhost" || parsed.host.ends_with(".localhost");
    let address = site::address(&parsed.host) || parsed.host.contains(':');
    (!address && (parsed.secure || local)).then_some(parsed.host)
}

fn web(caller: &Caller) -> bool {
    caller.package.is_none()
}

fn options(request: &str) -> Result<Value, Refusal> {
    match serde_json::from_str::<Value>(request) {
        Ok(value) if value.is_object() => Ok(value),
        _ => Err(refuse(Reason::Data, "The request is not valid JSON")),
    }
}

fn text<'a>(value: &'a Value, name: &str) -> Option<&'a str> {
    value.get(name).and_then(Value::as_str).filter(|text| !text.is_empty())
}

fn rp_id(named: Option<&str>, caller: &Caller) -> Result<String, Refusal> {
    let host = if web(caller) { web_host(&caller.origin) } else { None };
    if web(caller) && host.is_none() {
        return Err(refuse(Reason::Security, "Passkeys work only on secure websites"));
    }
    let rp_id = match named {
        Some(named) => named.to_owned(),
        None => host.clone().ok_or_else(|| refuse(Reason::Security, "The site did not say who it is"))?,
    };
    if let Some(host) = host
        && !may_use(&host, &rp_id)
        && !caller.related.as_deref().is_some_and(|well_known| related_origin(&caller.origin, &rp_id, well_known))
    {
        return Err(refuse(Reason::Security, format!("{host} cannot use passkeys of {rp_id}")));
    }
    Ok(rp_id)
}

pub fn may_use(host: &str, rp_id: &str) -> bool {
    if site::origin(&format!("https://{rp_id}")).is_none_or(|parsed| parsed.host != rp_id || parsed.port.is_some()) {
        return false;
    }
    host == rp_id || (host.ends_with(&format!(".{rp_id}")) && psl::domain_str(rp_id).is_some())
}

pub const MAX_RELATED_LABELS: usize = 5;
pub const MAX_RELATED_BYTES: usize = 64 * 1024;

pub fn related_origin(caller_origin: &str, rp_id: &str, well_known: &str) -> bool {
    let Some(caller) = site::origin(caller_origin).filter(|caller| caller.secure) else {
        return false;
    };
    if well_known.len() > MAX_RELATED_BYTES || site::origin(&format!("https://{rp_id}")).is_none_or(|parsed| parsed.host != rp_id || parsed.port.is_some()) || psl::domain_str(rp_id).is_none() {
        return false;
    }
    let Ok(document) = serde_json::from_str::<Value>(well_known) else {
        return false;
    };
    let Some(origins) = document.get("origins").and_then(Value::as_array) else {
        return false;
    };
    let mut labels: Vec<String> = Vec::new();
    for item in origins.iter().filter_map(Value::as_str) {
        let Some(origin) = site::origin(item.strip_suffix('/').unwrap_or(item)) else {
            continue;
        };
        let Some(label) = psl::domain(origin.host.as_bytes()).and_then(|domain| {
            let suffix = domain.suffix().as_bytes().len();
            let whole = domain.as_bytes();
            std::str::from_utf8(&whole[..whole.len().saturating_sub(suffix + 1)]).ok().filter(|label| !label.is_empty()).map(str::to_owned)
        }) else {
            continue;
        };
        if labels.len() >= MAX_RELATED_LABELS && !labels.contains(&label) {
            continue;
        }
        if origin == caller {
            return true;
        }
        if !labels.contains(&label) {
            labels.push(label);
        }
    }
    false
}

pub fn request_rp_id(request: &str, caller: &Caller) -> Result<String, Refusal> {
    rp_id(text(&options(request)?, "rpId"), caller)
}

pub fn check_creation(request: &str, caller: &Caller) -> Result<String, Refusal> {
    creation(&options(request)?, caller)
}

pub fn wants_discoverable(request: &str) -> bool {
    options(request).map(|options| asks_discoverable(&options)).unwrap_or(true)
}

fn asks_discoverable(options: &Value) -> bool {
    let selection = options.get("authenticatorSelection");
    match selection.and_then(|selection| selection.get("residentKey")).and_then(Value::as_str) {
        Some(resident) => resident != "discouraged",
        None => selection.and_then(|selection| selection.get("requireResidentKey")).and_then(Value::as_bool) != Some(false),
    }
}

fn creation(options: &Value, caller: &Caller) -> Result<String, Refusal> {
    let rp_id = rp_id(options.get("rp").and_then(|rp| text(rp, "id")), caller)?;
    let algorithms = options.get("pubKeyCredParams").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    if !algorithms.iter().any(|algorithm| algorithm.get("alg").and_then(Value::as_i64) == Some(ES256)) {
        return Err(refuse(Reason::NotSupported, "The site asked for a key type Tessera does not make"));
    }
    Ok(rp_id)
}

pub fn allowed(request: &str) -> Vec<Vec<u8>> {
    options(request).ok().map(|options| ids(options.get("allowCredentials")).unwrap_or_default()).unwrap_or_default()
}

fn ids(list: Option<&Value>) -> Result<Vec<Vec<u8>>, Refusal> {
    let Some(list) = list.and_then(Value::as_array) else { return Ok(Vec::new()) };
    list.iter()
        .filter_map(|entry| text(entry, "id"))
        .map(|id| decode(id).ok_or_else(|| refuse(Reason::Data, "The request has a malformed identifier")))
        .collect()
}

fn challenge(options: &Value) -> Result<&str, Refusal> {
    let challenge = text(options, "challenge").ok_or_else(|| refuse(Reason::Data, "The request has no challenge"))?;
    decode(challenge).ok_or_else(|| refuse(Reason::Data, "The request has a malformed challenge"))?;
    Ok(challenge)
}

fn client_data(caller: &Caller, kind: &str, options: &Value) -> Result<Option<Vec<u8>>, Refusal> {
    if caller.client_data_hash.is_some() {
        return Ok(None);
    }
    let data = ClientData {
        kind,
        challenge: challenge(options)?,
        origin: &caller.origin,
        cross_origin: caller.top_origin.is_some(),
        top_origin: caller.top_origin.as_deref(),
        package: caller.package.as_deref(),
    };
    Ok(Some(serde_json::to_vec(&data).map_err(|_| refuse(Reason::Data, "The request cannot be answered"))?))
}

fn credential(id: &[u8], response: Value, extensions: Value) -> String {
    json!({
        "id": encode(id),
        "rawId": encode(id),
        "type": "public-key",
        "authenticatorAttachment": "platform",
        "response": response,
        "clientExtensionResults": extensions,
    })
    .to_string()
}

pub fn register(request: &str, caller: &Caller, known: &[StoredPasskey]) -> Result<Registered, Refusal> {
    let options = options(request)?;
    let rp_id = creation(&options, caller)?;
    let user = options.get("user").filter(|user| user.is_object()).ok_or_else(|| refuse(Reason::Data, "The request has no user"))?;
    let user_handle = decode(user.get("id").and_then(Value::as_str).unwrap_or_default()).ok_or_else(|| refuse(Reason::Data, "The request has a malformed identifier"))?;
    let user_name = text(user, "name").or_else(|| text(user, "displayName")).unwrap_or_default().to_owned();
    let excluded = ids(options.get("excludeCredentials"))?;
    if known.iter().any(|stored| stored.rp_id == rp_id && excluded.contains(&stored.credential_id)) {
        return Err(refuse(Reason::InvalidState, "Tessera already keeps a passkey for this account"));
    }
    let discoverable = asks_discoverable(&options);
    let data = client_data(caller, "webauthn.create", &options)?;
    let failed = || refuse(Reason::NotAllowed, "Tessera could not make a key");
    let random = SystemRandom::new();
    let pair = EcdsaKeyPair::generate(&ECDSA_P256_SHA256_ASN1_SIGNING).map_err(|_| failed())?;
    let private_key = Zeroizing::new(pair.to_pkcs8v1().map_err(|_| failed())?.as_ref().to_vec());
    let point = pair.public_key().as_ref();
    let mut credential_id = vec![0u8; ID_BYTES];
    random.fill(&mut credential_id).map_err(|_| failed())?;
    let mut authenticator_data = sha256(rp_id.as_bytes());
    authenticator_data.push(SIGNED_FLAGS | ATTESTED);
    authenticator_data.extend_from_slice(&[0; 4]);
    authenticator_data.extend_from_slice(&[0; 16]);
    authenticator_data.extend_from_slice(&(credential_id.len() as u16).to_be_bytes());
    authenticator_data.extend_from_slice(&credential_id);
    authenticator_data.extend_from_slice(&cose(point));
    let mut response = json!({
        "attestationObject": encode(&attestation(&authenticator_data)),
        "authenticatorData": encode(&authenticator_data),
        "transports": ["internal", "hybrid"],
        "publicKeyAlgorithm": ES256,
        "publicKey": encode(&[SPKI_P256.as_slice(), point].concat()),
    });
    if let Some(data) = data {
        response["clientDataJSON"] = Value::String(encode(&data));
    }
    let json = credential(&credential_id, response, json!({ "credProps": { "rk": discoverable } }));
    Ok(Registered { passkey: Passkey { rp_id, credential_id, user_handle, user_name, discoverable, label: String::new(), private_key }, json })
}

pub fn authenticate(request: &str, caller: &Caller, passkey: &Passkey) -> Result<String, Refusal> {
    let options = options(request)?;
    let rp_id = rp_id(text(&options, "rpId"), caller)?;
    let allowed = ids(options.get("allowCredentials"))?;
    if rp_id != passkey.rp_id || (!allowed.is_empty() && !allowed.contains(&passkey.credential_id)) {
        return Err(refuse(Reason::NotAllowed, "This passkey belongs to another site"));
    }
    if allowed.is_empty() && !passkey.discoverable {
        return Err(refuse(Reason::NotAllowed, "This passkey is only for the second step"));
    }
    let mut authenticator_data = sha256(rp_id.as_bytes());
    authenticator_data.extend_from_slice(&[SIGNED_FLAGS, 0, 0, 0, 0]);
    let data = client_data(caller, "webauthn.get", &options)?;
    let hash = match (&data, &caller.client_data_hash) {
        (Some(data), _) => sha256(data),
        (None, Some(hash)) => hash.clone(),
        (None, None) => return Err(refuse(Reason::Data, "The caller carried neither client data nor a hash")),
    };
    let key = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &passkey.private_key).map_err(|_| refuse(Reason::NotAllowed, "The passkey's key is damaged"))?;
    let signature = key
        .sign(&SystemRandom::new(), &[authenticator_data.as_slice(), hash.as_slice()].concat())
        .map_err(|_| refuse(Reason::NotAllowed, "Tessera could not sign in"))?;
    let mut response = json!({
        "authenticatorData": encode(&authenticator_data),
        "signature": encode(signature.as_ref()),
        "userHandle": encode(&passkey.user_handle),
    });
    if let Some(data) = data {
        response["clientDataJSON"] = Value::String(encode(&data));
    }
    Ok(credential(&passkey.credential_id, response, json!({})))
}

fn cose(point: &[u8]) -> Vec<u8> {
    cbor(&Cbor::Map(vec![
        (Cbor::Int(1), Cbor::Int(2)),
        (Cbor::Int(3), Cbor::Int(ES256)),
        (Cbor::Int(-1), Cbor::Int(1)),
        (Cbor::Int(-2), Cbor::Bytes(point[1..33].to_vec())),
        (Cbor::Int(-3), Cbor::Bytes(point[33..65].to_vec())),
    ]))
}

fn attestation(authenticator_data: &[u8]) -> Vec<u8> {
    cbor(&Cbor::Map(vec![
        (Cbor::Text("fmt".into()), Cbor::Text("none".into())),
        (Cbor::Text("attStmt".into()), Cbor::Map(Vec::new())),
        (Cbor::Text("authData".into()), Cbor::Bytes(authenticator_data.to_vec())),
    ]))
}

enum Cbor {
    Int(i64),
    Bytes(Vec<u8>),
    Text(String),
    Map(Vec<(Cbor, Cbor)>),
}

fn cbor(value: &Cbor) -> Vec<u8> {
    let mut out = Vec::new();
    write_cbor(&mut out, value);
    out
}

fn write_cbor(out: &mut Vec<u8>, value: &Cbor) {
    match value {
        Cbor::Int(number) if *number >= 0 => head(out, 0, *number as u64),
        Cbor::Int(number) => head(out, 1, (-1 - *number) as u64),
        Cbor::Bytes(bytes) => {
            head(out, 2, bytes.len() as u64);
            out.extend_from_slice(bytes);
        }
        Cbor::Text(text) => {
            head(out, 3, text.len() as u64);
            out.extend_from_slice(text.as_bytes());
        }
        Cbor::Map(entries) => {
            head(out, 5, entries.len() as u64);
            for (key, item) in entries {
                write_cbor(out, key);
                write_cbor(out, item);
            }
        }
    }
}

fn head(out: &mut Vec<u8>, major: u8, length: u64) {
    let kind = major << 5;
    match length {
        0..24 => out.push(kind | length as u8),
        24..0x100 => out.extend_from_slice(&[kind | 24, length as u8]),
        0x100..0x10000 => {
            out.push(kind | 25);
            out.extend_from_slice(&(length as u16).to_be_bytes());
        }
        _ => {
            out.push(kind | 26);
            out.extend_from_slice(&(length as u32).to_be_bytes());
        }
    }
}

#[cfg(test)]
mod tests {
    use aws_lc_rs::signature::{ECDSA_P256_SHA256_ASN1, UnparsedPublicKey};

    use super::*;
    use crate::clock::Stamp;

    const SPEC_KEY: &str = "6e68e7a58484a3264f66b77f5d6dc5bc36a47085b615c9727ab334e8c369c2ee";
    const SPEC_ATTESTATION: &str = "a363666d74646e6f6e656761747453746d74a068617574684461746158a4bfabc37432958b063360d3ad6461c9c4735ae7f8edd46592a5e0f01452b2e4b559000000008446ccb9ab1db374750b2367ff6f3a1f0020f91f391db4c9b2fde0ea70189cba3fb63f579ba6122b33ad94ff3ec330084be4a5010203262001215820afefa16f97ca9b2d23eb86ccb64098d20db90856062eb249c33a9b672f26df61225820930a56b87a2fca66334b03458abf879717c12cc68ed73290af2e2664796b9220";
    const SPEC_GET_DATA: &str = "bfabc37432958b063360d3ad6461c9c4735ae7f8edd46592a5e0f01452b2e4b51900000000";
    const SPEC_GET_CLIENT: &str = "7b2274797065223a22776562617574686e2e676574222c226368616c6c656e6765223a224f63446e55685158756c5455506f334a5558543049393770767a7a59425039745a63685879617630314167222c226f726967696e223a2268747470733a2f2f6578616d706c652e6f7267222c2263726f73734f726967696e223a66616c73657d";
    const SPEC_GET_SIGNATURE: &str = "3046022100f50a4e2e4409249c4a853ba361282f09841df4dd4547a13a87780218deffcd380221008480ac0f0b93538174f575bf11a1dd5d78c6e486013f937295ea13653e331e87";
    const SPEC_GET_CHALLENGE: &str = "OcDnUhQXulTUPo3JUXT0I97pvzzYBP9tZchXyav01Ag";

    fn hex(text: &str) -> Vec<u8> {
        (0..text.len()).step_by(2).map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap()).collect()
    }

    fn pkcs8_without_public_key(scalar: &[u8]) -> Vec<u8> {
        let mut der = hex("304d020100301306072a8648ce3d020106082a8648ce3d030107043330310201010420");
        der.extend_from_slice(scalar);
        der.extend_from_slice(&hex("a00a06082a8648ce3d030107"));
        der
    }

    fn item(values: &[(&str, &str)]) -> Item {
        let stamp = Stamp { millis: 1, counter: 0, device: Id([1; 16]) };
        let mut item = Item::new(Id([7; 16]), Kind::Login, stamp);
        for (name, value) in values {
            item.set(name, Some((*value).to_owned()), *name == field::PASSKEY_KEY, stamp);
        }
        item
    }

    fn passkey(rp_id: &str, private_key: Vec<u8>) -> Passkey {
        Passkey { rp_id: rp_id.into(), credential_id: vec![1, 2, 3, 4], user_handle: vec![9, 8], user_name: "Jane".into(), discoverable: true, label: String::new(), private_key: Zeroizing::new(private_key) }
    }

    fn generated() -> (Vec<u8>, Vec<u8>) {
        let pair = EcdsaKeyPair::generate(&ECDSA_P256_SHA256_ASN1_SIGNING).unwrap();
        (pair.to_pkcs8v1().unwrap().as_ref().to_vec(), pair.public_key().as_ref().to_vec())
    }

    fn get(rp_id: Option<&str>, allow: &[&str]) -> String {
        let mut request = json!({ "challenge": "Z2V0LWNoYWxsZW5nZQ" });
        if let Some(rp_id) = rp_id {
            request["rpId"] = json!(rp_id);
        }
        if !allow.is_empty() {
            request["allowCredentials"] = json!(allow.iter().map(|id| json!({ "type": "public-key", "id": id })).collect::<Vec<_>>());
        }
        request.to_string()
    }

    fn create(rp_id: Option<&str>) -> Value {
        let mut request = json!({
            "rp": { "name": "Example" },
            "challenge": "Y3JlYXRlLWNoYWxsZW5nZQ",
            "user": { "id": encode(&[9, 8, 7]), "name": "jane@example.com", "displayName": "Jane" },
            "pubKeyCredParams": [{ "type": "public-key", "alg": -8 }, { "type": "public-key", "alg": ES256 }],
        });
        if let Some(rp_id) = rp_id {
            request["rp"]["id"] = json!(rp_id);
        }
        request
    }

    fn response(json: &str) -> Value {
        serde_json::from_str::<Value>(json).unwrap()["response"].clone()
    }

    fn bytes(value: &Value, name: &str) -> Vec<u8> {
        decode(value[name].as_str().unwrap()).unwrap()
    }

    fn verifies(point: &[u8], response: &Value, hash: &[u8]) -> bool {
        let signed = [bytes(response, "authenticatorData"), hash.to_vec()].concat();
        UnparsedPublicKey::new(&ECDSA_P256_SHA256_ASN1, point).verify(&signed, &bytes(response, "signature")).is_ok()
    }

    fn reason(result: Result<impl std::fmt::Debug, Refusal>) -> Reason {
        result.unwrap_err().reason
    }

    #[test]
    fn a_site_may_use_the_passkeys_of_another_site_that_lists_it_in_its_well_known_file() {
        let get = |rp_id: &str| json!({ "rpId": rp_id, "challenge": "c2lnbg" }).to_string();
        let live = "https://login.live.com";
        let listed = json!({ "origins": ["https://login.microsoft.com", "https://login.live.com/", "https://account.live.com"] }).to_string();
        let caller = |origin: &str, well_known: Option<&str>| Caller::web(origin).related(well_known.map(str::to_owned));
        assert_eq!(reason(request_rp_id(&get("login.microsoft.com"), &caller(live, None))), Reason::Security, "without the file it is another site");
        assert_eq!(request_rp_id(&get("login.microsoft.com"), &caller(live, Some(&listed))).unwrap(), "login.microsoft.com");
        assert_eq!(reason(request_rp_id(&get("login.microsoft.com"), &caller("https://evil.live.com", Some(&listed)))), Reason::Security, "only the exact origins listed");
        assert_eq!(reason(request_rp_id(&get("login.microsoft.com"), &caller("http://login.live.com", Some(&listed)))), Reason::Security);
        assert_eq!(reason(request_rp_id(&get("com"), &caller(live, Some(&listed)))), Reason::Security, "a public suffix is never a relying party");
        let crowded = json!({ "origins": ["https://a.example", "https://b.example", "https://c.example", "https://d.example", "https://e.example", "https://login.live.com"] }).to_string();
        assert!(!related_origin(live, "login.microsoft.com", &crowded), "at most five site labels are read");
        let repeats = json!({ "origins": ["https://a.example", "https://www.a.example", "https://a.co.uk", "https://b.example", "https://c.example", "https://d.example", "https://login.live.com"] }).to_string();
        assert!(related_origin(live, "login.microsoft.com", &repeats), "one label counts once");
        for broken in ["", "not json", "{\"origins\": \"https://login.live.com\"}", "[]", &format!("{{\"origins\": [\"{live}\"], \"pad\": \"{}\"}}", "x".repeat(MAX_RELATED_BYTES))] {
            assert!(!related_origin(live, "login.microsoft.com", broken), "{} bytes refused", broken.len());
        }
    }

    #[test]
    fn the_spec_test_vector_key_signs_and_encodes_like_the_spec() {
        let private_key = pkcs8_without_public_key(&hex(SPEC_KEY));
        let pair = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &private_key).expect("a PKCS#8 key without its public point, as Java writes it, is read");
        let point = pair.public_key().as_ref();
        let spec_attestation = hex(SPEC_ATTESTATION);
        let authenticator_data = &spec_attestation[spec_attestation.len() - 164..];
        assert_eq!(attestation(authenticator_data), spec_attestation, "the attestation object is the spec's CBOR byte for byte");
        assert!(authenticator_data.ends_with(&cose(point)), "the COSE key of the spec's private key is the spec's credential public key");
        assert_eq!(&authenticator_data[..32], sha256(b"example.org").as_slice());
        let spec_signed = [hex(SPEC_GET_DATA), sha256(&hex(SPEC_GET_CLIENT))].concat();
        assert!(UnparsedPublicKey::new(&ECDSA_P256_SHA256_ASN1, point).verify(&spec_signed, &hex(SPEC_GET_SIGNATURE)).is_ok());

        let request = json!({ "challenge": SPEC_GET_CHALLENGE, "rpId": "example.org" }).to_string();
        let signed = response(&authenticate(&request, &Caller::web("https://example.org"), &passkey("example.org", private_key)).unwrap());
        assert_eq!(bytes(&signed, "clientDataJSON"), hex(SPEC_GET_CLIENT), "clientDataJSON is serialized exactly as the spec does");
        assert_eq!(bytes(&signed, "authenticatorData"), [&hex(SPEC_GET_DATA)[..32], &[SIGNED_FLAGS, 0, 0, 0, 0]].concat());
        assert!(verifies(point, &signed, &sha256(&hex(SPEC_GET_CLIENT))));
    }

    #[test]
    fn passkeys_android_made_before_the_move_keep_working() {
        let android: Value = serde_json::from_str(include_str!("../tests/fixtures/android-passkey.json")).unwrap();
        let values: Vec<(&str, &str)> = android["fields"].as_object().unwrap().iter().map(|(name, value)| (name.as_str(), value.as_str().unwrap())).collect();
        let passkey = Passkey::of(&item(&values)).expect("the fields Android stores make a passkey");
        let created = &android["created"]["response"];
        let point = bytes(created, "publicKey")[26..].to_vec();
        let data = bytes(created, "authenticatorData");
        assert_eq!(attestation(&data), bytes(created, "attestationObject"), "Android's attestation object is the core's CBOR byte for byte");
        assert!(data.ends_with(&cose(&point)), "and so is its COSE key");
        assert_eq!(data[32], SIGNED_FLAGS | ATTESTED);
        let get = android["getRequest"].as_str().unwrap();
        let browser = Caller::web("https://login.example.com");
        let hash = decode(android["appHash"].as_str().unwrap()).unwrap();
        let hashed = Caller { client_data_hash: Some(hash.clone()), ..browser.clone() };
        let app = Caller { origin: "android:apk-key-hash:abc".into(), package: Some("com.example.app".into()), client_data_hash: None, top_origin: None, related: None };
        for (name, caller) in [("signed", &browser), ("signedWithHash", &hashed), ("signedForApk", &app)] {
            let before = &android[name]["response"];
            let signed_hash = if caller.client_data_hash.is_some() { hash.clone() } else { sha256(&bytes(before, "clientDataJSON")) };
            assert!(verifies(&point, before, &signed_hash), "Android's {name} signature verifies");
            let now = response(&authenticate(get, caller, &passkey).unwrap());
            assert_eq!(bytes(&now, "authenticatorData"), bytes(before, "authenticatorData"), "{name}: the same authenticator data");
            assert_eq!(now["userHandle"], before["userHandle"]);
            assert_eq!(now.get("clientDataJSON").is_some(), before.get("clientDataJSON").is_some(), "{name}");
            if let Some(data) = now.get("clientDataJSON").and_then(Value::as_str) {
                let parse = |text: &str| serde_json::from_slice::<Value>(&decode(text).unwrap()).unwrap();
                assert_eq!(parse(data), parse(before["clientDataJSON"].as_str().unwrap()), "{name}: the same client data");
            }
            let now_hash = if caller.client_data_hash.is_some() { hash.clone() } else { sha256(&bytes(&now, "clientDataJSON")) };
            assert!(verifies(&point, &now, &now_hash), "{name}: the core signs with Android's key for Android's public key");
        }
    }

    #[test]
    fn a_frame_of_another_site_says_so_in_the_client_data() {
        let (private_key, point) = generated();
        let key = passkey("example.com", private_key);
        let framed = response(&authenticate(&get(Some("example.com"), &[]), &Caller::framed("https://login.example.com", "https://shop.test"), &key).unwrap());
        let data = bytes(&framed, "clientDataJSON");
        assert!(String::from_utf8(data.clone()).unwrap().ends_with(r#","crossOrigin":true,"topOrigin":"https://shop.test"}"#), "spec field order");
        assert!(verifies(&point, &framed, &sha256(&data)));
        assert_eq!(reason(authenticate(&get(Some("example.com"), &[]), &Caller::framed("https://evil.test", "https://example.com"), &key)), Reason::Security, "the rpId is checked against the frame, not the page around it");
    }

    #[test]
    fn the_site_decides_whether_a_new_key_is_discoverable() {
        for (selection, expected) in [
            (json!(null), true),
            (json!({}), true),
            (json!({ "residentKey": "required" }), true),
            (json!({ "residentKey": "preferred" }), true),
            (json!({ "residentKey": "discouraged" }), false),
            (json!({ "requireResidentKey": false }), false),
            (json!({ "requireResidentKey": true }), true),
            (json!({ "residentKey": "preferred", "requireResidentKey": false }), true),
        ] {
            let mut request = create(Some("example.com"));
            if !selection.is_null() {
                request["authenticatorSelection"] = selection.clone();
            }
            assert_eq!(wants_discoverable(&request.to_string()), expected, "{selection}");
            let registered = register(&request.to_string(), &Caller::web("https://example.com"), &[]).unwrap();
            assert_eq!(registered.passkey.discoverable, expected);
        }
    }

    #[test]
    fn cbor_lengths_use_the_shortest_head() {
        let text = |length: usize| cbor(&Cbor::Text("a".repeat(length)))[..cbor(&Cbor::Text("a".repeat(length))).len() - length].to_vec();
        assert_eq!(text(23), [0x77]);
        assert_eq!(text(24), [0x78, 24]);
        assert_eq!(text(255), [0x78, 255]);
        assert_eq!(text(256), [0x79, 1, 0]);
        assert_eq!(text(65_536), [0x7a, 0, 1, 0, 0]);
        assert_eq!(cbor(&Cbor::Int(-7)), [0x26]);
        assert_eq!(cbor(&Cbor::Int(-25)), [0x38, 24]);
        assert_eq!(cbor(&Cbor::Map(Vec::new())), [0xa0]);
    }

    #[test]
    fn a_registration_verifies_like_a_relying_party_checks_it() {
        let caller = Caller::web("https://login.example.com");
        let registered = register(&create(Some("example.com")).to_string(), &caller, &[]).unwrap();
        let credential: Value = serde_json::from_str(&registered.json).unwrap();
        let created = &credential["response"];
        assert_eq!(credential["type"], "public-key");
        assert_eq!(credential["id"], credential["rawId"]);
        assert_eq!(credential["clientExtensionResults"], json!({ "credProps": { "rk": true } }));
        assert_eq!(created["transports"], json!(["internal", "hybrid"]));
        assert_eq!(created["publicKeyAlgorithm"], ES256);
        let client: Value = serde_json::from_slice(&bytes(created, "clientDataJSON")).unwrap();
        assert_eq!(client, json!({ "type": "webauthn.create", "challenge": "Y3JlYXRlLWNoYWxsZW5nZQ", "origin": "https://login.example.com", "crossOrigin": false }));
        let data = bytes(created, "authenticatorData");
        assert_eq!(&data[..32], sha256(b"example.com").as_slice());
        assert_eq!(data[32], 0x5d, "user present, verified, backup eligible, backed up, attested");
        assert_eq!(&data[33..53], [0; 20], "sign count 0 and no AAGUID");
        assert_eq!(&data[53..55], [0, 16]);
        let credential_id = &data[55..71];
        assert_eq!(credential_id, bytes(&credential, "rawId").as_slice());
        assert_eq!(attestation(&data), bytes(created, "attestationObject"));
        let spki = bytes(created, "publicKey");
        assert_eq!(&spki[..26], SPKI_P256);
        let point = &spki[26..];
        assert_eq!(&data[71..], cose(point).as_slice());

        let stored = &registered.passkey;
        assert_eq!((stored.rp_id.as_str(), stored.user_name.as_str(), stored.user_handle.as_slice()), ("example.com", "jane@example.com", [9, 8, 7].as_slice()));
        let saved = item(&stored.first_changes().iter().filter_map(|change| Some((change.name.as_str(), change.value.as_deref()?))).collect::<Vec<_>>());
        assert!(stored.first_changes().iter().all(|change| change.protected == change.name.ends_with(".key")), "only the private keys are secret fields");
        let reread = Passkey::of(&saved).unwrap();
        assert_eq!(reread.credential_id, credential_id);
        let signed = response(&authenticate(&get(Some("example.com"), &[&encode(credential_id)]), &caller, &reread).unwrap());
        assert!(verifies(point, &signed, &sha256(&bytes(&signed, "clientDataJSON"))), "the stored key signs for the registered public key");
        assert_eq!(bytes(&signed, "userHandle"), [9, 8, 7]);
    }

    #[test]
    fn signing_follows_what_the_caller_supplied() {
        let (private_key, point) = generated();
        let key = passkey("example.com", private_key);
        let browser = response(&authenticate(&get(Some("example.com"), &[]), &Caller::web("https://example.com"), &key).unwrap());
        assert_eq!(bytes(&browser, "authenticatorData"), [sha256(b"example.com"), vec![0x1d, 0, 0, 0, 0]].concat());
        assert!(verifies(&point, &browser, &sha256(&bytes(&browser, "clientDataJSON"))));

        let hashed = Caller { client_data_hash: Some(vec![7, 7, 7]), ..Caller::web("https://example.com") };
        let privileged = response(&authenticate(&get(Some("example.com"), &[]), &hashed, &key).unwrap());
        assert!(privileged.get("clientDataJSON").is_none(), "a browser that hashed its own client data gets none back");
        assert!(verifies(&point, &privileged, &[7, 7, 7]));

        let app = Caller { origin: "android:apk-key-hash:abc".into(), package: Some("com.example.app".into()), client_data_hash: None, top_origin: None, related: None };
        let native = response(&authenticate(&get(Some("example.com"), &[]), &app, &key).unwrap());
        let client: Value = serde_json::from_slice(&bytes(&native, "clientDataJSON")).unwrap();
        assert_eq!(client["origin"], "android:apk-key-hash:abc");
        assert_eq!(client["androidPackageName"], "com.example.app");
        assert!(verifies(&point, &native, &sha256(&bytes(&native, "clientDataJSON"))));
    }

    #[test]
    fn only_the_site_that_owns_the_rp_id_may_use_it() {
        for (origin, rp_id) in [
            ("https://example.com", "example.com"),
            ("https://login.example.com", "example.com"),
            ("https://a.b.example.co.uk", "example.co.uk"),
            ("https://example.com:8443", "example.com"),
            ("http://localhost:8080", "localhost"),
            ("http://app.localhost", "app.localhost"),
            ("https://xn--80ak6aa92e.com", "xn--80ak6aa92e.com"),
        ] {
            assert_eq!(request_rp_id(&get(Some(rp_id), &[]), &Caller::web(origin)).as_deref(), Ok(rp_id), "{origin} may use {rp_id}");
        }
        for (origin, rp_id) in [
            ("https://example.com", "login.example.com"),
            ("https://evil.com", "example.com"),
            ("https://notexample.com", "example.com"),
            ("https://example.com.evil.com", "example.com"),
            ("https://user.github.io", "github.io"),
            ("https://shop.co.uk", "co.uk"),
            ("https://example.com", "com"),
            ("http://example.com", "example.com"),
            ("https://127.0.0.1", "127.0.0.1"),
            ("https://[::1]", "::1"),
            ("https://example.com", "Example.com"),
            ("https://example.com", "example.com:443"),
            ("https://example.com", "example.com."),
            ("ftp://example.com", "example.com"),
            ("null", "example.com"),
        ] {
            assert_eq!(reason(request_rp_id(&get(Some(rp_id), &[]), &Caller::web(origin))), Reason::Security, "{origin} must not use {rp_id}");
        }
        assert_eq!(request_rp_id(&get(None, &[]), &Caller::web("https://www.example.com:8443")).as_deref(), Ok("www.example.com"), "without an rpId the page's host is the rpId");
        let app = Caller { origin: "android:apk-key-hash:abc".into(), package: Some("com.example.app".into()), client_data_hash: None, top_origin: None, related: None };
        assert_eq!(request_rp_id(&get(Some("example.com"), &[]), &app).as_deref(), Ok("example.com"), "an Android app names its site as before");
        assert_eq!(reason(request_rp_id(&get(None, &[]), &app)), Reason::Security);
    }

    #[test]
    fn a_passkey_answers_only_its_own_site_and_allowed_ids() {
        let (private_key, _) = generated();
        let key = passkey("example.com", private_key);
        let caller = Caller::web("https://example.com");
        assert_eq!(reason(authenticate(&get(Some("example.com"), &[&encode(&[6])]), &caller, &key)), Reason::NotAllowed);
        assert!(authenticate(&get(Some("example.com"), &[&encode(&[6]), &encode(&[1, 2, 3, 4])]), &caller, &key).is_ok());
        assert_eq!(reason(authenticate(&get(Some("other.com"), &[]), &Caller::web("https://other.com"), &key)), Reason::NotAllowed);
        assert_eq!(reason(authenticate(&get(Some("example.com"), &[]), &Caller::web("https://evil.com"), &key)), Reason::Security);
        assert_eq!(reason(authenticate(&get(Some("example.com"), &["not base64!"]), &caller, &key)), Reason::Data);
        assert_eq!(reason(authenticate("not json", &caller, &key)), Reason::Data);
        assert_eq!(reason(authenticate(r#"{"rpId":"example.com"}"#, &caller, &key)), Reason::Data, "no challenge");
        assert_eq!(reason(authenticate(r#"{"rpId":"example.com","challenge":"a+b/"}"#, &caller, &key)), Reason::Data);
        assert_eq!(reason(authenticate(&get(Some("example.com"), &[]), &caller, &passkey("example.com", vec![1, 2, 3]))), Reason::NotAllowed);
        assert_eq!(allowed(&get(None, &[&encode(&[1, 2, 3, 4]), &encode(&[5])])), [vec![1, 2, 3, 4], vec![5]]);
        assert!(allowed(&get(None, &["not base64!"])).is_empty());
        assert!(allowed("not json").is_empty());
    }

    #[test]
    fn registration_refuses_what_the_site_or_tessera_already_has() {
        let caller = Caller::web("https://example.com");
        let known = [StoredPasskey { id: Id([1; 16]), title: "Example".into(), rp_id: "example.com".into(), credential_id: vec![1, 2, 3, 4], user_name: "Jane".into(), discoverable: true, label: String::new(), added: Added { millis: 0, updated: false } }];
        let mut excluded = create(None);
        excluded["excludeCredentials"] = json!([{ "type": "public-key", "id": encode(&[1, 2, 3, 4]) }]);
        assert_eq!(reason(register(&excluded.to_string(), &caller, &known)), Reason::InvalidState);
        assert!(register(&excluded.to_string(), &Caller::web("https://other.example"), &known).is_ok(), "the same id of another site is not ours");
        let mut rsa = create(None);
        rsa["pubKeyCredParams"] = json!([{ "type": "public-key", "alg": -257 }]);
        assert_eq!(reason(register(&rsa.to_string(), &caller, &[])), Reason::NotSupported);
        let mut nobody = create(None);
        nobody.as_object_mut().unwrap().remove("user");
        assert_eq!(reason(register(&nobody.to_string(), &caller, &[])), Reason::Data);
        assert_eq!(reason(register(&create(Some("github.io")).to_string(), &Caller::web("https://me.github.io"), &[])), Reason::Security);
        assert_eq!(reason(register("[]", &caller, &[])), Reason::Data);
        let named = register(&create(None).to_string(), &Caller::web("https://www.example.com"), &[]).unwrap();
        assert_eq!(named.passkey.rp_id, "www.example.com");
    }

    #[test]
    fn only_a_complete_field_set_makes_a_passkey() {
        let (private_key, _) = generated();
        let full = [
            (field::PASSKEY_RP, "example.com".to_owned()),
            (field::PASSKEY_ID, encode(&[1, 2, 3, 4])),
            (field::PASSKEY_USER, encode(&[9, 8])),
            (field::PASSKEY_NAME, "Jane".to_owned()),
            (field::PASSKEY_KEY, encode(&private_key)),
        ];
        let values = |skip: &str, replace: Option<(&str, &str)>| -> Vec<(&str, String)> {
            full.iter()
                .filter(|(name, _)| *name != skip)
                .map(|(name, value)| (*name, replace.filter(|(target, _)| target == name).map_or_else(|| value.clone(), |(_, value)| value.to_owned())))
                .collect()
        };
        let make = |values: Vec<(&str, String)>| Passkey::of(&item(&values.iter().map(|(name, value)| (*name, value.as_str())).collect::<Vec<_>>()));
        let passkey = make(values("", None)).unwrap();
        assert_eq!((passkey.rp_id.as_str(), passkey.credential_id.as_slice(), passkey.user_handle.as_slice(), passkey.user_name.as_str()), ("example.com", [1, 2, 3, 4].as_slice(), [9, 8].as_slice(), "Jane"));
        assert_eq!(passkey.private_key.as_slice(), private_key.as_slice());
        assert!(!format!("{passkey:?}").contains(&encode(&private_key)), "the key never shows in debug output");
        assert_eq!(make(values(field::PASSKEY_NAME, None)).unwrap().user_name, "");
        let padded = format!("{}==", encode(&[1, 2]));
        assert_eq!(make(values("", Some((field::PASSKEY_KEY, &padded)))).unwrap().private_key.as_slice(), [1, 2], "padded base64url from imports is read too");
        for missing in [field::PASSKEY_RP, field::PASSKEY_ID, field::PASSKEY_USER, field::PASSKEY_KEY] {
            assert!(make(values(missing, None)).is_none(), "{missing} is required");
        }
        assert!(make(values("", Some((field::PASSKEY_RP, "")))).is_none());
        assert!(make(values("", Some((field::PASSKEY_ID, "not base64!")))).is_none());
        assert!(make(values("", Some((field::PASSKEY_KEY, "")))).is_none());
    }
}
