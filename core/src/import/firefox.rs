use std::io::Write;
use std::num::NonZeroU32;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use aws_lc_rs::cipher::{self, DecryptionContext, PaddedBlockDecryptingKey, UnboundCipherKey};
use aws_lc_rs::digest;
use aws_lc_rs::iv::{FixedLength, IV_LEN_128_BIT};
use aws_lc_rs::pbkdf2;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use cbc::cipher::{BlockModeDecrypt, KeyIvInit, block_padding::Pkcs7};
use rusqlite::{Connection, OpenFlags};
use serde_json::Value;
use zeroize::Zeroizing;

use crate::error::{Error, Result, invalid};
use crate::import::{Format, MAX_FILE, Parsed, corrupt};

use super::browser::{Login, column, finish, has, header};
use super::keepassxc::csv_rows;

const CKA_ID: [u8; 16] = [0xf8, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01];
const OID_PBES2: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x05, 0x0d];
const OID_PBKDF2: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x05, 0x0c];
const OID_AES256_CBC: &[u8] = &[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x01, 0x2a];
const OID_DES_EDE3_CBC: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x03, 0x07];
const MAX_ITERATIONS: usize = 5_000_000;

type TdesCbcDecryptor = cbc::Decryptor<des::TdesEde3>;

pub(super) fn looks_like_csv(first: &str) -> bool {
    let Some(names) = header(first) else {
        return false;
    };
    has(&names, "url")
        && has(&names, "username")
        && has(&names, "password")
        && (has(&names, "httprealm") || has(&names, "formactionorigin") || has(&names, "guid"))
}

pub(super) fn csv(bytes: &[u8]) -> Result<Parsed> {
    let text = std::str::from_utf8(bytes).map_err(|_| corrupt("Firefox CSV"))?;
    let rows = csv_rows(text.trim_start_matches('\u{feff}'));
    let Some((header, rows)) = rows.split_first() else {
        return Err(corrupt("Firefox CSV"));
    };
    let names: Vec<String> = header.iter().map(|name| name.trim().trim_start_matches('\u{feff}').to_lowercase()).collect();
    let url_column = column(&names, &["url"]).ok_or_else(|| corrupt("Firefox CSV"))?;
    let username_column = column(&names, &["username"]).ok_or_else(|| corrupt("Firefox CSV"))?;
    let password_column = column(&names, &["password"]).ok_or_else(|| corrupt("Firefox CSV"))?;
    let form_column = column(&names, &["formactionorigin"]);
    let guid_column = column(&names, &["guid"]);
    let mut entries = Vec::with_capacity(rows.len());
    for row in rows {
        if row.iter().all(|cell| cell.trim().is_empty()) {
            continue;
        }
        let cell = |index: Option<usize>| index.and_then(|index| row.get(index)).map_or("", String::as_str);
        let mut login = Login::new();
        login.username = cell(Some(username_column)).to_owned();
        if !cell(Some(password_column)).is_empty() {
            login.password = Some(Zeroizing::new(cell(Some(password_column)).to_owned()));
        }
        login.push_url(cell(Some(url_column)));
        if login.urls.is_empty() {
            login.push_url(cell(form_column));
        }
        let guid = cell(guid_column).trim();
        if !guid.is_empty() {
            login.key = Some(format!("firefox:{guid}"));
        }
        entries.push(login);
    }
    finish(entries, Format::FirefoxCsv)
}

struct Keys {
    tdes: Option<Zeroizing<Vec<u8>>>,
    aes: Option<Zeroizing<Vec<u8>>>,
}

pub(super) fn profile(directory: &Path, password: Option<&[u8]>) -> Result<Parsed> {
    let database = directory.join("key4.db");
    let logins_file = directory.join("logins.json");
    if !database.is_file() || !logins_file.is_file() {
        return Err(corrupt("Firefox profile"));
    }
    let size = |path: &Path| std::fs::metadata(path).map(|meta| meta.len()).unwrap_or(u64::MAX);
    if size(&database) > MAX_FILE as u64 || size(&logins_file) > MAX_FILE as u64 {
        return Err(invalid(format!("the file is larger than {MAX_FILE} bytes")));
    }
    let logins_bytes = Zeroizing::new(std::fs::read(&logins_file).map_err(|_| corrupt("Firefox profile"))?);
    let database_bytes = Zeroizing::new(std::fs::read(&database).map_err(|_| corrupt("Firefox profile"))?);
    profile_bytes(&logins_bytes, &database_bytes, password)
}

