use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

use crate::clock::Stamp;
use crate::error::{Error, Result};
use crate::id::Id;

pub const MAX_HISTORY: usize = 10;
pub const CUSTOM_PREFIX: &str = "custom.";

pub mod option {
    pub const MARKDOWN: &str = "option.markdown";
    pub const ON: &str = "on";
    pub const OFF: &str = "off";
    pub const DETECTED: &str = "auto";
    pub const ALL: [&str; 1] = [MARKDOWN];

    pub fn known(name: &str) -> bool {
        name == MARKDOWN
    }

    pub fn valid(name: &str, value: &str) -> bool {
        name == MARKDOWN && matches!(value, ON | OFF | DETECTED)
    }
}

pub mod field {
    pub const TITLE: &str = "title";
    pub const USERNAME: &str = "username";
    pub const PASSWORD: &str = "password";
    pub const URLS: &str = "urls";
    pub const NOTES: &str = "notes";
    pub const TOTP: &str = "totp";
    pub const CARD_HOLDER: &str = "card.holder";
    pub const CARD_NUMBER: &str = "card.number";
    pub const CARD_EXPIRY: &str = "card.expiry";
    pub const CARD_CVV: &str = "card.cvv";
    pub const CARD_PIN: &str = "card.pin";
    pub const BILLING_NAME: &str = "card.billing.name";
    pub const BILLING_EMAIL: &str = "card.billing.email";
    pub const BILLING_PHONE: &str = "card.billing.phone";
    pub const BILLING_LINE1: &str = "card.billing.line1";
    pub const BILLING_LINE2: &str = "card.billing.line2";
    pub const BILLING_CITY: &str = "card.billing.city";
    pub const BILLING_REGION: &str = "card.billing.region";
    pub const BILLING_POSTAL: &str = "card.billing.postal";
    pub const BILLING_COUNTRY: &str = "card.billing.country";
    pub const SSH_PRIVATE: &str = "ssh.private";
    pub const SSH_PUBLIC: &str = "ssh.public";
    pub const SSH_PASSPHRASE: &str = "ssh.passphrase";
    pub const PASSKEY_RP: &str = "passkey.rp";
    pub const PASSKEY_ID: &str = "passkey.id";
    pub const PASSKEY_USER: &str = "passkey.user";
    pub const PASSKEY_NAME: &str = "passkey.name";
    pub const PASSKEY_KEY: &str = "passkey.key";
    pub const PASSKEY_DISCOVERABLE: &str = "passkey.discoverable";
    pub const PASSKEY_LABEL: &str = "passkey.label";
    pub const GROUP: &str = "group";
    pub const TRASHED: &str = "trashed";
    pub const SOURCE: &str = "source";
    pub const SPACE: &str = "space";
    pub const POSITION: &str = "position";
    pub const GENERATED_PLACE: &str = "generated.place";
    pub const GENERATED_DOMAIN: &str = "generated.domain";
    pub const GENERATED_PACKAGE: &str = "generated.package";
    pub const INBOX_KEY: &str = "inbox.key";
    pub const INBOX_PUBLIC: &str = "inbox.public";
    pub const APP_PACKAGE: &str = "app.package";
    pub const APP_NAME: &str = "app.name";
    pub const APP_ICON: &str = "app.icon";
    pub const WEBSITE_HOST: &str = "website.host";
    pub const WEBSITE_ICON: &str = "website.icon";
    pub const WEBSITE_QUALITY: &str = "website.quality";
}

pub const BILLING_FIELDS: [&str; 9] = [
    field::BILLING_NAME,
    field::BILLING_EMAIL,
    field::BILLING_PHONE,
    field::BILLING_LINE1,
    field::BILLING_LINE2,
    field::BILLING_CITY,
    field::BILLING_REGION,
    field::BILLING_POSTAL,
    field::BILLING_COUNTRY,
];

pub const ORDERED_FIELDS: [&str; 23] = [
    field::TITLE,
    field::USERNAME,
    field::PASSWORD,
    field::TOTP,
    field::URLS,
    field::CARD_HOLDER,
    field::CARD_NUMBER,
    field::CARD_EXPIRY,
    field::CARD_CVV,
    field::CARD_PIN,
    field::BILLING_NAME,
    field::BILLING_EMAIL,
    field::BILLING_PHONE,
    field::BILLING_LINE1,
    field::BILLING_LINE2,
    field::BILLING_CITY,
    field::BILLING_REGION,
    field::BILLING_POSTAL,
    field::BILLING_COUNTRY,
    field::SSH_PUBLIC,
    field::SSH_PRIVATE,
    field::SSH_PASSPHRASE,
    field::NOTES,
];

