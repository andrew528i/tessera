use std::collections::HashMap;
use std::num::NonZeroU32;

use aws_lc_rs::cipher::{self, DecryptionContext, UnboundCipherKey, PaddedBlockDecryptingKey};
use aws_lc_rs::iv::{FixedLength, IV_LEN_128_BIT};
use aws_lc_rs::{digest, hkdf, hmac, pbkdf2};
use base64::Engine;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD};
use serde_json::Value;
use zeroize::Zeroizing;

use crate::error::{Error, Result, invalid};
use crate::import::{Draft, Format, Lost, Parsed, Unlock, Warning, corrupt, entry_limit, password};
use crate::item::{Kind, field};
use crate::vault::Change;

use super::keepassxc::{content_key, csv_rows};

const MAX_ITERATIONS: u32 = 5_000_000;
const MIN_PBKDF2_ITERATIONS: u32 = 5_000;
const MIN_ARGON2_ITERATIONS: u32 = 2;
const MAX_ARGON2_ITERATIONS: u32 = 10;
const MIN_ARGON2_MEMORY: u32 = 16;
const MAX_ARGON2_MEMORY: u32 = 1024;
const MAX_ARGON2_PARALLELISM: u32 = 16;

struct Passkey {
    rp: String,
    id: String,
    user: String,
    name: String,
    key: Zeroizing<String>,
}

struct Found {
    kind: Kind,
    title: String,
    username: String,
    password: Option<Zeroizing<String>>,
    urls: Vec<String>,
    notes: String,
    otp: Option<Zeroizing<String>>,
    custom: Vec<(String, Zeroizing<String>, bool)>,
    passkeys: Vec<Passkey>,
    recycle: bool,
    history: bool,
    attachments: bool,
    favorite: bool,
    lost_passkeys: bool,
}

impl Found {
    fn new(kind: Kind) -> Self {
        Self {
            kind,
            title: String::new(),
            username: String::new(),
            password: None,
            urls: Vec::new(),
            notes: String::new(),
            otp: None,
            custom: Vec::new(),
            passkeys: Vec::new(),
            recycle: false,
            history: false,
            attachments: false,
            favorite: false,
            lost_passkeys: false,
        }
    }

    fn title(&self) -> String {
        if !self.title.is_empty() {
            return self.title.clone();
        }
        if let Some(url) = self.urls.first() {
            let host = crate::site::host(url);
            if !host.is_empty() {
                return host;
            }
        }
        if !self.username.is_empty() {
            return self.username.clone();
        }
        "Untitled".to_owned()
    }

    fn push_url(&mut self, url: &str) {
        let url = url.trim();
        if url.is_empty() || self.urls.iter().any(|known| known.eq_ignore_ascii_case(url)) {
            return;
        }
        self.urls.push(url.to_owned());
    }

    fn put(&mut self, name: &str, value: &str, protected: bool) {
        if value.is_empty() {
            return;
        }
        self.custom.retain(|(existing, _, _)| existing != name);
        self.custom.push((name.to_owned(), Zeroizing::new(value.to_owned()), protected));
    }

    fn add_custom(&mut self, label: &str, value: &str, protected: bool) {
        if value.is_empty() {
            return;
        }
        let label = label.trim();
        let label = if label.is_empty() { "field" } else { label };
        let base = format!("custom.{label}");
        let mut name = base.clone();
        let mut number = 2;
        while self.custom.iter().any(|(existing, _, _)| *existing == name) {
            name = format!("{base} {number}");
            number += 1;
        }
        self.custom.push((name, Zeroizing::new(value.to_owned()), protected));
    }
}

struct Entry {
    group: Option<String>,
    found: Found,
    key: Option<String>,
}

