mod keepassxc;
mod onepassword;
mod tessera;

use crate::backup;
use crate::error::{Error, Result, invalid};
use crate::item::Kind;
use crate::vault::Change;

pub const MAX_FILE: usize = 24 * 1024 * 1024;
pub const MAX_ENTRIES: usize = 10_000;

const KDBX_MAGIC: [u8; 8] = [0x03, 0xd9, 0xa2, 0x9a, 0x67, 0xfb, 0x4b, 0xb5];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Tessera,
    KeePassXc,
    OnePassword,
}

impl Source {
    pub fn name(self) -> &'static str {
        match self {
            Self::Tessera => "Tessera",
            Self::KeePassXc => "KeePassXC",
            Self::OnePassword => "1Password",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    TesseraBackup,
    Kdbx,
    KeePassXml,
    KeePassCsv,
    KeePassHtml,
    Passkey,
    OnePassword1pux,
    OnePasswordCsv,
    OnePassword1pif,
}

impl Format {
    pub fn source(self) -> Source {
        match self {
            Format::TesseraBackup => Source::Tessera,
            Format::OnePassword1pux | Format::OnePasswordCsv | Format::OnePassword1pif => Source::OnePassword,
            _ => Source::KeePassXc,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::TesseraBackup => "tessera backup",
            Self::Kdbx => "kdbx",
            Self::KeePassXml => "keepass xml",
            Self::KeePassCsv => "keepass csv",
            Self::KeePassHtml => "keepass html",
            Self::Passkey => "passkey",
            Self::OnePassword1pux => "1password 1pux",
            Self::OnePasswordCsv => "1password csv",
            Self::OnePassword1pif => "1password 1pif",
        }
    }
}

pub struct Unlock<'a> {
    pub password: Option<&'a [u8]>,
    pub key_file: Option<&'a [u8]>,
}

pub struct Parsed {
    pub format: Format,
    pub drafts: Vec<Draft>,
    pub skipped: Vec<Skipped>,
    pub warnings: Vec<Warning>,
    pub backup: Option<backup::Backup>,
}

pub struct Draft {
    pub key: String,
    pub kind: Kind,
    pub group: Option<String>,
    pub changes: Vec<Change>,
    pub recycle: bool,
    pub expired: bool,
    pub warnings: Vec<Warning>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skipped {
    pub title: String,
    pub reason: SkipReason,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkipReason {
    RecycleBin,
    Passkey,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Warning {
    Expired(String),
    Totp(String),
    Lost { title: String, what: Lost },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lost {
    Tags,
    History,
    Attachments,
    Icons,
}

pub fn detect(file_name: &str, bytes: &[u8]) -> Option<Format> {
    if bytes.starts_with(backup::MAGIC) {
        return Some(Format::TesseraBackup);
    }
    if bytes.starts_with(&KDBX_MAGIC) {
        return Some(Format::Kdbx);
    }
    if let Some(format) = onepassword::zip_format(bytes) {
        return Some(format);
    }
    let text = head_text(bytes)?;
    if text.starts_with("<?xml") || text.contains("<KeePassFile") {
        return Some(Format::KeePassXml);
    }
    if text.starts_with("<!doctype html") || text.starts_with("<html") {
        return Some(Format::KeePassHtml);
    }
    if let Some(first) = text.lines().find(|line| !line.trim().is_empty()) {
        let first = first.trim_start_matches('\u{feff}').trim();
        if first.starts_with("\"Group\",\"Title\"") || first.starts_with("Group,Title") {
            return Some(Format::KeePassCsv);
        }
        if onepassword::looks_like_csv(first) {
            return Some(Format::OnePasswordCsv);
        }
        if onepassword::looks_like_pif(text) {
            return Some(Format::OnePassword1pif);
        }
    }
    if text.starts_with('{') && text.contains("\"relyingParty\"") {
        return Some(Format::Passkey);
    }
    match file_name.rsplit_once('.') {
        Some((_, extension)) => match extension.to_ascii_lowercase().as_str() {
            "tessera" => Some(Format::TesseraBackup),
            "kdbx" | "kdb" => Some(Format::Kdbx),
            "xml" => Some(Format::KeePassXml),
            "csv" => Some(Format::KeePassCsv),
            "html" | "htm" => Some(Format::KeePassHtml),
            "passkey" => Some(Format::Passkey),
            "1pux" => Some(Format::OnePassword1pux),
            "1pif" => Some(Format::OnePassword1pif),
            _ => None,
        },
        None => None,
    }
}

pub fn needs_password(format: Format) -> bool {
    matches!(format, Format::TesseraBackup | Format::Kdbx)
}

pub fn read(format: Format, bytes: &[u8], secret: Option<&Unlock>) -> Result<Parsed> {
    if bytes.len() > MAX_FILE {
        return Err(invalid(format!("the file is larger than {MAX_FILE} bytes")));
    }
    match format {
        Format::TesseraBackup => tessera::read(bytes, secret),
        Format::Kdbx => keepassxc::kdbx(bytes, secret),
        Format::KeePassXml => keepassxc::xml(bytes),
        Format::KeePassCsv => keepassxc::csv(bytes),
        Format::KeePassHtml => keepassxc::html(bytes),
        Format::Passkey => keepassxc::passkey(bytes),
        Format::OnePassword1pux => onepassword::pux(bytes),
        Format::OnePasswordCsv => onepassword::csv(bytes),
        Format::OnePassword1pif => onepassword::pif(bytes),
    }
}

pub(crate) fn head_text(bytes: &[u8]) -> Option<&str> {
    let head = bytes.get(..512.min(bytes.len()))?;
    let head = head.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(head);
    match std::str::from_utf8(head) {
        Ok(text) => Some(text),
        Err(error) => std::str::from_utf8(&head[..error.valid_up_to()]).ok(),
    }
}

pub(crate) fn password<'a>(secret: Option<&Unlock<'a>>, what: &str) -> Result<&'a [u8]> {
    secret
        .and_then(|secret| secret.password)
        .filter(|password| !password.is_empty())
        .ok_or_else(|| invalid(format!("this file needs the {what}")))
}

pub(crate) fn entry_limit(count: usize) -> Result<()> {
    if count > MAX_ENTRIES {
        return Err(invalid(format!("the file holds more than {MAX_ENTRIES} entries")));
    }
    Ok(())
}

pub(crate) fn corrupt(what: &str) -> Error {
    invalid(format!("this is not a readable {what}"))
}

pub(crate) fn missing(what: &str) -> Error {
    invalid(format!("this file needs {what}"))
}