const META_FIELDS: [&str; 4] = [field::GROUP, field::TRASHED, field::SOURCE, field::SPACE];
const UNTRACKED_FIELDS: [&str; 10] = [
    field::WEBSITE_HOST,
    field::WEBSITE_ICON,
    field::WEBSITE_QUALITY,
    field::APP_ICON,
    field::POSITION,
    field::GENERATED_PLACE,
    field::GENERATED_DOMAIN,
    field::GENERATED_PACKAGE,
    field::INBOX_KEY,
    field::INBOX_PUBLIC,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FieldChangeKind {
    Added,
    Changed,
    Removed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldChange {
    pub name: String,
    pub kind: FieldChangeKind,
}

pub fn field_changes(
    before: &BTreeMap<String, Value>,
    before_options: Option<&BTreeMap<String, String>>,
    after: &BTreeMap<String, Value>,
    after_options: Option<&BTreeMap<String, String>>,
) -> Vec<FieldChange> {
    let tracked = |name: &&String| !UNTRACKED_FIELDS.contains(&name.as_str()) && !META_FIELDS.contains(&name.as_str());
    let mut names: Vec<&String> = before.keys().chain(after.keys()).filter(tracked).collect();
    names.sort();
    names.dedup();
    let mut keys: Vec<FieldChangeKind> = Vec::new();
    let mut changes: Vec<FieldChange> = names
        .into_iter()
        .filter_map(|name| {
            let kind = match (before.get(name), after.get(name)) {
                (None, Some(_)) => FieldChangeKind::Added,
                (Some(_), None) => FieldChangeKind::Removed,
                (Some(old), Some(new)) if old != new => FieldChangeKind::Changed,
                _ => return None,
            };
            if let Some((_, part)) = passkey_field(name) {
                keys.push(if part == "key" { kind } else { FieldChangeKind::Changed });
                return None;
            }
            Some(FieldChange { name: name.clone(), kind })
        })
        .collect();
    if !keys.is_empty() {
        let whole = |wanted: FieldChangeKind| keys.contains(&wanted) && keys.iter().all(|kind| *kind == wanted || *kind == FieldChangeKind::Changed);
        let kind = if whole(FieldChangeKind::Added) {
            FieldChangeKind::Added
        } else if whole(FieldChangeKind::Removed) {
            FieldChangeKind::Removed
        } else {
            FieldChangeKind::Changed
        };
        changes.push(FieldChange { name: PASSKEY.to_owned(), kind });
    }
    if let (Some(before), Some(after)) = (before_options, after_options) {
        let chosen = |options: &BTreeMap<String, String>, name: &str| options.get(name).filter(|value| value.as_str() != option::DETECTED).cloned();
        for name in option::ALL {
            if chosen(before, name) != chosen(after, name) {
                changes.push(FieldChange { name: name.to_string(), kind: FieldChangeKind::Changed });
            }
        }
    }
    changes
}
const SECRET_FIELDS: [&str; 9] = [
    field::PASSWORD,
    field::TOTP,
    field::CARD_NUMBER,
    field::CARD_CVV,
    field::CARD_PIN,
    field::SSH_PRIVATE,
    field::SSH_PASSPHRASE,
    field::PASSKEY_KEY,
    field::INBOX_KEY,
];

pub const PASSKEY: &str = "passkey";

pub const PASSKEY_PARTS: [&str; 7] = ["rp", "id", "user", "name", "key", "discoverable", "label"];

pub fn passkey_field(name: &str) -> Option<(Option<&str>, &str)> {
    let rest = name.strip_prefix("passkey.")?;
    let (slot, part) = match rest.rsplit_once('.') {
        Some((slot, part)) if !slot.is_empty() && slot.chars().all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_')) => (Some(slot), part),
        Some(_) => return None,
        None => (None, rest),
    };
    PASSKEY_PARTS.contains(&part).then_some((slot, part))
}

pub fn passkey_field_name(slot: Option<&str>, part: &str) -> String {
    match slot {
        Some(slot) => format!("passkey.{slot}.{part}"),
        None => format!("passkey.{part}"),
    }
}

pub fn is_secret_field(name: &str) -> bool {
    SECRET_FIELDS.contains(&name) || passkey_field(name).is_some_and(|(_, part)| part == "key")
}

pub(crate) fn is_meta_field(name: &str) -> bool {
    META_FIELDS.contains(&name)
}

pub fn is_billing_field(name: &str) -> bool {
    BILLING_FIELDS.contains(&name)
}

pub fn is_known_field(name: &str) -> bool {
    use field::*;
    [
        TITLE, USERNAME, PASSWORD, URLS, NOTES, TOTP, CARD_HOLDER, CARD_NUMBER, CARD_EXPIRY, CARD_CVV, CARD_PIN,
        SSH_PRIVATE, SSH_PUBLIC, SSH_PASSPHRASE, GROUP, TRASHED,
    ]
    .contains(&name)
        || passkey_field(name).is_some()
        || is_billing_field(name)
        || name.strip_prefix(CUSTOM_PREFIX).is_some_and(|custom| !custom.trim().is_empty())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Login,
    Note,
    Card,
    Ssh,
    Group,
    Usage,
    Generated,
    Activity,
    Inbox,
    InboxKey,
    AppIcon,
    WebsiteIcon,
}

impl Kind {
    pub fn is_record(self) -> bool {
        matches!(self, Kind::Usage | Kind::Generated | Kind::Activity | Kind::Inbox | Kind::InboxKey | Kind::AppIcon | Kind::WebsiteIcon)
    }
}

const APP_PREFIX: &str = "androidapp://";
const SETTINGS_APP: &str = "androidapp://com.android.settings";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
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

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
pub struct Field {
    #[serde(rename = "v", default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(rename = "p", default, skip_serializing_if = "is_false")]
    pub protected: bool,
    #[zeroize(skip)]
    #[serde(rename = "s")]
    pub stamp: Stamp,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
pub struct Value {
    #[serde(rename = "v")]
    pub value: String,
    #[serde(rename = "p", default, skip_serializing_if = "is_false")]
    pub protected: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
pub struct OptionField {
    #[serde(rename = "v", default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[zeroize(skip)]
    #[serde(rename = "s")]
    pub stamp: Stamp,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(from = "StoredVersion")]
pub struct Version {
    pub stamp: Stamp,
    pub fields: BTreeMap<String, Value>,
    pub options: Option<BTreeMap<String, String>>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Attachment {
    pub name: String,
    pub size: u64,
    #[serde(default, skip_serializing_if = "is_false")]
    pub removed: bool,
    pub stamp: Stamp,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(from = "StoredItem")]
pub struct Item {
    pub format: u32,
    pub id: Id,
    pub kind: Kind,
    pub created: Stamp,
    pub fields: BTreeMap<String, Field>,
    pub options: BTreeMap<String, OptionField>,
    pub attachments: BTreeMap<Id, Attachment>,
    pub history: Vec<Version>,
    pub purged: Option<Stamp>,
}

#[derive(Deserialize)]
struct StoredVersion {
    stamp: Stamp,
    fields: BTreeMap<String, Value>,
    #[serde(default)]
    billing: BTreeMap<String, Value>,
    #[serde(default)]
    options: Option<BTreeMap<String, String>>,
}

impl From<StoredVersion> for Version {
    fn from(stored: StoredVersion) -> Self {
        let mut fields = stored.fields;
        fields.extend(stored.billing);
        Self { stamp: stored.stamp, fields, options: stored.options }
    }
}

#[derive(Serialize)]
struct StoredVersionRef<'a> {
    stamp: &'a Stamp,
    fields: BTreeMap<&'a str, &'a Value>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    billing: BTreeMap<&'a str, &'a Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    options: &'a Option<BTreeMap<String, String>>,
}

impl Serialize for Version {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        let (fields, billing) = split_billing(&self.fields);
        StoredVersionRef { stamp: &self.stamp, fields, billing, options: &self.options }.serialize(serializer)
    }
}

#[derive(Deserialize)]
struct StoredItem {
    #[serde(default = "crate::format::default_version", deserialize_with = "crate::format::item_version")]
    format: u32,
    id: Id,
    kind: Kind,
    created: Stamp,
    #[serde(default)]
    fields: BTreeMap<String, Field>,
    #[serde(default)]
    billing: BTreeMap<String, Field>,
    #[serde(default)]
    options: BTreeMap<String, OptionField>,
    #[serde(default)]
    attachments: BTreeMap<Id, Attachment>,
    #[serde(default)]
    history: Vec<Version>,
    #[serde(default)]
    purged: Option<Stamp>,
}

impl From<StoredItem> for Item {
    fn from(stored: StoredItem) -> Self {
        let mut fields = stored.fields;
        for (name, theirs) in stored.billing {
            if fields.get(&name).is_none_or(|ours| newer(&theirs.stamp, &theirs, &ours.stamp, ours)) {
                fields.insert(name, theirs);
            }
        }
        Self {
            format: stored.format,
            id: stored.id,
            kind: stored.kind,
            created: stored.created,
            fields,
            options: stored.options,
            attachments: stored.attachments,
            history: stored.history,
            purged: stored.purged,
        }
    }
}

#[derive(Serialize)]
struct StoredItemRef<'a> {
    format: u32,
    id: Id,
    kind: Kind,
    created: &'a Stamp,
    fields: BTreeMap<&'a str, &'a Field>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    billing: BTreeMap<&'a str, &'a Field>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    options: &'a BTreeMap<String, OptionField>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    attachments: &'a BTreeMap<Id, Attachment>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    history: &'a Vec<Version>,
    #[serde(skip_serializing_if = "Option::is_none")]
    purged: &'a Option<Stamp>,
}

impl Serialize for Item {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        let (fields, billing) = split_billing(&self.fields);
        StoredItemRef {
            format: self.stored_format(),
            id: self.id,
            kind: self.kind,
            created: &self.created,
            fields,
            billing,
            options: &self.options,
            attachments: &self.attachments,
            history: &self.history,
            purged: &self.purged,
        }
        .serialize(serializer)
    }
}

fn split_billing<T>(fields: &BTreeMap<String, T>) -> (BTreeMap<&str, &T>, BTreeMap<&str, &T>) {
    fields.iter().map(|(name, value)| (name.as_str(), value)).partition(|(name, _)| !is_billing_field(name))
}

impl Item {
    pub fn new(id: Id, kind: Kind, created: Stamp) -> Self {
        Self {
            format: crate::format::CURRENT,
            id,
            kind,
            created,
            fields: BTreeMap::new(),
            options: BTreeMap::new(),
            attachments: BTreeMap::new(),
            history: Vec::new(),
            purged: None,
        }
    }

    pub fn stored_format(&self) -> u32 {
        let billing = self.fields.iter().any(|(name, field)| field.value.is_some() && is_billing_field(name));
        if billing { self.format.max(crate::format::BILLING) } else { self.format }
    }

    pub fn value(&self, name: &str) -> Option<&str> {
        self.fields.get(name).and_then(|field| field.value.as_deref())
    }

    pub fn is_purged(&self) -> bool {
        self.purged.is_some()
    }

    pub fn trashed_at(&self) -> Option<u64> {
        self.value(field::TRASHED).and_then(|millis| millis.parse().ok())
    }

    pub fn group(&self) -> Option<Id> {
        self.value(field::GROUP).and_then(|id| id.parse().ok())
    }

    pub fn option(&self, name: &str) -> Option<&str> {
        if self.kind != Kind::Note || !option::known(name) {
            return None;
        }
        self.options
            .get(name)
            .and_then(|field| field.value.as_deref())
            .filter(|value| option::valid(name, value))
    }

    pub fn options(&self) -> BTreeMap<String, String> {
        if self.kind != Kind::Note {
            return BTreeMap::new();
        }
        self.options
            .iter()
            .filter_map(|(name, field)| {
                let value = field.value.as_deref()?;
                option::valid(name, value).then(|| (name.clone(), value.to_owned()))
            })
            .collect()
    }

    pub fn keep_options_for_kind(&mut self) {
        if self.kind != Kind::Note {
            self.options.clear();
        }
    }

    pub fn has_option(&self, name: &str) -> bool {
        self.option(name).is_some()
    }

    pub fn set_option(&mut self, name: &str, value: Option<String>, stamp: Stamp) {
        if self.is_purged() || self.kind != Kind::Note || !option::known(name) {
            return;
        }
        if let Some(value) = value.as_deref()
            && !option::valid(name, value)
        {
            return;
        }
        let value = value.filter(|value| option::valid(name, value));
        match self.options.get(name) {
            Some(current) if current.stamp >= stamp => {}
            None if value.is_none() => {}
            _ => {
                self.options.insert(name.to_owned(), OptionField { value, stamp });
            }
        }
    }

    fn auto_valid(&self) -> bool {
        let Some(field) = self.options.get(option::MARKDOWN) else {
            return false;
        };
        self.fields.get(field::NOTES).is_some_and(|notes| notes.stamp <= field.stamp)
    }

    pub fn search_notes(&self) -> &str {
        if self.kind != Kind::Note {
            return "";
        }
        self.fields
            .get(field::NOTES)
            .filter(|notes| !notes.protected)
            .and_then(|notes| notes.value.as_deref())
            .unwrap_or("")
    }

    pub fn markdown(&self) -> bool {
        if self.kind != Kind::Note {
            return false;
        }
        match self.option(option::MARKDOWN) {
            Some(option::ON) => true,
            Some(option::DETECTED) => self.auto_valid(),
            _ => false,
        }
    }

    pub fn detect_markdown(&mut self, stamp: Stamp) {
        if self.kind != Kind::Note {
            return;
        }
        let current = self.options.get(option::MARKDOWN).and_then(|field| field.value.as_deref());
        if matches!(current, Some(option::ON) | Some(option::OFF)) {
            return;
        }
        if self.value(field::NOTES).is_some_and(crate::markdown::looks) {
            if current != Some(option::DETECTED) || !self.auto_valid() {
                let stamp = self.fields.get(field::NOTES).map(|notes| notes.stamp.max(stamp)).unwrap_or(stamp);
                self.set_option(option::MARKDOWN, Some(option::DETECTED.to_owned()), stamp);
            }
        } else if current.is_some() {
            self.set_option(option::MARKDOWN, None, stamp);
        }
    }

    pub fn live_attachments(&self) -> impl Iterator<Item = (&Id, &Attachment)> {
        self.attachments.iter().filter(|(_, attachment)| !attachment.removed)
    }

    pub fn tags(&self) -> Vec<Tag> {
        let urls: Vec<String> = self.value(field::URLS).map(|urls| urls.lines().map(|url| url.trim().to_ascii_lowercase()).collect()).unwrap_or_default();
        let wifi = urls.iter().any(|url| url == SETTINGS_APP);
        let app = urls.iter().any(|url| url.starts_with(APP_PREFIX) && url != SETTINGS_APP);
        [
            (self.kind == Kind::Note).then_some(Tag::Note),
            (self.kind == Kind::Card).then_some(Tag::Card),
            (self.kind == Kind::Ssh).then_some(Tag::Ssh),
            wifi.then_some(Tag::Wifi),
            app.then_some(Tag::App),
            self.value(field::TOTP).is_some().then_some(Tag::Totp),
            self.fields.iter().any(|(name, field)| field.value.is_some() && passkey_field(name).is_some_and(|(_, part)| part == "key")).then_some(Tag::Passkey),
            self.live_attachments().next().is_some().then_some(Tag::Files),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    pub fn set(&mut self, name: &str, value: Option<String>, protected: bool, stamp: Stamp) {
        if self.is_purged() {
            return;
        }
        if option::known(name) {
            self.set_option(name, value, stamp);
            return;
        }
        let value = value.filter(|value| !value.is_empty());
        let protected = protected && value.is_some();
        match self.fields.get(name) {
            Some(current) if current.stamp >= stamp => {}
            Some(current) if current.value == value && current.protected == protected => {}
            None if value.is_none() => {}
            _ => {
                self.fields.insert(name.to_owned(), Field { value, protected, stamp });
            }
        }
    }

    pub fn content(&self) -> BTreeMap<String, Value> {
        self.fields
            .iter()
            .filter(|(name, _)| !META_FIELDS.contains(&name.as_str()))
            .filter_map(|(name, field)| {
                field.value.as_ref().map(|value| {
                    (name.clone(), Value { value: value.clone(), protected: field.protected })
                })
            })
            .collect()
    }

    pub fn remember(&mut self, stamp: Stamp) {
        if self.kind == Kind::Group || self.is_purged() {
            return;
        }
        let fields = self.content();
        if fields.is_empty() {
            return;
        }
        let options = self.options();
        if self.history.iter().any(|version| version.fields == fields && version.options.as_ref() == Some(&options)) {
            return;
        }
        self.history.push(Version { stamp, fields, options: Some(options) });
        self.trim_history();
    }

    pub fn purge(&mut self, stamp: Stamp) {
        self.fields.clear();
        self.options.clear();
        self.attachments.clear();
        self.history.clear();
        self.purged = Some(match self.purged {
            Some(current) => current.min(stamp),
            None => stamp,
        });
    }

    fn merge_body(&mut self, other: &Item) -> Result<()> {
        if self.id != other.id || self.kind != other.kind {
            return Err(Error::Corrupt);
        }
        self.created = self.created.min(other.created);
        self.format = self.format.max(other.format);
        if let Some(stamp) = other.purged {
            self.purge(stamp);
        }
        if self.is_purged() {
            return Ok(());
        }
        for (name, theirs) in &other.fields {
            if self.fields.get(name).is_none_or(|ours| newer(&theirs.stamp, theirs, &ours.stamp, ours)) {
                self.fields.insert(name.clone(), theirs.clone());
            }
        }
        if self.kind == Kind::Note {
            for (name, theirs) in &other.options {
                if self.options.get(name).is_none_or(|ours| option_wins(theirs, ours)) {
                    self.options.insert(name.clone(), theirs.clone());
                }
            }
        } else {
            self.options.clear();
        }
        for (id, theirs) in &other.attachments {
            let merged = match self.attachments.get(id) {
                None => theirs.clone(),
                Some(ours) => {
                    let removed = ours.removed || theirs.removed;
                    let mut winner = if newer(&theirs.stamp, theirs, &ours.stamp, ours) { theirs.clone() } else { ours.clone() };
                    winner.removed = removed;
                    winner
                }
            };
            self.attachments.insert(*id, merged);
        }
        Ok(())
    }

    fn push_sides(&mut self, sides: Vec<(BTreeMap<String, Value>, BTreeMap<String, Field>, BTreeMap<String, String>)>) {
        if self.kind == Kind::Group {
            return;
        }
        let merged = self.content();
        for (content, fields, options) in sides {
            if content.is_empty() || content == merged {
                continue;
            }
            let replaced = self
                .fields
                .iter()
                .filter(|(name, field)| !META_FIELDS.contains(&name.as_str()) && fields.get(*name).map(|side| side.stamp) != Some(field.stamp))
                .map(|(_, field)| field.stamp)
                .max();
            if let Some(stamp) = replaced {
                self.history.push(Version { stamp, fields: content, options: Some(options) });
            }
        }
    }

    fn finish_history(&mut self) {
        self.history.sort();
        let mut kept: Vec<(BTreeMap<String, Value>, Option<BTreeMap<String, String>>)> = Vec::new();
        self.history.retain(|version| {
            let key = (version.fields.clone(), version.options.clone());
            let fresh = !kept.contains(&key);
            if fresh {
                kept.push(key);
            }
            fresh
        });
        self.trim_history();
    }

    pub fn merge(&mut self, other: &Item) -> Result<()> {
        if self.id != other.id || self.kind != other.kind {
            return Err(Error::Corrupt);
        }
        let sides = vec![
            (self.content(), self.fields.clone(), self.options()),
            (other.content(), other.fields.clone(), other.options()),
        ];
        self.merge_body(other)?;
        if self.is_purged() {
            return Ok(());
        }
        self.history.extend(other.history.iter().cloned());
        self.push_sides(sides);
        self.finish_history();
        Ok(())
    }

    pub(crate) fn merge_many(items: Vec<Item>) -> Result<Item> {
        let mut iter = items.into_iter();
        let Some(mut merged) = iter.next() else {
            return Err(Error::Corrupt);
        };
        let others: Vec<Item> = iter.collect();
        for other in &others {
            if merged.id != other.id || merged.kind != other.kind {
                return Err(Error::Corrupt);
            }
        }
        if merged.is_purged() || others.iter().any(|other| other.purged.is_some()) {
            for other in &others {
                merged.merge_body(other)?;
            }
            return Ok(merged);
        }
        let mut sides = vec![(merged.content(), merged.fields.clone(), merged.options())];
        for other in &others {
            sides.push((other.content(), other.fields.clone(), other.options()));
            merged.history.extend(other.history.iter().cloned());
            merged.merge_body(other)?;
        }
        merged.push_sides(sides);
        merged.finish_history();
        Ok(merged)
    }

    pub fn visible_history(&self) -> &[Version] {
        let mut end = self.history.len();
        while end > 0 && self.unchanged_since(&self.history[end - 1]) {
            end -= 1;
        }
        &self.history[..end]
    }

    pub fn version_changes(&self) -> Vec<Option<Vec<FieldChange>>> {
        let history = self.visible_history();
        history
            .iter()
            .enumerate()
            .map(|(index, version)| {
                let previous = index.checked_sub(1).map(|earlier| &history[earlier])?;
                Some(field_changes(&previous.fields, previous.options.as_ref(), &version.fields, version.options.as_ref()))
            })
            .collect()
    }

    pub fn current_changes(&self) -> Option<Vec<FieldChange>> {
        let newest = self.visible_history().last()?;
        let options = self.options();
        Some(field_changes(&newest.fields, newest.options.as_ref(), &self.content(), Some(&options)))
    }

    pub fn forget_unchanged(&mut self, stamp: Stamp) {
        if self.history.last().is_some_and(|newest| newest.stamp == stamp && self.unchanged_since(newest)) {
            self.history.pop();
        }
    }

    fn unchanged_since(&self, version: &Version) -> bool {
        field_changes(&version.fields, version.options.as_ref(), &self.content(), Some(&self.options())).is_empty()
    }

    fn trim_history(&mut self) {
        if self.history.len() > MAX_HISTORY {
            self.history.drain(..self.history.len() - MAX_HISTORY);
        }
    }
}

fn newer<T: Ord>(theirs_stamp: &Stamp, theirs: &T, ours_stamp: &Stamp, ours: &T) -> bool {
    (theirs_stamp, theirs) > (ours_stamp, ours)
}

fn option_wins(theirs: &OptionField, ours: &OptionField) -> bool {
    let explicit = |value: Option<&str>| matches!(value, Some(option::ON) | Some(option::OFF));
    match (explicit(theirs.value.as_deref()), explicit(ours.value.as_deref())) {
        (true, false) => true,
        (false, true) => false,
        _ => newer(&theirs.stamp, theirs, &ours.stamp, ours),
    }
}

pub fn revision(item: &Item) -> String {
    use aws_lc_rs::digest;
    use base64::Engine;
    use base64::engine::general_purpose::STANDARD;

    let canonical = Zeroizing::new(serde_json::to_vec(item).unwrap_or_default());
    STANDARD.encode(digest::digest(&digest::SHA256, &canonical).as_ref())
}

fn is_false(value: &bool) -> bool {
    !value
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stamp(millis: u64, device: u8) -> Stamp {
        Stamp { millis, counter: 0, device: Id([device; 16]) }
    }

    fn login() -> Item {
        Item::new(Id([9; 16]), Kind::Login, stamp(1, 1))
    }

    #[test]
    fn later_writes_win_per_field() {
        let mut ours = login();
        ours.set(field::TITLE, Some("Ours".into()), false, stamp(10, 1));
        ours.set(field::PASSWORD, Some("old".into()), true, stamp(10, 1));
        let mut theirs = ours.clone();
        theirs.set(field::PASSWORD, Some("new".into()), true, stamp(20, 2));
        ours.set(field::TITLE, Some("Renamed".into()), false, stamp(30, 1));
        let mut left = ours.clone();
        left.merge(&theirs).unwrap();
        let mut right = theirs.clone();
        right.merge(&ours).unwrap();
        assert_eq!(left, right);
        assert_eq!(left.value(field::TITLE), Some("Renamed"));
        assert_eq!(left.value(field::PASSWORD), Some("new"));
    }

    #[test]
    fn older_writes_are_ignored() {
        let mut item = login();
        item.set(field::TITLE, Some("New".into()), false, stamp(20, 1));
        item.set(field::TITLE, Some("Old".into()), false, stamp(10, 2));
        assert_eq!(item.value(field::TITLE), Some("New"));
    }

    #[test]
    fn empty_values_clear_the_field() {
        let mut item = login();
        item.set(field::NOTES, Some("text".into()), true, stamp(10, 1));
        item.set(field::NOTES, Some(String::new()), true, stamp(20, 1));
        assert_eq!(item.value(field::NOTES), None);
        assert!(!item.fields[field::NOTES].protected);
    }

    #[test]
    fn purge_wins_and_wipes_everything() {
        let mut ours = login();
        ours.set(field::PASSWORD, Some("secret".into()), true, stamp(10, 1));
        let mut theirs = ours.clone();
        theirs.purge(stamp(20, 2));
        ours.set(field::PASSWORD, Some("newer".into()), true, stamp(30, 1));
        ours.merge(&theirs).unwrap();
        assert!(ours.is_purged());
        assert!(ours.fields.is_empty());
        ours.set(field::TITLE, Some("ghost".into()), false, stamp(40, 1));
        assert!(ours.fields.is_empty());
    }

    #[test]
    fn removed_attachments_stay_removed() {
        let mut ours = login();
        let id = Id([3; 16]);
        ours.attachments.insert(id, Attachment { name: "a.txt".into(), size: 1, removed: false, stamp: stamp(10, 1) });
        let mut theirs = ours.clone();
        theirs.attachments.get_mut(&id).unwrap().removed = true;
        theirs.attachments.get_mut(&id).unwrap().stamp = stamp(11, 2);
        ours.attachments.get_mut(&id).unwrap().name = "b.txt".into();
        ours.attachments.get_mut(&id).unwrap().stamp = stamp(12, 1);
        ours.merge(&theirs).unwrap();
        assert!(ours.attachments[&id].removed);
        assert_eq!(ours.live_attachments().count(), 0);
    }

    #[test]
    fn tags_follow_what_the_item_holds() {
        let mut item = login();
        assert!(item.tags().is_empty());
        item.set(field::URLS, Some("https://example.com\n ANDROIDAPP://com.android.settings ".into()), false, stamp(2, 1));
        assert_eq!(item.tags(), [Tag::Wifi]);
        item.set(field::URLS, Some("androidapp://com.android.settings\nandroidapp://org.thunderbird.android".into()), false, stamp(3, 1));
        item.set(field::TOTP, Some("otpauth://totp/a?secret=JBSWY3DPEHPK3PXP".into()), true, stamp(3, 1));
        item.set(field::PASSKEY_KEY, Some("key".into()), true, stamp(3, 1));
        let id = Id([3; 16]);
        item.attachments.insert(id, Attachment { name: "a.txt".into(), size: 1, removed: false, stamp: stamp(3, 1) });
        assert_eq!(item.tags(), [Tag::Wifi, Tag::App, Tag::Totp, Tag::Passkey, Tag::Files]);
        item.attachments.get_mut(&id).unwrap().removed = true;
        item.set(field::TOTP, None, true, stamp(4, 1));
        item.set(field::URLS, Some("https://example.com/androidapp://com.android.settings".into()), false, stamp(4, 1));
        assert_eq!(item.tags(), [Tag::Passkey]);
        for (kind, tag) in [(Kind::Note, Tag::Note), (Kind::Card, Tag::Card), (Kind::Ssh, Tag::Ssh)] {
            assert_eq!(Item::new(Id([4; 16]), kind, stamp(1, 1)).tags(), [tag]);
        }
        assert_eq!(serde_json::to_value(Tag::Wifi).unwrap(), "wifi");
    }

    #[test]
    fn history_keeps_the_last_versions_without_meta_fields() {
        let mut item = login();
        for round in 0..15u64 {
            item.set(field::PASSWORD, Some(format!("p{round}")), true, stamp(round * 2 + 10, 1));
            item.set(field::GROUP, Some(Id([round as u8; 16]).to_string()), false, stamp(round * 2 + 10, 1));
            item.remember(stamp(round * 2 + 11, 1));
        }
        assert_eq!(item.history.len(), MAX_HISTORY);
        assert_eq!(item.history.last().unwrap().fields[field::PASSWORD].value, "p14");
        assert!(item.history.iter().all(|version| !version.fields.contains_key(field::GROUP)));
        let before = item.history.len();
        item.remember(stamp(100, 1));
        assert_eq!(item.history.len(), before);
    }

    #[test]
    fn a_password_changed_on_two_devices_apart_keeps_the_earlier_change_in_history() {
        let mut start = login();
        start.set(field::PASSWORD, Some("start".into()), true, stamp(10, 1));
        let mut phone = start.clone();
        phone.remember(stamp(20, 1));
        phone.set(field::PASSWORD, Some("phone".into()), true, stamp(20, 1));
        let mut laptop = start.clone();
        laptop.remember(stamp(30, 2));
        laptop.set(field::PASSWORD, Some("laptop".into()), true, stamp(30, 2));
        let mut left = phone.clone();
        left.merge(&laptop).unwrap();
        let mut right = laptop.clone();
        right.merge(&phone).unwrap();
        assert_eq!(left, right, "both devices end up with the same record");
        assert_eq!(left.value(field::PASSWORD), Some("laptop"), "the latest change wins");
        let earlier: Vec<&str> = left.history.iter().map(|version| version.fields[field::PASSWORD].value.as_str()).collect();
        assert_eq!(earlier, ["start", "phone"], "the losing change stays in history, every version once");
        let mut again = left.clone();
        again.merge(&right).unwrap();
        assert_eq!(again, left, "merging the same state again changes nothing");
    }

    #[test]
    fn merging_many_versions_keeps_only_stored_contents() {
        let mut base = login();
        base.set(field::TITLE, Some("Start".into()), false, stamp(1, 1));
        let mut first = base.clone();
        first.remember(stamp(2, 1));
        first.set(field::NOTES, Some("one".into()), false, stamp(2, 1));
        let mut second = base.clone();
        second.remember(stamp(3, 2));
        second.set(field::PASSWORD, Some("two".into()), true, stamp(3, 2));
        let mut third = base.clone();
        third.remember(stamp(4, 3));
        third.set(field::URLS, Some("https://three.test".into()), false, stamp(4, 3));
        let forward = Item::merge_many(vec![first.clone(), second.clone(), third.clone()]).unwrap();
        let backward = Item::merge_many(vec![third.clone(), second.clone(), first.clone()]).unwrap();
        assert_eq!(forward, backward, "the order of the concurrent versions does not matter");
        let mut blended = first.clone();
        blended.merge(&second).unwrap();
        assert_eq!(forward.value(field::NOTES), Some("one"));
        assert_eq!(forward.value(field::PASSWORD), Some("two"));
        assert_eq!(forward.value(field::URLS), Some("https://three.test"));
        let contents: Vec<BTreeMap<String, Value>> = forward.history.iter().map(|version| version.fields.clone()).collect();
        assert!(contents.contains(&first.content()));
        assert!(contents.contains(&second.content()));
        assert!(contents.contains(&third.content()));
        assert!(!contents.contains(&blended.content()), "a blend of two concurrent versions never enters History");
        assert_eq!(forward.history.len(), 4);
    }

    #[test]
    fn a_zero_format_marker_reads_as_the_current_one() {
        let item: Item = serde_json::from_str(
            r#"{"format":0,"id":"00000000000000000000000000000001","kind":"login","created":{"m":1,"c":0,"d":"11111111111111111111111111111111"}}"#,
        )
        .unwrap();
        assert_eq!(item.format, crate::format::CURRENT);
    }

    #[test]
    fn merge_reconciles_the_format_marker() {
        let first = login();
        let mut second = login();
        second.format = crate::format::CURRENT + 1;
        let mut left = first.clone();
        left.merge(&second).unwrap();
        let mut right = second.clone();
        right.merge(&first).unwrap();
        assert_eq!(left, right);
        assert_eq!(left.format, crate::format::CURRENT + 1);
    }

    fn changed(changes: &Option<Vec<FieldChange>>) -> Vec<(&str, FieldChangeKind)> {
        changes.as_ref().map(|list| list.iter().map(|change| (change.name.as_str(), change.kind)).collect()).unwrap_or_default()
    }

    #[test]
    fn each_version_names_what_its_save_changed_without_values() {
        let mut item = login();
        item.set(field::TITLE, Some("GitHub".into()), false, stamp(10, 1));
        item.set(field::PASSWORD, Some("first-secret".into()), true, stamp(10, 1));
        item.remember(stamp(20, 1));
        item.set(field::PASSWORD, Some("second-secret".into()), true, stamp(20, 1));
        item.set(field::URLS, Some("https://github.com".into()), false, stamp(20, 1));
        item.set(field::WEBSITE_ICON, Some("icon".into()), false, stamp(20, 1));
        item.remember(stamp(30, 1));
        item.set(field::URLS, None, false, stamp(30, 1));
        item.set(&format!("{CUSTOM_PREFIX}PIN"), Some("1234".into()), true, stamp(30, 1));
        let versions = item.version_changes();
        assert_eq!(versions.len(), 2);
        assert_eq!(versions[0], None, "the oldest kept version has nothing to compare with");
        assert_eq!(changed(&versions[1]), [(field::PASSWORD, FieldChangeKind::Changed), (field::URLS, FieldChangeKind::Added)], "the website icon is bookkeeping");
        assert_eq!(changed(&item.current_changes()), [("custom.PIN", FieldChangeKind::Added), (field::URLS, FieldChangeKind::Removed)]);
        let json = serde_json::to_string(&(versions, item.current_changes())).unwrap();
        assert!(!json.contains("secret") && !json.contains("1234"), "only names and kinds, never values: {json}");
        assert_eq!(login().current_changes(), None, "an entry without history has nothing to compare");
    }

    #[test]
    fn every_passkey_change_reads_as_one_passkey_change_without_raw_field_names() {
        let mut item = login();
        let key = |item: &mut Item, slot: Option<&str>, value: Option<&str>, at: u64| {
            for part in ["rp", "id", "user"] {
                item.set(&passkey_field_name(slot, part), value.map(|_| format!("{part}-{}", slot.unwrap_or("first"))), false, stamp(at, 1));
            }
            item.set(&passkey_field_name(slot, "key"), value.map(str::to_owned), true, stamp(at, 1));
        };
        key(&mut item, None, Some("k1"), 10);
        key(&mut item, Some("AAEC"), Some("k1"), 10);
        item.remember(stamp(20, 1));
        key(&mut item, Some("AAED"), Some("k2"), 20);
        key(&mut item, Some("AAEE"), Some("k3"), 20);
        assert_eq!(changed(&item.current_changes()), [(PASSKEY, FieldChangeKind::Added)], "two keys added at once are one passkey change");
        item.remember(stamp(30, 1));
        item.set(&passkey_field_name(Some("AAED"), "label"), Some("Laptop".into()), false, stamp(30, 1));
        assert_eq!(changed(&item.current_changes()), [(PASSKEY, FieldChangeKind::Changed)], "a new name changes the passkey");
        item.remember(stamp(40, 1));
        key(&mut item, Some("AAEE"), None, 40);
        key(&mut item, None, None, 40);
        key(&mut item, Some("AAEC"), None, 40);
        assert_eq!(changed(&item.current_changes()), [(PASSKEY, FieldChangeKind::Removed)]);
        item.remember(stamp(50, 1));
        key(&mut item, Some("AAED"), None, 50);
        key(&mut item, Some("AAEF"), Some("k4"), 50);
        assert_eq!(changed(&item.current_changes()), [(PASSKEY, FieldChangeKind::Changed)], "one key out and another in at once is a change");
        let names: Vec<String> = item.version_changes().into_iter().flatten().flatten().map(|change| change.name).collect();
        assert!(names.iter().all(|name| !name.starts_with("passkey.")), "{names:?}");
    }

    #[test]
    fn the_oldest_version_kept_after_trimming_is_not_compared() {
        let mut item = login();
        for round in 0..15u64 {
            item.remember(stamp(round * 2 + 11, 1));
            item.set(field::PASSWORD, Some(format!("p{round}")), true, stamp(round * 2 + 11, 1));
        }
        let versions = item.version_changes();
        assert_eq!(versions.len(), MAX_HISTORY);
        assert_eq!(versions[0], None);
        assert!(versions[1..].iter().all(|changes| changed(changes) == [(field::PASSWORD, FieldChangeKind::Changed)]));
    }

    #[test]
    fn detected_markdown_is_not_a_change_but_a_chosen_one_is() {
        let mut note = Item::new(Id([5; 16]), Kind::Note, stamp(1, 1));
        note.set(field::NOTES, Some("plain".into()), false, stamp(10, 1));
        note.remember(stamp(20, 1));
        note.set(field::NOTES, Some("# Heading".into()), false, stamp(20, 1));
        note.set_option(option::MARKDOWN, Some(option::DETECTED.into()), stamp(20, 1));
        note.remember(stamp(30, 1));
        note.set_option(option::MARKDOWN, Some(option::OFF.into()), stamp(30, 1));
        assert_eq!(changed(&note.version_changes()[1]), [(field::NOTES, FieldChangeKind::Changed)]);
        assert_eq!(changed(&note.current_changes()), [(option::MARKDOWN, FieldChangeKind::Changed)]);
    }

    #[test]
    fn versions_merged_from_two_devices_compare_in_time_order() {
        let mut start = login();
        start.set(field::USERNAME, Some("alex".into()), false, stamp(10, 1));
        start.set(field::PASSWORD, Some("start".into()), true, stamp(10, 1));
        let mut phone = start.clone();
        phone.remember(stamp(20, 1));
        phone.set(field::PASSWORD, Some("phone".into()), true, stamp(20, 1));
        let mut laptop = start.clone();
        laptop.remember(stamp(30, 2));
        laptop.set(field::USERNAME, Some("alex.m".into()), false, stamp(30, 2));
        phone.merge(&laptop).unwrap();
        let versions = phone.version_changes();
        assert_eq!(versions[0], None);
        assert!(versions[1..].iter().all(|changes| !changed(changes).is_empty()), "every later version names a change: {versions:?}");
        let mut names: Vec<&str> = versions.iter().flat_map(|changes| changed(changes)).map(|(name, _)| name).collect();
        let current = phone.current_changes();
        names.extend(changed(&current).into_iter().map(|(name, _)| name));
        assert!(names.contains(&field::PASSWORD) && names.contains(&field::USERNAME), "{names:?}");
    }

    #[test]
    fn a_save_that_changes_nothing_keeps_no_version() {
        let mut item = login();
        item.set(field::PASSWORD, Some("same".into()), true, stamp(10, 1));
        item.remember(stamp(20, 1));
        item.set(field::PASSWORD, Some("same".into()), true, stamp(20, 1));
        item.forget_unchanged(stamp(20, 1));
        assert!(item.history.is_empty(), "the same value saved again is not a version");
        item.remember(stamp(30, 1));
        item.set(field::WEBSITE_ICON, Some("icon".into()), false, stamp(30, 1));
        item.forget_unchanged(stamp(30, 1));
        assert!(item.history.is_empty(), "icon bookkeeping is not a version");
        item.remember(stamp(40, 1));
        item.set(field::PASSWORD, Some("other".into()), true, stamp(40, 1));
        item.forget_unchanged(stamp(40, 1));
        assert_eq!(item.history.len(), 1, "a real change keeps the state before it");
    }

    #[test]
    fn an_old_twin_of_the_current_state_is_hidden_from_the_list() {
        let mut item = login();
        item.set(field::PASSWORD, Some("first".into()), true, stamp(10, 1));
        item.remember(stamp(20, 1));
        item.set(field::PASSWORD, Some("second".into()), true, stamp(20, 1));
        item.remember(stamp(30, 1));
        assert_eq!(item.history.len(), 2, "a vault written before this rule holds a twin of now");
        assert_eq!(item.visible_history().len(), 1);
        assert_eq!(item.version_changes(), vec![None]);
        assert_eq!(changed(&item.current_changes()), [(field::PASSWORD, FieldChangeKind::Changed)], "now names the real last change, not the twin");
    }

    #[test]
    fn a_save_that_changes_nothing_on_one_device_gives_the_same_history_in_both_merge_orders() {
        let mut start = login();
        start.set(field::PASSWORD, Some("start".into()), true, stamp(10, 1));
        let mut phone = start.clone();
        phone.remember(stamp(20, 1));
        phone.set(field::PASSWORD, Some("start".into()), true, stamp(20, 1));
        phone.forget_unchanged(stamp(20, 1));
        let mut laptop = start.clone();
        laptop.remember(stamp(30, 2));
        laptop.set(field::PASSWORD, Some("laptop".into()), true, stamp(30, 2));
        laptop.forget_unchanged(stamp(30, 2));
        let mut one = phone.clone();
        one.merge(&laptop).unwrap();
        let mut two = laptop.clone();
        two.merge(&phone).unwrap();
        assert_eq!(one.history, two.history, "both orders agree");
        assert_eq!(one.history.len(), 1, "only the real change left a version: {:?}", one.history);
        assert_eq!(one.visible_history().len(), 1);
    }

    #[test]
    fn a_restore_shows_the_fields_it_brought_back() {
        let mut item = login();
        item.set(field::PASSWORD, Some("old".into()), true, stamp(10, 1));
        item.set(field::NOTES, Some("keep".into()), false, stamp(10, 1));
        item.remember(stamp(20, 1));
        item.set(field::PASSWORD, Some("new".into()), true, stamp(20, 1));
        item.remember(stamp(30, 1));
        item.set(field::PASSWORD, Some("old".into()), true, stamp(30, 1));
        assert_eq!(changed(&item.current_changes()), [(field::PASSWORD, FieldChangeKind::Changed)]);
    }

    #[test]
    fn history_keeps_each_content_once() {
        let mut item = login();
        let first = stamp(10, 1);
        let second = stamp(20, 1);
        let third = stamp(30, 1);
        item.set(field::PASSWORD, Some("old".into()), true, first);
        item.remember(first);
        item.set(field::PASSWORD, Some("new".into()), true, second);
        item.remember(second);
        item.set(field::PASSWORD, Some("old".into()), true, third);
        item.remember(third);
        let contents: Vec<&str> = item.history.iter().map(|version| version.fields[field::PASSWORD].value.as_str()).collect();
        assert_eq!(contents, ["old", "new"]);
    }

    #[test]
    fn merge_refuses_a_different_item() {
        let mut item = login();
        let other = Item::new(Id([8; 16]), Kind::Login, stamp(1, 1));
        assert!(item.merge(&other).is_err());
        let note = Item::new(item.id, Kind::Note, stamp(1, 1));
        assert!(item.merge(&note).is_err());
    }

    #[test]
    fn field_names_are_checked() {
        assert!(is_known_field(field::CARD_PIN));
        assert!(is_known_field(field::PASSKEY_KEY));
        assert!(is_secret_field(field::PASSKEY_KEY));
        assert!(!is_secret_field(field::PASSKEY_RP));
        assert!(is_known_field("custom.Recovery codes"));
        assert!(!is_known_field("custom. "));
        assert!(!is_known_field("color"));
        assert!(!is_known_field(option::MARKDOWN));
        assert!(!is_known_field("option.future"));
        assert!(option::known(option::MARKDOWN));
        assert!(!option::known("option.future"));
        assert!(option::valid(option::MARKDOWN, option::ON));
        assert!(option::valid(option::MARKDOWN, option::OFF));
        assert!(option::valid(option::MARKDOWN, option::DETECTED));
        assert!(!option::valid(option::MARKDOWN, "maybe"));
        assert!(!is_secret_field(option::MARKDOWN));
    }

    #[derive(Serialize, Deserialize)]
    struct OldVersion {
        stamp: Stamp,
        fields: BTreeMap<String, Value>,
    }

    #[derive(Serialize, Deserialize)]
    struct OldItem {
        format: u32,
        id: Id,
        kind: Kind,
        created: Stamp,
        #[serde(default)]
        fields: BTreeMap<String, Field>,
        #[serde(default)]
        attachments: BTreeMap<Id, Attachment>,
        #[serde(default)]
        history: Vec<OldVersion>,
        #[serde(default)]
        purged: Option<Stamp>,
    }

    #[test]
    fn options_round_trip_outside_fields_and_an_old_client_saves_without_them() {
        let mut note = Item::new(Id([5; 16]), Kind::Note, stamp(1, 1));
        note.set(field::NOTES, Some("# Plan\n- one".into()), false, stamp(2, 1));
        note.set(option::MARKDOWN, Some(option::ON.into()), false, stamp(3, 1));
        let json = serde_json::to_string(&note).unwrap();
        assert!(!json.contains("\"fields\":{\"option"), "options are not entry fields");
        let parsed: Item = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, note);
        assert!(parsed.markdown());
        assert_eq!(parsed.options().get(option::MARKDOWN).map(String::as_str), Some(option::ON));
        assert!(parsed.has_option(option::MARKDOWN));
        assert!(!parsed.content().contains_key(option::MARKDOWN), "an option is not shown as an entry field");
        let mut remembered = note.clone();
        remembered.remember(stamp(4, 1));
        assert!(!remembered.history[0].fields.contains_key(option::MARKDOWN), "an option change is not History");
        assert_eq!(remembered.history[0].options.as_ref().and_then(|map| map.get(option::MARKDOWN)).map(String::as_str), Some(option::ON));

        let old: OldItem = serde_json::from_str(&json).unwrap();
        assert!(!old.fields.keys().any(|name| name.contains("option")), "an old client sees no raw option field");
        let old_json = serde_json::to_string(&old).unwrap();
        assert!(!old_json.contains("\"options\""));
        let reloaded: Item = serde_json::from_str(&old_json).unwrap();
        assert_eq!(reloaded.value(field::NOTES), Some("# Plan\n- one"));
        assert!(!reloaded.has_option(option::MARKDOWN), "an old client save drops what it does not know");
        assert!(!reloaded.markdown());

        let legacy: Item = serde_json::from_str(
            r##"{"format":1,"id":"00000000000000000000000000000005","kind":"note","created":{"m":1,"c":0,"d":"11111111111111111111111111111111"},"fields":{"notes":{"v":"# Old","s":{"m":1,"c":0,"d":"11111111111111111111111111111111"}}}}"##,
        )
        .unwrap();
        assert!(!legacy.has_option(option::MARKDOWN), "notes saved before options stay plain");
        assert!(!legacy.markdown());
        assert!(legacy.options().is_empty());

        let mut future = parsed.clone();
        future.set_option("option.future", Some("value".into()), stamp(5, 1));
        assert_eq!(future.options().len(), 1, "the option namespace is closed");
        let mut bad = parsed.clone();
        bad.set_option(option::MARKDOWN, Some("maybe".into()), stamp(5, 1));
        assert_eq!(bad.option(option::MARKDOWN), Some(option::ON), "an unknown value is ignored");
        let mut stored: Item = serde_json::from_str(&json.replace("\"v\":\"on\"", "\"v\":\"maybe\"")).unwrap();
        assert_eq!(stored.option(option::MARKDOWN), None);
        assert!(!stored.markdown(), "an unknown stored value never counts as on");
        stored.set(field::NOTES, Some("plain".into()), false, stamp(9, 1));
        stored.detect_markdown(stamp(9, 1));
        assert_eq!(stored.option(option::MARKDOWN), None, "an unknown stored value does not disable detection");
    }

    #[test]
    fn billing_fields_are_stored_apart_so_older_clients_never_see_them() {
        let mut card = Item::new(Id([7; 16]), Kind::Card, stamp(1, 1));
        card.set(field::TITLE, Some("Visa".into()), false, stamp(2, 1));
        card.set(field::CARD_NUMBER, Some("4111111111111111".into()), true, stamp(2, 1));
        card.set(field::BILLING_POSTAL, Some("10115".into()), false, stamp(2, 1));
        card.remember(stamp(3, 1));
        card.set(field::BILLING_CITY, Some("Berlin".into()), false, stamp(3, 1));
        assert!(is_known_field(field::BILLING_CITY));
        assert!(!is_secret_field(field::BILLING_CITY));
        assert_eq!(card.content()[field::BILLING_CITY].value, "Berlin", "billing is an ordinary entry field in memory");

        let json = serde_json::to_string(&card).unwrap();
        let stored: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert!(stored["fields"].as_object().unwrap().keys().all(|name| !is_billing_field(name)), "{json}");
        assert_eq!(stored["billing"][field::BILLING_CITY]["v"], "Berlin");
        assert_eq!(stored["format"], crate::format::BILLING, "older clients keep such an entry intact instead of rewriting it");
        assert_eq!(serde_json::to_value(login()).unwrap()["format"], crate::format::CURRENT, "other entries stay readable for older clients");
        let mut cleared = card.clone();
        cleared.set(field::BILLING_POSTAL, None, false, stamp(5, 1));
        cleared.set(field::BILLING_CITY, None, false, stamp(5, 1));
        assert_eq!(serde_json::to_value(&cleared).unwrap()["format"], crate::format::CURRENT, "a card whose address was removed is readable again");
        assert!(stored["history"][0]["fields"].as_object().unwrap().keys().all(|name| !is_billing_field(name)), "{json}");
        assert_eq!(stored["history"][0]["billing"][field::BILLING_POSTAL]["v"], "10115");
        let mut parsed: Item = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.format, crate::format::BILLING);
        parsed.format = card.format;
        assert_eq!(parsed, card);

        let old: OldItem = serde_json::from_str(&json).unwrap();
        assert!(!old.fields.keys().any(|name| is_billing_field(name)), "an old client sees no billing field");
        assert!(!old.history.iter().any(|version| version.fields.keys().any(|name| is_billing_field(name))), "nor in History");
        let old_json = serde_json::to_string(&old).unwrap();
        let mut saved_by_old: Item = serde_json::from_str(&old_json).unwrap();
        assert_eq!(saved_by_old.value(field::CARD_NUMBER), Some("4111111111111111"));
        assert_eq!(saved_by_old.value(field::BILLING_CITY), None);
        saved_by_old.set(field::TITLE, Some("Visa Gold".into()), false, stamp(4, 2));
        let mut merged = card.clone();
        merged.merge(&saved_by_old).unwrap();
        assert_eq!(merged.value(field::TITLE), Some("Visa Gold"));
        assert_eq!(merged.value(field::BILLING_CITY), Some("Berlin"), "a sync with an old client keeps the billing address");
        assert_eq!(merged.value(field::BILLING_POSTAL), Some("10115"));

        let both = json.replacen("\"fields\":{", "\"fields\":{\"card.billing.city\":{\"v\":\"Bonn\",\"s\":{\"m\":1,\"c\":0,\"d\":\"01010101010101010101010101010101\"}},", 1);
        let parsed: Item = serde_json::from_str(&both).unwrap();
        assert_eq!(parsed.value(field::BILLING_CITY), Some("Berlin"), "the newer write wins when both places hold a billing field");
    }

    #[test]
    fn options_merge_per_option_by_stamp_and_detected_on_goes_stale() {
        let mut loaded = Item::new(Id([6; 16]), Kind::Note, stamp(1, 1));
        loaded.set(field::NOTES, Some("# Plan\n- one".into()), false, stamp(2, 1));
        loaded.set(option::MARKDOWN, Some(option::ON.into()), false, stamp(3, 1));

        let mut off = loaded.clone();
        off.set(option::MARKDOWN, Some(option::OFF.into()), false, stamp(6, 2));
        let mut left = loaded.clone();
        left.merge(&off).unwrap();
        let mut right = off.clone();
        right.merge(&loaded).unwrap();
        assert_eq!(left, right, "both devices agree after the sync merge");
        assert!(!left.markdown());
        assert_eq!(left.option(option::MARKDOWN), Some(option::OFF));
        let mut older = left.clone();
        older.set(option::MARKDOWN, Some(option::ON.into()), false, stamp(4, 1));
        assert!(!older.markdown(), "an older write never brings the option back");

        let mut peer = loaded.clone();
        let mut unaware: Item = serde_json::from_str(&serde_json::to_string(&loaded).unwrap()).unwrap();
        unaware.options.clear();
        unaware.set(field::NOTES, Some("# Plan\n- more".into()), false, stamp(8, 3));
        let mut merged = peer.clone();
        merged.merge(&unaware).unwrap();
        assert!(merged.markdown(), "a peer that does not know the option keeps it");
        assert_eq!(merged.value(field::NOTES), Some("# Plan\n- more"));

        let mut detected = Item::new(Id([7; 16]), Kind::Note, stamp(1, 1));
        detected.set(field::NOTES, Some("# Plan\n- one".into()), false, stamp(10, 1));
        detected.detect_markdown(stamp(10, 1));
        assert!(detected.markdown());
        let mut plain = detected.clone();
        plain.set(field::NOTES, Some("plain words now".into()), false, stamp(20, 2));
        assert!(!plain.markdown(), "a detected on is stale after a newer plain text");
        let mut synced = detected.clone();
        synced.merge(&plain).unwrap();
        assert_eq!(synced.value(field::NOTES), Some("plain words now"));
        assert!(!synced.markdown(), "a detected on never beats a newer plain edit on another device");
        let mut reverse = plain.clone();
        reverse.merge(&detected).unwrap();
        assert!(!reverse.markdown());
        assert_eq!(synced.value(field::NOTES), reverse.value(field::NOTES));
        peer = detected.clone();
        peer.set(option::MARKDOWN, Some(option::ON.into()), false, stamp(12, 1));
        let mut kept = peer.clone();
        kept.merge(&plain).unwrap();
        assert!(kept.markdown(), "an explicit on is the user's choice and stays");
    }

    #[test]
    fn explicit_choices_beat_a_newer_detection_from_another_device() {
        let mut phone = Item::new(Id([8; 16]), Kind::Note, stamp(1, 1));
        phone.set(field::NOTES, Some("# Plan\n- one".into()), false, stamp(2, 1));
        phone.detect_markdown(stamp(2, 1));
        phone.set(option::MARKDOWN, Some(option::OFF.into()), false, stamp(3, 1));

        let mut tablet = Item::new(Id([8; 16]), Kind::Note, stamp(1, 1));
        tablet.set(field::NOTES, Some("# Plan\n- one".into()), false, stamp(2, 1));
        tablet.detect_markdown(stamp(2, 1));
        tablet.set(field::NOTES, Some("# Plan\n- two".into()), false, stamp(5, 2));
        tablet.detect_markdown(stamp(5, 2));
        assert_eq!(tablet.option(option::MARKDOWN), Some(option::DETECTED));

        let mut left = phone.clone();
        left.merge(&tablet).unwrap();
        let mut right = tablet.clone();
        right.merge(&phone).unwrap();
        assert_eq!(left, right, "both devices agree after the sync merge");
        assert_eq!(left.option(option::MARKDOWN), Some(option::OFF), "an explicit choice beats a newer detected on");
        assert!(!left.markdown());
        assert_eq!(left.value(field::NOTES), Some("# Plan\n- two"));

        let mut plain_tablet = Item::new(Id([9; 16]), Kind::Note, stamp(1, 1));
        plain_tablet.set(field::NOTES, Some("# Start\n- one".into()), false, stamp(2, 1));
        plain_tablet.detect_markdown(stamp(2, 1));
        let mut chosen = plain_tablet.clone();
        chosen.set(option::MARKDOWN, Some(option::ON.into()), false, stamp(3, 1));
        let mut cleared = plain_tablet.clone();
        cleared.set(field::NOTES, Some("plain words".into()), false, stamp(6, 2));
        cleared.detect_markdown(stamp(6, 2));
        assert_eq!(cleared.options.get(option::MARKDOWN).and_then(|field| field.value.clone()), None);
        let mut forward = chosen.clone();
        forward.merge(&cleared).unwrap();
        let mut backward = cleared.clone();
        backward.merge(&chosen).unwrap();
        assert_eq!(forward, backward);
        assert_eq!(forward.option(option::MARKDOWN), Some(option::ON), "an explicit on beats a newer detection clear");
        assert!(forward.markdown());
        assert_eq!(forward.value(field::NOTES), Some("plain words"));
    }

    #[test]
    fn options_belong_only_to_notes_and_protected_notes_are_not_searchable() {
        let mut login = Item::new(Id([10; 16]), Kind::Login, stamp(1, 1));
        login.set(field::NOTES, Some("- not a note".into()), false, stamp(2, 1));
        login.set(option::MARKDOWN, Some(option::ON.into()), false, stamp(3, 1));
        assert!(!login.has_option(option::MARKDOWN), "a login never takes a note option");
        assert!(!login.markdown());
        assert!(login.options().is_empty());

        let mut note = Item::new(Id([11; 16]), Kind::Note, stamp(1, 1));
        note.set(field::NOTES, Some("# Trip\ncolosseum".into()), false, stamp(2, 1));
        assert_eq!(note.search_notes(), "# Trip\ncolosseum");
        note.set(field::NOTES, Some("# Trip\ncolosseum".into()), true, stamp(3, 1));
        assert_eq!(note.search_notes(), "", "a protected note body is not searchable");
        assert_eq!(login.search_notes(), "", "only notes have searchable note text");
    }

    #[test]
    fn an_option_on_a_non_note_is_ignored_and_dropped_by_merge() {
        let ours = login();
        let mut theirs = login();
        theirs.options.insert(option::MARKDOWN.to_owned(), OptionField { value: Some(option::ON.to_owned()), stamp: stamp(5, 2) });
        assert_eq!(theirs.option(option::MARKDOWN), None);
        assert!(theirs.options().is_empty());
        let mut left = ours.clone();
        left.merge(&theirs).unwrap();
        assert!(left.options.is_empty(), "a login never keeps an incoming note option");
        assert!(!left.has_option(option::MARKDOWN));
        let mut right = theirs.clone();
        right.merge(&ours).unwrap();
        assert!(right.options.is_empty(), "a stored stray option is dropped on merge");
        assert_eq!(left, right);
    }
}