pub(super) fn json_format(bytes: &[u8]) -> Option<Format> {
    let value = parse_json(bytes)?;
    let object = value.as_object()?;
    if object.get("encrypted").and_then(Value::as_bool) == Some(true) {
        if object.get("passwordProtected").and_then(Value::as_bool) == Some(true) {
            return Some(Format::BitwardenEncryptedJson);
        }
        return Some(Format::BitwardenRestrictedJson);
    }
    if object.contains_key("relyingParty") {
        return None;
    }
    if let Some(items) = object.get("items").and_then(Value::as_array) {
        return (object.contains_key("folders")
            || object.contains_key("collections")
            || object.get("encrypted").and_then(Value::as_bool) == Some(false)
            || !items.is_empty()
            || object.get("encrypted").and_then(Value::as_bool).is_none())
        .then_some(Format::BitwardenJson);
    }
    None
}

pub(super) fn looks_like_csv(first: &str) -> bool {
    let columns = csv_rows(first);
    let Some(header) = columns.first() else {
        return false;
    };
    let names: Vec<String> = header.iter().map(|name| name.trim().trim_start_matches('\u{feff}').to_lowercase()).collect();
    let has = |wanted: &str| names.iter().any(|name| name == wanted);
    has("name")
        && has("type")
        && (has("folder") || has("collections"))
        && (has("login_uri") || has("login_username") || has("login_password") || has("login_totp"))
}

pub(super) fn restricted_json() -> Result<Parsed> {
    Err(invalid("this Bitwarden export is account-restricted and can only be opened by the Bitwarden account that made it. Export it again from Bitwarden as unencrypted JSON or as password-protected JSON"))
}

pub(super) fn json(bytes: &[u8]) -> Result<Parsed> {
    let value = parse_json(bytes).ok_or_else(|| corrupt("Bitwarden JSON export"))?;
    parse_root(&value, Format::BitwardenJson)
}

fn parse_root(value: &Value, format: Format) -> Result<Parsed> {
    let items = value
        .get("items")
        .and_then(Value::as_array)
        .ok_or_else(|| corrupt("Bitwarden JSON export"))?;
    let folders = grouping_map(value.get("folders"));
    let collections = grouping_map(value.get("collections"));
    let mut entries = Vec::with_capacity(items.len());
    for item in items {
        let found = parse_item(item);
        let group = group_for(item, &folders, &collections);
        let id = text(Some(item), "id");
        let key = (!id.trim().is_empty()).then(|| format!("bitwarden:{id}"));
        entries.push(Entry { group, found, key });
    }
    finish(entries, format)
}

fn grouping_map(value: Option<&Value>) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for entry in value.and_then(Value::as_array).into_iter().flatten() {
        let id = text(Some(entry), "id");
        let name = text(Some(entry), "name");
        if !id.trim().is_empty() && !name.trim().is_empty() {
            map.insert(id, name);
        }
    }
    map
}

fn group_for(item: &Value, folders: &HashMap<String, String>, collections: &HashMap<String, String>) -> Option<String> {
    let mut names: Vec<String> = item
        .get("collectionIds")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter_map(|id| collections.get(id).cloned())
        .collect();
    if names.is_empty() {
        let folder = item.get("folderId").and_then(Value::as_str).and_then(|id| folders.get(id));
        names.extend(folder.cloned());
    }
    if names.is_empty() {
        return None;
    }
    Some(folders_apart(&names))
}

fn folders_apart(names: &[String]) -> String {
    names.iter().flat_map(|name| name.split('/')).map(str::trim).filter(|name| !name.is_empty()).collect::<Vec<_>>().join(" / ")
}

fn parse_item(item: &Value) -> Found {
    let item_type = item.get("type").and_then(Value::as_u64).unwrap_or(1) as u8;
    let kind = match item_type {
        2 | 4 => Kind::Note,
        3 => Kind::Card,
        5 => Kind::Ssh,
        _ => Kind::Login,
    };
    let mut found = Found::new(kind);
    found.title = text(Some(item), "name");
    found.notes = text(Some(item), "notes");
    found.favorite = item.get("favorite").and_then(Value::as_bool).unwrap_or(false);
    found.recycle = item.get("deletedDate").is_some_and(|value| !value.is_null());
    found.history = item.get("passwordHistory").and_then(Value::as_array).is_some_and(|history| !history.is_empty());
    found.attachments = item.get("attachments").and_then(Value::as_array).is_some_and(|files| !files.is_empty());

    for value in item.get("fields").and_then(Value::as_array).into_iter().flatten() {
        let name = text(Some(value), "name");
        let value_text = text(Some(value), "value");
        if value_text.is_empty() {
            continue;
        }
        let field_type = value.get("type").and_then(Value::as_u64).unwrap_or(0);
        found.add_custom(&name, &value_text, field_type == 1);
    }

    match item_type {
        1 => parse_login(&mut found, item),
        3 => parse_card(&mut found, item),
        4 => parse_identity(&mut found, item),
        5 => parse_ssh(&mut found, item),
        2 => {}
        _ => parse_other(&mut found, item),
    }
    found
}

