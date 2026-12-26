pub mod local;

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use tessera_core::clock::Stamp;
use tessera_core::item::FieldChange;
use tessera_core::{Id, Kind, Tag};
use zeroize::Zeroizing;

use crate::local::Stream;
#[cfg(any(target_os = "linux", windows))]
pub use crate::local::{default_socket, default_state};

#[cfg(target_os = "macos")]
pub fn home() -> std::path::PathBuf {
    std::env::var_os("TESSERA_HOME")
        .map(std::path::PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::home_dir().map(|home| home.join("Library/Application Support/Tessera")))
        .unwrap_or_else(|| std::path::PathBuf::from("/var/empty/Tessera"))
}

#[cfg(target_os = "macos")]
pub fn default_socket() -> std::path::PathBuf {
    home().join("tessera.sock")
}

#[cfg(target_os = "macos")]
pub fn default_state() -> std::path::PathBuf {
    home().join("vault.noindex")
}

pub const MAX_LINE: u64 = (tessera_core::import::MAX_FILE as u64) * 4 + 1024 * 1024;

pub type Secret = Zeroizing<String>;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "kebab-case")]
pub enum Request {
    Status,
    Init { password: Secret, #[serde(default)] name: Option<String> },
    InitWithHidden { password: Secret, hidden: Secret, #[serde(default)] name: Option<String> },
    Unlock { password: Secret },
    Lock,
    Pair { link: Secret, name: String },
    RestoreBackup { data: Secret, password: Secret, name: String },
    Listen,
    SetListen { enabled: bool, #[serde(default)] port: Option<u16>, #[serde(default)] temporary: bool },
    List,
    Trashed,
    Item { id: Id },
    Apps,
    WebsiteIcon { host: String },
    WebsiteIcons,
    RememberWebsiteIcon { host: String, icon: String, quality: String },
    Reveal { id: Id, field: String, #[serde(default)] version: Option<Stamp> },
    Totp { id: Id },
    Used { id: Id },
    Create { kind: Kind, fields: Vec<FieldInput>, #[serde(default)] group: Option<Id> },
    Update { id: Id, fields: Vec<FieldInput>, #[serde(default)] revision: Option<String> },
    MarkTask { id: Id, revision: String, line: u32, done: bool },
    Move { id: Id, group: Option<Id> },
    MoveMany { moves: Vec<MoveRef> },
    Trash { id: Id },
    Restore { id: Id },
    Purge { id: Id },
    Groups,
    CreateGroup { name: String },
    RenameGroup { id: Id, name: String },
    MoveGroup { id: Id, index: usize },
    DeleteGroup { id: Id, #[serde(default)] to_trash: bool, #[serde(default)] group: Option<Id> },
    TrashMany { ids: Vec<Id> },
    RestoreMany { ids: Vec<Id> },
    RestoreGroup { name: String, ids: Vec<Id> },
    VerifyPassword { password: Secret },
    Attach { id: Id, name: String, data: Secret },
    Detach { id: Id, attachment: Id },
    Attachment { id: Id, attachment: Id },
    History { id: Id },
    Revert { id: Id, version: Stamp },
    Generate { style: Style },
    Health,
    ChangePassword { current: Secret, new: Secret },
    ChangePasswordWithHidden { current: Secret, new: Secret, hidden: Secret },
    CreateHiddenSpace { current: Secret, hidden: Secret },
    CreateHiddenSpaceOpen { hidden: Secret },
    DeleteHiddenSpace { password: Secret },
    Sync,
    Devices,
    Invite { #[serde(default)] name: Option<String> },
    JoinStart,
    JoinStatus,
    JoinRenew,
    JoinStop,
    JoinLeave,
    GuestExpect { link: Secret },
    GuestAnswer { allow: bool },
    GuestStatus,
    GuestStop,
    FirewallSeen,
    Codes,
    Generated,
    KeepGenerated { password: Secret, #[serde(default)] place: Option<String> },
    ForgetGenerated { id: Id },
    RenameDevice { fingerprint: String, name: String },
    RemoveDevice { fingerprint: String },
    Recover { password: Secret },
    Export { password: Secret },
    ExportPasskey { id: Id, password: Secret, #[serde(default)] credential: Option<String> },
    RemovePasskey { id: Id, credential: String },
    NamePasskey { id: Id, credential: String, label: String },
    Import { data: Secret, password: Secret },
    ImportPreview { path: String, #[serde(default)] password: Option<Secret>, #[serde(default)] key_file: Option<String> },
    ImportPreviewData {
        name: String,
        data: Secret,
        #[serde(default)]
        database: Option<Secret>,
        #[serde(default)]
        password: Option<Secret>,
        #[serde(default)]
        key_file: Option<Secret>,
    },
    ImportRowData {
        name: String,
        data: Secret,
        #[serde(default)]
        database: Option<Secret>,
        #[serde(default)]
        password: Option<Secret>,
        #[serde(default)]
        key_file: Option<Secret>,
        key: String,
    },
    ImportFileData {
        name: String,
        data: Secret,
        #[serde(default)]
        database: Option<Secret>,
        #[serde(default)]
        password: Option<Secret>,
        #[serde(default)]
        key_file: Option<Secret>,
        placement: Placement,
        #[serde(default)]
        choices: ImportChoices,
    },
    ImportFile {
        path: String,
        #[serde(default)]
        password: Option<Secret>,
        #[serde(default)]
        key_file: Option<String>,
        placement: Placement,
        #[serde(default)]
        choices: ImportChoices,
    },
    UndoPreview { activity: Id },
    UndoImport { activity: Id },
    ImportRow { path: String, #[serde(default)] password: Option<Secret>, #[serde(default)] key_file: Option<String>, key: String },
    Activity,
    ExportFile { password: Secret, path: String, #[serde(default)] overwrite: bool },
    Search { query: String, candidates: Vec<SearchCandidate> },
    PageState { token: Secret },
    PageLogins { token: Secret, origin: String },
    PageFill { token: Secret, origin: String, id: Id },
    PageSearch { token: Secret, query: String },
    PageValue { token: Secret, id: Id, field: String },
    PageIcons { token: Secret, hosts: Vec<String> },
    PageCards { token: Secret },
    PageCard { token: Secret, id: Id },
    PageUsed { token: Secret, id: Id },
    PageCode { token: Secret, id: Id },
    PageSaveCheck { token: Secret, origin: String, save: PageSaveInput },
    PageSave { token: Secret, origin: String, save: PageSaveInput, #[serde(default)] update: Option<Id>, #[serde(default)] as_new: bool, #[serde(default)] unless_known: bool },
    PageUnsave { token: Secret, id: Id },
    PageRested { token: Secret, visit: bool },
    PageKeepGenerated { token: Secret, origin: String, password: Secret },
    PageEditable { token: Secret, id: Id },
    PageEdit { token: Secret, id: Id, changes: Vec<PageFieldChange> },
    BrowserPair { name: String, token: Secret },
    BrowserPending,
    BrowserAnswer { code: String, allow: bool },
    Browsers,
    RemoveBrowser { id: String },
    PagePasskeys { token: Secret, origin: String, request: String, #[serde(default)] create: bool, #[serde(default)] top_origin: Option<String>, #[serde(default)] related: Option<String> },
    PagePasskeySign { token: Secret, origin: String, id: Id, request: String, #[serde(default)] top_origin: Option<String>, #[serde(default)] credential: Option<String>, #[serde(default)] related: Option<String> },
    PagePasskeyCreate { token: Secret, origin: String, request: String, #[serde(default)] top_origin: Option<String>, #[serde(default)] related: Option<String> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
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

impl ImportFormat {
    pub fn of(format: tessera_core::import::Format) -> Self {
        use tessera_core::import::Format as Core;
        match format {
            Core::TesseraBackup => Self::TesseraBackup,
            Core::Kdbx => Self::Kdbx,
            Core::KeePassXml => Self::KeepassXml,
            Core::KeePassCsv => Self::KeepassCsv,
            Core::KeePassHtml => Self::KeepassHtml,
            Core::Passkey => Self::Passkey,
            Core::OnePassword1pux => Self::OnePux,
            Core::OnePasswordCsv => Self::OnePasswordCsv,
            Core::OnePassword1pif => Self::OnePif,
            Core::BitwardenJson => Self::BitwardenJson,
            Core::BitwardenCsv => Self::BitwardenCsv,
            Core::BitwardenEncryptedJson => Self::BitwardenEncryptedJson,
            Core::BitwardenRestrictedJson => Self::BitwardenRestrictedJson,
            Core::ChromeCsv => Self::ChromeCsv,
            Core::FirefoxCsv => Self::FirefoxCsv,
            Core::AppleCsv => Self::AppleCsv,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Placement {
    KeepFolders,
    Group { name: String },
    General,
}

impl Placement {
    pub fn core(&self) -> tessera_core::Placement {
        match self {
            Self::KeepFolders => tessera_core::Placement::KeepFolders,
            Self::Group { name } => tessera_core::Placement::Group(name.clone()),
            Self::General => tessera_core::Placement::General,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkippedView {
    pub title: String,
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WarningView {
    pub kind: String,
    pub title: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ConflictChoice {
    /// Import the conflicting entry as a copy with a distinct title.
    #[default]
    KeepBoth,
    /// Update the existing entry with the imported fields.
    Replace,
    /// Do not import the conflicting entry.
    Skip,
}

impl ConflictChoice {
    pub fn core(self) -> tessera_core::ConflictChoice {
        match self {
            Self::KeepBoth => tessera_core::ConflictChoice::KeepBoth,
            Self::Replace => tessera_core::ConflictChoice::Replace,
            Self::Skip => tessera_core::ConflictChoice::Skip,
        }
    }
}

/// The user's review choices for an import.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportChoices {
    /// Keys of the rows to import. `None` uses the preview's `checked_by_default` flags.
    #[serde(default)]
    pub keys: Option<Vec<String>>,
    /// Per-conflict resolution by row key.
    #[serde(default)]
    pub conflicts: BTreeMap<String, ConflictChoice>,
    /// Resolution for conflicts missing from `conflicts`.
    #[serde(default)]
    pub default_conflict: ConflictChoice,
}

impl ImportChoices {
    pub fn core(&self) -> tessera_core::ImportChoices {
        tessera_core::ImportChoices {
            keys: self.keys.clone(),
            conflicts: self.conflicts.iter().map(|(key, choice)| (key.clone(), choice.core())).collect(),
            default_conflict: self.default_conflict.core(),
        }
    }
}

/// One row of the import review list.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreviewRowView {
    /// Stable key shared by the preview and the import request.
    pub key: String,
    /// Entry kind from the file.
    pub kind: Kind,
    /// Entry title; never a secret value.
    pub title: String,
    /// Entry username; empty when the kind has no username.
    pub username: String,
    /// Website host from the entry URL; never a full secret value.
    pub host: String,
    /// Group path from the file, `None` for the root.
    pub group: Option<String>,
    /// Entry came from the source's recycle bin or trash.
    pub in_recycle_bin: bool,
    /// Entry is expired according to the source.
    pub expired: bool,
    /// Per-entry warnings, names and kinds only.
    pub warnings: Vec<WarningView>,
    /// What importing this row will do.
    pub status: RowStatusView,
    /// Whether the row is ticked by default.
    pub checked_by_default: bool,
}

/// How a row relates to the current vault.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum RowStatusView {
    /// No identity or content match exists.
    New,
    /// Exact content match to an existing entry.
    Copy,
    /// Same identity as an existing entry with different content.
    Conflict {
        /// Id of the existing entry.
        existing_id: Id,
        /// Title of the existing entry.
        existing_title: String,
        /// Group name of the existing entry; empty when it has no group.
        existing_group: String,
        /// Names of fields that differ; never values.
        changed_fields: Vec<String>,
    },
    /// Tessera backup entry with a known id and newer edits.
    Update {
        /// Id of the existing entry.
        existing_id: Id,
        /// Title of the existing entry.
        existing_title: String,
        /// Group name of the existing entry; empty when it has no group.
        existing_group: String,
        /// Names of fields that differ; never values.
        changed_fields: Vec<String>,
    },
}

impl RowStatusView {
    fn of(status: tessera_core::RowStatus) -> Self {
        match status {
            tessera_core::RowStatus::New => Self::New,
            tessera_core::RowStatus::Copy => Self::Copy,
            tessera_core::RowStatus::Conflict { existing_id, existing_title, existing_group, changed_fields } => {
                Self::Conflict { existing_id, existing_title, existing_group, changed_fields }
            }
            tessera_core::RowStatus::Update { existing_id, existing_title, existing_group, changed_fields } => {
                Self::Update { existing_id, existing_title, existing_group, changed_fields }
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportPreviewView {
    pub format: ImportFormat,
    pub source: String,
    pub needs_password: bool,
    pub logins: usize,
    pub notes: usize,
    pub cards: usize,
    pub ssh: usize,
    pub passkeys: usize,
    pub total: usize,
    pub skipped: Vec<SkippedView>,
    pub warnings: Vec<WarningView>,
    /// Every importable row in the file, in file order.
    pub rows: Vec<PreviewRowView>,
}

impl ImportPreviewView {
    pub fn of(parsed: &tessera_core::import::Parsed, preview: &tessera_core::ImportPreview) -> Self {
        use tessera_core::Kind;
        let count = |kind: Kind| parsed.drafts.iter().filter(|draft| draft.kind == kind).count();
        Self {
            format: ImportFormat::of(parsed.format),
            source: parsed.format.source().key().to_owned(),
            needs_password: tessera_core::import::needs_password(parsed.format),
            logins: count(Kind::Login),
            notes: count(Kind::Note),
            cards: count(Kind::Card),
            ssh: count(Kind::Ssh),
            passkeys: parsed.drafts.iter().map(|draft| tessera_core::webauthn::keys_in(&draft.changes)).sum(),
            total: parsed.drafts.len(),
            skipped: parsed.skipped.iter().map(|skipped| SkippedView { title: skipped.title.clone(), reason: skipped_reason(skipped.reason) }).collect(),
            warnings: parsed.warnings.iter().map(warning_view).collect(),
            rows: preview
                .rows
                .iter()
                .map(|row| PreviewRowView {
                    key: row.key.clone(),
                    kind: row.kind,
                    title: row.title.clone(),
                    username: row.username.clone(),
                    host: row.host.clone(),
                    group: row.group.clone(),
                    in_recycle_bin: row.in_recycle_bin,
                    expired: row.expired,
                    warnings: row.warnings.iter().map(warning_view).collect(),
                    status: RowStatusView::of(row.status.clone()),
                    checked_by_default: row.checked_by_default,
                })
                .collect(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportFieldView {
    pub name: String,
    pub value: String,
    pub protected: bool,
    pub shown: String,
    pub masked: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportVersionView {
    pub at: u64,
    pub fields: Vec<ImportFieldView>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportExistingView {
    pub id: Id,
    pub title: String,
    pub group: String,
    pub fields: Vec<ImportFieldView>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportRowDetailsView {
    pub key: String,
    pub kind: Kind,
    pub title: String,
    pub username: String,
    pub group: Option<String>,
    pub status: RowStatusView,
    pub fields: Vec<ImportFieldView>,
    pub history: Vec<ImportVersionView>,
    pub existing: Option<ImportExistingView>,
}

impl ImportRowDetailsView {
    pub fn of(details: &tessera_core::RowDetails) -> Self {
        let fields = |fields: &[tessera_core::RowField]| {
            fields
                .iter()
                .map(|field| ImportFieldView {
                    name: field.name.clone(),
                    shown: tessera_core::format::shown_value(&field.name, &field.value),
                    masked: tessera_core::format::masked_value(&field.name, &field.value),
                    value: field.value.clone(),
                    protected: field.protected,
                })
                .collect()
        };
        Self {
            key: details.key.clone(),
            kind: details.kind,
            title: details.title.clone(),
            username: details.username.clone(),
            group: details.group.clone(),
            status: RowStatusView::of(details.status.clone()),
            fields: fields(&details.fields),
            history: details.history.iter().map(|version| ImportVersionView { at: version.at, fields: fields(&version.fields) }).collect(),
            existing: details.existing.as_ref().map(|existing| ImportExistingView {
                id: existing.id,
                title: existing.title.clone(),
                group: existing.group.clone(),
                fields: fields(&existing.fields),
            }),
        }
    }
}

pub fn skipped_reason(reason: tessera_core::import::SkipReason) -> String {
    match reason {
        tessera_core::import::SkipReason::RecycleBin => "recycle-bin".to_owned(),
        tessera_core::import::SkipReason::Passkey => "passkey".to_owned(),
        tessera_core::import::SkipReason::TooLarge => "too-large".to_owned(),
        tessera_core::import::SkipReason::Ssh => "ssh".to_owned(),
    }
}

pub fn warning_view(warning: &tessera_core::import::Warning) -> WarningView {
    use tessera_core::import::Warning;
    match warning {
        Warning::Expired(title) => WarningView { kind: "expired".to_owned(), title: title.clone() },
        Warning::Totp(title) => WarningView { kind: "totp".to_owned(), title: title.clone() },
        Warning::Lost { title, what } => WarningView { kind: lost_kind(*what).to_owned(), title: title.clone() },
        Warning::TooLarge(title) => WarningView { kind: "too-large".to_owned(), title: title.clone() },
    }
}

fn lost_kind(what: tessera_core::import::Lost) -> &'static str {
    use tessera_core::import::Lost;
    match what {
        Lost::Tags => "lost-tags",
        Lost::History => "lost-history",
        Lost::Attachments => "lost-attachments",
        Lost::Icons => "lost-icons",
        Lost::Favorites => "lost-favorites",
        Lost::Passkeys => "lost-passkeys",
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportedEntryView {
    pub id: Id,
    pub title: String,
    pub group: String,
    pub outcome: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileImportReport {
    pub activity: Id,
    /// New entries created.
    pub added: usize,
    /// Existing entries updated by Replace.
    pub replaced: usize,
    /// Conflicts imported as a distinct copy (Keep both).
    pub copied: usize,
    /// Existing entries updated from a Tessera backup by id.
    pub updated: usize,
    /// Default-checked entries the user unticked, and conflicts skipped.
    pub skipped_user: usize,
    /// Exact copies left out of the import.
    pub skipped_copies: usize,
    /// Recycle bin entries left out of the import.
    pub skipped_recycle: usize,
    /// Alias of `skipped_copies` kept for older clients.
    pub duplicates: usize,
    /// Alias of `copied` kept for older clients.
    pub renamed: usize,
    /// Distinct groups that received imported entries.
    pub groups: usize,
    /// Imported logins with weak passwords.
    pub weak: usize,
    /// Imported logins whose password is also used by another live login.
    pub reused: usize,
    pub skipped: Vec<SkippedView>,
    #[serde(default)]
    pub imported: Vec<ImportedEntryView>,
    #[serde(default)]
    pub group_names: Vec<String>,
    #[serde(default)]
    pub created_group_names: Vec<String>,
}

impl FileImportReport {
    pub fn of(report: tessera_core::ImportReport) -> Self {
        Self {
            activity: report.activity,
            added: report.added,
            replaced: report.replaced,
            copied: report.copied,
            updated: report.updated,
            skipped_user: report.skipped_user,
            skipped_copies: report.skipped_copies,
            skipped_recycle: report.skipped_recycle,
            duplicates: report.duplicates,
            renamed: report.renamed,
            groups: report.groups,
            weak: report.weak,
            reused: report.reused,
            skipped: report.skipped.iter().map(|skipped| SkippedView { title: skipped.title.clone(), reason: skipped_reason(skipped.reason) }).collect(),
            imported: report
                .imported
                .iter()
                .map(|entry| ImportedEntryView { id: entry.id, title: entry.title.clone(), group: entry.group.clone(), outcome: entry.outcome.clone() })
                .collect(),
            group_names: report.group_names,
            created_group_names: report.created_group_names,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UndoPreviewView {
    pub entries: usize,
    pub edited: usize,
    /// Replaced or updated entries that will be restored to their previous version.
    pub restored: usize,
    #[serde(default)]
    pub groups: Vec<String>,
    pub undone: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Undone {
    pub trashed: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityView {
    pub id: Id,
    pub action: String,
    pub time: u64,
    pub device: String,
    pub format: String,
    pub outcome: String,
    pub placement: String,
    pub merged: usize,
    pub entries: Vec<Id>,
    pub groups: Vec<Id>,
    pub edited: Option<usize>,
    pub undone: Option<u64>,
}

impl ActivityView {
    pub fn of(activity: &tessera_core::Activity) -> Self {
        Self {
            id: activity.id,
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
            merged: activity.merged,
            entries: activity.entries.clone(),
            groups: activity.groups.clone(),
            edited: activity.edited,
            undone: activity.undone,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportedFile {
    pub activity: Id,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Style {
    Strong,
    Letters { length: usize },
    Symbols { length: usize },
    Pin { length: usize },
    Words { count: usize },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FieldInput {
    pub name: String,
    pub value: Option<Secret>,
    #[serde(default)]
    pub protected: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MoveRef {
    pub id: Id,
    pub group: Option<Id>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Moved {
    pub moved: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HiddenDeleted {
    pub closed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListenView {
    pub enabled: bool,
    pub managed: bool,
    pub address: Option<String>,
    pub port: u16,
    #[serde(default)]
    pub firewall: Option<FirewallView>,
    #[serde(default)]
    pub permission: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupRef {
    pub id: Id,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub id: Id,
    pub kind: Kind,
    pub title: String,
    pub username: Option<String>,
    pub urls: Vec<String>,
    pub group: Option<GroupRef>,
    pub password: bool,
    pub totp: bool,
    #[serde(default)]
    pub totp_period: Option<u64>,
    pub attachments: usize,
    pub created: u64,
    pub modified: u64,
    pub trashed: Option<u64>,
    #[serde(default)]
    pub used: Option<u64>,
    #[serde(default)]
    pub tags: Vec<Tag>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldView {
    pub name: String,
    pub value: Option<String>,
    pub protected: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttachmentView {
    pub id: Id,
    pub name: String,
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OptionView {
    pub name: String,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemView {
    pub entry: Entry,
    pub fields: Vec<FieldView>,
    pub attachments: Vec<AttachmentView>,
    pub history: usize,
    #[serde(default)]
    pub revision: String,
    #[serde(default)]
    pub options: Vec<OptionView>,
    #[serde(default)]
    pub markdown: bool,
    #[serde(default)]
    pub passkey_added: Option<tessera_core::webauthn::Added>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changes: Option<Vec<FieldChange>>,
    #[serde(default)]
    pub passkeys: Vec<PasskeyView>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PasskeyView {
    pub credential: String,
    pub rp_id: String,
    pub user_name: String,
    pub label: String,
    pub discoverable: bool,
    pub added: tessera_core::webauthn::Added,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchCandidate {
    #[serde(default)]
    pub id: Option<Id>,
    pub title: String,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub urls: Vec<String>,
    #[serde(default)]
    pub group: String,
    #[serde(default)]
    pub tags: Vec<Tag>,
    #[serde(default)]
    pub touched: u64,
    #[serde(default)]
    pub boost: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageLogin {
    pub id: Id,
    pub title: String,
    pub username: Option<String>,
    pub host: Option<String>,
    pub password: bool,
    pub totp: bool,
    pub fills: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserPairing {
    pub paired: bool,
    pub code: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserPendingView {
    pub code: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserView {
    pub id: String,
    pub name: String,
    pub added: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageCardView {
    pub id: Id,
    pub title: String,
    pub holder: Option<String>,
    pub last: Option<String>,
    pub expiry: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageSaveInput {
    pub username: Option<String>,
    pub password: Secret,
    #[serde(default)]
    pub current: Option<Secret>,
    #[serde(default)]
    pub signup: bool,
    #[serde(default)]
    pub changing: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageFieldChange {
    pub field: String,
    pub before: Secret,
    pub after: Secret,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageEditView {
    pub title: String,
    pub username: String,
    pub password: Secret,
    pub website: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageEdited {
    pub id: Id,
    pub title: String,
    pub changed: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageSaveMatch {
    pub entry: Option<Id>,
    pub title: Option<String>,
    pub username: Option<String>,
    pub same: bool,
    pub choice: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageSaved {
    pub id: Id,
    pub title: String,
    pub outcome: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageCardSecret {
    pub number: Option<Secret>,
    pub holder: Option<Secret>,
    pub expiry: Option<Secret>,
    pub code: Option<Secret>,
    pub name: Option<Secret>,
    pub email: Option<Secret>,
    pub phone: Option<Secret>,
    pub line1: Option<Secret>,
    pub line2: Option<Secret>,
    pub city: Option<Secret>,
    pub region: Option<Secret>,
    pub postal: Option<Secret>,
    pub country: Option<Secret>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PagePasskey {
    pub id: Id,
    pub title: String,
    pub user_name: String,
    #[serde(default)]
    pub credential: String,
    #[serde(default)]
    pub label: String,
    #[serde(default = "yes")]
    pub discoverable: bool,
    #[serde(default)]
    pub added: u64,
    #[serde(default)]
    pub updated: bool,
}

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PagePasskeys {
    pub rp_id: String,
    pub passkeys: Vec<PagePasskey>,
    #[serde(default)]
    pub second_step: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PasskeySigned {
    pub credential: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PasskeyCreated {
    pub credential: String,
    pub id: Id,
    pub title: String,
    pub saved: tessera_core::webauthn::PasskeySaved,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageSecret {
    pub username: Option<Secret>,
    pub password: Option<Secret>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppView {
    pub package: String,
    pub name: String,
    #[serde(default)]
    pub icon: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebsiteIconView {
    pub host: String,
    pub icon: String,
    #[serde(default)]
    pub quality: String,
    #[serde(default)]
    pub score: u32,
    #[serde(default)]
    pub good: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersionView {
    pub version: Stamp,
    pub at: u64,
    pub fields: Vec<FieldView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changes: Option<Vec<FieldChange>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupView {
    pub id: Id,
    pub name: String,
    pub count: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntryRef {
    pub id: Id,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WeakView {
    pub id: Id,
    pub title: String,
    pub score: u8,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HealthView {
    pub reused: Vec<Vec<EntryRef>>,
    pub weak: Vec<WeakView>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Revealed {
    pub value: Secret,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SmsCode {
    pub code: Secret,
    pub sender: String,
    pub received: u64,
    pub device: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Code {
    pub code: Secret,
    pub remaining: u64,
    pub period: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Created {
    pub id: Id,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct File {
    pub name: String,
    pub data: Secret,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Exported {
    pub activity: Id,
    pub data: Secret,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ExportedPasskey {
    pub file: Secret,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportReport {
    pub added: usize,
    pub merged: usize,
    pub skipped: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Generated {
    pub password: Secret,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GeneratedView {
    pub id: Id,
    pub password: Secret,
    pub place: Option<String>,
    pub created: u64,
    #[serde(default)]
    pub username: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Status {
    pub vault: bool,
    pub unlocked: bool,
    pub devices: usize,
    pub listening: Option<String>,
    pub last_sync: Option<u64>,
    pub sync_error: Option<String>,
    #[serde(default)]
    pub offline: Vec<String>,
    #[serde(default)]
    pub waiting: Vec<String>,
    pub recovery: bool,
    #[serde(default)]
    pub newer_format: bool,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub hidden_status: Option<HiddenView>,
    #[serde(default)]
    pub joined_through: Option<String>,
    #[serde(default)]
    pub changes: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HiddenView {
    pub waiting_for_devices: bool,
    #[serde(default)]
    pub waiting_for: Vec<String>,
    pub weaker_deniability: bool,
    pub entries: u32,
    pub opaque_rows: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncReport {
    pub received: usize,
    pub sent: usize,
    pub files: usize,
    pub peers: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceView {
    pub fingerprint: String,
    pub name: String,
    pub kind: String,
    pub this: bool,
    pub added: u64,
    pub seen: Option<u64>,
    pub addresses: Vec<String>,
    #[serde(default)]
    pub release: Option<String>,
    #[serde(default)]
    pub protocol: u32,
    #[serde(default)]
    pub last_seen: Option<u64>,
    #[serde(default)]
    pub behind: bool,
    #[serde(default)]
    pub outdated: bool,
    #[serde(default)]
    pub silent: bool,
    #[serde(default)]
    pub twin: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InviteView {
    pub link: Secret,
    pub expires: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct JoinView {
    pub stage: String,
    pub link: Option<Secret>,
    pub expires: u64,
    pub host: Option<String>,
    pub note: Option<String>,
    pub detail: Option<String>,
    pub complete: bool,
    pub reached: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuestView {
    pub fingerprint: String,
    pub name: String,
    pub kind: String,
    pub known: bool,
    pub state: String,
    pub reached: Option<bool>,
    pub obstacle: Option<String>,
    pub vpn: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FirewallView {
    pub system: String,
    pub command: Option<String>,
    pub port: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ErrorCode {
    WrongPassword,
    Locked,
    NoVault,
    Rekeyed,
    NotFound,
    Duplicate { id: Id },
    Conflict,
    Invalid,
    Network,
    Corrupt,
    Throttled { seconds: u32 },
    Internal,
    Unpaired,
    Refused { reason: tessera_core::webauthn::Reason },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[error("{message}")]
pub struct ApiError {
    pub code: ErrorCode,
    pub message: String,
}

impl ApiError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self { code, message: message.into() }
    }
}

impl From<tessera_core::Error> for ApiError {
    fn from(error: tessera_core::Error) -> Self {
        use tessera_core::Error;
        let code = match &error {
            Error::WrongPassword => ErrorCode::WrongPassword,
            Error::Rekeyed => ErrorCode::Rekeyed,
            Error::NotFound => ErrorCode::NotFound,
            Error::Duplicate { id } => ErrorCode::Duplicate { id: *id },
            Error::Conflict => ErrorCode::Conflict,
            Error::Invalid(_) => ErrorCode::Invalid,
            Error::Newer | Error::Unknown => ErrorCode::Invalid,
            Error::Network(_) => ErrorCode::Network,
            Error::Corrupt => ErrorCode::Corrupt,
            Error::Throttled { seconds } => ErrorCode::Throttled { seconds: *seconds },
            Error::Crypto | Error::Storage(_) => ErrorCode::Internal,
            Error::Refused(refusal) => ErrorCode::Refused { reason: refusal.reason },
        };
        Self::new(code, error.to_string())
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Response {
    Ok(serde_json::Value),
    Error(ApiError),
}

pub struct Client {
    reader: BufReader<Stream>,
    writer: Stream,
}

impl Client {
    pub fn connect(path: &Path) -> Result<Self, ApiError> {
        let stream = Stream::connect(path).map_err(|error| {
            ApiError::new(ErrorCode::Internal, format!("the Tessera daemon is not running ({}: {error})", path.display()))
        })?;
        let writer = stream.try_clone().map_err(|error| ApiError::new(ErrorCode::Internal, error.to_string()))?;
        Ok(Self { reader: BufReader::new(stream), writer })
    }

    pub fn call<T: DeserializeOwned>(&mut self, request: &Request) -> Result<T, ApiError> {
        let broken = |error: std::io::Error| ApiError::new(ErrorCode::Internal, format!("the daemon connection broke: {error}"));
        let mut line = Zeroizing::new(serde_json::to_vec(request).expect("requests always serialize"));
        line.push(b'\n');
        self.writer.write_all(&line).map_err(broken)?;
        let reply = read_line(&mut self.reader).map_err(broken)?;
        if reply.is_empty() {
            return Err(ApiError::new(ErrorCode::Internal, "the daemon closed the connection"));
        }
        match serde_json::from_slice(&reply) {
            Ok(Response::Ok(value)) => serde_json::from_value(value)
                .map_err(|error| ApiError::new(ErrorCode::Internal, format!("unexpected reply: {error}"))),
            Ok(Response::Error(error)) => Err(error),
            Err(error) => Err(ApiError::new(ErrorCode::Internal, format!("unreadable reply: {error}"))),
        }
    }
}

pub fn read_line(reader: &mut impl BufRead) -> std::io::Result<Zeroizing<Vec<u8>>> {
    let mut line = Zeroizing::new(Vec::new());
    let read = reader.take(MAX_LINE + 1).read_until(b'\n', &mut line)?;
    if read as u64 > MAX_LINE {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "the message is too long"));
    }
    if line.last() == Some(&b'\n') {
        line.pop();
    }
    Ok(line)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_use_a_flat_json_shape() {
        let request = Request::Reveal { id: Id([1; 16]), field: "password".into(), version: None };
        let json = serde_json::to_value(&request).unwrap();
        assert_eq!(json["op"], "reveal");
        assert_eq!(json["field"], "password");
        let parsed: Request = serde_json::from_str(r#"{"op":"unlock","password":"pw"}"#).unwrap();
        assert!(matches!(parsed, Request::Unlock { password } if password.as_str() == "pw"));
        let style: Request = serde_json::from_str(r#"{"op":"generate","style":{"kind":"letters","length":12}}"#).unwrap();
        assert!(matches!(style, Request::Generate { style: Style::Letters { length: 12 } }));
        let words: Request = serde_json::from_str(r#"{"op":"generate","style":{"kind":"words","count":6}}"#).unwrap();
        assert!(matches!(words, Request::Generate { style: Style::Words { count: 6 } }));
    }

    #[test]
    fn responses_carry_either_a_value_or_an_error() {
        let ok = serde_json::to_string(&Response::Ok(serde_json::json!({"id": Id([2; 16])}))).unwrap();
        assert!(ok.starts_with(r#"{"ok":"#));
        let error = serde_json::to_string(&Response::Error(ApiError::new(ErrorCode::Locked, "locked"))).unwrap();
        assert_eq!(error, r#"{"error":{"code":"locked","message":"locked"}}"#);
        let duplicate = ApiError::from(tessera_core::Error::Duplicate { id: Id([3; 16]) });
        let json = serde_json::to_value(&duplicate).unwrap();
        assert_eq!(json["code"]["duplicate"]["id"], Id([3; 16]).to_string());
        assert_eq!(serde_json::from_value::<ApiError>(json).unwrap(), duplicate);
    }

    #[test]
    fn an_import_report_keeps_the_keys_the_desktop_result_screen_reads() {
        let report = FileImportReport {
            activity: Id([4; 16]),
            added: 1,
            replaced: 0,
            copied: 1,
            updated: 0,
            skipped_user: 2,
            skipped_copies: 3,
            skipped_recycle: 4,
            duplicates: 3,
            renamed: 1,
            groups: 1,
            weak: 0,
            reused: 0,
            skipped: Vec::new(),
            imported: vec![ImportedEntryView { id: Id([5; 16]), title: "Mail".into(), group: "Work".into(), outcome: "new".into() }],
            group_names: vec!["Work".into()],
            created_group_names: vec!["Work".into()],
        };
        let json = serde_json::to_value(&report).unwrap();
        assert_eq!(json["activity"], Id([4; 16]).to_string());
        for (key, value) in [("added", 1), ("copied", 1), ("skipped_user", 2), ("skipped_copies", 3), ("skipped_recycle", 4)] {
            assert_eq!(json[key], value, "{key}");
        }
        assert_eq!(json["imported"][0], serde_json::json!({ "id": Id([5; 16]).to_string(), "title": "Mail", "group": "Work", "outcome": "new" }));
        assert_eq!(json["group_names"], serde_json::json!(["Work"]));
        assert_eq!(json["created_group_names"], serde_json::json!(["Work"]));
        let mut older = json;
        for key in ["imported", "group_names", "created_group_names"] {
            older.as_object_mut().unwrap().remove(key);
        }
        let parsed: FileImportReport = serde_json::from_value(older).unwrap();
        assert!(parsed.imported.is_empty() && parsed.group_names.is_empty(), "a report from an older daemon still reads");
    }

    #[test]
    fn long_lines_are_refused() {
        let mut input = std::io::Cursor::new(vec![b'x'; MAX_LINE as usize + 10]);
        assert!(read_line(&mut input).is_err());
        let mut input = std::io::Cursor::new(b"one\ntwo\n".to_vec());
        assert_eq!(read_line(&mut input).unwrap().as_slice(), b"one");
        assert_eq!(read_line(&mut input).unwrap().as_slice(), b"two");
        assert!(read_line(&mut input).unwrap().is_empty());
    }

    #[test]
    fn the_line_limit_fits_the_largest_import_request() {
        let encoded = (tessera_core::import::MAX_FILE as u64).div_ceil(3) * 4;
        assert!(MAX_LINE >= encoded * 3 + 4096, "the file, the Firefox database and the key file all fit one line");
    }
}
