mod icons;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde::Deserialize;
use tessera_core::checkout;
use tessera_core::clock::{Stamp, now_millis};
use tessera_core::crypto::KdfParams;
use tessera_core::format::{self, CardNetwork as CoreCardNetwork, Expiry, ExpiryLayout as CoreExpiryLayout};
use tessera_core::generated::Origin;
use tessera_core::generator::{self, Kind as GeneratorKind};
use tessera_core::item::{FieldChange as CoreFieldChange, FieldChangeKind as CoreFieldChangeKind, Value, field};
use tessera_core::inbox::{self, LockedLogin};
use tessera_core::journal;
use tessera_core::lock::{self as core_lock, Choice as CoreLockChoice, Events as CoreLockEvents};
use tessera_core::totp::Totp;
use tessera_core::webauthn;
use tessera_core::import::{self as core_import, Unlock};
use tessera_core::members::{Claim, DeviceKind, Member, device_name, sign_device};
use tessera_core::search::{self, Candidate};
use tessera_core::site;
use tessera_core::sync::{self, Replica};
use tessera_core::{Change, Error, Id, Item, Keys, Kind as CoreKind, Tag as CoreTag, Vault, backup, files};
use tessera_net::invites::INVITE_MILLIS;
use tessera_net::arrival::{self, ArrivalNote, CODE_LIFETIME};
use tessera_net::pairing;
use tessera_net::{
    Arrival, ArrivalOptions, ArrivalStage, Codes, GuestState, Guests, Identity, Invite, Invites, Network, Obstacle, PeerClient, PeerService, Scanned, Trust, reach, serve,
};
use tokio::runtime::Runtime;
use tokio::sync::{broadcast, oneshot};
use zeroize::Zeroizing;