fn parse_login(found: &mut Found, item: &Value) {
    let login = item.get("login");
    found.username = text(login, "username");
    let secret = text(login, "password");
    if !secret.is_empty() {
        found.password = Some(Zeroizing::new(secret));
    }
    if let Some(uris) = login.and_then(|login| login.get("uris")).and_then(Value::as_array) {
        for uri in uris {
            let value = text(Some(uri), "uri");
            found.push_url(&value);
        }
    }
    let legacy = text(login, "uri");
    found.push_url(&legacy);
    let totp = text(login, "totp");
    if !totp.trim().is_empty() {
        found.otp = Some(Zeroizing::new(totp));
    }
    if let Some(credentials) = login.and_then(|login| login.get("fido2Credentials")).and_then(Value::as_array) {
        for credential in credentials {
            match parse_passkey(credential, &found.username) {
                Some(passkey) if !found.passkeys.iter().any(|kept| kept.id == passkey.id) => found.passkeys.push(passkey),
                Some(_) => {}
                None => found.lost_passkeys = true,
            }
        }
    }
}

fn parse_passkey(credential: &Value, username: &str) -> Option<Passkey> {
    let rp = text(Some(credential), "rpId").trim().to_owned();
    let id = normalize_credential_id(&text(Some(credential), "credentialId"))?;
    let key_value = text(Some(credential), "keyValue");
    let key = normalize_key(&key_value)?;
    if rp.is_empty() || id.is_empty() || key.is_empty() {
        return None;
    }
    let user = normalize_b64url_text(&text(Some(credential), "userHandle"));
    let mut name = text(Some(credential), "userName");
    if name.trim().is_empty() {
        name = text(Some(credential), "userDisplayName");
    }
    if name.trim().is_empty() {
        name = username.to_owned();
    }
    Some(Passkey { rp, id, user, name, key: Zeroizing::new(key) })
}

fn parse_card(found: &mut Found, item: &Value) {
    let card = item.get("card");
    let holder = text(card, "cardholderName");
    found.put(field::CARD_HOLDER, &holder, false);
    let number = text(card, "number");
    let digits: String = number.chars().filter(char::is_ascii_digit).collect();
    if digits.len() >= 12 {
        found.put(field::CARD_NUMBER, &digits, true);
    } else if !number.trim().is_empty() {
        found.put(field::CARD_NUMBER, &number, true);
    }
    let code = text(card, "code");
    found.put(field::CARD_CVV, &code, true);
    let month = text(card, "expMonth");
    let year = text(card, "expYear");
    if let Some(expiry) = expiry(&month, &year) {
        found.put(field::CARD_EXPIRY, &expiry, true);
    }
    let brand = text(card, "brand");
    if !brand.trim().is_empty() && digits.len() < 12 {
        found.add_custom("Brand", &brand, false);
    }
}

fn expiry(month: &str, year: &str) -> Option<String> {
    let month_text = month.trim();
    let year_text = year.trim();
    if month_text.is_empty() && year_text.is_empty() {
        return None;
    }
    let month_number: u32 = month_text.parse().ok()?;
    if !(1..=12).contains(&month_number) {
        return None;
    }
    let year_digits: String = year_text.chars().filter(char::is_ascii_digit).collect();
    if year_digits.len() < 2 {
        return None;
    }
    Some(format!("{month_number:02}{}", &year_digits[year_digits.len() - 2..]))
}