pub fn profile_bytes(logins_bytes: &[u8], database_bytes: &[u8], password: Option<&[u8]>) -> Result<Parsed> {
    if logins_bytes.len() > MAX_FILE || database_bytes.len() > MAX_FILE {
        return Err(invalid(format!("the file is larger than {MAX_FILE} bytes")));
    }
    let directory = std::env::temp_dir().join(format!("tessera-firefox-{}", crate::Id::random()?));
    std::fs::DirBuilder::new().mode(0o700).create(&directory).map_err(|_| Error::Crypto)?;
    let guard = TempDirectory(directory);
    let database = guard.path().join("key4.db");
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&database).map_err(|_| Error::Crypto)?;
    file.write_all(database_bytes).map_err(|_| Error::Crypto)?;
    drop(file);
    profile_opened(logins_bytes, &database, password)
}

struct TempDirectory(PathBuf);

impl TempDirectory {
    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDirectory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn profile_opened(logins_bytes: &[u8], database: &Path, password: Option<&[u8]>) -> Result<Parsed> {
    let root: Value = serde_json::from_slice(logins_bytes).map_err(|_| corrupt("Firefox profile"))?;
    let logins = root
        .get("logins")
        .and_then(Value::as_array)
        .ok_or_else(|| corrupt("Firefox profile"))?;
    let connection = Connection::open_with_flags(&database, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|_| corrupt("Firefox profile"))?;
    let (global_salt, check): (Vec<u8>, Vec<u8>) = connection
        .query_row("SELECT item1, item2 FROM metaData WHERE id = 'password'", [], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })
        .map_err(|_| corrupt("Firefox profile"))?;
    let master = password.filter(|password| !password.is_empty()).unwrap_or_default();
    let unlocked = decrypt_pbe(&check, &global_salt, master);
    let checked = match unlocked {
        Ok(checked) => checked,
        Err(_) if master.is_empty() => {
            return Err(invalid("this Firefox profile has a primary password; export the logins from Firefox to a file"));
        }
        Err(_) => return Err(Error::WrongPassword),
    };
    if checked.as_slice() != b"password-check" {
        if master.is_empty() {
            return Err(invalid("this Firefox profile has a primary password; export the logins from Firefox to a file"));
        }
        return Err(Error::WrongPassword);
    }
    let mut keys = Keys { tdes: None, aes: None };
    let mut statement = connection
        .prepare("SELECT a11, a102 FROM nssPrivate")
        .map_err(|_| corrupt("Firefox profile"))?;
    let rows = statement
        .query_map([], |row| Ok((row.get::<_, Option<Vec<u8>>>(0)?, row.get::<_, Option<Vec<u8>>>(1)?)))
        .map_err(|_| corrupt("Firefox profile"))?;
    for row in rows {
        let (value, id) = row.map_err(|_| corrupt("Firefox profile"))?;
        if id.as_deref() != Some(CKA_ID.as_slice()) {
            continue;
        }
        let Some(value) = value else {
            continue;
        };
        let Ok(plain) = decrypt_pbe(&value, &global_salt, master) else {
            continue;
        };
        match plain.len() {
            24 => keys.tdes = Some(plain),
            32 => keys.aes = Some(plain),
            _ => {}
        }
    }
    if keys.tdes.is_none() && keys.aes.is_none() {
        return Err(corrupt("Firefox profile"));
    }
    let mut entries = Vec::with_capacity(logins.len());
    for item in logins {
        let encrypted_username = item.get("encryptedUsername").and_then(Value::as_str);
        let encrypted_password = item.get("encryptedPassword").and_then(Value::as_str);
        let (Some(encrypted_username), Some(encrypted_password)) = (encrypted_username, encrypted_password) else {
            continue;
        };
        let username = decrypt_field(encrypted_username, &keys).ok_or_else(|| corrupt("Firefox profile"))?;
        let secret = decrypt_field(encrypted_password, &keys).ok_or_else(|| corrupt("Firefox profile"))?;
        let mut login = Login::new();
        login.username = username;
        if !secret.is_empty() {
            login.password = Some(Zeroizing::new(secret));
        }
        if let Some(hostname) = item.get("hostname").and_then(Value::as_str) {
            login.push_url(hostname);
        }
        if login.urls.is_empty()
            && let Some(form) = item.get("formSubmitURL").and_then(Value::as_str)
        {
            login.push_url(form);
        }
        if let Some(guid) = item.get("guid").and_then(Value::as_str).map(str::trim).filter(|guid| !guid.is_empty()) {
            login.key = Some(format!("firefox:{guid}"));
        }
        entries.push(login);
    }
    finish(entries, Format::FirefoxCsv)
}