uniffi::setup_scaffolding!();

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum TesseraError {
    #[error("Wrong password")]
    WrongPassword,
    #[error("The vault is locked")]
    Locked,
    #[error("The master password was changed on another device")]
    Rekeyed,
    #[error("Not found")]
    NotFound,
    #[error("This entry already exists")]
    Duplicate { id: String },
    #[error("The entry changed while it was being edited")]
    Conflict,
    #[error("{detail}")]
    Invalid { detail: String },
    #[error("{detail}")]
    Network { detail: String },
    #[error("The vault data is damaged")]
    Corrupt,
    #[error("Too many wrong passwords. Try again in {seconds} s")]
    Throttled { seconds: u32 },
    #[error("{detail}")]
    Internal { detail: String },
    #[error("{detail}")]
    Refused { reason: PasskeyRefusal, detail: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum PasskeyRefusal {
    NotAllowed,
    InvalidState,
    NotSupported,
    Security,
    Data,
}

impl From<webauthn::Reason> for PasskeyRefusal {
    fn from(reason: webauthn::Reason) -> Self {
        match reason {
            webauthn::Reason::NotAllowed => Self::NotAllowed,
            webauthn::Reason::InvalidState => Self::InvalidState,
            webauthn::Reason::NotSupported => Self::NotSupported,
            webauthn::Reason::Security => Self::Security,
            webauthn::Reason::Data => Self::Data,
        }
    }
}

impl From<Error> for TesseraError {
    fn from(error: Error) -> Self {
        match error {
            Error::WrongPassword => Self::WrongPassword,
            Error::Rekeyed => Self::Rekeyed,
            Error::NotFound => Self::NotFound,
            Error::Duplicate { id } => Self::Duplicate { id: id.to_string() },
            Error::Conflict => Self::Conflict,
            Error::Invalid(detail) => Self::Invalid { detail },
            Error::Newer => Self::Invalid { detail: error.to_string() },
            Error::Unknown => Self::Invalid { detail: "the other device does not know this one".into() },
            Error::Network(detail) => Self::Network { detail },
            Error::Corrupt => Self::Corrupt,
            Error::Throttled { seconds } => Self::Throttled { seconds },
            Error::Crypto | Error::Storage(_) => Self::Internal { detail: error.to_string() },
            Error::Refused(refusal) => Self::Refused { reason: refusal.reason.into(), detail: refusal.message },
        }
    }
}

type Outcome<T> = Result<T, TesseraError>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum Kind {
    Login,
    Note,
    Card,
    Ssh,
}

impl Kind {
    fn core(self) -> CoreKind {
        match self {
            Self::Login => CoreKind::Login,
            Self::Note => CoreKind::Note,
            Self::Card => CoreKind::Card,
            Self::Ssh => CoreKind::Ssh,
        }
    }

    fn of(kind: CoreKind) -> Option<Self> {
        match kind {
            CoreKind::Login => Some(Self::Login),
            CoreKind::Note => Some(Self::Note),
            CoreKind::Card => Some(Self::Card),
            CoreKind::Ssh => Some(Self::Ssh),
            CoreKind::Group
            | CoreKind::Usage
            | CoreKind::Generated
            | CoreKind::Activity
            | CoreKind::Inbox
            | CoreKind::InboxKey
            | CoreKind::AppIcon
            | CoreKind::WebsiteIcon => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum Tag {
    Note,
    Card,
    Ssh,
    Wifi,
    App,
    Totp,
    Passkey,
    Files,
}

impl From<CoreTag> for Tag {
    fn from(tag: CoreTag) -> Self {
        match tag {
            CoreTag::Note => Self::Note,
            CoreTag::Card => Self::Card,
            CoreTag::Ssh => Self::Ssh,
            CoreTag::Wifi => Self::Wifi,
            CoreTag::App => Self::App,
            CoreTag::Totp => Self::Totp,
            CoreTag::Passkey => Self::Passkey,
            CoreTag::Files => Self::Files,
        }
    }
}

impl From<Tag> for CoreTag {
    fn from(tag: Tag) -> Self {
        match tag {
            Tag::Note => Self::Note,
            Tag::Card => Self::Card,
            Tag::Ssh => Self::Ssh,
            Tag::Wifi => Self::Wifi,
            Tag::App => Self::App,
            Tag::Totp => Self::Totp,
            Tag::Passkey => Self::Passkey,
            Tag::Files => Self::Files,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum CardNetwork {
    Visa,
    Mastercard,
    Amex,
    Mir,
    UnionPay,
    Jcb,
    Discover,
    Diners,
    Maestro,
}

impl From<CoreCardNetwork> for CardNetwork {
    fn from(network: CoreCardNetwork) -> Self {
        match network {
            CoreCardNetwork::Visa => Self::Visa,
            CoreCardNetwork::Mastercard => Self::Mastercard,
            CoreCardNetwork::Amex => Self::Amex,
            CoreCardNetwork::Mir => Self::Mir,
            CoreCardNetwork::UnionPay => Self::UnionPay,
            CoreCardNetwork::Jcb => Self::Jcb,
            CoreCardNetwork::Discover => Self::Discover,
            CoreCardNetwork::Diners => Self::Diners,
            CoreCardNetwork::Maestro => Self::Maestro,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum FieldProblem {
    CardNumber,
    CardNumberCharacters,
    Expiry,
    WebsiteSpaces,
    WebsiteAddress,
    WebsiteDomain,
}

impl From<format::Problem> for FieldProblem {
    fn from(problem: format::Problem) -> Self {
        match problem {
            format::Problem::CardNumber => Self::CardNumber,
            format::Problem::CardNumberCharacters => Self::CardNumberCharacters,
            format::Problem::Expiry => Self::Expiry,
            format::Problem::WebsiteSpaces => Self::WebsiteSpaces,
            format::Problem::WebsiteAddress => Self::WebsiteAddress,
            format::Problem::WebsiteDomain => Self::WebsiteDomain,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct TagLabel {
    pub tag: Tag,
    pub label: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum Style {
    Strong,
    Letters,
    Symbols,
    Pin,
    Words,
}

impl Style {
    fn kind(self) -> GeneratorKind {
        match self {
            Self::Strong => GeneratorKind::Strong,
            Self::Letters => GeneratorKind::Letters,
            Self::Symbols => GeneratorKind::Symbols,
            Self::Pin => GeneratorKind::Pin,
            Self::Words => GeneratorKind::Words,
        }
    }

    fn of(kind: GeneratorKind) -> Self {
        match kind {
            GeneratorKind::Strong => Self::Strong,
            GeneratorKind::Letters => Self::Letters,
            GeneratorKind::Symbols => Self::Symbols,
            GeneratorKind::Pin => Self::Pin,
            GeneratorKind::Words => Self::Words,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum LockAfter {
    Leave,
    OneMinute,
    ThreeMinutes,
    FiveMinutes,
    FifteenMinutes,
    OneHour,
    ScreenOff,
    Restart,
}

impl LockAfter {
    fn core(self) -> CoreLockChoice {
        match self {
            Self::Leave => CoreLockChoice::Leave,
            Self::OneMinute => CoreLockChoice::OneMinute,
            Self::ThreeMinutes => CoreLockChoice::ThreeMinutes,
            Self::FiveMinutes => CoreLockChoice::FiveMinutes,
            Self::FifteenMinutes => CoreLockChoice::FifteenMinutes,
            Self::OneHour => CoreLockChoice::OneHour,
            Self::ScreenOff => CoreLockChoice::ScreenOff,
            Self::Restart => CoreLockChoice::Restart,
        }
    }

    fn of(choice: CoreLockChoice) -> Self {
        match choice {
            CoreLockChoice::Leave => Self::Leave,
            CoreLockChoice::OneMinute => Self::OneMinute,
            CoreLockChoice::ThreeMinutes => Self::ThreeMinutes,
            CoreLockChoice::FiveMinutes => Self::FiveMinutes,
            CoreLockChoice::FifteenMinutes => Self::FifteenMinutes,
            CoreLockChoice::OneHour => Self::OneHour,
            CoreLockChoice::ScreenOff => Self::ScreenOff,
            CoreLockChoice::Restart => Self::Restart,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, uniffi::Record)]
pub struct LockEvents {
    pub left: bool,
    pub screen_off: bool,
    pub manual: bool,
    pub restart: bool,
    pub opened: bool,
}

impl From<LockEvents> for CoreLockEvents {
    fn from(events: LockEvents) -> Self {
        Self {
            left: events.left,
            screen_off: events.screen_off,
            manual: events.manual,
            restart: events.restart,
            opened: events.opened,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Record)]
pub struct GeneratorLengths {
    pub min: u32,
    pub max: u32,
    pub default: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum ExpiryLayout {
    MonthYear,
    MonthFullYear,
    Month,
    Year,
    FullYear,
}

impl ExpiryLayout {
    fn of(layout: CoreExpiryLayout) -> Self {
        match layout {
            CoreExpiryLayout::MonthYear => Self::MonthYear,
            CoreExpiryLayout::MonthFullYear => Self::MonthFullYear,
            CoreExpiryLayout::Month => Self::Month,
            CoreExpiryLayout::Year => Self::Year,
            CoreExpiryLayout::FullYear => Self::FullYear,
        }
    }

    fn core(self) -> CoreExpiryLayout {
        match self {
            Self::MonthYear => CoreExpiryLayout::MonthYear,
            Self::MonthFullYear => CoreExpiryLayout::MonthFullYear,
            Self::Month => CoreExpiryLayout::Month,
            Self::Year => CoreExpiryLayout::Year,
            Self::FullYear => CoreExpiryLayout::FullYear,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Record)]
pub struct CardExpiry {
    pub month: u32,
    pub year: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct Entry {
    pub id: String,
    pub kind: Kind,
    pub title: String,
    pub username: Option<String>,
    pub urls: Vec<String>,
    pub group_id: Option<String>,
    pub group_name: Option<String>,
    pub has_password: bool,
    pub has_totp: bool,
    pub totp_period: Option<u64>,
    pub attachments: u32,
    pub modified: u64,
    pub trashed: Option<u64>,
    pub used: Option<u64>,
    pub tags: Vec<Tag>,
    #[uniffi(default)]
    pub passkey: Option<EntryPasskey>,
    #[uniffi(default)]
    pub passkeys: Vec<EntryPasskey>,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct EntryPasskey {
    pub rp: String,
    pub credential_id: String,
    pub user_name: String,
    #[uniffi(default = true)]
    pub discoverable: bool,
    #[uniffi(default = 0)]
    pub added: u64,
    #[uniffi(default = false)]
    pub updated: bool,
    #[uniffi(default)]
    pub label: String,
    #[uniffi(default)]
    pub used: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct PasskeyCaller {
    pub origin: String,
    pub package_name: Option<String>,
    pub client_data_hash: Option<Vec<u8>>,
}

impl PasskeyCaller {
    fn core(&self) -> webauthn::Caller {
        webauthn::Caller { origin: self.origin.clone(), package: self.package_name.clone(), client_data_hash: self.client_data_hash.clone(), top_origin: None, related: None }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum PasskeySaved {
    Created,
    Added,
    Replaced,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct CreatedPasskey {
    pub json: String,
    pub id: String,
    pub title: String,
    pub saved: PasskeySaved,
}

impl From<webauthn::CreatedPasskey> for CreatedPasskey {
    fn from(created: webauthn::CreatedPasskey) -> Self {
        let saved = match created.saved {
            webauthn::PasskeySaved::Created => PasskeySaved::Created,
            webauthn::PasskeySaved::Added => PasskeySaved::Added,
            webauthn::PasskeySaved::Replaced => PasskeySaved::Replaced,
        };
        Self { json: created.json, id: created.id.to_string(), title: created.title, saved }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct Field {
    pub name: String,
    pub value: String,
    pub protected: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct FieldValue {
    pub name: String,
    pub value: Option<String>,
    pub protected: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct AttachmentInfo {
    pub id: String,
    pub name: String,
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct OptionValue {
    pub name: String,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct ItemDetails {
    pub entry: Entry,
    pub fields: Vec<Field>,
    pub attachments: Vec<AttachmentInfo>,
    pub history: u32,
    pub revision: String,
    #[uniffi(default)]
    pub options: Vec<OptionValue>,
    #[uniffi(default)]
    pub markdown: bool,
    #[uniffi(default)]
    pub changes: Option<Vec<FieldChange>>,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct AppInfo {
    pub package: String,
    pub name: String,
    pub icon: Option<Vec<u8>>,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct WebsiteIconInfo {
    pub host: String,
    pub icon: Vec<u8>,
    pub quality: String,
    pub score: u32,
    pub good: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct Version {
    pub millis: u64,
    pub counter: u32,
    pub device: String,
    pub fields: Vec<Field>,
    #[uniffi(default)]
    pub changes: Option<Vec<FieldChange>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum FieldChangeKind {
    Added,
    Changed,
    Removed,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct FieldChange {
    pub name: String,
    pub kind: FieldChangeKind,
}

fn field_changes(changes: Option<Vec<CoreFieldChange>>) -> Option<Vec<FieldChange>> {
    changes.map(|list| {
        list.into_iter()
            .map(|change| FieldChange {
                name: change.name,
                kind: match change.kind {
                    CoreFieldChangeKind::Added => FieldChangeKind::Added,
                    CoreFieldChangeKind::Changed => FieldChangeKind::Changed,
                    CoreFieldChangeKind::Removed => FieldChangeKind::Removed,
                },
            })
            .collect()
    })
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct GroupInfo {
    pub id: String,
    pub name: String,
    pub count: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct Code {
    pub code: String,
    pub remaining: u64,
    pub period: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct TotpDestination {
    pub existing_id: Option<String>,
    pub title: String,
    pub username: Option<String>,
    pub replace: bool,
    pub old_account: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct TotpReplacement {
    pub old_account: String,
    pub new_account: String,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct EntryRef {
    pub id: String,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct WeakPassword {
    pub id: String,
    pub title: String,
    pub score: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, uniffi::Record)]
pub struct PasswordHealth {
    pub reused: Vec<Vec<EntryRef>>,
    pub weak: Vec<WeakPassword>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, uniffi::Record)]
pub struct ImportResult {
    pub added: u32,
    pub merged: u32,
    pub skipped: u32,
}

impl From<backup::Imported> for ImportResult {
    fn from(imported: backup::Imported) -> Self {
        Self { added: imported.added as u32, merged: imported.merged as u32, skipped: imported.skipped as u32 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum ImportFormat {
    TesseraBackup,
    Kdbx,
    KeepassXml,
    KeepassCsv,
    KeepassHtml,
    Passkey,
    OnePux,
    OnePasswordCsv,
    OnePif,
    BitwardenJson,
    BitwardenCsv,
    BitwardenEncryptedJson,
    BitwardenRestrictedJson,
    ChromeCsv,
    FirefoxCsv,
    AppleCsv,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum ImportSourceOrigin {
    File,
    FoundOnDevice,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct ImportSourceInfo {
    pub id: String,
    pub logo: String,
    pub title_key: String,
    pub help_key: String,
    pub formats: Vec<ImportFormat>,
    pub origin: ImportSourceOrigin,
    pub installed: bool,
}

fn source_entry(entry: &core_import::SourceEntry) -> ImportSourceInfo {
    ImportSourceInfo {
        id: entry.id.to_owned(),
        logo: entry.logo.to_owned(),
        title_key: entry.title_key.to_owned(),
        help_key: entry.help_key.to_owned(),
        formats: entry.formats.iter().copied().map(ImportFormat::of).collect(),
        origin: match entry.origin {
            core_import::SourceOrigin::File => ImportSourceOrigin::File,
            core_import::SourceOrigin::FoundOnDevice => ImportSourceOrigin::FoundOnDevice,
        },
        installed: entry.installed,
    }
}

impl ImportFormat {
    fn of(format: core_import::Format) -> Self {
        match format {
            core_import::Format::TesseraBackup => Self::TesseraBackup,
            core_import::Format::Kdbx => Self::Kdbx,
            core_import::Format::KeePassXml => Self::KeepassXml,
            core_import::Format::KeePassCsv => Self::KeepassCsv,
            core_import::Format::KeePassHtml => Self::KeepassHtml,
            core_import::Format::Passkey => Self::Passkey,
            core_import::Format::OnePassword1pux => Self::OnePux,
            core_import::Format::OnePasswordCsv => Self::OnePasswordCsv,
            core_import::Format::OnePassword1pif => Self::OnePif,
            core_import::Format::BitwardenJson => Self::BitwardenJson,
            core_import::Format::BitwardenCsv => Self::BitwardenCsv,
            core_import::Format::BitwardenEncryptedJson => Self::BitwardenEncryptedJson,
            core_import::Format::BitwardenRestrictedJson => Self::BitwardenRestrictedJson,
            core_import::Format::ChromeCsv => Self::ChromeCsv,
            core_import::Format::FirefoxCsv => Self::FirefoxCsv,
            core_import::Format::AppleCsv => Self::AppleCsv,
        }
    }

    fn core(self) -> core_import::Format {
        match self {
            Self::TesseraBackup => core_import::Format::TesseraBackup,
            Self::Kdbx => core_import::Format::Kdbx,
            Self::KeepassXml => core_import::Format::KeePassXml,
            Self::KeepassCsv => core_import::Format::KeePassCsv,
            Self::KeepassHtml => core_import::Format::KeePassHtml,
            Self::Passkey => core_import::Format::Passkey,
            Self::OnePux => core_import::Format::OnePassword1pux,
            Self::OnePasswordCsv => core_import::Format::OnePasswordCsv,
            Self::OnePif => core_import::Format::OnePassword1pif,
            Self::BitwardenJson => core_import::Format::BitwardenJson,
            Self::BitwardenCsv => core_import::Format::BitwardenCsv,
            Self::BitwardenEncryptedJson => core_import::Format::BitwardenEncryptedJson,
            Self::BitwardenRestrictedJson => core_import::Format::BitwardenRestrictedJson,
            Self::ChromeCsv => core_import::Format::ChromeCsv,
            Self::FirefoxCsv => core_import::Format::FirefoxCsv,
            Self::AppleCsv => core_import::Format::AppleCsv,
        }
    }

    fn source(self) -> &'static str {
        match self {
            Self::TesseraBackup => "tessera",
            Self::OnePux | Self::OnePasswordCsv | Self::OnePif => "1password",
            Self::BitwardenJson | Self::BitwardenCsv | Self::BitwardenEncryptedJson | Self::BitwardenRestrictedJson => "bitwarden",
            Self::ChromeCsv => "chrome",
            Self::FirefoxCsv => "firefox",
            Self::AppleCsv => "apple",
            _ => "keepassxc",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum Placement {
    KeepFolders,
    Group,
    General,
}

impl Placement {
    fn core(self, group: Option<String>) -> tessera_core::Placement {
        match self {
            Self::KeepFolders => tessera_core::Placement::KeepFolders,
            Self::Group => tessera_core::Placement::Group(group.unwrap_or_else(|| "KeePassXC".to_owned())),
            Self::General => tessera_core::Placement::General,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct SkippedInfo {
    pub title: String,
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct ImportWarning {
    pub kind: String,
    pub title: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, uniffi::Enum)]
pub enum ConflictChoice {
    #[default]
    KeepBoth,
    Replace,
    Skip,
}

impl ConflictChoice {
    fn core(self) -> tessera_core::ConflictChoice {
        match self {
            Self::KeepBoth => tessera_core::ConflictChoice::KeepBoth,
            Self::Replace => tessera_core::ConflictChoice::Replace,
            Self::Skip => tessera_core::ConflictChoice::Skip,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, uniffi::Record)]
pub struct ImportChoices {
    pub keys: Option<Vec<String>>,
    pub conflicts: HashMap<String, ConflictChoice>,
    pub default_conflict: ConflictChoice,
}

impl ImportChoices {
    fn core(&self) -> tessera_core::ImportChoices {
        tessera_core::ImportChoices {
            keys: self.keys.clone(),
            conflicts: self.conflicts.iter().map(|(key, choice)| (key.clone(), choice.core())).collect(),
            default_conflict: self.default_conflict.core(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum ImportRowStatus {
    New,
    Copy,
    Conflict,
    Update,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MoveInput {
    pub id: String,
    pub group: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct ImportField {
    pub name: String,
    pub value: String,
    pub protected: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct ImportVersion {
    pub at: u64,
    pub fields: Vec<ImportField>,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct ImportExisting {
    pub id: String,
    pub title: String,
    pub group: String,
    pub fields: Vec<ImportField>,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct ImportRowDetails {
    pub key: String,
    pub kind: Kind,
    pub title: String,
    pub username: String,
    pub group: Option<String>,
    pub status: ImportRowStatus,
    pub fields: Vec<ImportField>,
    pub history: Vec<ImportVersion>,
    pub existing: Option<ImportExisting>,
}

fn import_field(field: &tessera_core::RowField) -> ImportField {
    ImportField { name: field.name.clone(), value: field.value.clone(), protected: field.protected }
}

fn import_row_details(details: tessera_core::RowDetails) -> ImportRowDetails {
    let status = match &details.status {
        tessera_core::RowStatus::New => ImportRowStatus::New,
        tessera_core::RowStatus::Copy => ImportRowStatus::Copy,
        tessera_core::RowStatus::Conflict { .. } => ImportRowStatus::Conflict,
        tessera_core::RowStatus::Update { .. } => ImportRowStatus::Update,
    };
    ImportRowDetails {
        key: details.key,
        kind: Kind::of(details.kind).unwrap_or(Kind::Login),
        title: details.title,
        username: details.username,
        group: details.group,
        status,
        fields: details.fields.iter().map(import_field).collect(),
        history: details
            .history
            .iter()
            .map(|version| ImportVersion { at: version.at, fields: version.fields.iter().map(import_field).collect() })
            .collect(),
        existing: details.existing.map(|existing| ImportExisting {
            id: existing.id.to_string(),
            title: existing.title,
            group: existing.group,
            fields: existing.fields.iter().map(import_field).collect(),
        }),
    }
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct ImportRow {
    pub key: String,
    pub kind: Kind,
    pub title: String,
    pub username: String,
    pub host: String,
    pub group: Option<String>,
    pub in_recycle_bin: bool,
    pub expired: bool,
    pub warnings: Vec<ImportWarning>,
    pub status: ImportRowStatus,
    pub existing_id: Option<String>,
    pub existing_title: Option<String>,
    pub existing_group: Option<String>,
    pub changed_fields: Vec<String>,
    pub checked_by_default: bool,
}

fn import_row(row: &tessera_core::PreviewRow) -> ImportRow {
    let (status, existing_id, existing_title, existing_group, changed_fields) = match &row.status {
        tessera_core::RowStatus::New => (ImportRowStatus::New, None, None, None, Vec::new()),
        tessera_core::RowStatus::Copy => (ImportRowStatus::Copy, None, None, None, Vec::new()),
        tessera_core::RowStatus::Conflict { existing_id, existing_title, existing_group, changed_fields } => (
            ImportRowStatus::Conflict,
            Some(existing_id.to_string()),
            Some(existing_title.clone()),
            Some(existing_group.clone()),
            changed_fields.clone(),
        ),
        tessera_core::RowStatus::Update { existing_id, existing_title, existing_group, changed_fields } => (
            ImportRowStatus::Update,
            Some(existing_id.to_string()),
            Some(existing_title.clone()),
            Some(existing_group.clone()),
            changed_fields.clone(),
        ),
    };
    ImportRow {
        key: row.key.clone(),
        kind: Kind::of(row.kind).unwrap_or(Kind::Login),
        title: row.title.clone(),
        username: row.username.clone(),
        host: row.host.clone(),
        group: row.group.clone(),
        in_recycle_bin: row.in_recycle_bin,
        expired: row.expired,
        warnings: row.warnings.iter().map(warning_info).collect(),
        status,
        existing_id,
        existing_title,
        existing_group,
        changed_fields,
        checked_by_default: row.checked_by_default,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct ImportPreview {
    pub format: ImportFormat,
    pub source: String,
    pub needs_password: bool,
    pub logins: u32,
    pub notes: u32,
    pub cards: u32,
    pub ssh: u32,
    pub passkeys: u32,
    pub total: u32,
    pub skipped: Vec<SkippedInfo>,
    pub warnings: Vec<ImportWarning>,
    pub rows: Vec<ImportRow>,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct FileImportResult {
    pub activity: String,
    pub added: u32,
    pub replaced: u32,
    pub copied: u32,
    pub updated: u32,
    pub skipped_user: u32,
    pub skipped_copies: u32,
    pub skipped_recycle: u32,
    pub duplicates: u32,
    pub renamed: u32,
    pub groups: u32,
    pub weak: u32,
    pub reused: u32,
    pub skipped: Vec<SkippedInfo>,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct UndoPreview {
    pub entries: u32,
    pub edited: u32,
    pub restored: u32,
    pub groups: Vec<String>,
    pub undone: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct ActivityInfo {
    pub id: String,
    pub action: String,
    pub time: u64,
    pub device: String,
    pub format: String,
    pub outcome: String,
    pub placement: String,
    pub merged: u32,
    pub entries: Vec<String>,
    pub groups: Vec<String>,
    pub edited: Option<u32>,
    pub undone: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct ExportedFile {
    pub activity: String,
    pub data: Vec<u8>,
}

fn skipped_info(skipped: &core_import::Skipped) -> SkippedInfo {
    let reason = match skipped.reason {
        core_import::SkipReason::RecycleBin => "recycle-bin",
        core_import::SkipReason::Passkey => "passkey",
        core_import::SkipReason::TooLarge => "too-large",
        core_import::SkipReason::Ssh => "ssh",
    };
    SkippedInfo { title: skipped.title.clone(), reason: reason.to_owned() }
}

fn warning_info(warning: &core_import::Warning) -> ImportWarning {
    let kind = match warning {
        core_import::Warning::Expired(_) => "expired",
        core_import::Warning::Totp(_) => "totp",
        core_import::Warning::TooLarge(_) => "too-large",
        core_import::Warning::Lost { what, .. } => match what {
            core_import::Lost::Tags => "lost-tags",
            core_import::Lost::History => "lost-history",
            core_import::Lost::Attachments => "lost-attachments",
            core_import::Lost::Icons => "lost-icons",
            core_import::Lost::Favorites => "lost-favorites",
            core_import::Lost::Passkeys => "lost-passkeys",
        },
    };
    let title = match warning {
        core_import::Warning::Expired(title) | core_import::Warning::Totp(title) | core_import::Warning::Lost { title, .. } | core_import::Warning::TooLarge(title) => title.clone(),
    };
    ImportWarning { kind: kind.to_owned(), title }
}

fn read_import(format: ImportFormat, data: &[u8], password: Option<&Zeroizing<String>>, key_file: Option<&[u8]>) -> Outcome<core_import::Parsed> {
    let unlock = Unlock { password: password.map(|password| password.as_bytes()), key_file };
    Ok(core_import::read(format.core(), data, Some(&unlock))?)
}

fn save_result(outcome: &tessera_core::save::SaveOutcome) -> SaveResult {
    match outcome {
        tessera_core::save::SaveOutcome::Created { .. } => SaveResult::Created,
        tessera_core::save::SaveOutcome::UpdatedPassword { .. } => SaveResult::UpdatedPassword,
        tessera_core::save::SaveOutcome::AddedLogin { .. } => SaveResult::AddedLogin,
        tessera_core::save::SaveOutcome::AlreadyHasPassword { .. } => SaveResult::AlreadyHasPassword,
    }
}

fn inbox_results(results: Vec<inbox::AppliedRecord>) -> Vec<InboxResult> {
    results
        .into_iter()
        .map(|result| InboxResult {
            record: result.record.to_string(),
            item: result.item.map(|item| item.to_string()),
            applied: result.applied,
            reason: result.reason,
            title: result.title,
            username: result.username,
            result: result.result.as_ref().map(save_result),
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn save_request(
    domain: Option<String>,
    package_name: Option<String>,
    via_app: bool,
    title: String,
    username: Option<String>,
    password: String,
    current: Option<String>,
    signup: bool,
    changing: bool,
    picked: Option<String>,
    as_new: bool,
    group: Option<String>,
    update: Option<String>,
    verified: Vec<VerifiedHosts>,
) -> Outcome<tessera_core::save::SaveRequest> {
    Ok(tessera_core::save::SaveRequest {
        target: tessera_core::save::Target { domain, package: package_name, via_app, verified: verified_apps(verified), origin: None },
        title,
        username,
        password: Zeroizing::new(password),
        current: current.map(Zeroizing::new),
        signup,
        changing,
        picked: picked.as_deref().map(id).transpose()?,
        as_new,
        group: group.as_deref().map(id).transpose()?,
        update: update.as_deref().map(id).transpose()?,
        id: None,
    })
}

fn device_label(identity: &Identity, vault: &mut Vault) -> String {
    let me = identity.fingerprint();
    vault
        .members()
        .ok()
        .and_then(|members| members.get(&me).map(|member| member.name.clone()))
        .unwrap_or_else(|| "Device".to_owned())
}

#[derive(Clone, Debug, Default, PartialEq, Eq, uniffi::Record)]
pub struct SyncResult {
    pub received: u32,
    pub sent: u32,
    pub files: u32,
    pub peers: u32,
    pub reached: Vec<String>,
    pub failures: Vec<String>,
    pub offline: Vec<String>,
    pub waiting: Vec<String>,
    pub inbox: Vec<InboxResult>,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct GeneratedInfo {
    pub id: String,
    pub password: String,
    pub place: Option<String>,
    pub domain: Option<String>,
    pub package_name: Option<String>,
    pub username: Option<String>,
    pub created: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum SaveResult {
    Created,
    UpdatedPassword,
    AddedLogin,
    AlreadyHasPassword,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct SavedLogin {
    pub id: String,
    pub title: String,
    pub result: SaveResult,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct SaveMatch {
    pub existing_id: Option<String>,
    pub existing_title: Option<String>,
    pub reason: String,
    pub related: u32,
    pub choice: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct InboxResult {
    pub record: String,
    pub item: Option<String>,
    pub applied: bool,
    pub reason: String,
    pub title: Option<String>,
    pub username: Option<String>,
    pub result: Option<SaveResult>,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct HiddenInfo {
    pub waiting_for_devices: bool,
    pub waiting_for: Vec<String>,
    pub weaker_deniability: bool,
    pub entries: u32,
    pub opaque_rows: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct PeerInfo {
    pub fingerprint: String,
    pub name: String,
    pub desktop: bool,
    pub addresses: Vec<String>,
    pub this: bool,
    pub seen: Option<u64>,
    pub release: Option<String>,
    pub protocol: u32,
    pub last_seen: Option<u64>,
    pub behind: bool,
    pub outdated: bool,
    pub silent: bool,
    #[uniffi(default = None)]
    pub twin: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct Target {
    pub fingerprint: String,
    pub name: String,
    pub address: String,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct InviteInfo {
    pub link: String,
    pub expires: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum JoinStage {
    Waiting,
    NoNetwork,
    Expired,
    Confirm,
    Copying,
    Joined,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum JoinNote {
    Declined,
    Lost,
    Failed { detail: String },
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct JoinInfo {
    pub stage: JoinStage,
    pub link: Option<String>,
    pub expires: u64,
    pub host: Option<String>,
    pub note: Option<JoinNote>,
    pub complete: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum GuestStage {
    Asking,
    Connecting,
    Unreachable,
    Copying,
    Joined,
    Declined,
    Taken,
    Cancelled,
    Lost,
    Expired,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct GuestInfo {
    pub fingerprint: String,
    pub name: String,
    pub desktop: bool,
    pub known: bool,
    pub stage: GuestStage,
    pub reached: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Record)]
pub struct NetworkState {
    pub local: bool,
    pub mobile: bool,
    pub vpn: bool,
    pub allowed: bool,
}

impl From<NetworkState> for Network {
    fn from(state: NetworkState) -> Self {
        Self { local: state.local, mobile: state.mobile, vpn: state.vpn, allowed: state.allowed }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum NetworkObstacle {
    NotAllowed,
    MobileData,
    NoNetwork,
    OtherNetwork,
    NoAnswer,
}

impl From<Obstacle> for NetworkObstacle {
    fn from(obstacle: Obstacle) -> Self {
        match obstacle {
            Obstacle::NotAllowed => Self::NotAllowed,
            Obstacle::MobileData => Self::MobileData,
            Obstacle::NoNetwork => Self::NoNetwork,
            Obstacle::OtherNetwork => Self::OtherNetwork,
            Obstacle::NoAnswer => Self::NoAnswer,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum CodeOwner {
    NewDevice,
    Vault,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
struct LegacyPeer {
    host: String,
    port: u16,
    hub: String,
}

struct Serving {
    address: String,
    stop: oneshot::Sender<()>,
    closed: oneshot::Receiver<()>,
}

#[derive(uniffi::Object)]
pub struct Tessera {
    directory: PathBuf,
    replica: PathBuf,
    legacy: PathBuf,
    identity: Arc<Identity>,
    runtime: Runtime,
    vault: Mutex<Option<Vault>>,
    syncing: Mutex<()>,
    invites: Arc<Invites>,
    serving: Mutex<Option<Serving>>,
    push: Mutex<Option<Option<String>>>,
    journal: Mutex<Option<PathBuf>>,
    hidden_last: Mutex<Option<Vec<u8>>>,
    arrival: Mutex<Option<Arrival>>,
    guests: Arc<Guests>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn id(text: &str) -> Outcome<Id> {
    text.parse().map_err(|_| TesseraError::NotFound)
}

enum SyncFiles {
    None,
    All,
    Only(Id),
}

fn fields(content: &std::collections::BTreeMap<String, Value>) -> Vec<Field> {
    content
        .iter()
        .map(|(name, value)| Field { name: name.clone(), value: value.value.clone(), protected: value.protected })
        .collect()
}

fn app_info(app: tessera_core::apps::AppInfo) -> AppInfo {
    AppInfo { package: app.package, name: app.name, icon: app.icon }
}

fn website_icon_info(icon: tessera_core::websites::WebsiteIcon) -> WebsiteIconInfo {
    WebsiteIconInfo {
        host: icon.host,
        icon: icon.icon,
        score: icon.quality.score(),
        good: icon.quality.good(),
        quality: serde_json::to_string(&icon.quality).unwrap_or_default(),
    }
}

fn changes(values: &[FieldValue]) -> Vec<Change> {
    values
        .iter()
        .map(|value| Change { name: value.name.clone(), value: value.value.clone(), protected: value.protected })
        .collect()
}

fn remove_me(vault: &mut Vault, me: &str) -> tessera_core::Result<()> {
    if vault.members()?.contains(me) {
        let statement = vault.sign_claim(Claim::Remove { fingerprint: me.to_owned() })?;
        vault.add_statements(&[statement])?;
    }
    Ok(())
}

#[uniffi::export]
impl Tessera {
    #[uniffi::constructor]
    pub fn new(directory: String) -> Outcome<Arc<Self>> {
        let directory = Path::new(&directory);
        std::fs::create_dir_all(directory).map_err(|error| TesseraError::Internal { detail: error.to_string() })?;
        let identity = Arc::new(Identity::load_or_create(&directory.join(IDENTITY_FILE))?);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .map_err(|error| TesseraError::Internal { detail: error.to_string() })?;
        Ok(Arc::new(Self {
            directory: directory.to_owned(),
            replica: directory.join(REPLICA_FILE),
            legacy: directory.join(LEGACY_FILE),
            identity: identity.clone(),
            runtime,
            vault: Mutex::new(None),
            syncing: Mutex::new(()),
            invites: Arc::new(Invites::default()),
            serving: Mutex::new(None),
            push: Mutex::new(None),
            journal: Mutex::new(None),
            hidden_last: Mutex::new(None),
            arrival: Mutex::new(None),
            guests: Arc::new(Guests::new(identity)),
        }))
    }

    pub fn is_set_up(&self) -> Outcome<bool> {
        Ok(Vault::is_set_up(&self.replica)?)
    }

    pub fn set_journal(&self, folder: String) {
        *lock(&self.journal) = Some(PathBuf::from(folder));
    }

    pub fn fingerprint(&self) -> String {
        self.identity.fingerprint()
    }

    pub fn create_vault(&self, password: String, name: String) -> Outcome<()> {
        self.found_with_hidden(&Zeroizing::new(password), None, &name, KdfParams::recommended()?)
    }

    pub fn create_vault_with_hidden(&self, password: String, hidden: Option<String>, name: String) -> Outcome<()> {
        let hidden = hidden.map(Zeroizing::new);
        if let Some(hidden) = &hidden {
            if hidden.as_str() == password {
                return Err(TesseraError::Invalid { detail: "the hidden password must be different from the ordinary one".into() });
            }
            check_password(hidden)?;
        }
        self.found_with_hidden(&Zeroizing::new(password), hidden.as_deref().map(|hidden| hidden.as_bytes()), &name, KdfParams::recommended()?)
    }

    pub fn create_hidden_space(&self, current: String, hidden: String) -> Outcome<()> {
        let current = Zeroizing::new(current);
        let hidden = Zeroizing::new(hidden);
        check_password(&hidden)?;
        if current.as_str() == hidden.as_str() {
            return Err(TesseraError::Invalid { detail: "the hidden password must be different from the ordinary one".into() });
        }
        self.with(|vault| {
            vault.create_hidden_space(current.as_bytes(), hidden.as_bytes())?;
            Ok(())
        })
    }

    pub fn create_hidden_space_open(&self, hidden: String) -> Outcome<()> {
        let hidden = Zeroizing::new(hidden);
        self.with(|vault| {
            vault.create_hidden_space_open(hidden.as_bytes())?;
            Ok(())
        })
    }

    pub fn delete_hidden_space(&self, password: String) -> Outcome<bool> {
        let password = Zeroizing::new(password);
        let inside = {
            let guard = lock(&self.vault);
            let vault = guard.as_ref().ok_or(TesseraError::Locked)?;
            vault.space() == tessera_core::Space::Hidden
        };
        if inside {
            tessera_core::attempts::check(&self.replica)?;
            let header = self.open_replica()?.header()?.ok_or(TesseraError::Locked)?;
            let candidate = tessera_core::hidden::HiddenKeys::derive(&header.kdf.stretch(password.as_bytes())?)?;
            let mut guard = lock(&self.vault);
            let vault = guard.as_mut().ok_or(TesseraError::Locked)?;
            if vault.space() != tessera_core::Space::Hidden {
                return Err(TesseraError::Locked);
            }
            if vault.confirm_hidden(&candidate).is_err() {
                tessera_core::attempts::failed(&self.replica)?;
                return Err(TesseraError::WrongPassword);
            }
            tessera_core::attempts::succeed(&self.replica);
            vault.delete_hidden_space()?;
            *guard = None;
            *lock(&self.hidden_last) = None;
            return Ok(true);
        }
        let mut hidden = Vault::open_hidden(&self.replica, password.as_bytes())?;
        hidden.delete_hidden_space()?;
        drop(hidden);
        if let Some(vault) = lock(&self.vault).as_mut() {
            vault.refresh()?;
        }
        Ok(false)
    }

    pub fn hidden_status(&self) -> Outcome<Option<HiddenInfo>> {
        self.with(|vault| {
            Ok(vault.hidden_status()?.map(|status| HiddenInfo {
                waiting_for_devices: status.waiting_for_devices,
                waiting_for: status.waiting_for,
                weaker_deniability: status.weaker_deniability,
                entries: status.entries as u32,
                opaque_rows: status.opaque_rows as u32,
            }))
        })
    }

    pub fn is_hidden(&self) -> bool {
        lock(&self.vault).as_ref().is_some_and(|vault| vault.space() == tessera_core::Space::Hidden)
    }

    pub fn hidden_space(&self) -> Option<String> {
        lock(&self.vault).as_ref()?.hidden_root().map(|root| root.to_string())
    }

    pub fn backup_created(&self, backup: Vec<u8>) -> Outcome<u64> {
        Ok(backup::info(&backup)?.created)
    }

    pub fn restore_vault(&self, backup: Vec<u8>, password: String, name: String) -> Outcome<ImportResult> {
        let info = backup::info(&backup)?;
        self.restore_from(&backup, &Zeroizing::new(password), &name, info.kdf)
    }

    pub fn export_backup(&self, password: String) -> Outcome<Vec<u8>> {
        self.export(&Zeroizing::new(password), KdfParams::recommended()?)
    }

    pub fn import_backup(&self, backup: Vec<u8>, password: String) -> Outcome<ImportResult> {
        let (_, opened) = backup::open(&backup, Zeroizing::new(password).as_bytes())?;
        self.with(|vault| Ok(vault.import(&opened)?.into()))
    }

    pub fn detect_format(&self, file_name: String, data: Vec<u8>) -> Option<ImportFormat> {
        core_import::detect(&file_name, &data).map(ImportFormat::of)
    }

    pub fn import_source(&self, format: ImportFormat) -> String {
        format.source().to_owned()
    }

    pub fn import_sources(&self, detected_browsers: Vec<String>) -> Vec<ImportSourceInfo> {
        let detected: Vec<core_import::DetectedBrowser> = detected_browsers
            .iter()
            .filter_map(|key| {
                core_import::Browser::from_key(key).map(|browser| core_import::DetectedBrowser {
                    browser,
                    profile: None,
                    profiles: Vec::new(),
                    icon: None,
                })
            })
            .collect();
        core_import::available_sources(core_import::Platform::Android, &detected).iter().map(source_entry).collect()
    }

    pub fn needs_password(&self, format: ImportFormat) -> bool {
        core_import::needs_password(format.core())
    }

    pub fn preview_import(&self, format: ImportFormat, data: Vec<u8>, password: Option<String>, key_file: Option<Vec<u8>>) -> Outcome<ImportPreview> {
        let password = password.map(Zeroizing::new);
        let parsed = read_import(format, &data, password.as_ref(), key_file.as_deref())?;
        let preview = self.with(|vault| Ok(vault.import_preview(&parsed)?))?;
        let count = |kind: CoreKind| parsed.drafts.iter().filter(|draft| draft.kind == kind).count() as u32;
        Ok(ImportPreview {
            format,
            source: format.source().to_owned(),
            needs_password: core_import::needs_password(format.core()),
            logins: count(CoreKind::Login),
            notes: count(CoreKind::Note),
            cards: count(CoreKind::Card),
            ssh: count(CoreKind::Ssh),
            passkeys: parsed.drafts.iter().map(|draft| webauthn::keys_in(&draft.changes)).sum::<usize>() as u32,
            total: parsed.drafts.len() as u32,
            skipped: parsed.skipped.iter().map(skipped_info).collect(),
            warnings: parsed.warnings.iter().map(warning_info).collect(),
            rows: preview.rows.iter().map(import_row).collect(),
        })
    }

    pub fn preview_row_details(&self, format: ImportFormat, data: Vec<u8>, password: Option<String>, key_file: Option<Vec<u8>>, key: String) -> Outcome<ImportRowDetails> {
        let password = password.map(Zeroizing::new);
        let parsed = read_import(format, &data, password.as_ref(), key_file.as_deref())?;
        self.with(|vault| Ok(import_row_details(vault.import_row_details(&parsed, &key)?)))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn import_file(
        &self,
        format: ImportFormat,
        data: Vec<u8>,
        password: Option<String>,
        key_file: Option<Vec<u8>>,
        placement: Placement,
        group: Option<String>,
        choices: ImportChoices,
    ) -> Outcome<FileImportResult> {
        let password = password.map(Zeroizing::new);
        let parsed = read_import(format, &data, password.as_ref(), key_file.as_deref())?;
        let core_placement = placement.core(group);
        let choices = choices.core();
        self.with(|vault| {
            let device = device_label(&self.identity, vault);
            let report = vault.import_choices(&parsed, &core_placement, &device, now_millis(), &choices)?;
            Ok(FileImportResult {
                activity: report.activity.to_string(),
                added: report.added as u32,
                replaced: report.replaced as u32,
                copied: report.copied as u32,
                updated: report.updated as u32,
                skipped_user: report.skipped_user as u32,
                skipped_copies: report.skipped_copies as u32,
                skipped_recycle: report.skipped_recycle as u32,
                duplicates: report.duplicates as u32,
                renamed: report.renamed as u32,
                groups: report.groups as u32,
                weak: report.weak as u32,
                reused: report.reused as u32,
                skipped: report.skipped.iter().map(skipped_info).collect(),
            })
        })
    }

    pub fn undo_preview_import(&self, activity: String) -> Outcome<UndoPreview> {
        let activity = id(&activity)?;
        self.with(|vault| {
            let preview = vault.undo_preview(activity)?;
            Ok(UndoPreview { entries: preview.entries as u32, edited: preview.edited as u32, restored: preview.restored as u32, groups: preview.groups, undone: preview.undone })
        })
    }

    pub fn undo_import(&self, activity: String) -> Outcome<u32> {
        let activity = id(&activity)?;
        self.with(|vault| Ok(vault.undo_import(activity)? as u32))
    }

    pub fn activity(&self) -> Outcome<Vec<ActivityInfo>> {
        self.with(|vault| {
            Ok(vault
                .activity()?
                .iter()
                .map(|activity| ActivityInfo {
                    id: activity.id.to_string(),
                    action: match activity.action {
                        tessera_core::Action::Import => "import".to_owned(),
                        tessera_core::Action::Export => "export".to_owned(),
                        tessera_core::Action::Inbox => "inbox".to_owned(),
                    },
                    time: activity.time,
                    device: activity.device.clone(),
                    format: activity.format.clone(),
                    outcome: activity.outcome.clone(),
                    placement: activity.placement.clone(),
                    merged: activity.merged as u32,
                    entries: activity.entries.iter().map(ToString::to_string).collect(),
                    groups: activity.groups.iter().map(ToString::to_string).collect(),
                    edited: activity.edited.map(|edited| edited as u32),
                    undone: activity.undone,
                })
                .collect())
        })
    }

    pub fn export_file(&self, password: String) -> Outcome<ExportedFile> {
        let password = Zeroizing::new(password);
        self.with(|vault| {
            let device = device_label(&self.identity, vault);
            let exported = vault.export(password.as_bytes(), KdfParams::recommended()?, &device, now_millis())?;
            Ok(ExportedFile { activity: exported.activity.to_string(), data: (*exported.data).clone() })
        })
    }

    pub fn leave(&self, password: String) -> Outcome<()> {
        let password = Zeroizing::new(password);
        let mut vault = Vault::unlock(&self.replica, password.as_bytes())?;
        remove_me(&mut vault, &self.identity.fingerprint())?;
        Ok(())
    }

    pub fn leave_unlocked(&self) -> Outcome<()> {
        let mut guard = lock(&self.vault);
        let vault = guard.as_mut().ok_or(TesseraError::Locked)?;
        remove_me(vault, &self.identity.fingerprint())?;
        Ok(())
    }

    pub fn leave_with_secret(&self, secret: Vec<u8>) -> Outcome<()> {
        let secret = Zeroizing::new(secret);
        let mut vault = Vault::with_keys(&self.replica, Keys::from_secret(&secret)?)?;
        remove_me(&mut vault, &self.identity.fingerprint())?;
        Ok(())
    }

    pub fn wipe(&self) -> Outcome<()> {
        self.stop_serving();
        let _guard = lock(&self.syncing);
        self.lock();
        *lock(&self.hidden_last) = None;
        self.remove(&[VAULT_FILES, &[IDENTITY_FILE]].concat())
    }

    pub fn invite_host(&self, link: String) -> Outcome<Target> {
        let invite = Invite::parse(&link)?;
        Ok(Target { fingerprint: invite.peer.clone(), name: invite.host.clone(), address: invite.address() })
    }

    pub fn pair(&self, link: String, name: String, address: Option<String>) -> Outcome<SyncResult> {
        if Vault::is_set_up(&self.replica)? {
            return Err(TesseraError::Invalid { detail: "This phone already holds a vault".into() });
        }
        *lock(&self.hidden_last) = None;
        let invite = Invite::parse(&link)?;
        let target = address.unwrap_or_else(|| invite.address());
        let _guard = lock(&self.syncing);
        let report = self.runtime.block_on(async {
            let mut client = PeerClient::connect(&target, &invite.peer, &self.identity).await?;
            let (header, statements) = client.enroll(&invite.token, &name, DeviceKind::Mobile).await?;
            self.open_replica()?.join(&header, &statements)?;
            let mut replica = self.open_replica()?;
            sync::sync(&mut replica, &invite.peer, &mut client).await
        })?;
        Ok(SyncResult { received: report.received as u32, sent: report.sent as u32, files: report.files as u32, peers: 1, reached: vec![invite.peer], failures: Vec::new(), offline: Vec::new(), waiting: Vec::new(), inbox: Vec::new() })
    }

    pub fn code_owner(&self, link: String) -> Outcome<CodeOwner> {
        Ok(match pairing::read(&link)? {
            Scanned::Join(_) => CodeOwner::NewDevice,
            Scanned::Pair(_) => CodeOwner::Vault,
        })
    }

    pub fn join_start(&self, name: String) -> Outcome<()> {
        let mut arrival = lock(&self.arrival);
        if arrival.is_some() {
            return Ok(());
        }
        if Vault::is_set_up(&self.replica)? {
            return Err(TesseraError::Invalid { detail: "This phone already holds a vault".into() });
        }
        *lock(&self.hidden_last) = None;
        let options = ArrivalOptions {
            replica: self.replica.clone(),
            name,
            kind: DeviceKind::Mobile,
            lifetime: CODE_LIFETIME,
            addresses: tessera_net::lan::own_addresses,
            neighbours: false,
            settled: Arc::new(|| None),
        };
        let identity = self.identity.clone();
        *arrival = Some(self.runtime.block_on(async move {
            let mut listener = tokio::net::TcpListener::bind(("::", tessera_net::DEFAULT_PORT)).await;
            if listener.is_err() {
                listener = tokio::net::TcpListener::bind(("0.0.0.0", 0)).await;
            }
            let listener = listener.map_err(|error| TesseraError::Network { detail: error.to_string() })?;
            Ok::<_, TesseraError>(Arrival::start(listener, identity, options)?)
        })?);
        Ok(())
    }

    pub fn join_tags(&self) -> Vec<String> {
        lock(&self.arrival).as_ref().map(Arrival::tags).unwrap_or_default()
    }

    pub fn join_found(&self, addresses: Vec<String>) {
        if let Some(arrival) = lock(&self.arrival).as_ref() {
            arrival.found(addresses.iter().filter_map(|address| address.parse().ok()).collect());
        }
    }

    pub fn join_status(&self) -> Outcome<JoinInfo> {
        let arrival = lock(&self.arrival);
        let view = arrival.as_ref().ok_or(TesseraError::NotFound)?.view()?;
        Ok(JoinInfo {
            stage: match view.stage {
                ArrivalStage::Waiting => JoinStage::Waiting,
                ArrivalStage::NoNetwork => JoinStage::NoNetwork,
                ArrivalStage::Expired => JoinStage::Expired,
                ArrivalStage::Confirm => JoinStage::Confirm,
                ArrivalStage::Copying => JoinStage::Copying,
                ArrivalStage::Joined => JoinStage::Joined,
            },
            link: view.link.map(|link| link.to_string()),
            expires: view.expires,
            host: view.host,
            note: view.note.map(|note| match note {
                ArrivalNote::Declined => JoinNote::Declined,
                ArrivalNote::Lost => JoinNote::Lost,
                ArrivalNote::Failed(detail) => JoinNote::Failed { detail },
            }),
            complete: view.complete,
        })
    }

    pub fn join_renew(&self) {
        if let Some(arrival) = lock(&self.arrival).as_ref() {
            arrival.renew();
        }
    }

    pub fn join_stop(&self) {
        let arrival = lock(&self.arrival).take();
        if let Some(arrival) = arrival {
            self.runtime.block_on(arrival.stop());
        }
    }

    pub fn joined_through(&self) -> Option<String> {
        arrival::joined_through(&self.replica)
    }

    pub fn join_leave(&self) -> Outcome<()> {
        if self.is_unlocked() {
            return Err(TesseraError::Invalid { detail: "this vault is already in use on this device".into() });
        }
        self.join_stop();
        self.stop_serving();
        let _guard = lock(&self.syncing);
        arrival::leave(&self.replica)?;
        Ok(())
    }

    pub fn guest_expect(&self, link: String) -> Outcome<String> {
        lock(&self.vault).as_ref().ok_or(TesseraError::Locked)?.invite_keys()?;
        let code = match pairing::read(&link)? {
            Scanned::Join(code) => code,
            Scanned::Pair(_) => {
                return Err(TesseraError::Invalid { detail: "this is the code of a device that already has a vault, scan the code of the new device".into() });
            }
        };
        let members = self.open_replica()?.members()?;
        if members.removed.contains(&code.peer) {
            return Err(TesseraError::Invalid { detail: "this device was removed from the vault and cannot join it again".into() });
        }
        let known = members.get(&code.peer).map(|member| member.name.clone());
        let tag = code.tag();
        let service = self.service()?;
        let guest = self.guests.expect(code, known)?;
        self.runtime.spawn(reach(service, guest));
        Ok(tag)
    }

    pub fn guest_answer(&self, allow: bool) -> Outcome<()> {
        if !allow {
            self.guests.decline();
            return Ok(());
        }
        let (header, keys) = lock(&self.vault).as_ref().ok_or(TesseraError::Locked)?.invite_keys()?;
        self.guests.admit(header, &keys)?;
        Ok(())
    }

    pub fn guest_status(&self) -> Option<GuestInfo> {
        let view = self.guests.view()?;
        Some(GuestInfo {
            fingerprint: view.fingerprint,
            name: view.name,
            desktop: view.kind != Some(DeviceKind::Mobile),
            known: view.known,
            stage: match view.state {
                GuestState::Asking => GuestStage::Asking,
                GuestState::Connecting => GuestStage::Connecting,
                GuestState::Unreachable => GuestStage::Unreachable,
                GuestState::Copying => GuestStage::Copying,
                GuestState::Joined => GuestStage::Joined,
                GuestState::Declined => GuestStage::Declined,
                GuestState::Taken => GuestStage::Taken,
                GuestState::Cancelled => GuestStage::Cancelled,
                GuestState::Lost => GuestStage::Lost,
                GuestState::Expired => GuestStage::Expired,
            },
            reached: view.reached,
        })
    }

    pub fn network_missing(&self, network: NetworkState) -> Option<NetworkObstacle> {
        Network::from(network).missing().map(Into::into)
    }

    pub fn guest_obstacle(&self, network: NetworkState) -> Option<NetworkObstacle> {
        self.guests.obstacle(network.into()).map(Into::into)
    }

    pub fn guest_stop(&self) {
        if let Some(guest) = self.guests.current() {
            let guests = self.guests.clone();
            self.runtime.spawn(async move {
                tokio::time::sleep(FAREWELL).await;
                guests.close(guest);
            });
        }
    }

    pub fn peers(&self) -> Outcome<Vec<PeerInfo>> {
        let replica = self.open_replica()?;
        let members = replica.members()?;
        let seen: std::collections::BTreeMap<String, u64> = replica.seen()?.into_iter().collect();
        let me = self.identity.fingerprint();
        let now = now_millis();
        let mut peers: Vec<PeerInfo> = members
            .devices
            .values()
            .map(|member| PeerInfo { twin: members.older_twin(&member.fingerprint).map(|twin| twin.fingerprint.clone()).filter(|twin| *twin != me), ..info(member, &me, &seen, now) })
            .collect();
        if let Some(legacy) = self.legacy_peer()?
            && !members.contains(&legacy.hub)
        {
            let address = if legacy.host.contains(':') { format!("[{}]:{}", legacy.host, legacy.port) } else { format!("{}:{}", legacy.host, legacy.port) };
            let seen = seen.get(&legacy.hub).copied();
            peers.push(PeerInfo {
                fingerprint: legacy.hub.clone(),
                name: legacy.host,
                desktop: true,
                addresses: vec![address],
                this: false,
                seen,
                release: None,
                protocol: 1,
                last_seen: seen,
                behind: false,
                outdated: true,
                silent: false,
                twin: None,
            });
        }
        peers.sort_by_key(|peer| (!peer.this, peer.name.to_lowercase()));
        Ok(peers)
    }

    pub fn sync(&self, targets: Vec<Target>) -> Outcome<SyncResult> {
        self.sync_targets(targets, SyncFiles::All)
    }

    pub fn sync_with_files(&self, targets: Vec<Target>, files: bool) -> Outcome<SyncResult> {
        self.sync_targets(targets, if files { SyncFiles::All } else { SyncFiles::None })
    }

    pub fn sync_file(&self, targets: Vec<Target>, file: String) -> Outcome<SyncResult> {
        let file = self::id(&file)?;
        self.sync_targets(targets, SyncFiles::Only(file))
    }

    pub fn reachable(&self, target: Target) -> bool {
        self.runtime
            .block_on(async { tokio::time::timeout(CONNECT_TIMEOUT, PeerClient::connect(&target.address, &target.fingerprint, &self.identity)).await })
            .is_ok_and(|connected| connected.is_ok())
    }

    pub fn set_push_token(&self, token: Option<String>) -> Outcome<()> {
        *lock(&self.push) = Some(token.filter(|token| !token.is_empty()));
        self.publish_profile()
    }

    pub fn invite(&self, name: Option<String>) -> Outcome<InviteInfo> {
        let (header, keys) = {
            let guard = lock(&self.vault);
            let vault = guard.as_ref().ok_or(TesseraError::Locked)?;
            vault.invite_keys()?
        };
        let address = lock(&self.serving).as_ref().map(|serving| serving.address.clone()).ok_or_else(|| TesseraError::Invalid {
            detail: "Connect the phone to the same Wi-Fi as the new device first".into(),
        })?;
        if !keys.can_sign() {
            return Err(TesseraError::Invalid { detail: "Unlock with the master password to add a device".into() });
        }
        let token = self.invites.create(name.as_deref(), header, keys)?;
        let (host, port) = address.rsplit_once(':').ok_or(TesseraError::Corrupt)?;
        let port = port.parse().map_err(|_| TesseraError::Corrupt)?;
        let invite = Invite { host: host.trim_matches(|character| character == '[' || character == ']').to_owned(), port, peer: self.identity.fingerprint(), token };
        Ok(InviteInfo { link: invite.uri(), expires: now_millis() + INVITE_MILLIS })
    }

    pub fn serve(&self, host: String) -> Outcome<String> {
        let current = lock(&self.serving).as_ref().map(|serving| serving.address.clone());
        if let Some(address) = current.filter(|address| address.starts_with(&format!("{host}:"))) {
            return Ok(address);
        }
        self.stop_serving();
        let listener = self
            .runtime
            .block_on(async {
                match tokio::net::TcpListener::bind(("0.0.0.0", tessera_net::DEFAULT_PORT)).await {
                    Ok(listener) => Ok(listener),
                    Err(_) => tokio::net::TcpListener::bind(("0.0.0.0", 0)).await,
                }
            })
            .map_err(|error| TesseraError::Network { detail: error.to_string() })?;
        let port = listener.local_addr().map_err(|error| TesseraError::Network { detail: error.to_string() })?.port();
        let address = if host.contains(':') { format!("[{host}]:{port}") } else { format!("{host}:{port}") };
        let service = self.service()?;
        let (stop, stopped) = oneshot::channel();
        let (done, closed) = oneshot::channel();
        let identity = self.identity.clone();
        self.runtime.spawn(async move {
            let _ = serve(
                listener,
                &identity,
                service,
                async {
                    let _ = stopped.await;
                },
                done,
            )
            .await;
        });
        *lock(&self.serving) = Some(Serving { address: address.clone(), stop, closed });
        self.publish_profile()?;
        Ok(address)
    }

    pub fn stop_serving(&self) {
        let serving = lock(&self.serving).take();
        if let Some(serving) = serving {
            let _ = serving.stop.send(());
            let closed = serving.closed;
            let _ = self.runtime.block_on(async move { tokio::time::timeout(std::time::Duration::from_secs(4), closed).await });
        }
    }

    pub fn rename_device(&self, fingerprint: String, name: String) -> Outcome<()> {
        let members = self.open_replica()?.members()?;
        if !members.contains(&fingerprint) {
            return Err(TesseraError::NotFound);
        }
        if members.devices.values().any(|member| member.fingerprint != fingerprint && member.name.eq_ignore_ascii_case(name.trim())) {
            return Err(TesseraError::Invalid { detail: format!("Another device is already called {}", name.trim()) });
        }
        self.sign(Claim::Rename { fingerprint, name })
    }

    pub fn remove_device(&self, fingerprint: String) -> Outcome<()> {
        if fingerprint == self.identity.fingerprint() {
            return Err(TesseraError::Invalid { detail: "Remove this phone from another device".into() });
        }
        if !self.open_replica()?.members()?.contains(&fingerprint) {
            return Err(TesseraError::NotFound);
        }
        self.sign(Claim::Remove { fingerprint })
    }

    pub fn needs_recovery(&self) -> Outcome<bool> {
        self.with(|vault| Ok(vault.needs_recovery()?))
    }

    pub fn newer_format(&self) -> Outcome<bool> {
        self.with(|vault| Ok(vault.newer_format()?))
    }

    pub fn recover(&self, password: String) -> Outcome<u32> {
        let password = Zeroizing::new(password);
        self.with(|vault| Ok(vault.recover(password.as_bytes())? as u32))
    }

    pub fn unlock(&self, password: String) -> Outcome<()> {
        let password = Zeroizing::new(password);
        let mut vault = Vault::unlock(&self.replica, password.as_bytes())?;
        let hidden = if vault.space() == tessera_core::Space::Hidden {
            Some(vault.hidden_inbox_public()?.unwrap_or_default())
        } else {
            None
        };
        arrival::settle(&self.replica);
        *lock(&self.hidden_last) = hidden;
        *lock(&self.vault) = Some(vault);
        Ok(())
    }

    pub fn needs_password_once(&self) -> Outcome<bool> {
        self.with(|vault| Ok(vault.space() == tessera_core::Space::Ordinary && !vault.keys().can_sign() && !vault.header()?.is_legacy()))
    }

    pub fn confirm_password(&self, password: String) -> Outcome<()> {
        let password = Zeroizing::new(password);
        let confirmed = Vault::unlock(&self.replica, password.as_bytes())?;
        let mut guard = lock(&self.vault);
        let open = guard.as_ref().ok_or(TesseraError::Locked)?;
        if open.space() != confirmed.space() {
            return Err(TesseraError::WrongPassword);
        }
        *guard = Some(confirmed);
        Ok(())
    }

    pub fn unlock_with_secret(&self, secret: Vec<u8>) -> Outcome<()> {
        let secret = Zeroizing::new(secret);
        let keys = Keys::from_secret(&secret)?;
        let mut vault = Vault::with_keys(&self.replica, keys)?;
        vault.entries()?;
        *lock(&self.hidden_last) = None;
        *lock(&self.vault) = Some(vault);
        Ok(())
    }

    pub fn key_secret(&self) -> Outcome<Vec<u8>> {
        let guard = lock(&self.vault);
        let vault = guard.as_ref().ok_or(TesseraError::Locked)?;
        if vault.space() == tessera_core::Space::Hidden {
            return Err(TesseraError::Invalid { detail: "Biometrics open only the ordinary space".into() });
        }
        Ok(vault.keys().to_secret().to_vec())
    }

    pub fn lock(&self) {
        let open = lock(&self.vault).take().is_some();
        if open {
            let _ = inbox::maybe_decoys(&self.replica, LOCK_DECOY_CHANCE);
        }
    }

    pub fn locked_use(&self) {
        if lock(&self.vault).is_none() {
            let _ = inbox::maybe_decoy(&self.replica, LOCK_DECOY_CHANCE);
        }
    }

    pub fn is_unlocked(&self) -> bool {
        lock(&self.vault).is_some()
    }

    pub fn entries(&self) -> Outcome<Vec<Entry>> {
        self.with(|vault| {
            let groups = vault.groups()?;
            let used = vault.used()?;
            let keys = vault.passkeys_used()?;
            Ok(vault.entries()?.into_iter().filter_map(|item| entry(item, &groups, &used, &keys)).collect())
        })
    }

    pub fn search_entries(&self, entries: Vec<Entry>, query: String, labels: Vec<TagLabel>, now: u64) -> Outcome<Vec<Entry>> {
        self.with(|vault| {
            let tags: Vec<Vec<CoreTag>> = entries.iter().map(|entry| entry.tags.iter().copied().map(CoreTag::from).collect()).collect();
            let labels: Vec<(CoreTag, String)> = labels.into_iter().map(|label| (label.tag.into(), label.label)).collect();
            let notes: Vec<String> = if query.trim().is_empty() {
                Vec::new()
            } else {
                vault.refresh()?;
                entries
                    .iter()
                    .map(|entry| {
                        id(&entry.id)
                            .ok()
                            .and_then(|target| vault.peek(target))
                            .map(|item| item.search_notes().to_owned())
                            .unwrap_or_default()
                    })
                    .collect()
            };
            let candidates: Vec<Candidate> = entries
                .iter()
                .enumerate()
                .map(|(index, entry)| Candidate {
                    title: &entry.title,
                    username: entry.username.as_deref().unwrap_or_default(),
                    urls: &entry.urls,
                    group: entry.group_name.as_deref().unwrap_or_default(),
                    notes: notes.get(index).map(String::as_str).unwrap_or_default(),
                    tags: &tags[index],
                    touched: entry.used.unwrap_or_default().max(entry.modified),
                    boost: 0,
                })
                .collect();
            Ok(search::rank(&candidates, &query, &labels, now).into_iter().map(|index| entries[index].clone()).collect())
        })
    }

    pub fn remember_app(&self, package: String, name: String, icon: Option<Vec<u8>>) -> Outcome<bool> {
        self.with(|vault| Ok(vault.remember_app(&package, &name, icon.as_deref())?))
    }

    pub fn app(&self, package: String) -> Outcome<Option<AppInfo>> {
        self.with(|vault| Ok(vault.app(&package)?.map(app_info)))
    }

    pub fn apps(&self) -> Outcome<Vec<AppInfo>> {
        self.with(|vault| Ok(vault.apps()?.into_iter().map(app_info).collect()))
    }

    pub fn remember_website_icon(&self, host: String, icon: Vec<u8>, quality: String) -> Outcome<bool> {
        let quality = tessera_core::websites::parse_quality(&quality)?;
        self.with(|vault| Ok(vault.remember_website_icon(&host, &icon, &quality)?))
    }

    pub fn website_icon(&self, host: String) -> Outcome<Option<WebsiteIconInfo>> {
        self.with(|vault| Ok(vault.website_icon(&host)?.map(website_icon_info)))
    }

    pub fn website_icons(&self) -> Outcome<Vec<WebsiteIconInfo>> {
        self.with(|vault| Ok(vault.website_icons()?.into_iter().map(website_icon_info).collect()))
    }

    pub fn generated(&self) -> Outcome<Vec<GeneratedInfo>> {
        self.with(|vault| {
            Ok(vault
                .generated(now_millis())?
                .into_iter()
                .map(|kept| GeneratedInfo {
                    id: kept.id.to_string(),
                    password: kept.password.to_string(),
                    place: kept.origin.place.clone(),
                    domain: kept.origin.domain.clone(),
                    package_name: kept.origin.package.clone(),
                    username: kept.origin.username.clone(),
                    created: kept.created,
                })
                .collect())
        })
    }

    pub fn keep_generated(
        &self,
        password: String,
        domain: Option<String>,
        package_name: Option<String>,
        username: Option<String>,
        created: Option<u64>,
    ) -> Outcome<String> {
        let origin = Origin { place: None, domain, package: package_name, username };
        self.with(|vault| Ok(vault.keep_generated(&password, &origin, created.unwrap_or_else(now_millis))?.to_string()))
    }

    pub fn name_generated(&self, id: String, username: String) -> Outcome<()> {
        let target = self::id(&id)?;
        self.with(|vault| Ok(vault.name_generated(target, &username)?))
    }

    pub fn forget_generated(&self, id: String) -> Outcome<()> {
        let target = self::id(&id)?;
        self.with(|vault| Ok(vault.forget_generated(target)?))
    }

    pub fn mark_used(&self, id: String) -> Outcome<()> {
        let target = self::id(&id)?;
        self.with(|vault| Ok(vault.mark_used(target)?))
    }

    pub fn health(&self) -> Outcome<PasswordHealth> {
        self.with(|vault| {
            let health = vault.health()?;
            Ok(PasswordHealth {
                reused: health
                    .reused
                    .into_iter()
                    .map(|group| group.into_iter().map(|entry| EntryRef { id: entry.id.to_string(), title: entry.title }).collect())
                    .collect(),
                weak: health
                    .weak
                    .into_iter()
                    .map(|entry| WeakPassword { id: entry.id.to_string(), title: entry.title, score: u32::from(entry.score) })
                    .collect(),
            })
        })
    }

    pub fn trashed(&self) -> Outcome<Vec<Entry>> {
        self.with(|vault| {
            let groups = vault.groups()?;
            let used = vault.used()?;
            let keys = vault.passkeys_used()?;
            Ok(vault.trashed()?.into_iter().filter_map(|item| entry(item, &groups, &used, &keys)).collect())
        })
    }

    pub fn item(&self, id: String) -> Outcome<ItemDetails> {
        let target = self::id(&id)?;
        self.with(|vault| {
            let groups = vault.groups()?;
            let used = vault.used()?;
            let keys = vault.passkeys_used()?;
            let item = vault.item(target)?;
            let entry = entry(item, &groups, &used, &keys).ok_or(TesseraError::NotFound)?;
            Ok(ItemDetails {
                entry,
                fields: fields(&item.content()),
                attachments: item
                    .live_attachments()
                    .map(|(id, attachment)| AttachmentInfo {
                        id: id.to_string(),
                        name: attachment.name.clone(),
                        size: attachment.size,
                    })
                    .collect(),
                history: item.visible_history().len() as u32,
                revision: tessera_core::item::revision(item),
                options: item.options().into_iter().map(|(name, value)| OptionValue { name, value }).collect(),
                markdown: item.markdown(),
                changes: field_changes(item.current_changes()),
            })
        })
    }

    pub fn create(&self, kind: Kind, values: Vec<FieldValue>, group: Option<String>) -> Outcome<String> {
        let group = group.as_deref().map(id).transpose()?;
        self.with(|vault| {
            let created = vault.create_item(kind.core(), &changes(&values))?;
            if group.is_some() {
                vault.move_to(created, group)?;
            }
            Ok(created.to_string())
        })
    }

    pub fn update(&self, id: String, values: Vec<FieldValue>) -> Outcome<()> {
        let target = self::id(&id)?;
        self.with(|vault| Ok(vault.update(target, &changes(&values))?))
    }

    pub fn update_loaded(&self, id: String, revision: String, values: Vec<FieldValue>) -> Outcome<()> {
        let target = self::id(&id)?;
        self.with(|vault| Ok(vault.update_loaded(target, &revision, &changes(&values))?))
    }

    pub fn mark_task(&self, id: String, revision: String, line: u32, done: bool) -> Outcome<()> {
        let target = self::id(&id)?;
        self.with(|vault| Ok(vault.mark_task(target, &revision, line as usize, done)?))
    }

    pub fn move_to(&self, id: String, group: Option<String>) -> Outcome<()> {
        let target = self::id(&id)?;
        let group = group.as_deref().map(self::id).transpose()?;
        self.with(|vault| Ok(vault.move_to(target, group)?))
    }

    pub fn move_many(&self, ids: Vec<String>, group: Option<String>) -> Outcome<u32> {
        let ids = ids.iter().map(|id| self::id(id)).collect::<Outcome<Vec<_>>>()?;
        let group = group.as_deref().map(self::id).transpose()?;
        self.with(|vault| Ok(vault.move_many(&ids, group)? as u32))
    }

    pub fn move_each(&self, moves: Vec<MoveInput>) -> Outcome<u32> {
        let moves = moves
            .iter()
            .map(|movement| Ok((self::id(&movement.id)?, movement.group.as_deref().map(self::id).transpose()?)))
            .collect::<Outcome<Vec<_>>>()?;
        self.with(|vault| Ok(vault.move_each(&moves)? as u32))
    }

    pub fn trash(&self, id: String) -> Outcome<()> {
        let target = self::id(&id)?;
        self.with(|vault| Ok(vault.trash_item(target)?))
    }

    pub fn trash_many(&self, ids: Vec<String>) -> Outcome<u32> {
        let ids = ids.iter().map(|id| self::id(id)).collect::<Outcome<Vec<_>>>()?;
        self.with(|vault| Ok(vault.trash_many(&ids)? as u32))
    }

    pub fn restore(&self, id: String) -> Outcome<()> {
        let target = self::id(&id)?;
        self.with(|vault| Ok(vault.restore_item(target)?))
    }

    pub fn restore_many(&self, ids: Vec<String>) -> Outcome<u32> {
        let ids = ids.iter().map(|id| self::id(id)).collect::<Outcome<Vec<_>>>()?;
        self.with(|vault| Ok(vault.restore_many(&ids)? as u32))
    }

    pub fn export_passkey(&self, id: String, credential_id: Option<String>, password: String) -> Outcome<String> {
        let target = self::id(&id)?;
        let credential = credential_id.as_deref().map(credential).transpose()?;
        let password = Zeroizing::new(password);
        self.with(|vault| Ok(vault.export_passkey(target, credential.as_deref(), password.as_bytes())?.to_string()))
    }

    pub fn sign_passkey(&self, id: String, credential_id: Option<String>, request: String, caller: PasskeyCaller) -> Outcome<String> {
        let target = self::id(&id)?;
        let credential = credential_id.as_deref().map(credential).transpose()?;
        self.with(|vault| {
            let signed = vault.sign_passkey(target, credential.as_deref(), &request, &caller.core())?;
            if let Some(credential) = &credential {
                let _ = vault.mark_passkey_used(target, credential);
            }
            Ok(signed)
        })
    }

    pub fn remove_passkey(&self, id: String, credential_id: String) -> Outcome<()> {
        let target = self::id(&id)?;
        let credential = credential(&credential_id)?;
        self.with(|vault| Ok(vault.remove_passkey(target, &credential)?))
    }

    pub fn name_passkey(&self, id: String, credential_id: String, label: String) -> Outcome<()> {
        let target = self::id(&id)?;
        let credential = credential(&credential_id)?;
        self.with(|vault| Ok(vault.name_passkey(target, &credential, &label)?))
    }

    pub fn create_passkey(&self, request: String, caller: PasskeyCaller) -> Outcome<CreatedPasskey> {
        self.with(|vault| Ok(vault.create_passkey(&request, &caller.core())?.into()))
    }

    pub fn purge(&self, id: String) -> Outcome<()> {
        let target = self::id(&id)?;
        self.with(|vault| Ok(vault.purge_item(target)?))
    }

    pub fn purge_many(&self, ids: Vec<String>) -> Outcome<u32> {
        let ids = ids.iter().map(|id| self::id(id)).collect::<Outcome<Vec<_>>>()?;
        self.with(|vault| Ok(vault.purge_many(&ids)? as u32))
    }

    pub fn groups(&self) -> Outcome<Vec<GroupInfo>> {
        self.with(|vault| {
            Ok(vault
                .groups()?
                .into_iter()
                .map(|group| GroupInfo { id: group.id.to_string(), name: group.name, count: group.count as u32 })
                .collect())
        })
    }

    pub fn create_group(&self, name: String) -> Outcome<String> {
        self.with(|vault| Ok(vault.create_group(&name)?.to_string()))
    }

    pub fn rename_group(&self, id: String, name: String) -> Outcome<()> {
        let target = self::id(&id)?;
        self.with(|vault| Ok(vault.rename_group(target, &name)?))
    }

    pub fn move_group(&self, id: String, index: u32) -> Outcome<()> {
        let target = self::id(&id)?;
        self.with(|vault| Ok(vault.move_group(target, index as usize)?))
    }

    pub fn delete_group(&self, id: String, trash: bool, group: Option<String>) -> Outcome<u32> {
        let target = self::id(&id)?;
        let destination = match group.as_deref() {
            Some(group) if !trash => Some(self::id(group)?),
            _ => None,
        };
        let kind = if trash { tessera_core::GroupTarget::Trash } else { tessera_core::GroupTarget::Group(destination) };
        self.with(|vault| Ok(vault.delete_group(target, kind)? as u32))
    }

    pub fn restore_group(&self, name: String, ids: Vec<String>) -> Outcome<String> {
        let ids = ids.iter().map(|id| self::id(id)).collect::<Outcome<Vec<_>>>()?;
        self.with(|vault| Ok(vault.restore_group(&name, &ids)?.to_string()))
    }

    pub fn check_password(&self, password: String) -> Outcome<()> {
        self.with(|vault| Ok(vault.verify_password(password.as_bytes())?))
    }

    pub fn throttle_seconds(&self) -> u32 {
        tessera_core::attempts::seconds_left(&self.replica)
    }

    pub fn check_totp(&self, text: String) -> Outcome<()> {
        Totp::parse(text.trim())?;
        Ok(())
    }

    pub fn totp_destination(&self, text: String) -> Outcome<TotpDestination> {
        let totp = Totp::parse(text.trim())?;
        self.with(|vault| {
            let entries: Vec<tessera_core::totp::Entry> = vault
                .entries()?
                .into_iter()
                .filter(|item| item.kind == tessera_core::Kind::Login)
                .map(|item| tessera_core::totp::Entry {
                    id: item.id,
                    title: item.value(field::TITLE).unwrap_or_default().to_owned(),
                    username: item.value(field::USERNAME).filter(|name| !name.is_empty()).map(str::to_owned),
                    urls: item.value(field::URLS).map(|urls| urls.lines().map(str::to_owned).collect()).unwrap_or_default(),
                    has_totp: item.value(field::TOTP).is_some(),
                })
                .collect();
            let destination = tessera_core::totp::destination(&totp, &entries);
            Ok(match destination {
                tessera_core::totp::Destination::Existing { id, title, username, replace } => {
                    let old_account = if replace {
                        vault
                            .item(id)?
                            .value(field::TOTP)
                            .and_then(|old| Totp::parse(old).ok())
                            .map(|old| {
                                let fallback = username.as_deref().filter(|name| !name.is_empty()).unwrap_or(&title);
                                old.account_name(fallback)
                            })
                    } else {
                        None
                    };
                    TotpDestination { existing_id: Some(id.to_string()), title, username, replace, old_account }
                }
                tessera_core::totp::Destination::New { title, username } => {
                    TotpDestination { existing_id: None, title, username, replace: false, old_account: None }
                }
            })
        })
    }

    pub fn totp(&self, id: String) -> Outcome<Code> {
        let target = self::id(&id)?;
        self.with(|vault| {
            let uri = vault.item(target)?.value(field::TOTP).ok_or(TesseraError::NotFound)?.to_owned();
            let totp = Totp::parse(&uri)?;
            let now = now_millis() / 1000;
            Ok(Code { code: totp.code(now), remaining: totp.remaining(now), period: totp.period })
        })
    }

    pub fn history(&self, id: String) -> Outcome<Vec<Version>> {
        let target = self::id(&id)?;
        self.with(|vault| {
            let item = vault.item(target)?;
            Ok(item
                .visible_history()
                .iter()
                .zip(item.version_changes())
                .rev()
                .map(|(version, changes)| Version {
                    millis: version.stamp.millis,
                    counter: version.stamp.counter,
                    device: version.stamp.device.to_string(),
                    fields: fields(&version.fields),
                    changes: field_changes(changes),
                })
                .collect())
        })
    }

    pub fn revert(&self, id: String, version: Version) -> Outcome<()> {
        let target = self::id(&id)?;
        let stamp = Stamp { millis: version.millis, counter: version.counter, device: self::id(&version.device)? };
        self.with(|vault| Ok(vault.restore_version(target, stamp)?))
    }

    pub fn attach(&self, id: String, name: String, data: Vec<u8>) -> Outcome<String> {
        let target = self::id(&id)?;
        let data = Zeroizing::new(data);
        self.with(|vault| Ok(vault.attach(target, &name, &data)?.to_string()))
    }

    pub fn attachment(&self, id: String, attachment: String) -> Outcome<Vec<u8>> {
        let target = self::id(&id)?;
        let attachment = self::id(&attachment)?;
        self.with(|vault| Ok(vault.attachment(target, attachment)?.to_vec()))
    }

    pub fn detach(&self, id: String, attachment: String) -> Outcome<()> {
        let target = self::id(&id)?;
        let attachment = self::id(&attachment)?;
        self.with(|vault| Ok(vault.detach(target, attachment)?))
    }

    pub fn generate(&self, style: Style, length: u32) -> Outcome<String> {
        Ok(generator::generate(style.kind().style(length as usize))?.to_string())
    }

    pub fn relay_code(&self, targets: Vec<Target>, code: String, sender: String) -> Outcome<u32> {
        let code = Zeroizing::new(code);
        let mut delivered = 0;
        for target in targets {
            let sent = self.runtime.block_on(async {
                tokio::time::timeout(CONNECT_TIMEOUT, async {
                    PeerClient::connect(&target.address, &target.fingerprint, &self.identity).await?.relay(&code, &sender).await
                })
                .await
            });
            if matches!(sent, Ok(Ok(()))) {
                delivered += 1;
            }
        }
        Ok(delivered)
    }

    pub fn can_save_locked(&self) -> Outcome<bool> {
        if lock(&self.hidden_last).is_some() {
            return Ok(true);
        }
        Ok(self.open_replica()?.members()?.inbox.is_some())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn save_locked(
        &self,
        domain: Option<String>,
        package_name: Option<String>,
        title: String,
        username: Option<String>,
        password: String,
        origin_place: Option<String>,
        origin_domain: Option<String>,
        origin_package: Option<String>,
        origin_username: Option<String>,
        created: u64,
        update: Option<String>,
        group: Option<String>,
        as_new: bool,
        via_app: bool,
    ) -> Outcome<String> {
        let update = update.as_deref().map(id).transpose()?;
        let group = group.as_deref().map(id).transpose()?;
        let origin = if origin_place.is_some() || origin_domain.is_some() || origin_package.is_some() || origin_username.is_some() {
            Some(Origin { place: origin_place, domain: origin_domain, package: origin_package, username: origin_username })
        } else {
            None
        };
        let payload = LockedLogin {
            title,
            username,
            password,
            domain,
            package: package_name,
            origin,
            created,
            device: Id::default(),
            update,
            group,
            as_new,
            via_app,
        };
        let hidden = lock(&self.hidden_last).clone();
        let record = match hidden {
            Some(public) if public.is_empty() => {
                if self.open_replica()?.members()?.behind().is_empty() {
                    return Err(TesseraError::Invalid { detail: "this login cannot be kept while Tessera is locked yet, unlock Tessera and save it again".into() });
                }
                return Err(TesseraError::Invalid { detail: "every device must be updated before this save can be kept".into() });
            }
            Some(public) => inbox::save_locked_hidden_row(&self.replica, &payload, &public, self.identity.spki().to_vec(), |message| self.identity.sign(message))?,
            None => inbox::save_locked_row(&self.replica, &payload, self.identity.spki().to_vec(), |message| self.identity.sign(message))?,
        };
        let row: String = record.1.iter().map(|byte| format!("{byte:02x}")).collect();
        Ok(format!("{}:{row}", record.0))
    }

    pub fn discard_locked(&self, record: String) -> Outcome<()> {
        let (record, row) = record.split_once(':').map_or((record.as_str(), None), |(record, row)| (record, Some(row)));
        let row = row
            .map(|row| (0..row.len()).step_by(2).map(|at| row.get(at..at + 2).and_then(|pair| u8::from_str_radix(pair, 16).ok())).collect::<Option<Vec<u8>>>())
            .map(|row| row.ok_or(TesseraError::Corrupt))
            .transpose()?;
        tessera_core::inbox::discard_locked(&self.replica, id(record)?, row.as_deref())?;
        Ok(())
    }

    pub fn apply_inbox(&self) -> Outcome<Vec<InboxResult>> {
        self.with(|vault| {
            let device = device_label(&self.identity, vault);
            Ok(inbox_results(vault.apply_inbox(now_millis(), &device)?))
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn match_save(
        &self,
        domain: Option<String>,
        package_name: Option<String>,
        via_app: bool,
        title: String,
        username: Option<String>,
        password: String,
        current: Option<String>,
        signup: bool,
        changing: bool,
        picked: Option<String>,
        as_new: bool,
        verified: Vec<VerifiedHosts>,
    ) -> Outcome<SaveMatch> {
        let request = save_request(domain, package_name, via_app, title, username, password, current, signup, changing, picked, as_new, None, None, verified)?;
        self.with(|vault| {
            let found = vault.match_save(&request)?;
            Ok(SaveMatch {
                existing_id: found.entry.map(|id| id.to_string()),
                existing_title: found.title,
                reason: found.reason.to_owned(),
                related: found.related as u32,
                choice: found.choice,
            })
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn save_login(
        &self,
        domain: Option<String>,
        package_name: Option<String>,
        via_app: bool,
        title: String,
        username: Option<String>,
        password: String,
        current: Option<String>,
        signup: bool,
        changing: bool,
        picked: Option<String>,
        as_new: bool,
        update: Option<String>,
        group: Option<String>,
        verified: Vec<VerifiedHosts>,
    ) -> Outcome<SavedLogin> {
        let request = save_request(domain, package_name, via_app, title, username, password, current, signup, changing, picked, as_new, group, update, verified)?;
        self.with(|vault| {
            let outcome = vault.save_login(&request)?;
            let result = save_result(&outcome);
            Ok(SavedLogin { id: outcome.id().to_string(), title: outcome.title().to_owned(), result })
        })
    }

    pub fn change_password(&self, current: String, new: String) -> Outcome<()> {
        self.change_password_with_hidden(current, new, None)
    }

    pub fn change_password_with_hidden(&self, current: String, new: String, hidden: Option<String>) -> Outcome<()> {
        let current = Zeroizing::new(current);
        let new = Zeroizing::new(new);
        check_password(&new)?;
        let hidden = hidden.map(Zeroizing::new);
        if let Some(hidden) = &hidden {
            check_password(hidden)?;
            if hidden.as_str() == current.as_str() || hidden.as_str() == new.as_str() {
                return Err(TesseraError::Invalid { detail: "the hidden password must be different from the ordinary one".into() });
            }
        }
        let current_vault = Vault::unlock(&self.replica, current.as_bytes())?;
        let mut vault = current_vault;
        if let Some(hidden) = &hidden {
            let header = vault.header()?;
            let next = KdfParams { salt: header.kdf.salt.clone(), ..KdfParams::recommended()? };
            vault.change_password(new.as_bytes(), next)?;
            vault.create_hidden_space(new.as_bytes(), hidden.as_bytes())?;
        } else {
            vault.change_password(new.as_bytes(), KdfParams::recommended()?)?;
        }
        *lock(&self.hidden_last) = None;
        *lock(&self.vault) = Some(vault);
        Ok(())
    }

    pub fn purge_expired(&self) -> Outcome<u32> {
        self.with(|vault| Ok(vault.purge_expired(now_millis())? as u32))
    }
}

impl Tessera {
    fn sync_targets(&self, targets: Vec<Target>, files: SyncFiles) -> Outcome<SyncResult> {
        let _guard = lock(&self.syncing);
        self.publish_profile()?;
        let mut result = SyncResult::default();
        let mut reached = std::collections::BTreeSet::new();
        let mut away = Vec::new();
        let mut waiting = Vec::new();
        let newcomer = self.open_replica()?.members()?.is_newcomer(&self.identity.fingerprint(), now_millis());
        for target in targets {
            if reached.contains(&target.fingerprint) {
                continue;
            }
            let outcome = self.runtime.block_on(async {
                let mut client = tokio::time::timeout(CONNECT_TIMEOUT, PeerClient::connect(&target.address, &target.fingerprint, &self.identity))
                    .await
                    .map_err(|_| Error::Network(format!("{} did not answer", target.name)))??;
                let mut replica = self.open_replica()?;
                match files {
                    SyncFiles::All => sync::sync_with(&mut replica, &target.fingerprint, &mut client, true).await,
                    SyncFiles::None => sync::sync_with(&mut replica, &target.fingerprint, &mut client, false).await,
                    SyncFiles::Only(file) => sync::sync_file(&mut replica, &target.fingerprint, &mut client, file).await,
                }
            });
            match outcome {
                Ok(report) => {
                    result.received += report.received as u32;
                    result.sent += report.sent as u32;
                    result.files += report.files as u32;
                    reached.insert(target.fingerprint);
                }
                Err(Error::Unknown) if newcomer => waiting.push((target.fingerprint, target.name)),
                Err(error) => {
                    if matches!(error, Error::Network(_)) {
                        away.push((target.fingerprint, target.name.clone()));
                    }
                    result.failures.push(format!("{}: {error}", target.name));
                }
            }
        }
        for (fingerprint, name) in &waiting {
            if !reached.contains(fingerprint) && !result.waiting.contains(name) {
                result.waiting.push(name.clone());
            }
        }
        for (fingerprint, name) in away {
            if !reached.contains(&fingerprint) && !result.offline.contains(&name) && !result.waiting.contains(&name) {
                result.offline.push(name);
            }
        }
        result.peers = reached.len() as u32;
        result.reached = reached.into_iter().collect();
        let unlocked = lock(&self.vault).is_some();
        if !unlocked && result.received > 0 {
            let _ = inbox::maybe_decoy(&self.replica, DECOY_CHANCE);
        }
        if unlocked {
            let mut applied = Vec::new();
            self.with(|vault| {
                let device = device_label(&self.identity, vault);
                applied = inbox_results(vault.apply_inbox(now_millis(), &device)?);
                vault.tidy()?;
                Ok(())
            })?;
            result.inbox = applied;
        }
        Ok(result)
    }

    fn service(&self) -> tessera_core::Result<PeerService> {
        let replica = Arc::new(Mutex::new(self.open_replica()?));
        let events = broadcast::channel(16).0;
        Ok(PeerService::new(replica, Arc::new(Trust::new(Default::default())), self.invites.clone(), Arc::new(Codes::default()), events).with_guests(self.guests.clone()))
    }

    fn open_replica(&self) -> tessera_core::Result<Replica> {
        let journal = lock(&self.journal).clone();
        Replica::open_with_logs(&self.replica, journal.as_deref())
    }

    fn with<T>(&self, work: impl FnOnce(&mut Vault) -> Outcome<T>) -> Outcome<T> {
        let mut guard = lock(&self.vault);
        let vault = guard.as_mut().ok_or(TesseraError::Locked)?;
        match work(vault) {
            Err(TesseraError::Rekeyed) => {
                *guard = None;
                *lock(&self.hidden_last) = None;
                Err(TesseraError::Rekeyed)
            }
            other => other,
        }
    }

    fn legacy_peer(&self) -> Outcome<Option<LegacyPeer>> {
        files::read_optional(&self.legacy)?
            .map(|bytes| serde_json::from_slice(&bytes).map_err(|_| TesseraError::Corrupt))
            .transpose()
    }

    fn found(&self, password: &str, name: &str, kdf: KdfParams) -> Outcome<()> {
        self.found_with_hidden(password, None, name, kdf)
    }

    fn found_with_hidden(&self, password: &str, hidden: Option<&[u8]>, name: &str, kdf: KdfParams) -> Outcome<()> {
        if Vault::is_set_up(&self.replica)? {
            return Err(TesseraError::Invalid { detail: "This phone already holds a vault".into() });
        }
        check_password(password)?;
        let name = device_name(name)?;
        let vault = Vault::create_with_hidden(&self.replica, password.as_bytes(), hidden, kdf)?;
        *lock(&self.hidden_last) = None;
        *lock(&self.vault) = Some(vault);
        self.sign(Claim::Add { fingerprint: self.fingerprint(), name, kind: DeviceKind::Mobile }).and_then(|()| self.publish_profile()).inspect_err(|_| {
            *lock(&self.vault) = None;
            Vault::discard(&self.replica);
        })
    }

    fn export(&self, password: &str, kdf: KdfParams) -> Outcome<Vec<u8>> {
        self.with(|vault| Ok(vault.backup(password.as_bytes(), kdf, now_millis())?))
    }

    fn restore_from(&self, backup: &[u8], password: &str, name: &str, _kdf: KdfParams) -> Outcome<ImportResult> {
        if Vault::is_set_up(&self.replica)? {
            return Err(TesseraError::Invalid { detail: "This phone already holds a vault".into() });
        }
        let info = backup::info(backup)?;
        let (_, opened) = backup::open(backup, password.as_bytes())?;
        let kdf = opened.header_kdf.clone().unwrap_or(info.kdf);
        self.found(password, name, kdf)?;
        let imported = self.with(|vault| {
            let imported = vault.import(&opened)?;
            let _ = vault.restore_opaque(&opened)?;
            Ok(imported)
        });
        match imported {
            Ok(imported) => Ok(imported.into()),
            Err(error) => {
                self.lock();
                self.remove(VAULT_FILES)?;
                Err(error)
            }
        }
    }

    fn remove(&self, names: &[&str]) -> Outcome<()> {
        for name in names {
            match std::fs::remove_file(self.directory.join(name)) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                    return Err(TesseraError::Internal { detail: error.to_string() });
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn sign(&self, claim: Claim) -> Outcome<()> {
        self.with(|vault| {
            if !vault.keys().can_sign() {
                return Err(TesseraError::Invalid { detail: "Unlock with the master password to manage devices".into() });
            }
            let statement = vault.sign_claim(claim)?;
            vault.add_statements(&[statement])?;
            Ok(())
        })
    }

    fn publish_profile(&self) -> Outcome<()> {
        let mut replica = self.open_replica()?;
        let me = self.identity.fingerprint();
        let members = replica.members()?;
        let Some(member) = members.get(&me) else {
            return Ok(());
        };
        let addresses = lock(&self.serving).as_ref().map_or_else(|| member.addresses.clone(), |serving| vec![serving.address.clone()]);
        let push = lock(&self.push).clone().unwrap_or_else(|| member.push.clone());
        if member.kind == DeviceKind::Mobile && member.addresses == addresses && member.push == push && member.profile_current(now_millis()) {
            return Ok(());
        }
        let claim = Claim::Profile {
            fingerprint: me,
            kind: DeviceKind::Mobile,
            addresses,
            push,
            version: tessera_core::members::APP_VERSION,
            release: Some(tessera_core::RELEASE.to_owned()),
        };
        let statement = sign_device(claim, now_millis(), self.identity.spki(), |message| self.identity.sign(message))?;
        replica.add_statement(&statement)?;
        Ok(())
    }
}

#[uniffi::export]
pub fn password_strength(password: String) -> u8 {
    tessera_core::health::password_strength(&Zeroizing::new(password))
}

#[uniffi::export]
pub fn generator_lengths(style: Style) -> Option<GeneratorLengths> {
    let to = |value: usize| u32::try_from(value).unwrap_or(u32::MAX);
    style.kind().lengths().map(|lengths| GeneratorLengths { min: to(lengths.min), max: to(lengths.max), default: to(lengths.default) })
}

#[uniffi::export]
pub fn generator_length(style: Style, wanted: u32) -> u32 {
    u32::try_from(style.kind().length(wanted as usize)).unwrap_or(u32::MAX)
}

#[uniffi::export]
pub fn signup_style(style: Style) -> Style {
    Style::of(style.kind().for_signup())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum AutofillRole {
    Username,
    Password,
    Code,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum AutofillKind {
    Empty,
    Text,
    Number,
    Phone,
    DateTime,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum AutofillScreen {
    Signup,
    Signin,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct AutofillField {
    pub key: String,
    pub id_entry: Option<String>,
    pub hint: Option<String>,
    pub label: Option<String>,
    pub name: Option<String>,
    pub html_id: Option<String>,
    pub placeholder: Option<String>,
    pub aria_label: Option<String>,
    pub html_label: Option<String>,
    pub title: Option<String>,
    pub hints: Vec<String>,
    pub autocomplete: String,
    pub html_type: String,
    pub inputmode: String,
    pub kind: AutofillKind,
    pub masked: bool,
    pub number_password: bool,
    pub person_name_input: bool,
    pub max_length: i32,
    pub visible: bool,
    pub web: bool,
    pub multiline: bool,
    pub decimal: bool,
    pub focused: bool,
}

impl AutofillField {
    fn core(self) -> tessera_core::form::Field {
        tessera_core::form::Field {
            key: self.key,
            id_entry: self.id_entry,
            hint: self.hint,
            label: self.label,
            name: self.name,
            html_id: self.html_id,
            placeholder: self.placeholder,
            aria_label: self.aria_label,
            html_label: self.html_label,
            title: self.title,
            hints: self.hints,
            autocomplete: self.autocomplete,
            html_type: self.html_type,
            inputmode: self.inputmode,
            kind: match self.kind {
                AutofillKind::Empty => tessera_core::form::FieldKind::Empty,
                AutofillKind::Text => tessera_core::form::FieldKind::Text,
                AutofillKind::Number => tessera_core::form::FieldKind::Number,
                AutofillKind::Phone => tessera_core::form::FieldKind::Phone,
                AutofillKind::DateTime => tessera_core::form::FieldKind::DateTime,
                AutofillKind::Other => tessera_core::form::FieldKind::Other,
            },
            masked: self.masked,
            number_password: self.number_password,
            person_name_input: self.person_name_input,
            max_length: self.max_length,
            visible: self.visible,
            web: self.web,
            multiline: self.multiline,
            decimal: self.decimal,
            focused: self.focused,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct AutofillForm {
    pub fields: Vec<AutofillField>,
    pub screen: String,
    pub buttons: String,
    pub manual: bool,
    pub previous: Vec<String>,
    pub previous_modes: Vec<AutofillScreen>,
    pub place: String,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct AutofillVerdict {
    pub roles: Vec<AutofillRole>,
    pub reasons: Vec<String>,
    pub usernames: Vec<u32>,
    pub passwords: Vec<u32>,
    pub codes: Vec<u32>,
    pub fresh: Vec<u32>,
    pub login: Option<u32>,
    pub label_login: Option<String>,
    pub signup: bool,
    pub reset: bool,
    pub local_part: bool,
    pub email_code: bool,
    pub code_boxes: bool,
    pub screen: AutofillScreen,
    pub steps: u32,
    pub unknown: bool,
    pub notes: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum CheckoutPart {
    Number,
    Holder,
    Code,
    Expiry,
    Month,
    Year,
    Name,
    GivenName,
    FamilyName,
    Email,
    Phone,
    PhoneCode,
    Line1,
    Line2,
    City,
    Region,
    Postal,
    Country,
}

impl CheckoutPart {
    fn of(part: checkout::Part) -> Self {
        match part {
            checkout::Part::Number => Self::Number,
            checkout::Part::Holder => Self::Holder,
            checkout::Part::Code => Self::Code,
            checkout::Part::Expiry => Self::Expiry,
            checkout::Part::Month => Self::Month,
            checkout::Part::Year => Self::Year,
            checkout::Part::Name => Self::Name,
            checkout::Part::GivenName => Self::GivenName,
            checkout::Part::FamilyName => Self::FamilyName,
            checkout::Part::PhoneCode => Self::PhoneCode,
            checkout::Part::Email => Self::Email,
            checkout::Part::Phone => Self::Phone,
            checkout::Part::Line1 => Self::Line1,
            checkout::Part::Line2 => Self::Line2,
            checkout::Part::City => Self::City,
            checkout::Part::Region => Self::Region,
            checkout::Part::Postal => Self::Postal,
            checkout::Part::Country => Self::Country,
        }
    }

    fn core(self) -> checkout::Part {
        match self {
            Self::Number => checkout::Part::Number,
            Self::Holder => checkout::Part::Holder,
            Self::Code => checkout::Part::Code,
            Self::Expiry => checkout::Part::Expiry,
            Self::Month => checkout::Part::Month,
            Self::Year => checkout::Part::Year,
            Self::Name => checkout::Part::Name,
            Self::GivenName => checkout::Part::GivenName,
            Self::FamilyName => checkout::Part::FamilyName,
            Self::PhoneCode => checkout::Part::PhoneCode,
            Self::Email => checkout::Part::Email,
            Self::Phone => checkout::Part::Phone,
            Self::Line1 => checkout::Part::Line1,
            Self::Line2 => checkout::Part::Line2,
            Self::City => checkout::Part::City,
            Self::Region => checkout::Part::Region,
            Self::Postal => checkout::Part::Postal,
            Self::Country => checkout::Part::Country,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum CheckoutSection {
    Shipping,
    Billing,
}

#[uniffi::export]
pub fn checkout_section(text: String) -> Option<CheckoutSection> {
    checkout::section(&text).map(|section| match section {
        checkout::Section::Shipping => CheckoutSection::Shipping,
        checkout::Section::Billing => CheckoutSection::Billing,
    })
}

#[uniffi::export]
pub fn classify_checkout(fields: Vec<AutofillField>, sections: Vec<Option<CheckoutSection>>) -> Vec<Option<CheckoutPart>> {
    let fields: Vec<tessera_core::form::Field> = fields.into_iter().map(AutofillField::core).collect();
    let sections: Vec<Option<checkout::Section>> = sections
        .into_iter()
        .map(|section| {
            section.map(|section| match section {
                CheckoutSection::Shipping => checkout::Section::Shipping,
                CheckoutSection::Billing => checkout::Section::Billing,
            })
        })
        .collect();
    checkout::classify(&fields, &sections).into_iter().map(|part| part.map(CheckoutPart::of)).collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Record)]
pub struct CheckoutShape {
    pub layout: Option<ExpiryLayout>,
    pub joined: bool,
}

#[uniffi::export]
pub fn checkout_shape(part: CheckoutPart, field: AutofillField) -> CheckoutShape {
    let field = field.core();
    CheckoutShape { layout: checkout::layout(part.core(), &field).map(ExpiryLayout::of), joined: checkout::joined(part.core(), &field) }
}

#[uniffi::export]
pub fn checkout_dial_code(text: String) -> Option<String> {
    checkout::dial_code(&text)
}

#[derive(Clone, Debug, Default, PartialEq, Eq, uniffi::Record)]
pub struct CheckoutCard {
    pub number: Option<String>,
    pub holder: Option<String>,
    pub expiry: Option<String>,
    pub code: Option<String>,
    pub name: Option<String>,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub line1: Option<String>,
    pub line2: Option<String>,
    pub city: Option<String>,
    pub region: Option<String>,
    pub postal: Option<String>,
    pub country: Option<String>,
}

impl CheckoutCard {
    fn core(self) -> Zeroizing<checkout::Card> {
        Zeroizing::new(checkout::Card {
            number: self.number,
            holder: self.holder,
            expiry: self.expiry,
            code: self.code,
            name: self.name,
            email: self.email,
            phone: self.phone,
            line1: self.line1,
            line2: self.line2,
            city: self.city,
            region: self.region,
            postal: self.postal,
            country: self.country,
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, uniffi::Record)]
pub struct CheckoutPhone {
    pub autocomplete: String,
    pub hints: Vec<String>,
    pub max_length: i32,
    pub country: Option<String>,
}

#[uniffi::export]
pub fn checkout_text(part: CheckoutPart, shape: CheckoutShape, card: CheckoutCard, dial: Option<String>, keep_dial: bool, code_field: bool, phone: CheckoutPhone) -> Option<String> {
    let phone_signals = checkout::Phone { autocomplete: &phone.autocomplete, hints: &phone.hints, max_length: phone.max_length, country: phone.country.as_deref() };
    let around = checkout::Around { dial: dial.as_deref(), keep_dial, code_field, phone: phone_signals };
    checkout::text(part.core(), shape.layout.map(ExpiryLayout::core), shape.joined, &card.core(), &around)
}

#[uniffi::export]
pub fn checkout_option(part: CheckoutPart, options: Vec<String>, card: CheckoutCard) -> Option<u32> {
    let choices: Vec<checkout::Choice> = options.into_iter().map(|text| checkout::Choice { value: text.clone(), text }).collect();
    checkout::option(part.core(), &choices, &card.core()).and_then(|index| u32::try_from(index).ok())
}

#[uniffi::export]
pub fn classify_form(form: AutofillForm) -> AutofillVerdict {
    let input = tessera_core::form::Input {
        fields: form
            .fields
            .into_iter()
            .map(AutofillField::core)
            .collect(),
        screen: form.screen,
        buttons: form.buttons,
        manual: form.manual,
        previous: form.previous.iter().map(|signature| signature.split(',').map(str::to_owned).collect()).collect(),
        phone_logins: false,
        previous_modes: form
            .previous_modes
            .into_iter()
            .map(|mode| match mode {
                AutofillScreen::Signup => tessera_core::form::Screen::Signup,
                AutofillScreen::Signin => tessera_core::form::Screen::Signin,
                AutofillScreen::Unknown => tessera_core::form::Screen::Unknown,
            })
            .collect(),
        place: form.place,
    };
    let verdict = tessera_core::form::classify(&input);
    let index = |value: usize| u32::try_from(value).unwrap_or(u32::MAX);
    AutofillVerdict {
        roles: verdict
            .roles
            .into_iter()
            .map(|role| match role {
                tessera_core::form::Role::Username => AutofillRole::Username,
                tessera_core::form::Role::Password => AutofillRole::Password,
                tessera_core::form::Role::Code => AutofillRole::Code,
                tessera_core::form::Role::Other => AutofillRole::Other,
            })
            .collect(),
        reasons: verdict.reasons,
        usernames: verdict.usernames.into_iter().map(index).collect(),
        passwords: verdict.passwords.into_iter().map(index).collect(),
        codes: verdict.codes.into_iter().map(index).collect(),
        fresh: verdict.fresh.into_iter().map(index).collect(),
        login: verdict.login.map(index),
        label_login: verdict.label_login,
        signup: verdict.signup,
        reset: verdict.reset,
        local_part: verdict.local_part,
        email_code: verdict.email_code,
        code_boxes: verdict.code_boxes,
        screen: match verdict.screen {
            tessera_core::form::Screen::Signup => AutofillScreen::Signup,
            tessera_core::form::Screen::Signin => AutofillScreen::Signin,
            tessera_core::form::Screen::Unknown => AutofillScreen::Unknown,
        },
        steps: verdict.steps,
        unknown: verdict.unknown,
        notes: verdict.notes,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct NotificationCode {
    pub code: Option<String>,
    pub link: Option<String>,
    pub sender: Option<String>,
    pub service: Option<String>,
}

#[uniffi::export]
pub fn parse_sms_code(text: String) -> Option<String> {
    tessera_core::code::extract_code(&text)
}

#[uniffi::export]
pub fn parse_notification(app: String, title: String, text: String) -> NotificationCode {
    let notice = tessera_core::code::notification(&app, &title, &text);
    NotificationCode {
        code: notice.code,
        link: notice.link,
        sender: notice.sender,
        service: notice.service,
    }
}

#[uniffi::export]
pub fn split_code(code: String, boxes: u32) -> Vec<String> {
    tessera_core::code::split_code(&code, boxes as usize)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum MarkdownStyle {
    Marker,
    Heading,
    Bold,
    Italic,
    Strike,
    Code,
    Link,
    Url,
    Task,
    Rule,
    Quote,
    TableHeader,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MarkdownHighlight {
    pub style: MarkdownStyle,
    pub start: u32,
    pub end: u32,
}

#[uniffi::export]
pub fn markdown_highlights(text: String) -> Vec<MarkdownHighlight> {
    use tessera_core::markdown::Style;
    tessera_core::markdown::highlights_utf16(&text)
        .into_iter()
        .map(|highlight| MarkdownHighlight {
            style: match highlight.style {
                Style::Marker => MarkdownStyle::Marker,
                Style::Heading => MarkdownStyle::Heading,
                Style::Bold => MarkdownStyle::Bold,
                Style::Italic => MarkdownStyle::Italic,
                Style::Strike => MarkdownStyle::Strike,
                Style::Code => MarkdownStyle::Code,
                Style::Link => MarkdownStyle::Link,
                Style::Url => MarkdownStyle::Url,
                Style::Task => MarkdownStyle::Task,
                Style::Rule => MarkdownStyle::Rule,
                Style::Quote => MarkdownStyle::Quote,
                Style::TableHeader => MarkdownStyle::TableHeader,
            },
            start: u32::try_from(highlight.start).unwrap_or(u32::MAX),
            end: u32::try_from(highlight.end).unwrap_or(u32::MAX),
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MarkdownEdit {
    pub text: String,
    pub cursor: u32,
}

#[uniffi::export]
pub fn markdown_continue_list(text: String, cursor: u32) -> Option<MarkdownEdit> {
    tessera_core::markdown::continue_list_utf16(&text, cursor as usize).map(|edit| MarkdownEdit { text: edit.text, cursor: u32::try_from(edit.cursor).unwrap_or(u32::MAX) })
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct VerifiedHosts {
    pub package: String,
    pub hosts: Vec<String>,
}

fn verified_apps(verified: Vec<VerifiedHosts>) -> Vec<tessera_core::save::VerifiedApp> {
    verified.into_iter().map(|app| tessera_core::save::VerifiedApp { package: app.package, hosts: app.hosts }).collect()
}

#[uniffi::export]
pub fn totp_replacement(old_value: String, new_value: String, site: String) -> Option<TotpReplacement> {
    tessera_core::totp::replacement(&old_value, &new_value, &site).map(|found| TotpReplacement { old_account: found.old_account, new_account: found.new_account })
}

#[uniffi::export]
pub fn match_score(title: String, urls: Vec<String>, domain: Option<String>, package_name: Option<String>, via_app: bool, verified: Vec<VerifiedHosts>) -> i32 {
    let target = tessera_core::save::Target { domain, package: package_name, via_app, verified: verified_apps(verified), origin: None };
    tessera_core::save::score_urls(&title, &urls, &target)
}

#[uniffi::export]
pub fn match_belongs(urls: Vec<String>, domain: Option<String>, package_name: Option<String>, via_app: bool, verified: Vec<VerifiedHosts>) -> bool {
    let target = tessera_core::save::Target { domain, package: package_name, via_app, verified: verified_apps(verified), origin: None };
    tessera_core::save::belongs_urls(&urls, &target)
}

#[uniffi::export]
pub fn match_tokens(package_name: String) -> Vec<String> {
    tessera_core::save::tokens(&package_name)
}

#[uniffi::export]
pub fn match_app_token(host: String) -> String {
    tessera_core::save::app_token(&host)
}

#[uniffi::export]
pub fn passkey_request_rp_id(request: String, caller: PasskeyCaller) -> Option<String> {
    webauthn::request_rp_id(&request, &caller.core()).ok()
}

#[uniffi::export]
pub fn passkey_allowed(request: String) -> Vec<Vec<u8>> {
    webauthn::allowed(&request)
}

#[uniffi::export]
pub fn site_base(host: String) -> String {
    site::base(&host)
}

#[uniffi::export]
pub fn site_same(left: String, right: String) -> bool {
    site::same_site(&left, &right)
}

#[uniffi::export]
pub fn lock_choices() -> Vec<LockAfter> {
    CoreLockChoice::ALL.into_iter().map(LockAfter::of).collect()
}

#[uniffi::export]
pub fn lock_after_default() -> LockAfter {
    LockAfter::of(CoreLockChoice::DEFAULT)
}

#[uniffi::export]
pub fn lock_after_key(choice: LockAfter) -> String {
    choice.core().key().to_owned()
}

#[uniffi::export]
pub fn lock_after_minutes(choice: LockAfter) -> Option<u32> {
    choice.core().minutes()
}

#[uniffi::export]
pub fn lock_after_parse(key: String) -> Option<LockAfter> {
    CoreLockChoice::parse(&key).map(LockAfter::of)
}

#[uniffi::export]
pub fn lock_after_choose(stored: Option<String>, legacy_minutes: Option<u32>) -> LockAfter {
    LockAfter::of(CoreLockChoice::choose(stored.as_deref(), legacy_minutes))
}

#[uniffi::export]
pub fn lock_due(now: u64, last_used: u64, choice: LockAfter, events: LockEvents) -> bool {
    core_lock::due(now, last_used, choice.core(), events.into())
}

#[uniffi::export]
pub fn lock_deadline(last_used: u64, choice: LockAfter) -> Option<u64> {
    core_lock::deadline(last_used, choice.core())
}

#[uniffi::export]
pub fn fill_session_active(started: u64, touched: u64, now: u64) -> bool {
    core_lock::active(started, touched, now)
}

#[uniffi::export]
pub fn fill_session_deadline(started: u64, touched: u64) -> u64 {
    core_lock::fill_deadline(started, touched)
}

#[uniffi::export]
pub fn fill_session_ends(started: u64, touched: u64, now: u64, events: LockEvents) -> bool {
    core_lock::fill_ends(started, touched, now, events.into())
}

#[uniffi::export]
pub fn fill_same_target(open_domain: Option<String>, open_package: Option<String>, target_domain: Option<String>, target_package: Option<String>) -> bool {
    core_lock::same_target(open_domain.as_deref(), open_package.as_deref(), target_domain.as_deref(), target_package.as_deref())
}

#[derive(uniffi::Object)]
pub struct Journal(journal::Journal);

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct JournalRecord {
    pub millis: u64,
    pub area: String,
    pub message: String,
}

#[uniffi::export]
impl Journal {
    #[uniffi::constructor]
    pub fn new(folder: String) -> Arc<Self> {
        Arc::new(Self(journal::Journal::new(folder, journal::LIMIT)))
    }

    pub fn write(&self, area: String, message: String) -> Outcome<()> {
        self.0.write(&area, &message).map_err(|error| TesseraError::Internal { detail: error.to_string() })
    }

    pub fn forget_screens(&self) -> Outcome<()> {
        self.0.forget_screens().map_err(|error| TesseraError::Internal { detail: error.to_string() })
    }

    pub fn records(&self) -> Vec<JournalRecord> {
        self.0
            .records()
            .into_iter()
            .map(|record| JournalRecord { millis: record.millis, area: record.area, message: record.message })
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct CardFace {
    pub label: String,
    pub start: u32,
    pub end: u32,
}

#[uniffi::export]
pub fn card_face(number: String, icon: Option<Vec<u8>>, tile: u32) -> CardFace {
    let network = CoreCardNetwork::of(&number);
    let [start, end] = format::card_colors(network, icon.as_deref(), tile);
    CardFace { label: network.map(CoreCardNetwork::label).unwrap_or_default().to_owned(), start, end }
}

#[uniffi::export]
pub fn card_network(number: String) -> Option<CardNetwork> {
    CoreCardNetwork::of(&number).map(CardNetwork::from)
}

#[uniffi::export]
pub fn field_problem(name: String, value: String) -> Option<FieldProblem> {
    format::field_problem(&name, &value).map(FieldProblem::from)
}

#[uniffi::export]
pub fn typed_value(name: String, text: String) -> Option<String> {
    format::typed_value(&name, &text)
}

#[uniffi::export]
pub fn typed_shown(name: String, value: String) -> String {
    format::typed_shown(&name, &value)
}

#[uniffi::export]
pub fn shown_value(name: String, value: String) -> String {
    format::shown_value(&name, &value)
}

#[uniffi::export]
pub fn masked_value(name: String, value: String) -> String {
    format::masked_value(&name, &value)
}

#[uniffi::export]
pub fn parse_card_expiry(text: String) -> Option<CardExpiry> {
    Expiry::parse(&text).map(|expiry| CardExpiry { month: u32::from(expiry.month), year: u32::from(expiry.year) })
}

#[uniffi::export]
pub fn format_card_expiry(text: String, layout: ExpiryLayout) -> Option<String> {
    Expiry::parse(&text).map(|expiry| expiry.render(layout.core()))
}

#[uniffi::export]
pub fn wifi_qr_payload(ssid: String, password: String) -> String {
    let password = Zeroizing::new(password);
    format::wifi_payload(&ssid, &password).to_string()
}

const REPLICA_FILE: &str = "replica.db";
const LEGACY_FILE: &str = "peer.json";
const VAULT_FILES: &[&str] = &[REPLICA_FILE, "replica.db-wal", "replica.db-shm", "replica.db-journal", "replica.db.attempts", "joined", LEGACY_FILE];
const IDENTITY_FILE: &str = "identity.pk8";

fn check_password(password: &str) -> Outcome<()> {
    if password.chars().count() < 8 {
        return Err(TesseraError::Invalid { detail: "The master password needs at least 8 characters".into() });
    }
    Ok(())
}

const DECOY_CHANCE: f64 = 1.0 / 3.0;
const LOCK_DECOY_CHANCE: f64 = 1.0 / 2.0;

const CONNECT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(4);
const FAREWELL: std::time::Duration = std::time::Duration::from_secs(4);

fn info(member: &Member, me: &str, seen: &std::collections::BTreeMap<String, u64>, now: u64) -> PeerInfo {
    let seen = seen.get(&member.fingerprint).copied();
    PeerInfo {
        fingerprint: member.fingerprint.clone(),
        name: member.name.clone(),
        desktop: member.kind == DeviceKind::Desktop,
        addresses: member.addresses.clone(),
        this: member.fingerprint == me,
        seen,
        release: member.release.clone(),
        protocol: member.version,
        last_seen: member.last_seen(seen, now),
        behind: member.behind(),
        outdated: member.outdated(),
        silent: member.silent(seen, now),
        twin: None,
    }
}

fn entry(
    item: &Item,
    groups: &[tessera_core::Group],
    used: &std::collections::BTreeMap<tessera_core::Id, u64>,
    keys: &std::collections::BTreeMap<(tessera_core::Id, Vec<u8>), u64>,
) -> Option<Entry> {
    let all = passkeys(item, keys);
    let kind = Kind::of(item.kind)?;
    let group = item.group().and_then(|id| groups.iter().find(|group| group.id == id));
    let modified = item
        .fields
        .values()
        .map(|field| field.stamp.millis)
        .chain(item.attachments.values().map(|attachment| attachment.stamp.millis))
        .max()
        .unwrap_or(item.created.millis);
    Some(Entry {
        id: item.id.to_string(),
        kind,
        title: item.value(field::TITLE).unwrap_or_default().to_owned(),
        username: item.value(field::USERNAME).map(str::to_owned),
        urls: item
            .value(field::URLS)
            .map(|urls| urls.lines().map(str::trim).filter(|url| !url.is_empty()).map(str::to_owned).collect())
            .unwrap_or_default(),
        group_id: group.map(|group| group.id.to_string()),
        group_name: group.map(|group| group.name.clone()),
        has_password: item.value(field::PASSWORD).is_some(),
        has_totp: item.value(field::TOTP).is_some(),
        totp_period: item.value(field::TOTP).and_then(|uri| Totp::parse(uri).ok()).map(|totp| totp.period),
        attachments: item.live_attachments().count() as u32,
        modified,
        trashed: item.trashed_at(),
        used: used.get(&item.id).copied(),
        tags: item.tags().into_iter().map(Tag::from).collect(),
        passkey: all.first().cloned(),
        passkeys: all,
    })
}

fn credential(text: &str) -> Outcome<Vec<u8>> {
    webauthn::decode(text).filter(|credential| !credential.is_empty()).ok_or_else(|| TesseraError::Invalid { detail: "the passkey id is not valid".into() })
}

fn passkeys(item: &Item, keys: &std::collections::BTreeMap<(tessera_core::Id, Vec<u8>), u64>) -> Vec<EntryPasskey> {
    webauthn::Passkey::all(item)
        .into_iter()
        .filter_map(|passkey| {
            let added = webauthn::added_for(item, &passkey.credential_id)?;
            Some(EntryPasskey {
                used: keys.get(&(item.id, passkey.credential_id.clone())).copied(),
                credential_id: webauthn::encode(&passkey.credential_id),
                rp: passkey.rp_id,
                user_name: passkey.user_name,
                discoverable: passkey.discoverable,
                added: added.millis,
                updated: added.updated,
                label: passkey.label,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_throttled_unlock_keeps_its_wait_and_does_not_call_the_right_password_wrong() {
        let directory = tempfile::TempDir::new().unwrap();
        let tessera = Tessera::new(directory.path().to_string_lossy().into_owned()).unwrap();
        let kdf = KdfParams::with_cost(KdfParams::MIN_MEMORY_KIB, KdfParams::MIN_ITERATIONS, 1).unwrap();
        drop(Vault::create(&tessera.replica, b"correct horse battery", kdf).unwrap());
        assert!(matches!(tessera.unlock("wrong".into()), Err(TesseraError::WrongPassword)));
        assert!(matches!(tessera.unlock("wrong".into()), Err(TesseraError::WrongPassword)));
        assert!(matches!(tessera.unlock("wrong".into()), Err(TesseraError::Throttled { seconds: 5 })));
        assert!(
            matches!(tessera.unlock("correct horse battery".into()), Err(TesseraError::Throttled { seconds }) if seconds == 5),
            "the correct password during the wait is throttled, not called wrong"
        );
    }

    #[test]
    fn checking_the_master_password_to_reveal_a_field_is_throttled_too() {
        let directory = tempfile::TempDir::new().unwrap();
        let tessera = Tessera::new(directory.path().to_string_lossy().into_owned()).unwrap();
        let kdf = KdfParams::with_cost(KdfParams::MIN_MEMORY_KIB, KdfParams::MIN_ITERATIONS, 1).unwrap();
        drop(Vault::create(&tessera.replica, b"correct horse battery", kdf).unwrap());
        tessera.unlock("correct horse battery".into()).unwrap();
        assert!(matches!(tessera.check_password("wrong".into()), Err(TesseraError::WrongPassword)));
        assert!(matches!(tessera.check_password("wrong".into()), Err(TesseraError::WrongPassword)));
        assert!(matches!(tessera.check_password("wrong".into()), Err(TesseraError::Throttled { seconds: 5 })));
        assert!(
            matches!(tessera.check_password("correct horse battery".into()), Err(TesseraError::Throttled { seconds }) if seconds == 5),
            "the quick check shares the throttle with unlock"
        );
    }

    #[test]
    fn serving_starts_and_stops_without_churning_the_profile() {
        let directory = tempfile::TempDir::new().unwrap();
        let tessera = Tessera::new(directory.path().to_string_lossy().into_owned()).unwrap();
        let kdf = KdfParams::with_cost(KdfParams::MIN_MEMORY_KIB, KdfParams::MIN_ITERATIONS, 1).unwrap();
        let mut vault = Vault::create(&tessera.replica, b"correct horse battery", kdf).unwrap();
        let add = Claim::Add { fingerprint: tessera.fingerprint(), name: "Pixel".into(), kind: DeviceKind::Mobile };
        let statement = vault.sign_claim(add).unwrap();
        vault.add_statements(&[statement]).unwrap();
        let (done, finished) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            let address = tessera.serve("127.0.0.1".into()).unwrap();
            assert!(address.starts_with("127.0.0.1:"));
            assert_eq!(tessera.serve("127.0.0.1".into()).unwrap(), address);
            let mine = |tessera: &Tessera| tessera.peers().unwrap().into_iter().find(|peer| peer.this).unwrap();
            let me = mine(&tessera);
            assert_eq!(me.addresses, std::slice::from_ref(&address));
            assert_eq!((me.release.as_deref(), me.protocol), (Some(tessera_core::RELEASE), tessera_core::members::APP_VERSION), "the phone publishes its release");
            assert!(me.last_seen.is_some() && !me.behind && !me.outdated && !me.silent, "{me:?}");
            let stranger = Tessera::new(tempfile::TempDir::new().unwrap().path().to_string_lossy().into_owned()).unwrap();
            let target = |fingerprint: String| Target { fingerprint, name: "Pixel".into(), address: address.clone() };
            assert!(stranger.reachable(target(tessera.fingerprint())), "the phone answers while it listens");
            assert!(!stranger.reachable(target(stranger.fingerprint())), "a device with another key at that address is not the one we look for");
            tessera.set_push_token(Some("token".into())).unwrap();
            tessera.stop_serving();
            let quiet = (0..50).any(|_| {
                std::thread::sleep(std::time::Duration::from_millis(100));
                !stranger.reachable(target(tessera.fingerprint()))
            });
            assert!(quiet, "nobody answers once the phone stops listening");
            assert_eq!(mine(&tessera).addresses, std::slice::from_ref(&address), "a pause in the background keeps the last address instead of signing a new profile");
            tessera.unlock("correct horse battery".into()).unwrap();
            assert!(tessera.invite(None).is_err(), "inviting needs the phone to listen");
            done.send(()).unwrap();
        });
        finished.recv_timeout(std::time::Duration::from_secs(30)).expect("serving must never deadlock");
        worker.join().unwrap();
    }

    #[test]
    fn a_phone_scans_the_code_of_a_new_phone_and_adds_it() {
        let kdf = KdfParams::with_cost(KdfParams::MIN_MEMORY_KIB, KdfParams::MIN_ITERATIONS, 1).unwrap();
        let folder = |directory: &tempfile::TempDir| Tessera::new(directory.path().to_string_lossy().into_owned()).unwrap();
        let (one, two) = (tempfile::TempDir::new().unwrap(), tempfile::TempDir::new().unwrap());
        let (first, second) = (folder(&one), folder(&two));
        first.found("correct horse battery", "Pixel", kdf).unwrap();
        second.join_start("Pixel 2".into()).unwrap();
        let Some(link) = second.join_status().unwrap().link else {
            return;
        };
        assert_eq!(first.code_owner(link.clone()).unwrap(), CodeOwner::NewDevice);
        assert!(second.guest_expect(link.clone()).is_err(), "a device without a vault adds nobody");
        let tag = first.guest_expect(link).unwrap();
        assert_eq!(second.join_tags(), [tag]);
        let wait = |what: &str, ready: &dyn Fn() -> bool| {
            assert!((0..300).any(|_| {
                std::thread::sleep(std::time::Duration::from_millis(100));
                ready()
            }), "{what}");
        };
        wait("the new phone names the one that answered", &|| second.join_status().unwrap().host.as_deref() == Some("Pixel"));
        assert_eq!(second.join_status().unwrap().stage, JoinStage::Confirm);
        wait("the first phone asks by name", &|| first.guest_status().is_some_and(|guest| guest.stage == GuestStage::Asking && guest.name == "Pixel 2" && !guest.desktop));
        first.guest_answer(true).unwrap();
        wait("the vault arrives", &|| second.join_status().unwrap().stage == JoinStage::Joined);
        wait("the first phone sees it", &|| first.guest_status().unwrap().stage == GuestStage::Joined);
        assert_eq!(second.joined_through().as_deref(), Some("Pixel"));
        second.join_stop();
        second.unlock("correct horse battery".into()).unwrap();
        assert!(second.joined_through().is_none() && second.join_leave().is_err(), "an opened vault is not left by starting over");
        assert_eq!(first.peers().unwrap().len(), 2);
    }

    fn without_signer(secret: &[u8]) -> Vec<u8> {
        let count = u32::from_be_bytes(secret[7..11].try_into().unwrap()) as usize;
        secret[..11 + count * 36].to_vec()
    }

    #[test]
    fn a_fingerprint_from_before_the_signing_key_adds_and_removes_devices_after_one_password() {
        let kdf = KdfParams::with_cost(KdfParams::MIN_MEMORY_KIB, KdfParams::MIN_ITERATIONS, 1).unwrap();
        let folder = |directory: &tempfile::TempDir| Tessera::new(directory.path().to_string_lossy().into_owned()).unwrap();
        let (one, two) = (tempfile::TempDir::new().unwrap(), tempfile::TempDir::new().unwrap());
        let (first, second) = (folder(&one), folder(&two));
        first.found("correct horse battery", "Pixel", kdf).unwrap();
        assert!(!first.needs_password_once().unwrap());
        let old = without_signer(&first.key_secret().unwrap());
        first.unlock_with_secret(old.clone()).unwrap();
        assert!(first.needs_password_once().unwrap());
        assert!(matches!(first.leave_unlocked(), Err(TesseraError::Invalid { .. })));
        assert!(matches!(first.leave_with_secret(old), Err(TesseraError::Invalid { .. })));

        second.join_start("Laptop".into()).unwrap();
        let Some(link) = second.join_status().unwrap().link else {
            return;
        };
        let wait = |what: &str, ready: &dyn Fn() -> bool| {
            assert!((0..300).any(|_| {
                std::thread::sleep(std::time::Duration::from_millis(100));
                ready()
            }), "{what}");
        };
        let asking = || first.guest_status().is_some_and(|guest| guest.stage == GuestStage::Asking);
        first.guest_expect(link.clone()).unwrap();
        wait("the first phone asks", &asking);
        assert!(matches!(first.guest_answer(true), Err(TesseraError::Invalid { .. })), "a missing signing key is no changed password");
        assert!(first.is_unlocked() && asking(), "the failed answer leaves the question open");
        assert_eq!(second.join_status().unwrap().stage, JoinStage::Confirm, "the new device hears of no refusal");

        assert!(matches!(first.confirm_password("wrong".into()), Err(TesseraError::WrongPassword)));
        assert!(first.is_unlocked() && first.needs_password_once().unwrap());
        first.confirm_password("correct horse battery".into()).unwrap();
        assert!(!first.needs_password_once().unwrap());
        first.guest_answer(true).unwrap();
        wait("the vault arrives", &|| second.join_status().unwrap().stage == JoinStage::Joined);

        let renewed = first.key_secret().unwrap();
        first.lock();
        assert!(first.needs_password_once().is_err() && first.confirm_password("correct horse battery".into()).is_err(), "a closed vault is not opened by the way");
        assert!(!first.is_unlocked());
        first.unlock_with_secret(renewed).unwrap();
        assert!(!first.needs_password_once().unwrap());
        first.rename_device(second.fingerprint(), "Work laptop".into()).unwrap();
        first.remove_device(second.fingerprint()).unwrap();
        assert_eq!(first.peers().unwrap().len(), 1);
    }

    #[test]
    fn a_phone_that_closes_the_question_unanswered_has_not_refused() {
        let kdf = KdfParams::with_cost(KdfParams::MIN_MEMORY_KIB, KdfParams::MIN_ITERATIONS, 1).unwrap();
        let folder = |directory: &tempfile::TempDir| Tessera::new(directory.path().to_string_lossy().into_owned()).unwrap();
        let (one, two) = (tempfile::TempDir::new().unwrap(), tempfile::TempDir::new().unwrap());
        let (first, second) = (folder(&one), folder(&two));
        first.found("correct horse battery", "Pixel", kdf).unwrap();
        second.join_start("Laptop".into()).unwrap();
        let Some(link) = second.join_status().unwrap().link else {
            return;
        };
        first.guest_expect(link).unwrap();
        let noted = || (0..300).find_map(|_| {
            std::thread::sleep(std::time::Duration::from_millis(100));
            let status = second.join_status().unwrap();
            if status.stage == JoinStage::Confirm {
                first.guest_stop();
            }
            status.note
        });
        assert!(matches!(noted(), Some(JoinNote::Lost)));
    }

    #[test]
    fn a_phone_starts_its_own_vault_and_brings_in_another_phone() {
        let kdf = || KdfParams::with_cost(KdfParams::MIN_MEMORY_KIB, KdfParams::MIN_ITERATIONS, 1).unwrap();
        let folder = |directory: &tempfile::TempDir| Tessera::new(directory.path().to_string_lossy().into_owned()).unwrap();
        let (one, two) = (tempfile::TempDir::new().unwrap(), tempfile::TempDir::new().unwrap());
        let first = folder(&one);
        assert!(matches!(first.found("short", "Pixel", kdf()), Err(TesseraError::Invalid { .. })));
        assert!(matches!(first.found("correct horse battery", " ", kdf()), Err(TesseraError::Invalid { .. })));
        assert!(!first.is_set_up().unwrap(), "a refused vault leaves nothing behind");

        first.found("correct horse battery", "Pixel", kdf()).unwrap();
        assert!(first.is_set_up().unwrap() && first.is_unlocked());
        let me = first.peers().unwrap().into_iter().find(|peer| peer.this).unwrap();
        assert_eq!((me.name.as_str(), me.desktop), ("Pixel", false));
        assert!(matches!(first.found("correct horse battery", "Pixel", kdf()), Err(TesseraError::Invalid { .. })));
        let title = FieldValue { name: field::TITLE.into(), value: Some("Mail".into()), protected: false };
        let password = FieldValue { name: field::PASSWORD.into(), value: Some("secret".into()), protected: true };
        first.create(Kind::Login, vec![title, password], None).unwrap();

        let address = first.serve("127.0.0.1".into()).unwrap();
        let link = first.invite(Some("Pixel 2".into())).unwrap().link;
        let second = folder(&two);
        second.pair(link, "Pixel 2".into(), Some(address)).unwrap();
        first.stop_serving();
        second.unlock("correct horse battery".into()).unwrap();
        assert_eq!(second.entries().unwrap().iter().map(|entry| entry.title.as_str()).collect::<Vec<_>>(), ["Mail"]);
        let names: Vec<String> = second.peers().unwrap().into_iter().map(|peer| peer.name).collect();
        assert!(names.contains(&"Pixel".to_owned()) && names.contains(&"Pixel 2".to_owned()), "{names:?}");

        let mail = second.entries().unwrap()[0].id.clone();
        let copy = FieldValue { name: field::TITLE.into(), value: Some(" MAIL".into()), protected: false };
        assert!(matches!(second.create(Kind::Login, vec![copy], None), Err(TesseraError::Duplicate { id }) if id == mail));
        let shop = FieldValue { name: field::TITLE.into(), value: Some("Shop".into()), protected: false };
        let password = FieldValue { name: field::PASSWORD.into(), value: Some("secret".into()), protected: true };
        let shop = second.create(Kind::Login, vec![shop, password], None).unwrap();
        let value = |name: &str, value: &str, protected: bool| FieldValue { name: name.into(), value: Some(value.into()), protected };
        let passkey = vec![
            value(field::PASSKEY_RP, "shop.test", false),
            value(field::PASSKEY_ID, "AAEC", false),
            value(field::PASSKEY_USER, "dXNlcg", false),
            value(field::PASSKEY_NAME, "me@shop.test", false),
            value(field::PASSKEY_KEY, "AQID", true),
        ];
        second.update(shop.clone(), passkey).unwrap();
        let passkeys: Vec<Option<(String, String, String, bool, bool, bool)>> = second
            .entries()
            .unwrap()
            .into_iter()
            .map(|entry| entry.passkey.map(|passkey| (passkey.rp, passkey.credential_id, passkey.user_name, passkey.discoverable, passkey.updated, passkey.added > 0)))
            .collect();
        assert_eq!(
            passkeys,
            [None, Some(("shop.test".into(), "AAEC".into(), "me@shop.test".into(), true, false, true))],
            "a passkey is listed without its private key, so a locked phone can still offer it, with the day it was added"
        );
        let more = vec![
            value("passkey.AAED.rp", "shop.test", false),
            value("passkey.AAED.id", "AAED", false),
            value("passkey.AAED.user", "dXNlcg", false),
            value("passkey.AAED.name", "me@shop.test", false),
            value("passkey.AAED.key", "AQIE", false),
            value("passkey.AAED.discoverable", "false", false),
        ];
        second.update(shop.clone(), more).unwrap();
        second.name_passkey(shop.clone(), "AAED".into(), "Second step".into()).unwrap();
        let keys = |phone: &Tessera| phone.entries().unwrap().into_iter().find(|entry| entry.id == shop).unwrap().passkeys;
        let listed: Vec<(String, String, bool)> = keys(&second).into_iter().map(|passkey| (passkey.credential_id, passkey.label, passkey.discoverable)).collect();
        assert_eq!(listed, [("AAEC".into(), String::new(), true), ("AAED".into(), "Second step".into(), false)], "every key of the entry is listed in the order it was added");
        let fields = second.item(shop.clone()).unwrap().fields;
        assert!(fields.iter().find(|field| field.name == "passkey.AAED.key").is_some_and(|field| field.protected), "a second private key is a secret even when a client forgets to say so");
        assert!(matches!(second.remove_passkey(shop.clone(), "not base64!".into()), Err(TesseraError::Invalid { .. })));
        second.remove_passkey(shop.clone(), "AAEC".into()).unwrap();
        let left = second.entries().unwrap().into_iter().find(|entry| entry.id == shop).unwrap();
        assert_eq!((left.passkeys.len(), left.passkey.map(|passkey| passkey.credential_id)), (1, Some("AAED".into())), "the remaining key is still offered");
        let health = second.health().unwrap();
        let reused: Vec<Vec<&str>> = health.reused.iter().map(|group| group.iter().map(|entry| entry.id.as_str()).collect()).collect();
        assert_eq!(reused, [[mail.as_str(), shop.as_str()]]);
        assert_eq!(health.weak.iter().map(|weak| weak.title.as_str()).collect::<Vec<_>>(), ["Mail", "Shop"]);
    }

    #[test]
    fn a_backup_restores_an_independent_vault_and_merges_into_one_in_use() {
        let kdf = || KdfParams::with_cost(KdfParams::MIN_MEMORY_KIB, KdfParams::MIN_ITERATIONS, 1).unwrap();
        let folder = |directory: &tempfile::TempDir| Tessera::new(directory.path().to_string_lossy().into_owned()).unwrap();
        let title = |value: &str| FieldValue { name: field::TITLE.into(), value: Some(value.into()), protected: false };
        let (one, two, three) = (tempfile::TempDir::new().unwrap(), tempfile::TempDir::new().unwrap(), tempfile::TempDir::new().unwrap());
        let source = folder(&one);
        source.found("correct horse battery", "Pixel", kdf()).unwrap();
        source.create(Kind::Note, vec![title("Recovery codes")], None).unwrap();
        assert!(matches!(source.export("wrong horse battery", kdf()), Err(TesseraError::WrongPassword)));
        let backup = source.export("correct horse battery", kdf()).unwrap();
        assert!(source.backup_created(backup.clone()).unwrap() > 0);
        assert!(matches!(source.backup_created(b"not a backup".to_vec()), Err(TesseraError::Invalid { .. })));

        let fresh = folder(&two);
        assert!(matches!(fresh.restore_from(&backup, "wrong horse battery", "Pixel 9", kdf()), Err(TesseraError::WrongPassword)));
        assert!(!fresh.is_set_up().unwrap(), "a failed restore leaves the phone untouched");
        let restored = fresh.restore_from(&backup, "correct horse battery", "Pixel 9", kdf()).unwrap();
        assert_eq!(restored, ImportResult { added: 1, merged: 0, skipped: 0 });
        assert!(fresh.is_unlocked());
        assert_eq!(fresh.entries().unwrap().iter().map(|entry| entry.title.as_str()).collect::<Vec<_>>(), ["Recovery codes"]);
        let devices: Vec<String> = fresh.peers().unwrap().into_iter().map(|peer| peer.name).collect();
        assert_eq!(devices, ["Pixel 9"], "the restored vault starts with this phone alone");
        assert!(matches!(fresh.restore_from(&backup, "correct horse battery", "Pixel 9", kdf()), Err(TesseraError::Invalid { .. })));

        let busy = folder(&three);
        busy.found("another master password", "Laptop", kdf()).unwrap();
        busy.create(Kind::Note, vec![title("Shopping")], None).unwrap();
        assert!(matches!(busy.import_backup(backup.clone(), "another master password".into()), Err(TesseraError::WrongPassword)));
        assert_eq!(busy.import_backup(backup.clone(), "correct horse battery".into()).unwrap().added, 1);
        assert_eq!(busy.import_backup(backup, "correct horse battery".into()).unwrap().added, 0);
        let mut titles: Vec<String> = busy.entries().unwrap().into_iter().map(|entry| entry.title).collect();
        titles.sort();
        assert_eq!(titles, ["Recovery codes", "Shopping"]);
    }

    #[test]
    fn a_vault_that_cannot_be_finished_leaves_the_phone_ready_to_try_again() {
        let kdf = || KdfParams::with_cost(KdfParams::MIN_MEMORY_KIB, KdfParams::MIN_ITERATIONS, 1).unwrap();
        for written in 0..3 {
            let directory = tempfile::TempDir::new().unwrap();
            let tessera = Tessera::new(directory.path().to_string_lossy().into_owned()).unwrap();
            assert!(!tessera.is_set_up().unwrap());
            rusqlite::Connection::open(&tessera.replica)
                .unwrap()
                .execute_batch(&format!(
                    "CREATE TRIGGER full BEFORE INSERT ON statements WHEN (SELECT count(*) FROM statements) = {written} BEGIN SELECT RAISE(ABORT, 'the disk is full'); END;"
                ))
                .unwrap();
            assert!(tessera.found("correct horse battery", "Pixel", kdf()).is_err(), "{written}");
            assert!(!tessera.is_unlocked() && !tessera.is_set_up().unwrap(), "nothing half made is left after {written} statements");
            tessera.found("correct horse battery", "Pixel", kdf()).unwrap();
            assert_eq!(tessera.peers().unwrap().len(), 1);
        }
    }

    #[test]
    fn a_large_import_made_on_another_device_is_read_and_undone_whole() {
        let kdf = || KdfParams::with_cost(KdfParams::MIN_MEMORY_KIB, KdfParams::MIN_ITERATIONS, 1).unwrap();
        let folder = |directory: &tempfile::TempDir| Tessera::new(directory.path().to_string_lossy().into_owned()).unwrap();
        let (one, two) = (tempfile::TempDir::new().unwrap(), tempfile::TempDir::new().unwrap());
        let (first, second) = (folder(&one), folder(&two));
        first.found("correct horse battery", "Laptop", kdf()).unwrap();
        let mut csv = "name,url,username,password,note\r\n".to_owned();
        for index in 0..2500 {
            csv.push_str(&format!("Site {index},https://site{index}.example,user{index},pass-{index},\"first\r\nsecond\"\r\n"));
        }
        let imported = first.import_file(ImportFormat::ChromeCsv, csv.into_bytes(), None, None, Placement::Group, Some("Chrome".into()), ImportChoices::default()).unwrap();
        assert_eq!(imported.added, 2500);
        let address = first.serve("127.0.0.1".into()).unwrap();
        let link = first.invite(Some("Pixel".into())).unwrap().link;
        second.pair(link, "Pixel".into(), Some(address)).unwrap();
        first.stop_serving();
        second.unlock("correct horse battery".into()).unwrap();
        let journal = second.activity().unwrap();
        assert_eq!((journal[0].device.as_str(), journal[0].entries.len()), ("Laptop", 2500));
        let entry = second.entries().unwrap()[0].id.clone();
        let notes = second.item(entry).unwrap().fields.into_iter().find(|field| field.name == field::NOTES).unwrap();
        assert_eq!(notes.value, "first\nsecond", "line breaks of Windows are read as line breaks");
        assert_eq!(second.undo_preview_import(imported.activity.clone()).unwrap().entries, 2500);
        assert_eq!(second.undo_import(imported.activity).unwrap(), 2500);
        assert!(second.entries().unwrap().is_empty() && second.groups().unwrap().is_empty());
        let trashed: Vec<String> = second.trashed().unwrap().into_iter().map(|entry| entry.id).collect();
        second.restore(trashed[0].clone()).unwrap();
        second.purge(trashed[1].clone()).unwrap();
        assert_eq!(second.purge_many(trashed.clone()).unwrap(), 2498);
        assert!(second.trashed().unwrap().is_empty());
        assert_eq!(second.entries().unwrap().iter().map(|entry| &entry.id).collect::<Vec<_>>(), [&trashed[0]], "an entry restored meanwhile stays");
    }

    #[test]
    fn two_devices_of_one_name_are_told_apart_and_still_asked_about() {
        let kdf = || KdfParams::with_cost(KdfParams::MIN_MEMORY_KIB, KdfParams::MIN_ITERATIONS, 1).unwrap();
        let folder = |directory: &tempfile::TempDir| Tessera::new(directory.path().to_string_lossy().into_owned()).unwrap();
        let directories = [(); 3].map(|()| tempfile::TempDir::new().unwrap());
        let [first, second, third] = [0, 1, 2].map(|index| folder(&directories[index]));
        first.found("correct horse battery", "Pixel", kdf()).unwrap();
        let address = first.serve("127.0.0.1".into()).unwrap();
        for phone in [&second, &third] {
            std::thread::sleep(std::time::Duration::from_millis(5));
            phone.pair(first.invite(Some("Galaxy".into())).unwrap().link, "Galaxy".into(), Some(address.clone())).unwrap();
        }
        first.stop_serving();
        let peers = first.peers().unwrap();
        let of = |phone: &Tessera| peers.iter().find(|peer| peer.fingerprint == phone.fingerprint()).unwrap();
        assert_eq!([of(&second), of(&third)].map(|peer| peer.name.as_str()), ["Galaxy", "Galaxy 2"]);
        assert_eq!(of(&third).twin, Some(second.fingerprint()), "the question whether it is the same device compares the names that were given");
        assert_eq!(of(&second).twin, None);
    }

    #[test]
    fn a_reset_phone_leaves_the_device_list_and_comes_back_as_a_new_device() {
        let kdf = || KdfParams::with_cost(KdfParams::MIN_MEMORY_KIB, KdfParams::MIN_ITERATIONS, 1).unwrap();
        let folder = |directory: &tempfile::TempDir| Tessera::new(directory.path().to_string_lossy().into_owned()).unwrap();
        let (one, two) = (tempfile::TempDir::new().unwrap(), tempfile::TempDir::new().unwrap());
        let first = folder(&one);
        first.found("correct horse battery", "Pixel", kdf()).unwrap();
        let address = first.serve("127.0.0.1".into()).unwrap();
        let link = first.invite(Some("Pixel 2".into())).unwrap().link;
        let second = folder(&two);
        second.pair(link, "Pixel 2".into(), Some(address.clone())).unwrap();
        let old = second.fingerprint();
        let target = Target { fingerprint: first.fingerprint(), name: "Pixel".into(), address };

        assert!(matches!(second.leave("wrong horse battery".into()), Err(TesseraError::WrongPassword)));
        second.leave("correct horse battery".into()).unwrap();
        second.sync(vec![target]).unwrap();
        first.stop_serving();
        let names: Vec<String> = first.peers().unwrap().into_iter().map(|peer| peer.name).collect();
        assert_eq!(names, ["Pixel"], "the first phone learns that the second one left");

        second.wipe().unwrap();
        let left: Vec<_> = std::fs::read_dir(two.path()).unwrap().map(|entry| entry.unwrap().file_name()).collect();
        assert!(left.is_empty(), "nothing of the old vault or key is left: {left:?}");
        assert!(!second.is_set_up().unwrap());
        let again = folder(&two);
        assert_ne!(again.fingerprint(), old, "the phone joins anywhere as a new device");
    }

    #[test]
    fn a_switched_off_device_is_reported_offline_and_not_as_a_failure_to_act_on() {
        let kdf = || KdfParams::with_cost(KdfParams::MIN_MEMORY_KIB, KdfParams::MIN_ITERATIONS, 1).unwrap();
        let folder = |directory: &tempfile::TempDir| Tessera::new(directory.path().to_string_lossy().into_owned()).unwrap();
        let (one, two) = (tempfile::TempDir::new().unwrap(), tempfile::TempDir::new().unwrap());
        let first = folder(&one);
        first.found("correct horse battery", "Workstation", kdf()).unwrap();
        let address = first.serve("127.0.0.1".into()).unwrap();
        let link = first.invite(Some("Pixel".into())).unwrap().link;
        let second = folder(&two);
        second.pair(link, "Pixel".into(), Some(address.clone())).unwrap();
        let target = Target { fingerprint: first.fingerprint(), name: "Workstation".into(), address };
        let gone = Target { address: "127.0.0.1:1".into(), ..target.clone() };

        let both = second.sync_with_files(vec![gone.clone(), target.clone()], false).unwrap();
        assert_eq!((both.peers, both.offline.len()), (1, 0), "a device reached at another address is not offline");
        first.stop_serving();
        let off = second.sync_with_files(vec![target, gone], false).unwrap();
        assert_eq!(off.peers, 0);
        assert_eq!(off.offline, ["Workstation"], "the device is named once however many addresses failed");
        assert_eq!(off.failures.len(), 2, "the transport text stays for the log");
    }

    #[test]
    fn searching_entries_reads_their_group_tags_translations_and_last_use() {
        let entry = |title: &str, username: Option<&str>, group: Option<&str>, tags: Vec<Tag>, used: Option<u64>| Entry {
            id: title.into(),
            kind: Kind::Login,
            title: title.into(),
            username: username.map(Into::into),
            urls: vec![format!("https://{}.example", title.to_lowercase())],
            group_id: group.map(Into::into),
            group_name: group.map(Into::into),
            has_password: true,
            has_totp: false,
            totp_period: None,
            attachments: 0,
            modified: 1,
            trashed: None,
            used,
            tags,
            passkey: None,
            passkeys: Vec::new(),
        };
        let entries = vec![
            entry("Gmail", Some("xoreodor@gmail.com"), None, vec![], None),
            entry("Visa", None, Some("Money"), vec![Tag::Card], None),
            entry("Mail", Some("me"), None, vec![], Some(9_000)),
        ];
        let directory = tempfile::TempDir::new().unwrap();
        let tessera = Tessera::new(directory.path().to_string_lossy().into_owned()).unwrap();
        tessera.found("correct horse battery", "Pixel", KdfParams::with_cost(KdfParams::MIN_MEMORY_KIB, KdfParams::MIN_ITERATIONS, 1).unwrap()).unwrap();
        let titles = |query: &str, labels: Vec<TagLabel>| -> Vec<String> {
            tessera.search_entries(entries.clone(), query.into(), labels, 10_000).unwrap().into_iter().map(|entry| entry.title).collect()
        };
        assert_eq!(titles("gm xore", vec![]), ["Gmail"]);
        assert_eq!(titles("money", vec![]), ["Visa"]);
        assert_eq!(titles("карта", vec![TagLabel { tag: Tag::Card, label: "Карта".into() }]), ["Visa"]);
        assert_eq!(titles("", vec![]), ["Mail", "Gmail", "Visa"]);
    }

    #[test]
    fn searching_by_the_note_body_reads_the_vault_and_skips_protected_notes() {
        let directory = tempfile::TempDir::new().unwrap();
        let tessera = Tessera::new(directory.path().to_string_lossy().into_owned()).unwrap();
        tessera.found("correct horse battery", "Pixel", KdfParams::with_cost(KdfParams::MIN_MEMORY_KIB, KdfParams::MIN_ITERATIONS, 1).unwrap()).unwrap();
        let note = tessera
            .create(
                Kind::Note,
                vec![
                    FieldValue { name: "title".into(), value: Some("Trip".into()), protected: false },
                    FieldValue { name: "notes".into(), value: Some("# Rome\nBook the Colosseum tour".into()), protected: false },
                ],
                None,
            )
            .unwrap();
        let _secret = tessera
            .create(
                Kind::Note,
                vec![
                    FieldValue { name: "title".into(), value: Some("Secret".into()), protected: false },
                    FieldValue { name: "notes".into(), value: Some("the pantry code is hiddenword".into()), protected: true },
                ],
                None,
            )
            .unwrap();
        let entries = tessera.entries().unwrap();
        let note_entry = entries.iter().find(|entry| entry.id == note).expect("the new note is listed");
        assert_eq!((note_entry.kind, note_entry.title.as_str()), (Kind::Note, "Trip"));
        let found = tessera.search_entries(entries.clone(), "colosseum".into(), vec![], 10_000).unwrap();
        assert_eq!(found.iter().map(|entry| entry.title.as_str()).collect::<Vec<_>>(), ["Trip"], "a word in the note body finds the note");
        let hidden = tessera.search_entries(entries.clone(), "hiddenword".into(), vec![], 10_000).unwrap();
        assert!(hidden.is_empty(), "a protected note body is not searchable");
        let details = tessera.item(note).unwrap();
        assert!(details.markdown, "the resolved markdown state is exposed");
    }
    #[test]
    fn a_onepassword_export_detects_and_imports_through_the_ffi() {
        let kdf = || KdfParams::with_cost(KdfParams::MIN_MEMORY_KIB, KdfParams::MIN_ITERATIONS, 1).unwrap();
        let directory = tempfile::TempDir::new().unwrap();
        let tessera = Tessera::new(directory.path().to_string_lossy().into_owned()).unwrap();
        tessera.found("correct horse battery", "Pixel", kdf()).unwrap();
        let pux = include_bytes!("../../core/tests/fixtures/onepassword.1pux");
        assert_eq!(tessera.detect_format("renamed.bin".into(), pux.to_vec()), Some(ImportFormat::OnePux));
        assert_eq!(tessera.detect_format("export.1pux".into(), Vec::new()), Some(ImportFormat::OnePux));
        assert_eq!(tessera.import_source(ImportFormat::OnePux), "1password");
        assert!(!tessera.needs_password(ImportFormat::OnePux));
        let preview = tessera.preview_import(ImportFormat::OnePux, pux.to_vec(), None, None).unwrap();
        assert_eq!(preview.total, if tessera_core::SSH_KEYS { 28 } else { 27 });
        assert_eq!((preview.format, preview.source.as_str()), (ImportFormat::OnePux, "1password"));
        assert!(preview.rows.iter().any(|row| row.title == "Archived login" && row.in_recycle_bin && !row.checked_by_default));
        let imported = tessera
            .import_file(ImportFormat::OnePux, pux.to_vec(), None, None, Placement::Group, Some("1Password".into()), ImportChoices::default())
            .unwrap();
        assert_eq!(imported.added, if tessera_core::SSH_KEYS { 26 } else { 25 });
        assert_eq!(imported.skipped_recycle, 2);
        assert!(tessera.entries().unwrap().iter().all(|entry| entry.group_name.as_deref() == Some("1Password")));
        assert_eq!(tessera.activity().unwrap()[0].format, "1password 1pux");
    }

    #[test]
    fn a_bitwarden_export_detects_and_imports_through_the_ffi() {
        let kdf = || KdfParams::with_cost(KdfParams::MIN_MEMORY_KIB, KdfParams::MIN_ITERATIONS, 1).unwrap();
        let directory = tempfile::TempDir::new().unwrap();
        let tessera = Tessera::new(directory.path().to_string_lossy().into_owned()).unwrap();
        tessera.found("correct horse battery", "Pixel", kdf()).unwrap();
        let sources = tessera.import_sources(vec![]);
        assert_eq!(
            sources.iter().map(|source| source.id.as_str()).collect::<Vec<_>>(),
            [
                "tessera",
                "bitwarden",
                "1password",
                "keepassxc",
                "apple",
                "chrome",
                "firefox",
                "brave",
                "samsung-internet",
                "edge",
                "opera",
                "vivaldi",
                "duckduckgo",
                "vanadium"
            ]
        );
        assert!(sources.iter().all(|source| !source.installed && !source.logo.is_empty()));
        let installed = tessera.import_sources(vec!["brave".into(), "chrome".into()]);
        assert_eq!(
            installed.iter().map(|source| source.id.as_str()).collect::<Vec<_>>(),
            [
                "chrome",
                "brave",
                "tessera",
                "bitwarden",
                "1password",
                "keepassxc",
                "apple",
                "firefox",
                "samsung-internet",
                "edge",
                "opera",
                "vivaldi",
                "duckduckgo",
                "vanadium"
            ]
        );
        let brave = installed.iter().find(|source| source.id == "brave").unwrap();
        assert!(brave.installed);
        assert_eq!(brave.logo, "brave");
        assert_eq!(brave.title_key, "import_source_brave");
        assert_eq!(brave.help_key, "import_source_brave_subtitle");
        assert_eq!(brave.origin, ImportSourceOrigin::File);
        let chrome = sources.iter().find(|source| source.id == "chrome").unwrap();
        assert_eq!(chrome.origin, ImportSourceOrigin::File);
        assert!(chrome.formats.contains(&ImportFormat::ChromeCsv));
        let apple = sources.iter().find(|source| source.id == "apple").unwrap();
        assert_eq!(apple.title_key, "import_source_apple");
        assert!(apple.formats.contains(&ImportFormat::AppleCsv));
        let bitwarden = sources.iter().find(|source| source.id == "bitwarden").unwrap();
        assert_eq!(bitwarden.title_key, "import_source_bitwarden");
        assert_eq!(bitwarden.help_key, "import_source_bitwarden_subtitle");
        assert_eq!(bitwarden.origin, ImportSourceOrigin::File);
        assert!(bitwarden.formats.contains(&ImportFormat::BitwardenEncryptedJson));
        assert!(bitwarden.formats.contains(&ImportFormat::BitwardenRestrictedJson));

        let json = include_bytes!("../../core/tests/fixtures/bitwarden.json");
        assert_eq!(tessera.detect_format("renamed.bin".into(), json.to_vec()), Some(ImportFormat::BitwardenJson));
        assert_eq!(tessera.import_source(ImportFormat::BitwardenJson), "bitwarden");
        assert!(!tessera.needs_password(ImportFormat::BitwardenJson));
        assert!(tessera.needs_password(ImportFormat::BitwardenEncryptedJson));
        let preview = tessera.preview_import(ImportFormat::BitwardenJson, json.to_vec(), None, None).unwrap();
        assert_eq!(preview.total, if tessera_core::SSH_KEYS { 10 } else { 9 });
        assert_eq!((preview.format, preview.source.as_str()), (ImportFormat::BitwardenJson, "bitwarden"));
        assert_eq!(preview.passkeys, 3, "every key counts, two of them in one item");
        if tessera_core::SSH_KEYS {
            assert!(preview.skipped.is_empty());
        } else {
            assert_eq!(preview.skipped.iter().map(|item| (item.title.as_str(), item.reason.as_str())).collect::<Vec<_>>(), [("My ssh key", "ssh")]);
        }
        let imported = tessera
            .import_file(ImportFormat::BitwardenJson, json.to_vec(), None, None, Placement::Group, Some("Bitwarden".into()), ImportChoices::default())
            .unwrap();
        assert_eq!(imported.added, if tessera_core::SSH_KEYS { 9 } else { 8 });
        if !tessera_core::SSH_KEYS {
            assert_eq!(imported.skipped.iter().map(|item| (item.title.as_str(), item.reason.as_str())).collect::<Vec<_>>(), [("My ssh key", "ssh")]);
        }
        assert_eq!(imported.skipped_recycle, 1);
        assert!(tessera.entries().unwrap().iter().any(|entry| entry.title == "Mail — Josué 📧" && entry.passkey.is_some()));

        let encrypted = include_bytes!("../../core/tests/fixtures/bitwarden-encrypted-pbkdf2.json");
        assert_eq!(tessera.detect_format("export.json".into(), encrypted.to_vec()), Some(ImportFormat::BitwardenEncryptedJson));
        let preview = tessera.preview_import(ImportFormat::BitwardenEncryptedJson, encrypted.to_vec(), Some("export-secret".into()), None).unwrap();
        assert_eq!(preview.total, 1);
        let wrong = tessera.preview_import(ImportFormat::BitwardenEncryptedJson, encrypted.to_vec(), Some("wrong password".into()), None).unwrap_err();
        assert!(matches!(wrong, TesseraError::WrongPassword));

        let restricted = include_bytes!("../../core/tests/fixtures/bitwarden-restricted.json");
        assert_eq!(tessera.detect_format("export.json".into(), restricted.to_vec()), Some(ImportFormat::BitwardenRestrictedJson));
        let message = match tessera.preview_import(ImportFormat::BitwardenRestrictedJson, restricted.to_vec(), None, None).unwrap_err() {
            TesseraError::Invalid { detail } => detail,
            other => panic!("unexpected error {other:?}"),
        };
        assert!(message.contains("account-restricted"), "{message}");
        assert_eq!(tessera.activity().unwrap()[0].format, "bitwarden json");
    }

    #[test]
    fn browser_exports_detect_and_import_through_the_ffi() {
        let kdf = || KdfParams::with_cost(KdfParams::MIN_MEMORY_KIB, KdfParams::MIN_ITERATIONS, 1).unwrap();
        let directory = tempfile::TempDir::new().unwrap();
        let tessera = Tessera::new(directory.path().to_string_lossy().into_owned()).unwrap();
        tessera.found("correct horse battery", "Pixel", kdf()).unwrap();
        let chrome = include_bytes!("../../core/tests/fixtures/chrome.csv");
        let firefox = include_bytes!("../../core/tests/fixtures/firefox.csv");
        let apple = include_bytes!("../../core/tests/fixtures/apple.csv");
        assert_eq!(tessera.detect_format("renamed.bin".into(), chrome.to_vec()), Some(ImportFormat::ChromeCsv));
        assert_eq!(tessera.detect_format("renamed.bin".into(), firefox.to_vec()), Some(ImportFormat::FirefoxCsv));
        assert_eq!(tessera.detect_format("renamed.bin".into(), apple.to_vec()), Some(ImportFormat::AppleCsv));
        assert_eq!(tessera.import_source(ImportFormat::ChromeCsv), "chrome");
        assert_eq!(tessera.import_source(ImportFormat::FirefoxCsv), "firefox");
        assert_eq!(tessera.import_source(ImportFormat::AppleCsv), "apple");
        assert!(!tessera.needs_password(ImportFormat::ChromeCsv));
        assert!(!tessera.needs_password(ImportFormat::FirefoxCsv));
        assert!(!tessera.needs_password(ImportFormat::AppleCsv));
        let preview = tessera.preview_import(ImportFormat::ChromeCsv, chrome.to_vec(), None, None).unwrap();
        assert_eq!((preview.format, preview.source.as_str(), preview.total), (ImportFormat::ChromeCsv, "chrome", 6));
        let imported = tessera
            .import_file(ImportFormat::ChromeCsv, chrome.to_vec(), None, None, Placement::Group, Some("Chrome".into()), ImportChoices::default())
            .unwrap();
        assert_eq!(imported.added, 6);
        assert_eq!(tessera.activity().unwrap()[0].format, "chrome csv");
        let apple_preview = tessera.preview_import(ImportFormat::AppleCsv, apple.to_vec(), None, None).unwrap();
        assert!(apple_preview.warnings.iter().any(|warning| warning.kind == "totp"));
    }

    #[test]
    fn a_keepass_export_imports_and_undoes_through_the_ffi() {
        let kdf = KdfParams::with_cost(KdfParams::MIN_MEMORY_KIB, KdfParams::MIN_ITERATIONS, 1).unwrap();
        let directory = tempfile::TempDir::new().unwrap();
        let tessera = Tessera::new(directory.path().to_string_lossy().into_owned()).unwrap();
        tessera.found("correct horse battery", "Pixel", kdf).unwrap();
        let xml = include_bytes!("../../core/tests/fixtures/keepassxc.xml");
        assert_eq!(tessera.detect_format("export.xml".into(), xml.to_vec()), Some(ImportFormat::KeepassXml));
        assert_eq!(tessera.detect_format("notes.txt".into(), b"hello".to_vec()), None);
        assert_eq!(tessera.import_source(ImportFormat::Kdbx), "keepassxc");
        assert_eq!(tessera.import_source(ImportFormat::TesseraBackup), "tessera");
        assert!(!tessera.needs_password(ImportFormat::KeepassXml));
        assert!(tessera.needs_password(ImportFormat::Kdbx));
        let preview = tessera.preview_import(ImportFormat::KeepassXml, xml.to_vec(), None, None).unwrap();
        assert_eq!(preview.total, 20);
        assert_eq!(preview.passkeys, 1);
        assert!(preview.rows.iter().any(|row| row.in_recycle_bin && !row.checked_by_default), "{:?}", preview.rows.iter().filter(|row| row.in_recycle_bin).collect::<Vec<_>>());
        assert!(preview.warnings.iter().any(|warning| warning.kind == "expired"));
        let imported = tessera
            .import_file(ImportFormat::KeepassXml, xml.to_vec(), None, None, Placement::Group, Some("KeePassXC".into()), ImportChoices::default())
            .unwrap();
        assert_eq!(imported.added, 19);
        assert_eq!(tessera.entries().unwrap().len(), 19);
        assert!(tessera.entries().unwrap().iter().all(|entry| entry.group_name.as_deref() == Some("KeePassXC")));
        let activity = tessera.activity().unwrap();
        assert_eq!(activity[0].id, imported.activity);
        assert_eq!(activity[0].device, "Pixel");
        assert_eq!(activity[0].action, "import");
        assert_eq!(activity[0].placement, "group KeePassXC");
        let kdbx = include_bytes!("../../core/tests/fixtures/keepassxc-argon2d-aes256.kdbx");
        assert!(matches!(
            tessera.preview_import(ImportFormat::Kdbx, kdbx.to_vec(), Some("wrong".into()), None),
            Err(TesseraError::WrongPassword)
        ));
        let exported = tessera.export_file("correct horse battery".into()).unwrap();
        assert_eq!(tessera.detect_format("backup.tessera".into(), exported.data.clone()), Some(ImportFormat::TesseraBackup));
        assert_eq!(tessera.activity().unwrap()[0].action, "export");
        let preview_undo = tessera.undo_preview_import(imported.activity.clone()).unwrap();
        assert_eq!((preview_undo.entries, preview_undo.edited, preview_undo.undone), (19, 0, false));
        assert_eq!(tessera.undo_import(imported.activity.clone()).unwrap(), 19);
        assert!(tessera.entries().unwrap().is_empty());
        assert_eq!(tessera.undo_import(imported.activity).unwrap(), 0);
        assert!(tessera.groups().unwrap().is_empty());
    }

    #[test]
    fn a_locked_save_after_the_hidden_space_is_applied_only_by_the_hidden_space() {
        let directory = tempfile::TempDir::new().unwrap();
        let tessera = Tessera::new(directory.path().to_string_lossy().into_owned()).unwrap();
        tessera
            .create_vault_with_hidden("correct horse battery".into(), Some("quiet hidden battery".into()), "Pixel".into())
            .unwrap();
        let add = Claim::Add { fingerprint: tessera.fingerprint(), name: "Pixel".into(), kind: DeviceKind::Mobile };
        let statement = {
            let guard = lock(&tessera.vault);
            guard.as_ref().expect("new vault").sign_claim(add).unwrap()
        };
        tessera.with(|vault| Ok(vault.add_statements(&[statement])?)).unwrap();
        tessera.unlock("quiet hidden battery".into()).unwrap();
        tessera.lock();
        assert!(tessera.can_save_locked().unwrap());
        let save = |title: &str, username: &str, password: &str, domain: &str| {
            tessera
                .save_locked(
                    Some(domain.into()),
                    None,
                    title.into(),
                    Some(username.into()),
                    password.into(),
                    None,
                    None,
                    None,
                    None,
                    1_000,
                    None,
                    None,
                    false,
                    false,
                )
                .unwrap()
        };
        let hidden_record = save("Hidden locked", "hidden-user", "hidden-pass", "hidden.example");
        assert_eq!(hidden_record.len(), 32 + 1 + 64, "a hidden save names its record and the exact row an undo replaces");
        tessera.unlock("correct horse battery".into()).unwrap();
        assert!(tessera.apply_inbox().unwrap().is_empty(), "the ordinary space never applies a hidden save");
        assert!(tessera.entries().unwrap().is_empty());
        tessera.lock();
        tessera.unlock("quiet hidden battery".into()).unwrap();
        let results = tessera.apply_inbox().unwrap();
        assert_eq!(results.len(), 1, "{results:?}");
        assert!(results[0].applied);
        assert!(hidden_record.starts_with(&results[0].record));
        assert_eq!(results[0].title.as_deref(), Some("Hidden locked"));
        assert!(tessera.entries().unwrap().iter().any(|entry| entry.title == "Hidden locked"));
        tessera.lock();

        tessera.unlock("correct horse battery".into()).unwrap();
        tessera.lock();
        let ordinary_record = save("Ordinary locked", "ordinary-user", "ordinary-pass", "ordinary.example");
        tessera.lock();
        tessera.unlock("quiet hidden battery".into()).unwrap();
        assert!(tessera.apply_inbox().unwrap().is_empty(), "the hidden space ignores an ordinary inbox save");
        assert!(!tessera.entries().unwrap().iter().any(|entry| entry.title == "Ordinary locked"));
        tessera.lock();
        tessera.unlock("correct horse battery".into()).unwrap();
        let results = tessera.apply_inbox().unwrap();
        assert_eq!(results.len(), 1, "{results:?}");
        assert!(results[0].applied);
        assert!(ordinary_record.starts_with(&results[0].record));
        assert!(tessera.entries().unwrap().iter().any(|entry| entry.title == "Ordinary locked"));
    }

    #[test]
    fn locked_autofill_use_writes_decoys_with_no_visible_record() {
        let directory = tempfile::TempDir::new().unwrap();
        let tessera = Tessera::new(directory.path().to_string_lossy().into_owned()).unwrap();
        tessera.create_vault("correct horse battery".into(), "Pixel".into()).unwrap();
        let rows = || Replica::open(&tessera.replica).unwrap().version_count().unwrap();
        let before = rows();
        tessera.lock();
        for _ in 0..40 {
            tessera.locked_use();
        }
        let written = rows() - before;
        assert!(written >= 3, "a plain phone used while locked writes several decoys, like several hidden saves would");
        assert!(written <= tessera_core::hidden::DAILY_CAP, "decoys stay within the daily budget: {written}");
    }

    #[test]
    fn undoing_a_hidden_locked_save_after_a_restart_still_discards_it() {
        let directory = tempfile::TempDir::new().unwrap();
        let folder = directory.path().to_string_lossy().into_owned();
        let tessera = Tessera::new(folder.clone()).unwrap();
        tessera
            .create_vault_with_hidden("correct horse battery".into(), Some("quiet hidden battery".into()), "Pixel".into())
            .unwrap();
        let add = Claim::Add { fingerprint: tessera.fingerprint(), name: "Pixel".into(), kind: DeviceKind::Mobile };
        let statement = {
            let guard = lock(&tessera.vault);
            guard.as_ref().expect("new vault").sign_claim(add).unwrap()
        };
        tessera.with(|vault| Ok(vault.add_statements(&[statement])?)).unwrap();
        tessera.unlock("quiet hidden battery".into()).unwrap();
        tessera.lock();
        let record = tessera
            .save_locked(Some("undo.example".into()), None, "Undone".into(), Some("user".into()), "pass".into(), None, None, None, None, 1_000, None, None, false, false)
            .unwrap();
        drop(tessera);
        let restarted = Tessera::new(folder).unwrap();
        restarted.discard_locked(record).unwrap();
        restarted.unlock("quiet hidden battery".into()).unwrap();
        assert!(restarted.apply_inbox().unwrap().iter().all(|result| !result.applied), "the undone save is never applied");
        assert!(!restarted.entries().unwrap().iter().any(|entry| entry.title == "Undone"));
    }

    #[test]
    fn a_hidden_locked_save_without_an_inbox_key_says_what_would_help() {
        let directory = tempfile::TempDir::new().unwrap();
        let tessera = Tessera::new(directory.path().to_string_lossy().into_owned()).unwrap();
        tessera.create_vault_with_hidden("correct horse battery".into(), Some("quiet hidden battery".into()), "Pixel".into()).unwrap();
        tessera.publish_profile().unwrap();
        let old = tessera_core::members::fingerprint(b"an old phone");
        let sign = |claim: Claim| {
            let statement = lock(&tessera.vault).as_ref().expect("open vault").sign_claim(claim).unwrap();
            tessera.with(|vault| Ok(vault.add_statements(&[statement])?)).unwrap();
        };
        sign(Claim::Add { fingerprint: old.clone(), name: "Old phone".into(), kind: DeviceKind::Mobile });
        let save = || {
            *lock(&tessera.hidden_last) = Some(Vec::new());
            match tessera.save_locked(Some("site.example".into()), None, "Site".into(), Some("user".into()), "pass".into(), None, None, None, None, 1_000, None, None, false, false) {
                Err(TesseraError::Invalid { detail }) => detail,
                other => panic!("a hidden save without a key is refused, got {other:?}"),
            }
        };
        assert_eq!(save(), "every device must be updated before this save can be kept", "a device that never reported its version holds the key back");
        sign(Claim::Remove { fingerprint: old });
        assert_eq!(save(), "this login cannot be kept while Tessera is locked yet, unlock Tessera and save it again", "with every device current only unlocking helps");
    }

    #[test]
    fn entry_options_go_through_the_ffi_and_markdown_is_detected() {
        let directory = tempfile::TempDir::new().unwrap();
        let tessera = Tessera::new(directory.path().to_string_lossy().into_owned()).unwrap();
        tessera.create_vault("correct horse battery".into(), "Pixel".into()).unwrap();
        let note = tessera
            .create(
                Kind::Note,
                vec![
                    FieldValue { name: "title".into(), value: Some("Plan".into()), protected: false },
                    FieldValue { name: "notes".into(), value: Some("# Trip\n- tickets".into()), protected: false },
                ],
                None,
            )
            .unwrap();
        let details = tessera.item(note.clone()).unwrap();
        assert!(details.options.iter().any(|option| option.name == "option.markdown" && option.value == "auto"));
        tessera.update(note.clone(), vec![FieldValue { name: "option.markdown".into(), value: Some("off".into()), protected: false }]).unwrap();
        let details = tessera.item(note.clone()).unwrap();
        assert!(details.options.iter().any(|option| option.name == "option.markdown" && option.value == "off"));
        tessera.update(note.clone(), vec![FieldValue { name: "notes".into(), value: Some("# Trip\n**soon**".into()), protected: false }]).unwrap();
        let details = tessera.item(note).unwrap();
        assert_eq!(details.options.len(), 1, "an option is not listed as an entry field");
        assert_eq!(details.options[0].name, "option.markdown");
        assert_eq!(details.options[0].value, "off");
        assert!(details.fields.iter().all(|field| field.name != "option.markdown"));
    }

    #[test]
    fn history_names_what_each_save_changed_through_the_ffi() {
        let directory = tempfile::TempDir::new().unwrap();
        let tessera = Tessera::new(directory.path().to_string_lossy().into_owned()).unwrap();
        tessera.create_vault("correct horse battery".into(), "Pixel".into()).unwrap();
        let value = |name: &str, value: &str, protected: bool| FieldValue { name: name.into(), value: Some(value.into()), protected };
        let id = tessera.create(Kind::Login, vec![value("title", "GitHub", false), value("password", "first-secret", true)], None).unwrap();
        tessera.update(id.clone(), vec![value("password", "second-secret", true), value("urls", "https://github.com", false)]).unwrap();
        tessera.update(id.clone(), vec![value("username", "alex", false)]).unwrap();
        let history = tessera.history(id.clone()).unwrap();
        assert_eq!(history.len(), 2);
        let names = |changes: &Option<Vec<FieldChange>>| changes.as_ref().map(|list| list.iter().map(|change| (change.name.clone(), change.kind)).collect::<Vec<_>>());
        assert_eq!(names(&history[0].changes), Some(vec![("password".to_string(), FieldChangeKind::Changed), ("urls".to_string(), FieldChangeKind::Added)]), "newest first");
        assert_eq!(names(&history[1].changes), None, "the oldest version has nothing to compare with");
        assert_eq!(names(&tessera.item(id).unwrap().changes), Some(vec![("username".to_string(), FieldChangeKind::Added)]));
    }

    #[test]
    fn a_locked_save_goes_through_the_ffi_and_is_applied_on_unlock() {
        let directory = tempfile::TempDir::new().unwrap();
        let tessera = Tessera::new(directory.path().to_string_lossy().into_owned()).unwrap();
        let kdf = KdfParams::with_cost(KdfParams::MIN_MEMORY_KIB, KdfParams::MIN_ITERATIONS, 1).unwrap();
        let mut vault = Vault::create(&tessera.replica, b"correct horse battery", kdf).unwrap();
        let add = Claim::Add { fingerprint: tessera.fingerprint(), name: "Pixel".into(), kind: DeviceKind::Mobile };
        let statement = vault.sign_claim(add).unwrap();
        vault.add_statements(&[statement]).unwrap();
        drop(vault);
        assert!(tessera.can_save_locked().unwrap());
        assert!(matches!(tessera.apply_inbox(), Err(TesseraError::Locked)));
        assert_eq!(
            tessera
                .match_save(
                    Some("shop.example".into()),
                    None,
                    false,
                    "Shop".into(),
                    Some("me@example.com".into()),
                    "old".into(),
                    None,
                    false,
                    false,
                    None,
                    false,
                    vec![],
                )
                .unwrap_err()
                .to_string(),
            "The vault is locked"
        );
        let record = tessera
            .save_locked(
                Some("shop.example".into()),
                None,
                "Shop".into(),
                Some("me@example.com".into()),
                "secret-1".into(),
                Some("Firefox".into()),
                Some("shop.example".into()),
                None,
                None,
                1_000,
                None,
                None,
                false,
                false,
            )
            .unwrap();
        assert_eq!(record.len(), 32 + 1 + 64, "an ordinary save has the same handle form as a hidden one");
        tessera.unlock("correct horse battery".into()).unwrap();
        let results = tessera.apply_inbox().unwrap();
        assert_eq!(results.len(), 1);
        assert!(results[0].applied, "{:?}", results);
        assert!(record.starts_with(&results[0].record));
        assert_eq!(results[0].title.as_deref(), Some("Shop"));
        assert_eq!(results[0].username.as_deref(), Some("me@example.com"));
        assert_eq!(results[0].result, Some(SaveResult::Created));
        assert_eq!(tessera.entries().unwrap().len(), 1);
        let activity = tessera.activity().unwrap();
        assert_eq!(activity[0].action, "inbox");
        assert_eq!(activity[0].device, "Pixel");

        let found = tessera
            .match_save(
                Some("shop.example".into()),
                None,
                false,
                "Shop".into(),
                Some("ME@example.com".into()),
                "secret-2".into(),
                None,
                false,
                false,
                None,
                false,
                vec![],
            )
            .unwrap();
        assert_eq!(found.existing_title.as_deref(), Some("Shop"));
        let saved = tessera
            .save_login(
                Some("shop.example".into()),
                None,
                false,
                "Shop".into(),
                Some("ME@example.com".into()),
                "secret-2".into(),
                None,
                false,
                false,
                None,
                false,
                None,
                None,
                vec![],
            )
            .unwrap();
        assert_eq!(saved.result, SaveResult::UpdatedPassword);
        assert!(tessera.entries().unwrap()[0].has_password);
        let item = tessera.item(saved.id.clone()).unwrap();
        assert_eq!(item.fields.iter().find(|field| field.name == "password").unwrap().value, "secret-2");
    }

    #[test]
    fn an_otpauth_code_finds_the_saved_login_and_names_replacement_accounts_through_the_ffi() {
        let kdf = KdfParams::with_cost(KdfParams::MIN_MEMORY_KIB, KdfParams::MIN_ITERATIONS, 1).unwrap();
        let directory = tempfile::TempDir::new().unwrap();
        let tessera = Tessera::new(directory.path().to_string_lossy().into_owned()).unwrap();
        tessera.found("correct horse battery", "Pixel", kdf).unwrap();
        let old = "otpauth://totp/GitHub:me@example.com?secret=JBSWY3DPEHPK3PXP";
        let value = |name: &str, value: &str, protected: bool| FieldValue { name: name.into(), value: Some(value.into()), protected };
        let id = tessera
            .create(
                Kind::Login,
                vec![
                    value(field::TITLE, "GitHub", false),
                    value(field::USERNAME, "me@example.com", false),
                    value(field::URLS, "https://github.com", false),
                    value(field::TOTP, old, true),
                ],
                None,
            )
            .unwrap();
        let destination = tessera.totp_destination("otpauth://totp/GitHub:me@example.com?secret=JBSWY3DPEHPK3PXQ".into()).unwrap();
        assert_eq!(destination.existing_id.as_deref(), Some(id.as_str()));
        assert!(destination.replace);
        assert_eq!(destination.old_account.as_deref(), Some("me@example.com"));
        let new = "otpauth://totp/GitHub:other@example.com?secret=JBSWY3DPEHPK3PXQ";
        let replacement = totp_replacement(old.into(), new.into(), "GitHub".into()).unwrap();
        assert_eq!((replacement.old_account.as_str(), replacement.new_account.as_str()), ("me@example.com", "other@example.com"));
        let fresh = tessera.totp_destination("otpauth://totp/GitLab:me@example.com?secret=JBSWY3DPEHPK3PXP".into()).unwrap();
        assert_eq!(fresh.existing_id, None);
        assert_eq!((fresh.title.as_str(), fresh.username.as_deref()), ("GitLab", Some("me@example.com")));
    }
}