fn parse_identity(found: &mut Found, item: &Value) {
    let identity = item.get("identity");
    const FIELDS: [(&str, &str, bool); 18] = [
        ("title", "Title", false),
        ("firstName", "First name", false),
        ("middleName", "Middle name", false),
        ("lastName", "Last name", false),
        ("address1", "Address 1", false),
        ("address2", "Address 2", false),
        ("address3", "Address 3", false),
        ("city", "City", false),
        ("state", "State", false),
        ("postalCode", "Postal code", false),
        ("country", "Country", false),
        ("company", "Company", false),
        ("email", "Email", false),
        ("phone", "Phone", false),
        ("ssn", "SSN", true),
        ("username", "Username", false),
        ("passportNumber", "Passport number", true),
        ("licenseNumber", "License number", true),
    ];
    for (key, label, protected) in FIELDS {
        let value = text(identity, key);
        found.add_custom(label, &value, protected);
    }
}

fn parse_ssh(found: &mut Found, item: &Value) {
    let key = item.get("sshKey");
    let private = text(key, "privateKey");
    found.put(field::SSH_PRIVATE, &private, true);
    let public = text(key, "publicKey");
    found.put(field::SSH_PUBLIC, &public, false);
    let fingerprint = text(key, "keyFingerprint");
    found.add_custom("Key fingerprint", &fingerprint, false);
}

fn parse_other(found: &mut Found, item: &Value) {
    for (name, value) in item.as_object().into_iter().flatten() {
        if matches!(
            name.as_str(),
            "id" | "organizationId" | "folderId" | "collectionIds" | "type" | "reprompt" | "name" | "notes" | "favorite" | "fields" | "passwordHistory" | "revisionDate" | "creationDate" | "deletedDate" | "archivedDate"
        ) {
            continue;
        }
        flatten_other(found, name, value);
    }
}

fn flatten_other(found: &mut Found, prefix: &str, value: &Value) {
    match value {
        Value::String(text) => found.add_custom(prefix, text, false),
        Value::Object(object) => {
            for (name, value) in object {
                flatten_other(found, &format!("{prefix} {name}"), value);
            }
        }
        Value::Number(number) => found.add_custom(prefix, &number.to_string(), false),
        Value::Bool(flag) => found.add_custom(prefix, if *flag { "true" } else { "false" }, false),
        _ => {}
    }
}

pub(super) fn csv(bytes: &[u8]) -> Result<Parsed> {
    let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
    let text = std::str::from_utf8(bytes).map_err(|_| corrupt("Bitwarden CSV export"))?;
    let rows = csv_rows(text);
    let Some(header) = rows.first() else {
        return Err(corrupt("Bitwarden CSV export"));
    };
    let columns: HashMap<String, usize> = header
        .iter()
        .enumerate()
        .map(|(index, name)| (name.trim().trim_start_matches('\u{feff}').to_lowercase(), index))
        .collect();
    let column = |names: &[&str]| -> Option<usize> { names.iter().find_map(|name| columns.get(*name).copied()) };
    let folder_column = column(&["folder"]);
    let collections_column = column(&["collections"]);
    let type_column = column(&["type"]);
    let name_column = column(&["name"]).ok_or_else(|| corrupt("Bitwarden CSV export"))?;
    let notes_column = column(&["notes"]);
    let fields_column = column(&["fields"]);
    let uri_column = column(&["login_uri", "uri"]);
    let username_column = column(&["login_username", "username"]);
    let password_column = column(&["login_password", "password"]);
    let totp_column = column(&["login_totp", "totp"]);
    let value = |row: &[String], index: Option<usize>| -> String {
        index.and_then(|index| row.get(index)).cloned().unwrap_or_default()
    };
    let mut entries = Vec::new();
    for row in rows.iter().skip(1) {
        if row.iter().all(|cell| cell.trim().is_empty()) {
            continue;
        }
        let kind = match value(row, type_column).trim().to_ascii_lowercase().as_str() {
            "note" => Kind::Note,
            _ => Kind::Login,
        };
        let mut found = Found::new(kind);
        found.title = value(row, Some(name_column)).trim().to_owned();
        found.notes = value(row, notes_column);
        if kind == Kind::Login {
            found.username = value(row, username_column);
            let password = value(row, password_column);
            if !password.is_empty() {
                found.password = Some(Zeroizing::new(password));
            }
            let uri = value(row, uri_column);
            found.push_url(&uri);
            let totp = value(row, totp_column);
            if !totp.trim().is_empty() {
                found.otp = Some(Zeroizing::new(totp));
            }
        }
        for line in value(row, fields_column).split(['\r', '\n']) {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let Some(position) = line.rfind(": ") else {
                continue;
            };
            let field_name = line[..position].trim();
            let field_value = line[position + 2..].trim();
            found.add_custom(field_name, field_value, false);
        }
        let mut group_names: Vec<String> = Vec::new();
        let collections = value(row, collections_column);
        if !collections.trim().is_empty() {
            group_names.extend(collections.split(',').map(str::trim).filter(|name| !name.is_empty()).map(str::to_owned));
        }
        if group_names.is_empty() {
            let folder = value(row, folder_column);
            if !folder.trim().is_empty() {
                group_names.push(folder.trim().to_owned());
            }
        }
        let group = (!group_names.is_empty()).then(|| folders_apart(&group_names));
        entries.push(Entry { group, found, key: None });
    }
    finish(entries, Format::BitwardenCsv)
}