fn decrypt_field(encoded: &str, keys: &Keys) -> Option<String> {
    let data = STANDARD.decode(encoded.trim().as_bytes()).ok()?;
    let (tag, sequence, rest) = der_tlv(&data)?;
    if tag != 0x30 || !rest.is_empty() {
        return None;
    }
    let children = der_children(sequence)?;
    let key_id = children.first()?.1;
    if key_id != CKA_ID.as_slice() {
        return None;
    }
    let &(alg_tag, algorithm) = children.get(1)?;
    if alg_tag != 0x30 {
        return None;
    }
    let alg_children = der_children(algorithm)?;
    let oid = alg_children.first()?.1;
    let iv = alg_children.get(1)?.1;
    let &(cipher_tag, ciphertext) = children.get(2)?;
    if cipher_tag != 0x04 {
        return None;
    }
    let plain = match oid {
        OID_DES_EDE3_CBC => {
            let key = keys.tdes.as_deref()?;
            decrypt_tdes(key, iv, ciphertext)?
        }
        OID_AES256_CBC => {
            let key = keys.aes.as_deref()?;
            decrypt_aes(key, iv, ciphertext)?
        }
        _ => return None,
    };
    String::from_utf8(plain).ok()
}

fn decrypt_tdes(key: &[u8], iv: &[u8], ciphertext: &[u8]) -> Option<Vec<u8>> {
    let key: [u8; 24] = key.get(..24)?.try_into().ok()?;
    let iv: [u8; 8] = iv.try_into().ok()?;
    let mut buffer = ciphertext.to_vec();
    let plain = TdesCbcDecryptor::new(&key.into(), &iv.into())
        .decrypt_padded::<Pkcs7>(&mut buffer)
        .ok()?;
    Some(plain.to_vec())
}

fn decrypt_aes(key: &[u8], iv: &[u8], ciphertext: &[u8]) -> Option<Vec<u8>> {
    let key_bytes = key.get(..32)?;
    let iv: [u8; 16] = iv.try_into().ok()?;
    let key = UnboundCipherKey::new(&cipher::AES_256, key_bytes).ok()?;
    let decrypting = PaddedBlockDecryptingKey::cbc_pkcs7(key).ok()?;
    let mut buffer = ciphertext.to_vec();
    let plain = decrypting
        .decrypt(
            &mut buffer,
            DecryptionContext::Iv128(FixedLength::<IV_LEN_128_BIT>::from(iv)),
        )
        .ok()?;
    Some(plain.to_vec())
}

