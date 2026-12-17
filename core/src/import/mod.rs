mod bitwarden;
mod keepassxc;
mod onepassword;
mod tessera;

use crate::backup;
use crate::clock::Stamp;
use crate::error::{Error, Result, invalid};
use crate::id::Id;
use crate::item::{Field, Item, Kind, field};
use crate::protocol::MAX_ATTACHMENT;
use crate::vault::Change;

pub const MAX_FILE: usize = 24 * 1024 * 1024;
pub const MAX_ENTRIES: usize = 10_000;

const KDBX_MAGIC: [u8; 8] = [0x03, 0xd9, 0xa2, 0x9a, 0x67, 0xfb, 0x4b, 0xb5];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Tessera,
    KeePassXc,
    OnePassword,
    Bitwarden,
}

impl Source {
    pub fn name(self) -> &'static str {
        match self {
            Self::Tessera => "Tessera",
            Self::KeePassXc => "KeePassXC",
            Self::OnePassword => "1Password",
            Self::Bitwarden => "Bitwarden",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Tessera => "tessera",
            Self::KeePassXc => "keepassxc",
            Self::OnePassword => "1password",
            Self::Bitwarden => "bitwarden",
        }
    }
}

/// How a client gets the file for a source. File sources are picked by the user;
/// a future found-on-device source (for example a Firefox profile on a computer)
/// is located by the client and offered next to the file sources.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceOrigin {
    File,
    FoundOnDevice,
}

pub struct SourceInfo {
    pub source: Source,
    pub title_key: &'static str,
    pub help_key: &'static str,
    pub formats: &'static [Format],
    pub origin: SourceOrigin,
}

/// The source list shared by every client. The keys are localisation keys:
/// `title_key` names the source and `help_key` tells the user how to make the file.
pub const SOURCES: &[SourceInfo] = &[
    SourceInfo {
        source: Source::Tessera,
        title_key: "import_source_tessera",
        help_key: "import_source_tessera_subtitle",
        formats: &[Format::TesseraBackup],
        origin: SourceOrigin::File,
    },
    SourceInfo {
        source: Source::KeePassXc,
        title_key: "import_source_keepassxc",
        help_key: "import_source_keepassxc_subtitle",
        formats: &[Format::Kdbx, Format::KeePassXml, Format::KeePassCsv, Format::KeePassHtml, Format::Passkey],
        origin: SourceOrigin::File,
    },
    SourceInfo {
        source: Source::OnePassword,
        title_key: "import_source_onepassword",
        help_key: "import_source_onepassword_subtitle",
        formats: &[Format::OnePassword1pux, Format::OnePasswordCsv, Format::OnePassword1pif],
        origin: SourceOrigin::File,
    },
    SourceInfo {
        source: Source::Bitwarden,
        title_key: "import_source_bitwarden",
        help_key: "import_source_bitwarden_subtitle",
        formats: &[Format::BitwardenJson, Format::BitwardenCsv, Format::BitwardenEncryptedJson, Format::BitwardenRestrictedJson],
        origin: SourceOrigin::File,
    },
];

pub fn known_sources() -> &'static [SourceInfo] {
    SOURCES
}

pub fn source_accepts(source: Source, format: Format) -> bool {
    SOURCES.iter().any(|info| info.source == source && info.formats.contains(&format))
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
    BitwardenJson,
    BitwardenCsv,
    BitwardenEncryptedJson,
    BitwardenRestrictedJson,
}