pub(super) fn encrypted_json(bytes: &[u8], secret: Option<&Unlock>) -> Result<Parsed> {
    let root = parse_json(bytes).ok_or_else(|| corrupt("Bitwarden JSON export"))?;
    if root.get("encrypted").and_then(Value::as_bool) != Some(true)
        || root.get("passwordProtected").and_then(Value::as_bool) != Some(true)
    {
        return Err(corrupt("password-protected Bitwarden JSON export"));
    }
    let password = password(secret, "password for the Bitwarden export")?;
    let salt = text(Some(&root), "salt");
    if salt.is_empty() {
        return Err(corrupt("Bitwarden JSON export"));
    }
    let kdf_type = root.get("kdfType").and_then(Value::as_u64).ok_or_else(|| corrupt("Bitwarden JSON export"))?;
    let iterations = root.get("kdfIterations").and_then(Value::as_u64).ok_or_else(|| corrupt("Bitwarden JSON export"))?;
    let memory = root.get("kdfMemory").and_then(Value::as_u64);
    let parallelism = root.get("kdfParallelism").and_then(Value::as_u64);
    let key = derive_key(kdf_type, iterations, memory, parallelism, password, &salt)?;
    let enc_key = hkdf_expand(&key, b"enc")?;
    let mac_key = hkdf_expand(&key, b"mac")?;
    let validation = text(Some(&root), "encKeyValidation_DO_NOT_EDIT");
    let data = text(Some(&root), "data");
    let validation = decrypt_enc_string(&validation, &enc_key, &mac_key).ok_or(Error::WrongPassword)?;
    if validation.is_empty() {
        return Err(Error::WrongPassword);
    }
    let plain = decrypt_enc_string(&data, &enc_key, &mac_key).ok_or(Error::WrongPassword)?;
    let inner: Value = serde_json::from_slice(&plain).map_err(|_| corrupt("Bitwarden JSON export"))?;
    let mut parsed = parse_root(&inner, Format::BitwardenEncryptedJson)?;
    parsed.format = Format::BitwardenEncryptedJson;
    Ok(parsed)
}