fn decrypt_pbe(input: &[u8], global_salt: &[u8], password: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
    let (tag, sequence, rest) = der_tlv(input).ok_or_else(|| corrupt("Firefox profile"))?;
    if tag != 0x30 || !rest.is_empty() {
        return Err(corrupt("Firefox profile"));
    }
    let outer = der_children(sequence).ok_or_else(|| corrupt("Firefox profile"))?;
    if outer.len() != 2 {
        return Err(corrupt("Firefox profile"));
    }
    let (alg_tag, algorithm) = outer[0];
    if alg_tag != 0x30 {
        return Err(corrupt("Firefox profile"));
    }
    let alg = der_children(algorithm).ok_or_else(|| corrupt("Firefox profile"))?;
    if alg.len() != 2 || alg[0].1 != OID_PBES2 {
        return Err(corrupt("Firefox profile"));
    }
    let (params_tag, params) = alg[1];
    if params_tag != 0x30 {
        return Err(corrupt("Firefox profile"));
    }
    let params = der_children(params).ok_or_else(|| corrupt("Firefox profile"))?;
    if params.len() != 2 {
        return Err(corrupt("Firefox profile"));
    }
    let (kdf_tag, kdf) = params[0];
    if kdf_tag != 0x30 {
        return Err(corrupt("Firefox profile"));
    }
    let kdf = der_children(kdf).ok_or_else(|| corrupt("Firefox profile"))?;
    if kdf.len() != 2 || kdf[0].1 != OID_PBKDF2 {
        return Err(corrupt("Firefox profile"));
    }
    let (kdf_params_tag, kdf_params) = kdf[1];
    if kdf_params_tag != 0x30 {
        return Err(corrupt("Firefox profile"));
    }
    let kdf_params = der_children(kdf_params).ok_or_else(|| corrupt("Firefox profile"))?;
    if kdf_params.len() < 3 || kdf_params[0].0 != 0x04 {
        return Err(corrupt("Firefox profile"));
    }
    let salt = kdf_params[0].1;
    let iterations = der_integer(kdf_params[1].1).ok_or_else(|| corrupt("Firefox profile"))?;
    let key_length = der_integer(kdf_params[2].1).ok_or_else(|| corrupt("Firefox profile"))?;
    if key_length != 32 || iterations == 0 || iterations > MAX_ITERATIONS {
        return Err(corrupt("Firefox profile"));
    }
    let (enc_tag, encryption) = params[1];
    if enc_tag != 0x30 {
        return Err(corrupt("Firefox profile"));
    }
    let encryption = der_children(encryption).ok_or_else(|| corrupt("Firefox profile"))?;
    if encryption.len() != 2 || encryption[0].1 != OID_AES256_CBC || encryption[1].0 != 0x04 {
        return Err(corrupt("Firefox profile"));
    }
    let iv_value = encryption[1].1;
    if iv_value.len() != 14 {
        return Err(corrupt("Firefox profile"));
    }
    let mut iv = Vec::with_capacity(16);
    iv.extend_from_slice(&[0x04, 0x0e]);
    iv.extend_from_slice(iv_value);
    let (cipher_tag, ciphertext) = outer[1];
    if cipher_tag != 0x04 {
        return Err(corrupt("Firefox profile"));
    }
    let mut material = Zeroizing::new(Vec::with_capacity(global_salt.len() + password.len()));
    material.extend_from_slice(global_salt);
    material.extend_from_slice(password);
    let seed = if global_salt.len() == 48 {
        Zeroizing::new(digest::digest(&digest::SHA384, material.as_slice()).as_ref().to_vec())
    } else {
        Zeroizing::new(digest::digest(&digest::SHA1_FOR_LEGACY_USE_ONLY, material.as_slice()).as_ref().to_vec())
    };
    let rounds = NonZeroU32::new(iterations as u32).ok_or_else(|| corrupt("Firefox profile"))?;
    let mut key = Zeroizing::new([0u8; 32]);
    pbkdf2::derive(pbkdf2::PBKDF2_HMAC_SHA256, rounds, salt, seed.as_slice(), key.as_mut());
    decrypt_aes(key.as_ref(), &iv, ciphertext).ok_or_else(|| corrupt("Firefox profile")).map(Zeroizing::new)
}

fn der_tlv(data: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    let tag = *data.first()?;
    let first = *data.get(1)?;
    let (length, header) = if first & 0x80 == 0 {
        (first as usize, 2)
    } else {
        let bytes = (first & 0x7f) as usize;
        if bytes == 0 || bytes > 4 {
            return None;
        }
        let mut length = 0usize;
        for index in 0..bytes {
            length = (length << 8) | *data.get(2 + index)? as usize;
        }
        (length, 2 + bytes)
    };
    let end = header.checked_add(length)?;
    if data.len() < end {
        return None;
    }
    Some((tag, &data[header..end], &data[end..]))
}

fn der_children(data: &[u8]) -> Option<Vec<(u8, &[u8])>> {
    let mut children = Vec::new();
    let mut rest = data;
    while !rest.is_empty() {
        let (tag, value, next) = der_tlv(rest)?;
        children.push((tag, value));
        rest = next;
    }
    Some(children)
}

fn der_integer(value: &[u8]) -> Option<usize> {
    if value.is_empty() || value.len() > 4 {
        return None;
    }
    let mut number = 0usize;
    for byte in value {
        number = (number << 8) | *byte as usize;
    }
    Some(number)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn leftovers() -> Vec<PathBuf> {
        let mut names: Vec<PathBuf> = std::fs::read_dir(std::env::temp_dir())
            .unwrap()
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| path.file_name().and_then(|name| name.to_str()).is_some_and(|name| name.starts_with("tessera-firefox-")))
            .collect();
        names.sort();
        names
    }

    #[test]
    fn the_key_database_lives_in_a_private_temp_folder_that_is_always_removed() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/firefox-profile");
        let logins = std::fs::read(root.join("logins.json")).unwrap();
        let database = std::fs::read(root.join("key4.db")).unwrap();
        let before = leftovers();
        let parsed = profile_bytes(&logins, &database, None).unwrap();
        assert!(!parsed.drafts.is_empty());
        assert_eq!(leftovers(), before, "the private folder is removed after a good read");
        assert!(profile_bytes(&logins, &database, Some(b"wrong password")).is_err());
        assert_eq!(leftovers(), before, "the private folder is removed after a failed read");
    }
}