impl Format {
    pub fn source(self) -> Source {
        match self {
            Format::TesseraBackup => Source::Tessera,
            Format::OnePassword1pux | Format::OnePasswordCsv | Format::OnePassword1pif => Source::OnePassword,
            Format::BitwardenJson
            | Format::BitwardenCsv
            | Format::BitwardenEncryptedJson
            | Format::BitwardenRestrictedJson => Source::Bitwarden,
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
            Self::BitwardenJson => "bitwarden json",
            Self::BitwardenCsv => "bitwarden csv",
            Self::BitwardenEncryptedJson => "bitwarden encrypted json",
            Self::BitwardenRestrictedJson => "bitwarden account-restricted json",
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
    TooLarge,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Warning {
    Expired(String),
    Totp(String),
    Lost { title: String, what: Lost },
    TooLarge(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lost {
    Tags,
    History,
    Attachments,
    Icons,
    Favorites,
    Passkeys,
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
    if let Some(format) = bitwarden::json_format(bytes) {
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
        if bitwarden::looks_like_csv(first) {
            return Some(Format::BitwardenCsv);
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
    matches!(format, Format::TesseraBackup | Format::Kdbx | Format::BitwardenEncryptedJson)
}

pub fn read(format: Format, bytes: &[u8], secret: Option<&Unlock>) -> Result<Parsed> {
    if bytes.len() > MAX_FILE {
        return Err(invalid(format!("the file is larger than {MAX_FILE} bytes")));
    }
    let mut parsed = match format {
        Format::TesseraBackup => tessera::read(bytes, secret)?,
        Format::Kdbx => keepassxc::kdbx(bytes, secret)?,
        Format::KeePassXml => keepassxc::xml(bytes)?,
        Format::KeePassCsv => keepassxc::csv(bytes)?,
        Format::KeePassHtml => keepassxc::html(bytes)?,
        Format::Passkey => keepassxc::passkey(bytes)?,
        Format::OnePassword1pux => onepassword::pux(bytes)?,
        Format::OnePasswordCsv => onepassword::csv(bytes)?,
        Format::OnePassword1pif => onepassword::pif(bytes)?,
        Format::BitwardenJson => bitwarden::json(bytes)?,
        Format::BitwardenCsv => bitwarden::csv(bytes)?,
        Format::BitwardenEncryptedJson => bitwarden::encrypted_json(bytes, secret)?,
        Format::BitwardenRestrictedJson => bitwarden::restricted_json()?,
    };
    mark_oversize(&mut parsed);
    Ok(parsed)
}

fn backup_attachments_fit(item: &Item, backup: &backup::Backup) -> bool {
    item.live_attachments().all(|(id, attachment)| {
        attachment.size <= MAX_ATTACHMENT as u64 && backup.file(*id).is_none_or(|data| data.len() <= MAX_ATTACHMENT)
    })
}

fn draft_fits(draft: &Draft) -> bool {
    let Ok(changes) = crate::vault::normalize(&draft.changes) else {
        return true;
    };
    let stamp = Stamp { millis: 0, counter: 0, device: Id::default() };
    let mut item = Item::new(Id::default(), draft.kind, stamp);
    for change in &changes {
        if let Some(value) = &change.value {
            item.fields.insert(change.name.clone(), Field { value: Some(value.clone()), protected: change.protected, stamp });
        }
    }
    crate::format::check_item(&item).is_ok()
        && serde_json::to_vec(&item).is_ok_and(|plain| plain.len() + 1024 <= crate::protocol::MAX_ENTRY)
}

fn mark_oversize(parsed: &mut Parsed) {
    let Parsed { drafts, warnings, backup, .. } = parsed;
    let mut added = Vec::new();
    for draft in drafts {
        let original = backup.as_ref().and_then(|backup| {
            draft.key.parse::<Id>().ok().and_then(|id| backup.items.iter().find(|item| item.id == id))
        });
        let fits = match (original, backup.as_ref()) {
            (Some(item), Some(backup)) => {
                crate::format::check_item(item).is_ok()
                    && backup_attachments_fit(item, backup)
                    && serde_json::to_vec(item).is_ok_and(|plain| plain.len() + 1024 <= crate::protocol::MAX_ENTRY)
            }
            _ => draft_fits(draft),
        };
        if !fits {
            let title = draft
                .changes
                .iter()
                .find(|change| change.name == field::TITLE)
                .and_then(|change| change.value.clone())
                .unwrap_or_default();
            let warning = Warning::TooLarge(title);
            draft.warnings.push(warning.clone());
            added.push(warning);
        }
    }
    warnings.extend(added);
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