fn derive_key(
    kdf_type: u64,
    iterations: u64,
    memory: Option<u64>,
    parallelism: Option<u64>,
    password: &[u8],
    salt: &str,
) -> Result<Zeroizing<[u8; 32]>> {
    let mut key = Zeroizing::new([0u8; 32]);
    match kdf_type {
        0 => {
            if !(MIN_PBKDF2_ITERATIONS as u64..=MAX_ITERATIONS as u64).contains(&iterations) {
                return Err(invalid("the Bitwarden KDF settings in this file are not supported"));
            }
            let rounds = NonZeroU32::new(iterations as u32).ok_or_else(|| corrupt("Bitwarden JSON export"))?;
            pbkdf2::derive(pbkdf2::PBKDF2_HMAC_SHA256, rounds, salt.as_bytes(), password, key.as_mut());
        }
        1 => {
            let memory = memory.ok_or_else(|| corrupt("Bitwarden JSON export"))?;
            let parallelism = parallelism.ok_or_else(|| corrupt("Bitwarden JSON export"))?;
            if !(MIN_ARGON2_ITERATIONS as u64..=MAX_ARGON2_ITERATIONS as u64).contains(&iterations)
                || !(MIN_ARGON2_MEMORY as u64..=MAX_ARGON2_MEMORY as u64).contains(&memory)
                || !(1..=MAX_ARGON2_PARALLELISM as u64).contains(&parallelism)
            {
                return Err(invalid("the Bitwarden KDF settings in this file are not supported"));
            }
            let params = argon2::Params::new((memory * 1024) as u32, iterations as u32, parallelism as u32, Some(32))
                .map_err(|_| corrupt("Bitwarden JSON export"))?;
            let argon = argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params);
            let salt_hash = digest::digest(&digest::SHA256, salt.as_bytes());
            argon
                .hash_password_into(password, salt_hash.as_ref(), key.as_mut())
                .map_err(|_| Error::Crypto)?;
        }
        _ => return Err(invalid("the Bitwarden KDF settings in this file are not supported")),
    }
    Ok(key)
}

struct HkdfLength(usize);

impl hkdf::KeyType for HkdfLength {
    fn len(&self) -> usize {
        self.0
    }
}

fn hkdf_expand(key: &[u8; 32], info: &[u8]) -> Result<Zeroizing<[u8; 32]>> {
    let prk = hkdf::Prk::new_less_safe(hkdf::HKDF_SHA256, key);
    let mut out = Zeroizing::new([0u8; 32]);
    prk.expand(&[info], HkdfLength(32))
        .map_err(|_| Error::Crypto)?
        .fill(out.as_mut())
        .map_err(|_| Error::Crypto)?;
    Ok(out)
}

fn decrypt_enc_string(encoded: &str, enc_key: &[u8; 32], mac_key: &[u8; 32]) -> Option<Zeroizing<Vec<u8>>> {
    let body = encoded.trim().strip_prefix("2.")?;
    let mut parts = body.split('|');
    let iv = decode_b64(parts.next()?)?;
    let data = decode_b64(parts.next()?)?;
    let mac = decode_b64(parts.next()?)?;
    if parts.next().is_some() || iv.len() != 16 || mac.len() != 32 || data.is_empty() {
        return None;
    }
    let mut authenticated = Vec::with_capacity(iv.len() + data.len());
    authenticated.extend_from_slice(&iv);
    authenticated.extend_from_slice(&data);
    let mac_key = hmac::Key::new(hmac::HMAC_SHA256, mac_key);
    hmac::verify(&mac_key, &authenticated, &mac).ok()?;
    let iv_bytes: [u8; 16] = iv.try_into().ok()?;
    let key = UnboundCipherKey::new(&cipher::AES_256, enc_key).ok()?;
    let decrypting = PaddedBlockDecryptingKey::cbc_pkcs7(key).ok()?;
    let mut buffer = data;
    let plain = decrypting
        .decrypt(&mut buffer, DecryptionContext::Iv128(FixedLength::<IV_LEN_128_BIT>::from(iv_bytes)))
        .ok()?;
    Some(Zeroizing::new(plain.to_vec()))
}

fn decode_b64(value: &str) -> Option<Vec<u8>> {
    let value = value.trim();
    STANDARD
        .decode(value)
        .or_else(|_| STANDARD_NO_PAD.decode(value.trim_end_matches('=')))
        .or_else(|_| URL_SAFE.decode(value))
        .or_else(|_| URL_SAFE_NO_PAD.decode(value.trim_end_matches('=')))
        .ok()
}

fn normalize_key(value: &str) -> Option<String> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    let bytes = decode_b64(value)?;
    if bytes.is_empty() {
        return None;
    }
    Some(URL_SAFE_NO_PAD.encode(bytes))
}

fn normalize_credential_id(value: &str) -> Option<String> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    if let Some(rest) = value.strip_prefix("b64.") {
        let bytes = decode_b64(rest)?;
        return (!bytes.is_empty()).then(|| URL_SAFE_NO_PAD.encode(bytes));
    }
    if let Some(bytes) = uuid_bytes(value) {
        return Some(URL_SAFE_NO_PAD.encode(bytes));
    }
    normalize_key(value)
}

fn uuid_bytes(value: &str) -> Option<Vec<u8>> {
    if value.len() != 36 {
        return None;
    }
    let bytes = value.as_bytes();
    if bytes[8] != b'-' || bytes[13] != b'-' || bytes[18] != b'-' || bytes[23] != b'-' {
        return None;
    }
    let compact: String = value.chars().filter(|character| *character != '-').collect();
    if compact.len() != 32 || !compact.chars().all(|character| character.is_ascii_hexdigit()) {
        return None;
    }
    let mut out = Vec::with_capacity(16);
    for index in (0..32).step_by(2) {
        out.push(u8::from_str_radix(&compact[index..index + 2], 16).ok()?);
    }
    Some(out)
}

fn normalize_b64url_text(value: &str) -> String {
    let value = value.trim();
    if value.is_empty() {
        return String::new();
    }
    match decode_b64(value) {
        Some(bytes) if !bytes.is_empty() => URL_SAFE_NO_PAD.encode(bytes),
        _ => value.to_owned(),
    }
}

fn parse_json(bytes: &[u8]) -> Option<Value> {
    let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
    if bytes.iter().copied().find(|byte| !byte.is_ascii_whitespace()).is_none_or(|byte| byte != b'{') {
        return None;
    }
    serde_json::from_slice(bytes).ok()
}

fn finish(entries: Vec<Entry>, format: Format) -> Result<Parsed> {
    let mut drafts = Vec::with_capacity(entries.len());
    let mut warnings = Vec::new();
    for (position, entry) in entries.into_iter().enumerate() {
        let (mut draft, more) = to_draft(&entry.found, entry.group.as_deref());
        draft.key = entry.key.filter(|key| !key.is_empty()).unwrap_or_else(|| content_key(position, &draft));
        warnings.extend(more);
        drafts.push(draft);
    }
    entry_limit(drafts.len())?;
    Ok(Parsed { format, drafts, skipped: Vec::new(), warnings, backup: None })
}

fn to_draft(found: &Found, group: Option<&str>) -> (Draft, Vec<Warning>) {
    let title = found.title();
    let mut changes = vec![Change::set(field::TITLE, title.clone())];
    if found.kind == Kind::Login && !found.username.is_empty() {
        changes.push(Change::set(field::USERNAME, found.username.clone()));
    }
    if let Some(password) = found.password.as_deref() {
        changes.push(Change::secret(field::PASSWORD, password.to_owned()));
    }
    if !found.notes.is_empty() {
        changes.push(Change::set(field::NOTES, found.notes.clone()));
    }
    if !found.urls.is_empty() {
        changes.push(Change::set(field::URLS, found.urls.join("\n")));
    }
    let mut warnings = Vec::new();
    if let Some(otp) = found.otp.as_deref() {
        match crate::totp::normalize(otp) {
            Ok(uri) => changes.push(Change::secret(field::TOTP, uri)),
            Err(_) => {
                changes.push(Change::secret("custom.TOTP", otp.to_owned()));
                warnings.push(Warning::Totp(title.clone()));
            }
        }
    }
    for (index, passkey) in found.passkeys.iter().enumerate() {
        let slots = if index == 0 { vec![Some(passkey.id.as_str()), None] } else { vec![Some(passkey.id.as_str())] };
        for slot in slots {
            let name = |part: &str| crate::item::passkey_field_name(slot, part);
            changes.push(Change::set(&name("rp"), passkey.rp.clone()));
            changes.push(Change::set(&name("id"), passkey.id.clone()));
            if !passkey.user.is_empty() {
                changes.push(Change::set(&name("user"), passkey.user.clone()));
            }
            if !passkey.name.is_empty() {
                changes.push(Change::set(&name("name"), passkey.name.clone()));
            }
            changes.push(Change::secret(&name("key"), passkey.key.as_str()));
        }
    }
    for (name, value, protected) in &found.custom {
        let target = if name.starts_with("custom.") || crate::item::is_known_field(name) {
            name.clone()
        } else {
            format!("custom.{name}")
        };
        changes.push(if *protected { Change::secret(target.as_str(), value.as_str()) } else { Change::set(target.as_str(), value.as_str()) });
    }
    for (held, what) in [
        (found.history, Lost::History),
        (found.attachments, Lost::Attachments),
        (found.favorite, Lost::Favorites),
        (found.lost_passkeys, Lost::Passkeys),
    ] {
        if held {
            warnings.push(Warning::Lost { title: title.clone(), what });
        }
    }
    let group = group.map(str::trim).filter(|group| !group.is_empty()).map(str::to_owned);
    let draft = Draft { key: String::new(), kind: found.kind, group, changes, recycle: found.recycle, expired: false, warnings: warnings.clone() };
    (draft, warnings)
}

fn text(object: Option<&Value>, key: &str) -> String {
    object
        .and_then(|value| value.get(key))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kdf_and_hkdf_match_bitwarden_test_vectors() {
        let pbkdf2 = derive_key(0, 10_000, None, None, b"67t9b5g67$%Dh89n", "test_key").unwrap();
        let expected = [
            31, 79, 104, 226, 150, 71, 177, 90, 194, 80, 172, 209, 17, 129, 132, 81, 138, 167, 69, 167, 254, 149, 2, 27, 39, 197, 64, 42, 22, 195, 86, 75,
        ];
        assert_eq!(pbkdf2.as_slice(), &expected);

        let argon = derive_key(1, 4, Some(32), Some(2), b"67t9b5g67$%Dh89n", "test_key").unwrap();
        let expected_argon = [
            207, 240, 225, 177, 162, 19, 163, 76, 98, 106, 179, 175, 224, 9, 17, 240, 20, 147, 237, 47, 246, 150, 141, 184, 62, 225, 131, 242, 51, 53, 225, 242,
        ];
        assert_eq!(argon.as_slice(), &expected_argon);

        let enc = hkdf_expand(&pbkdf2, b"enc").unwrap();
        let mac = hkdf_expand(&pbkdf2, b"mac").unwrap();
        assert_eq!(
            enc.as_slice(),
            &[
                111, 31, 178, 45, 238, 152, 37, 114, 143, 215, 124, 83, 135, 173, 195, 23, 142, 134, 120, 249, 61, 132, 163, 182, 113, 197, 189, 204, 188, 21, 237, 96,
            ]
        );
        assert_eq!(
            mac.as_slice(),
            &[
                221, 127, 206, 234, 101, 27, 202, 38, 86, 52, 34, 28, 78, 28, 185, 16, 48, 61, 127, 166, 209, 247, 194, 87, 232, 26, 48, 85, 193, 249, 179, 155,
            ]
        );
    }

    #[test]
    fn kdf_parameters_are_bounded() {
        assert!(derive_key(0, 4_999, None, None, b"secret", "salt").is_err());
        assert!(derive_key(0, 5_000_001, None, None, b"secret", "salt").is_err());
        assert!(derive_key(1, 1, Some(16), Some(1), b"secret", "salt").is_err());
        assert!(derive_key(1, 2, Some(15), Some(1), b"secret", "salt").is_err());
        assert!(derive_key(1, 2, Some(1025), Some(1), b"secret", "salt").is_err());
        assert!(derive_key(1, 2, Some(16), Some(17), b"secret", "salt").is_err());
        assert!(derive_key(2, 10_000, None, None, b"secret", "salt").is_err());
    }
}
