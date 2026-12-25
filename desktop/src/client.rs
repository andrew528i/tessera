use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io::{BufReader, Write};
use std::net::Shutdown;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tessera_api::{
    ActivityView, AppView, BrowserPendingView, BrowserView, Code, Created, DeviceView, Entry, ErrorCode, ExportedFile, ExportedPasskey, FieldInput, FileImportReport, Generated,
    GeneratedView, GroupView, GuestView, HealthView, HiddenDeleted, ImportChoices, ImportPreviewView, ImportRowDetailsView, InviteView, ItemView, JoinView, ListenView, Moved, MoveRef, PasskeyView,
    Placement, Request, Response, Revealed, SearchCandidate, Secret, SmsCode, Status, Style, SyncReport, UndoPreviewView, Undone, VersionView, WebsiteIconView,
};
use tessera_core::format::{masked_value, shown_value};
use tessera_core::clock::Stamp;
use tessera_core::item::{option, passkey_field, FieldChange};
use tessera_core::{Id, Kind, Tag};
use zeroize::Zeroizing;

use crate::{features, totp};

const UNLOCK_TIMEOUT: Duration = Duration::from_secs(300);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(120);
const RECENT_SECONDS: f64 = 30.0 * 24.0 * 60.0 * 60.0;
const CUSTOM_PREFIX: &str = "custom.";
const SETTINGS_APP: &str = "androidapp://com.android.settings";
const COMMON_FIELDS: [&str; 2] = ["notes", "totp"];
pub const SECRET_FIELDS: [&str; 7] = ["password", "totp", "card.number", "card.cvv", "card.pin", "ssh.private", "ssh.passphrase"];
const MAX_BACKUP_BYTES: u64 = 24 * 1024 * 1024;
const MULTILINE_FIELDS: [&str; 4] = ["notes", "urls", "ssh.public", "ssh.private"];
const HIDDEN_FIELDS: [&str; 4] = ["title", "totp", "group", "trashed"];
const CARD_FIELDS: [&str; 5] = ["card.holder", "card.number", "card.expiry", "card.cvv", "card.pin"];
const BILLING_FIELDS: [&str; 9] = [
    "card.billing.name",
    "card.billing.email",
    "card.billing.phone",
    "card.billing.line1",
    "card.billing.line2",
    "card.billing.city",
    "card.billing.region",
    "card.billing.postal",
    "card.billing.country",
];
const DETAIL_ORDER: [&str; 21] = [
    "username",
    "password",
    "card.holder",
    "card.number",
    "card.expiry",
    "card.cvv",
    "card.pin",
    "card.billing.name",
    "card.billing.email",
    "card.billing.phone",
    "card.billing.line1",
    "card.billing.line2",
    "card.billing.city",
    "card.billing.region",
    "card.billing.postal",
    "card.billing.country",
    "ssh.public",
    "ssh.private",
    "ssh.passphrase",
    "urls",
    "notes",
];
const LABELS: [(&str, &str); 20] = [
    ("username", "Username"),
    ("password", "Password"),
    ("notes", "Notes"),
    ("card.holder", "Card holder"),
    ("card.number", "Card number"),
    ("card.expiry", "Expiry"),
    ("card.cvv", "CVV"),
    ("card.pin", "PIN"),
    ("card.billing.name", "Name"),
    ("card.billing.email", "Email"),
    ("card.billing.phone", "Phone"),
    ("card.billing.line1", "Address line 1"),
    ("card.billing.line2", "Address line 2"),
    ("card.billing.city", "City"),
    ("card.billing.region", "State or region"),
    ("card.billing.postal", "Postal code"),
    ("card.billing.country", "Country"),
    ("ssh.public", "Public key"),
    ("ssh.private", "Private key"),
    ("ssh.passphrase", "Passphrase"),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    Locked(String),
    Conflict(String),
    Duplicate { message: String, path: String },
    Unreadable(String),
    TooLarge(String),
    Throttled { message: String, seconds: u32 },
    Message { message: String, raw: String },
    WrongCurrent { message: String, raw: String },
}

impl Failure {
    pub fn locked(&self) -> bool {
        matches!(self, Failure::Locked(_))
    }

    pub fn message(&self) -> &str {
        match self {
            Failure::Locked(message) | Failure::Conflict(message) | Failure::Unreadable(message) | Failure::TooLarge(message) => message,
            Failure::Throttled { message, .. } => message,
            Failure::Message { message, .. } | Failure::WrongCurrent { message, .. } => message,
            Failure::Duplicate { message, .. } => message,
        }
    }

    pub fn raw(&self) -> &str {
        match self {
            Failure::Message { raw, .. } | Failure::WrongCurrent { raw, .. } => raw,
            other => other.message(),
        }
    }

    pub fn restore_field(&self) -> &'static str {
        match self {
            Failure::Unreadable(_) | Failure::TooLarge(_) => "file",
            Failure::WrongCurrent { .. } | Failure::Throttled { .. } => "password",
            _ => "",
        }
    }

    pub fn import_kind(&self) -> &'static str {
        if matches!(self, Failure::Unreadable(_)) {
            return "unreadable";
        }
        if matches!(self, Failure::TooLarge(_)) {
            return "too-large";
        }
        if matches!(self, Failure::Throttled { .. }) {
            return "throttled";
        }
        let raw = self.raw();
        if raw.starts_with("storage: ") {
            "storage"
        } else if raw.contains("account-restricted") {
            "restricted"
        } else if raw.contains("wrong password") || raw.contains("needs the password") || raw.contains("needs a password") || raw.contains("needs the key file") {
            "wrong-password"
        } else if raw.contains("not a readable") || raw.contains("damaged") || raw.contains("corrupt") {
            "damaged"
        } else if raw.contains("holds nothing") || raw.contains("no entries") {
            "empty"
        } else if (raw.contains("is not a") && raw.contains("export")) || raw.contains("the file path") || raw.contains("is not a file") {
            "unsupported"
        } else {
            "generic"
        }
    }
}

impl From<&str> for Failure {
    fn from(message: &str) -> Self {
        Failure::Message { message: crate::native::tr(message), raw: message.to_owned() }
    }
}

impl From<String> for Failure {
    fn from(raw: String) -> Self {
        if let Some(rest) = raw.strip_prefix("Too many wrong passwords. Try again in ").and_then(|rest| rest.strip_suffix(" s")) {
            let message = crate::native::trn("Too many wrong passwords. Try again in %1 s", &[rest]);
            return Failure::Message { message, raw };
        }
        let message = crate::native::tr(&raw);
        Failure::Message { message, raw }
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.message())
    }
}

fn daemon_failure(request: &Request, error: tessera_api::ApiError) -> Failure {
    let network = "The other device is not reachable. Check that both devices are on the same network and that Tessera is open on the other one.";
    match error.code {
        ErrorCode::Network if matches!(request, Request::SetListen { .. }) => Failure::Message {
            message: crate::native::tr("Tessera could not accept connections on this computer. Another program may be using the port."),
            raw: error.message,
        },
        ErrorCode::Network if matches!(request, Request::Pair { .. }) => Failure::Message {
            message: crate::native::tr(network),
            raw: error.message,
        },
        ErrorCode::NotFound if matches!(request, Request::BrowserAnswer { .. }) => Failure::Message {
            message: crate::native::tr("This pairing request has expired. Ask again from the browser."),
            raw: error.message,
        },
        ErrorCode::NotFound if matches!(request, Request::RemoveBrowser { .. }) => Failure::Message {
            message: crate::native::tr("This browser was already removed."),
            raw: error.message,
        },
        ErrorCode::WrongPassword if matches!(request, Request::ChangePassword { .. }) => {
            Failure::WrongCurrent { message: crate::native::tr("The current password is wrong"), raw: error.message }
        }
        ErrorCode::WrongPassword if matches!(request, Request::Unlock { .. } | Request::Recover { .. } | Request::DeleteHiddenSpace { .. } | Request::VerifyPassword { .. }) => {
            Failure::Message { message: crate::native::tr("Wrong password"), raw: error.message }
        }
        ErrorCode::WrongPassword if matches!(request, Request::RestoreBackup { .. }) => {
            Failure::WrongCurrent { message: crate::native::tr("This password does not open the backup."), raw: error.message }
        }
        ErrorCode::Invalid if matches!(request, Request::RestoreBackup { .. }) && error.message.contains("newer Tessera") => {
            Failure::Unreadable(crate::native::tr("This backup was made by a newer Tessera. Update Tessera on this computer first."))
        }
        ErrorCode::Corrupt | ErrorCode::Invalid
            if matches!(request, Request::RestoreBackup { .. }) && (error.code == ErrorCode::Corrupt || error.message.contains("not a Tessera backup")) =>
        {
            Failure::Unreadable(crate::native::tr("This file is not a Tessera backup, or it is damaged."))
        }
        ErrorCode::Throttled { seconds } => Failure::Throttled {
            message: crate::native::trn("Too many wrong passwords. Try again in %1 s", &[&seconds.to_string()]),
            seconds,
        },
        ErrorCode::Internal => Failure::Message {
            message: crate::native::tr(if error.message.contains("disk is full") {
                "There is no space left on the disk. Free some space and try again."
            } else {
                "The vault file on this computer could not be read or written. Try again. If it goes on, check the disk."
            }),
            raw: error.message,
        },
        _ => {
            let message = if error.message.is_empty() { "Tessera request failed".to_owned() } else { error.message };
            Failure::from(message)
        }
    }
}

pub type Outcome<T> = Result<T, Failure>;

fn cannot_write(error: &std::io::Error) -> Failure {
    let message = match error.kind() {
        std::io::ErrorKind::PermissionDenied => "The folder is read-only or you cannot write to it",
        std::io::ErrorKind::NotFound => "The folder does not exist",
        std::io::ErrorKind::AlreadyExists => "A file with that name already exists",
        _ => "The file could not be written; check the folder and the free space",
    };
    Failure::from(message)
}

#[derive(Default)]
pub struct Editable {
    pub values: BTreeMap<String, String>,
    pub protected: Vec<String>,
    pub snapshot: String,
    pub markdown: String,
    pub formatted: bool,
}

pub struct Client {
    socket: PathBuf,
    session: Mutex<Session>,
    stream: Mutex<Option<UnixStream>>,
    cancelled: AtomicBool,
    open: AtomicBool,
    ended: AtomicBool,
}

#[derive(Default)]
struct Session {
    connection: Option<Connection>,
    groups: Vec<GroupView>,
}

impl Session {
    fn group(&self, name: &str) -> Option<Id> {
        let name = name.trim().to_lowercase();
        self.groups.iter().find(|group| group.name.trim().to_lowercase() == name).map(|group| group.id)
    }
}

struct Connection {
    reader: BufReader<UnixStream>,
    writer: UnixStream,
}

impl Client {
    pub fn new(socket: impl Into<PathBuf>) -> Self {
        Self {
            socket: socket.into(),
            session: Mutex::default(),
            stream: Mutex::default(),
            cancelled: AtomicBool::new(false),
            open: AtomicBool::new(false),
            ended: AtomicBool::new(false),
        }
    }

    pub fn unlocked(&self) -> bool {
        self.open.load(Ordering::SeqCst)
    }

    pub fn ended(&self) -> bool {
        self.ended.load(Ordering::SeqCst)
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }

    pub fn lock_session(&self) {
        self.cancel();
        self.ended.store(false, Ordering::SeqCst);
        self.open.store(false, Ordering::SeqCst);
        if let Some(stream) = guard(&self.stream).as_ref() {
            let _ = stream.shutdown(Shutdown::Both);
        }
        let mut session = guard(&self.session);
        self.close(&mut session);
    }

    pub fn unlock(&self, password: &str) -> Outcome<()> {
        let mut session = guard(&self.session);
        self.cancelled.store(false, Ordering::SeqCst);
        self.ended.store(false, Ordering::SeqCst);
        self.close(&mut session);
        let stream = UnixStream::connect(&self.socket).map_err(|_| Failure::from("The Tessera daemon is not running"))?;
        let (Ok(writer), Ok(watched)) = (stream.try_clone(), stream.try_clone()) else {
            return Err(Failure::from("The Tessera daemon is not running"));
        };
        session.connection = Some(Connection { reader: BufReader::new(stream), writer });
        *guard(&self.stream) = Some(watched);
        self.open.store(true, Ordering::SeqCst);
        let unlocked = self.call::<Value>(&mut session, &Request::Unlock { password: Zeroizing::new(password.to_owned()) }, UNLOCK_TIMEOUT);
        if let Err(failure) = &unlocked
            && !failure.locked()
        {
            self.close(&mut session);
        }
        unlocked.map(drop)
    }

    pub fn website_icons(&self) -> Outcome<Vec<WebsiteIconView>> {
        let mut session = guard(&self.session);
        self.call(&mut session, &Request::WebsiteIcons, REQUEST_TIMEOUT)
    }

    pub fn remember_website_icon(&self, host: &str, icon: &[u8], quality: &str) -> Outcome<bool> {
        let mut session = guard(&self.session);
        let icon = STANDARD.encode(icon);
        self.call(&mut session, &Request::RememberWebsiteIcon { host: host.to_owned(), icon, quality: quality.to_owned() }, REQUEST_TIMEOUT)
    }

    pub fn entries(&self) -> Outcome<(Vec<Value>, Vec<String>)> {
        let mut session = guard(&self.session);
        let listed: Vec<Entry> = self.call(&mut session, &Request::List, REQUEST_TIMEOUT)?;
        let apps: Vec<AppView> = self.call(&mut session, &Request::Apps, REQUEST_TIMEOUT)?;
        self.refresh_groups(&mut session)?;
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs_f64();
        let mut entries: Vec<(String, Value)> = Vec::new();
        for entry in listed.iter().filter(|entry| editable_kind(entry.kind)) {
            let mut summary = summary(entry, now);
            if let Some(package) = entry.urls.iter().find_map(|url| tessera_core::site::app(url)) {
                let stored = apps.iter().find(|app| app.package == package);
                let name = stored
                    .map(|app| app.name.trim().to_owned())
                    .filter(|name| !name.is_empty())
                    .unwrap_or_else(|| tessera_core::apps::fallback_name(&package));
                summary["app"] = json!(package);
                summary["appName"] = json!(name);
                summary["appIcon"] = json!(stored.and_then(|app| app.icon.clone()).unwrap_or_default());
            }
            if entry.kind == Kind::Card {
                let number = self.reveal(&mut session, &entry.id.to_string(), "card.number")?;
                if number.chars().filter(char::is_ascii_digit).count() > 4 {
                    summary["ending"] = json!(masked_value("card.number", &number));
                }
            }
            entries.push((entry.title.to_lowercase(), summary));
        }
        entries.sort_by(|left, right| left.0.cmp(&right.0));
        Ok((entries.into_iter().map(|(_, entry)| entry).collect(), session.groups.iter().map(|group| group.name.clone()).collect()))
    }

    pub fn mark_used(&self, path: &str) -> Outcome<()> {
        let mut session = guard(&self.session);
        self.call::<Value>(&mut session, &Request::Used { id: id(path)? }, REQUEST_TIMEOUT).map(drop)
    }

    pub fn value(&self, path: &str, field: &str) -> Outcome<Secret> {
        let mut session = guard(&self.session);
        if !["username", "password", "totp", "totpUri"].contains(&field) && !CARD_FIELDS.contains(&field) {
            return Err(Failure::from("Unsupported entry field"));
        }
        let value = match field {
            "totp" => self.call::<Code>(&mut session, &Request::Totp { id: id(path)? }, REQUEST_TIMEOUT)?.code,
            "totpUri" => self.reveal(&mut session, path, "totp")?,
            _ => self.reveal(&mut session, path, field)?,
        };
        if value.is_empty() && field != "totpUri" {
            let name = crate::native::tr(label(field)).to_lowercase();
            return Err(Failure::from(crate::native::trn("The entry has no %1", &[&name])));
        }
        Ok(value)
    }

    pub fn details(&self, path: &str) -> Outcome<(Vec<Value>, Vec<Value>)> {
        let (item, values, apps) = {
            let mut session = guard(&self.session);
            let (item, values) = self.values(&mut session, path)?;
            let apps: Vec<AppView> = if values.get("urls").is_some_and(|urls| urls.lines().any(|line| tessera_core::site::app(line).is_some())) {
                self.call(&mut session, &Request::Apps, REQUEST_TIMEOUT)?
            } else {
                Vec::new()
            };
            (item, values, apps)
        };
        let protected: Vec<&str> = item.fields.iter().filter(|field| field.protected).map(|field| field.name.as_str()).collect();
        let wifi = item.entry.tags.contains(&Tag::Wifi);
        let shown = |name: &&String| !HIDDEN_FIELDS.contains(&name.as_str()) && passkey_field(name).is_none();
        let mut names: Vec<&String> = values.keys().filter(shown).collect();
        names.sort_by_key(|name| (order(name), name.to_string()));
        let mut fields: Vec<Value> = Vec::new();
        for name in names.into_iter().filter(|name| !values[*name].is_empty()) {
            let value = &values[name];
            if name == "urls" {
                fields.extend(value.lines().enumerate().filter(|(_, website)| !(wifi && is_settings_app(website))).map(|(index, website)| {
                    if let Some(package) = tessera_core::site::app(website) {
                        let stored = apps.iter().find(|app| app.package == package);
                        let title = stored
                            .map(|app| app.name.trim().to_owned())
                            .filter(|title| !title.is_empty())
                            .unwrap_or_else(|| tessera_core::apps::fallback_name(&package));
                        return json!({
                            "name": format!("website:{}", index + 1),
                            "label": crate::native::tr("App"),
                            "value": title,
                            "copy": website,
                            "secondary": package,
                            "app": package,
                            "appIcon": stored.and_then(|app| app.icon.clone()).unwrap_or_default(),
                            "secret": false,
                            "multiline": false,
                        });
                    }
                    json!({ "name": format!("website:{}", index + 1), "label": crate::native::tr("Website"), "value": website, "secret": false, "multiline": false })
                }));
                continue;
            }
            let formatted = name.as_str() == "notes" && item.markdown;
            fields.push(json!({
                "name": name,
                "label": field_label(name, wifi),
                "value": value,
                "shown": shown_value(name, value),
                "masked": masked_value(name, value),
                "secret": SECRET_FIELDS.contains(&name.as_str()) || protected.contains(&name.as_str()),
                "multiline": MULTILINE_FIELDS.contains(&name.as_str()) || value.contains('\n'),
                "markdown": formatted,
                "revision": if formatted { item.revision.as_str() } else { "" },
            }));
        }
        for (index, passkey) in item.passkeys.iter().enumerate() {
            let suffix = if index == 0 { String::new() } else { format!(":{index}") };
            let key = passkey.credential.as_str();
            let label = if passkey.label.trim().is_empty() { crate::native::tr("Passkey") } else { passkey.label.trim().to_owned() };
            fields.push(json!({ "name": format!("passkey{suffix}"), "label": label, "value": passkey_line(passkey), "secret": false, "multiline": false, "passkeyRow": true, "credential": key, "passkeyLabel": passkey.label, "site": passkey.rp_id }));
            let mut detail = |name: &str, label: String, value: String| {
                let copyable = matches!(name, "name" | "id");
                fields.push(json!({ "name": format!("passkey.{name}{suffix}"), "label": label, "value": value, "secret": false, "multiline": false, "passkeyDetail": true, "credential": key, "noCopy": !copyable }));
            };
            if !passkey.discoverable {
                detail("use", crate::native::tr("Use"), crate::native::tr("Only for the second step"));
            }
            if !passkey.user_name.is_empty() && values.get("username").is_none_or(|username| *username != passkey.user_name) {
                detail("name", crate::native::tr("Username"), passkey.user_name.clone());
            }
            detail("id", crate::native::tr("Key ID"), passkey.credential.clone());
            let day = crate::native::day(passkey.added.millis);
            detail("added", crate::native::tr(if passkey.added.updated { "Updated" } else { "Added" }), day.clone());
            fields.push(json!({
                "name": format!("passkey.actions{suffix}"), "label": "", "value": "", "secret": false, "multiline": false, "passkeyDetail": true, "passkeyActions": true,
                "credential": key, "passkeyLabel": passkey.label.trim(), "site": passkey.rp_id, "added": day,
            }));
        }
        let attachments = if features::FILES {
            item.attachments.iter().map(|attachment| json!({ "name": attachment.name, "size": size_text(attachment.size) })).collect()
        } else {
            Vec::new()
        };
        Ok((fields, attachments))
    }

    pub fn mark_task(&self, path: &str, revision: &str, line: u32, done: bool) -> Outcome<String> {
        let mut session = guard(&self.session);
        self.call::<Value>(&mut session, &Request::MarkTask { id: id(path)?, revision: revision.to_owned(), line, done }, REQUEST_TIMEOUT)?;
        Ok(self.item(&mut session, path)?.revision)
    }

    pub fn editable(&self, path: &str) -> Outcome<Editable> {
        if path.is_empty() {
            return Ok(Editable::default());
        }
        let (item, values) = {
            let mut session = guard(&self.session);
            self.values(&mut session, path)?
        };
        let kind = item.entry.kind;
        if !editable_kind(kind) {
            return Err(Failure::from("This entry cannot be edited here"));
        }
        let mut editor: BTreeMap<String, String> = form_fields(kind).map(|name| (name.to_owned(), values.get(name).cloned().unwrap_or_default())).collect();
        for (name, value) in &values {
            if name.starts_with(CUSTOM_PREFIX) {
                editor.insert(name.clone(), value.clone());
            }
        }
        let protected: Vec<String> = item.fields.iter().filter(|field| field.protected).map(|field| field.name.clone()).collect();
        if !item.passkeys.is_empty() {
            editor.insert("passkey".into(), item.passkeys.iter().map(passkey_line).collect::<Vec<_>>().join("\n"));
        }
        let markdown = item.options.iter().find(|stored| stored.name == option::MARKDOWN).map(|stored| stored.value.clone()).unwrap_or_default();
        Ok(Editable { values: editor, protected, snapshot: item.revision.clone(), markdown, formatted: item.markdown })
    }

    pub fn name_passkey(&self, path: &str, credential: &str, label: &str) -> Outcome<()> {
        let mut session = guard(&self.session);
        self.call::<Value>(&mut session, &Request::NamePasskey { id: id(path)?, credential: credential.to_owned(), label: label.trim().to_owned() }, REQUEST_TIMEOUT).map(drop)
    }

    pub fn remove_passkey(&self, path: &str, credential: &str) -> Outcome<()> {
        let mut session = guard(&self.session);
        self.call::<Value>(&mut session, &Request::RemovePasskey { id: id(path)?, credential: credential.to_owned() }, REQUEST_TIMEOUT).map(drop)
    }

    pub fn export_passkey(&self, path: &str, credential: &str, password: &str, file: &str) -> Outcome<()> {
        let exported: ExportedPasskey = {
            let mut session = guard(&self.session);
            let credential = (!credential.is_empty()).then(|| credential.to_owned());
            self.call(&mut session, &Request::ExportPasskey { id: id(path)?, password: Zeroizing::new(password.to_owned()), credential }, REQUEST_TIMEOUT)?
        };
        let mut output = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(file)
            .map_err(|error| cannot_write(&error))?;
        output.write_all(exported.file.as_bytes()).map_err(|error| cannot_write(&error))
    }

    fn optional_password(password: &str) -> Option<Zeroizing<String>> {
        (!password.is_empty()).then(|| Zeroizing::new(password.to_owned()))
    }

    fn read_import(path: &str) -> Outcome<(String, Zeroizing<String>, Option<Zeroizing<String>>)> {
        let file = std::path::Path::new(path);
        let unreadable = || Failure::Unreadable(crate::native::tr("This file cannot be read"));
        let too_large = || Failure::TooLarge(crate::native::tr("This file is too large"));
        let limit = tessera_core::import::MAX_FILE as u64;
        let metadata = fs::metadata(file).map_err(|_| unreadable())?;
        if metadata.is_dir() {
            let logins_path = file.join("logins.json");
            let database_path = file.join("key4.db");
            for source in [&logins_path, &database_path] {
                let metadata = fs::metadata(source).map_err(|_| unreadable())?;
                if metadata.len() > limit {
                    return Err(too_large());
                }
            }
            let logins = fs::read(&logins_path).map_err(|_| unreadable())?;
            let database = fs::read(&database_path).map_err(|_| unreadable())?;
            if logins.len() as u64 > limit || database.len() as u64 > limit {
                return Err(too_large());
            }
            return Ok(("profile".to_owned(), Zeroizing::new(STANDARD.encode(&logins)), Some(Zeroizing::new(STANDARD.encode(&database)))));
        }
        if !metadata.is_file() {
            return Err(unreadable());
        }
        if metadata.len() > limit {
            return Err(too_large());
        }
        let bytes = fs::read(file).map_err(|_| unreadable())?;
        if bytes.len() as u64 > limit {
            return Err(too_large());
        }
        let name = file.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        Ok((name, Zeroizing::new(STANDARD.encode(&bytes)), None))
    }

    fn read_key_file(path: &str) -> Outcome<Option<Zeroizing<String>>> {
        if path.is_empty() {
            return Ok(None);
        }
        let file = std::path::Path::new(path);
        let metadata = fs::metadata(file).map_err(|_| Failure::Unreadable(crate::native::tr("This file cannot be read")))?;
        if !metadata.is_file() {
            return Err(Failure::Unreadable(crate::native::tr("This file cannot be read")));
        }
        if metadata.len() > tessera_core::import::MAX_FILE as u64 {
            return Err(Failure::TooLarge(crate::native::tr("This file is too large")));
        }
        let bytes = fs::read(path).map_err(|_| Failure::Unreadable(crate::native::tr("This file cannot be read")))?;
        if bytes.len() > tessera_core::import::MAX_FILE {
            return Err(Failure::TooLarge(crate::native::tr("This file is too large")));
        }
        Ok(Some(Zeroizing::new(STANDARD.encode(&bytes))))
    }

    pub fn preview_import(&self, path: &str, password: &str, key_file: &str) -> Outcome<ImportPreviewView> {
        let key_file = Self::read_key_file(key_file)?;
        let (name, data, database) = Self::read_import(path)?;
        let mut session = guard(&self.session);
        self.call(
            &mut session,
            &Request::ImportPreviewData { name, data, database, password: Self::optional_password(password), key_file },
            REQUEST_TIMEOUT,
        )
    }

    pub fn preview_import_row(&self, path: &str, password: &str, key_file: &str, key: &str) -> Outcome<ImportRowDetailsView> {
        let key_file = Self::read_key_file(key_file)?;
        let (name, data, database) = Self::read_import(path)?;
        let mut session = guard(&self.session);
        self.call(
            &mut session,
            &Request::ImportRowData { name, data, database, password: Self::optional_password(password), key_file, key: key.to_owned() },
            REQUEST_TIMEOUT,
        )
    }

    pub fn verify_password(&self, password: &str) -> Outcome<()> {
        let mut session = guard(&self.session);
        self.call::<Value>(&mut session, &Request::VerifyPassword { password: Zeroizing::new(password.to_owned()) }, REQUEST_TIMEOUT).map(drop)
    }

    pub fn import_file(&self, path: &str, password: &str, key_file: &str, placement: Placement) -> Outcome<FileImportReport> {
        let key_file = Self::read_key_file(key_file)?;
        let (name, data, database) = Self::read_import(path)?;
        let mut session = guard(&self.session);
        self.call(
            &mut session,
            &Request::ImportFileData {
                name,
                data,
                database,
                password: Self::optional_password(password),
                key_file,
                placement,
                choices: ImportChoices::default(),
            },
            REQUEST_TIMEOUT,
        )
    }

    pub fn activity(&self) -> Outcome<Vec<ActivityView>> {
        let mut session = guard(&self.session);
        self.call(&mut session, &Request::Activity, REQUEST_TIMEOUT)
    }

    pub fn search(&self, query: &str, candidates: Vec<SearchCandidate>) -> Outcome<Vec<usize>> {
        let mut session = guard(&self.session);
        self.call(&mut session, &Request::Search { query: query.to_owned(), candidates }, REQUEST_TIMEOUT)
    }

    pub fn undo_preview(&self, activity: &str) -> Outcome<UndoPreviewView> {
        let activity: Id = activity.parse().map_err(|_| Failure::from("The import is no longer there"))?;
        let mut session = guard(&self.session);
        self.call(&mut session, &Request::UndoPreview { activity }, REQUEST_TIMEOUT)
    }

    pub fn undo_import(&self, activity: &str) -> Outcome<Undone> {
        let activity: Id = activity.parse().map_err(|_| Failure::from("The import is no longer there"))?;
        let mut session = guard(&self.session);
        self.call(&mut session, &Request::UndoImport { activity }, REQUEST_TIMEOUT)
    }

    pub fn export_file(&self, password: &str, path: &str, overwrite: bool) -> Outcome<ExportedFile> {
        let exported: tessera_api::Exported = {
            let mut session = guard(&self.session);
            self.call(&mut session, &Request::Export { password: Zeroizing::new(password.to_owned()) }, REQUEST_TIMEOUT)?
        };
        let bytes = STANDARD.decode(exported.data.as_bytes()).map_err(|_| Failure::from("the backup is not base64"))?;
        let target = std::path::Path::new(path);
        if target.is_dir() {
            return Err(Failure::from("the export path is a directory"));
        }
        if target.exists() && !overwrite {
            return Err(Failure::from("the file already exists; choose overwrite to replace it"));
        }
        let parent = target.parent().filter(|parent| parent.is_dir()).ok_or_else(|| Failure::from("the export folder does not exist"))?;
        let name = target.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| "export".into());
        let temporary = parent.join(format!(".{name}.{}.tmp", Id::random().map_err(|error| Failure::from(error.to_string().as_str()))?));
        let written = (|| -> std::io::Result<()> {
            let mut file = fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&temporary)?;
            file.write_all(&bytes)?;
            file.sync_all()?;
            fs::rename(&temporary, target)
        })();
        if let Err(error) = written {
            let _ = fs::remove_file(&temporary);
            return Err(cannot_write(&error));
        }
        Ok(ExportedFile { activity: exported.activity })
    }

    pub fn import_totp(&self, path: &str, value: &str) -> Outcome<String> {
        let settings = totp::settings(value);
        let parsed = tessera_core::totp::Totp::parse(value).ok();
        let fallback = parsed
            .as_ref()
            .and_then(|totp| totp.issuer.clone().or_else(|| totp.account.clone()))
            .unwrap_or_else(|| "TOTP".into());
        let normalized = totp::normalize(value, &fallback, settings.period.into(), settings.digits.into(), &settings.algorithm)?;
        self.set_totp(path, &normalized)?;
        Ok(normalized)
    }

    pub fn set_totp(&self, path: &str, normalized: &str) -> Outcome<()> {
        let mut session = guard(&self.session);
        let id = id(path)?;
        let _ = match self.call::<ItemView>(&mut session, &Request::Item { id }, REQUEST_TIMEOUT) {
            Ok(item) => item,
            Err(failure) if !failure.locked() => return Err(Failure::from("The entry no longer exists")),
            Err(failure) => return Err(failure),
        };
        let fields = vec![FieldInput { name: "totp".into(), value: Some(Zeroizing::new(normalized.to_owned())), protected: true }];
        self.call::<Value>(&mut session, &Request::Update { id, fields, revision: None }, REQUEST_TIMEOUT).map(drop)
    }

    pub fn totp_destination(
        &self,
        uri: &str,
    ) -> Outcome<(tessera_core::totp::Destination, Option<String>)> {
        let totp = tessera_core::totp::Totp::parse(uri).map_err(|error| Failure::from(error.to_string()))?;
        let (entries, _) = self.entries()?;
        let candidates: Vec<tessera_core::totp::Entry> = entries
            .iter()
            .filter_map(|entry| {
                let id = entry["path"].as_str()?.parse::<Id>().ok()?;
                Some(tessera_core::totp::Entry {
                    id,
                    title: entry["title"].as_str().unwrap_or_default().to_owned(),
                    username: entry["username"].as_str().filter(|name| !name.is_empty()).map(str::to_owned),
                    urls: entry["urls"].as_str().unwrap_or_default().lines().map(str::to_owned).collect(),
                    has_totp: entry["hasTotp"].as_bool().unwrap_or(false),
                })
            })
            .collect();
        let destination = tessera_core::totp::destination(&totp, &candidates);
        let old_account = match &destination {
            tessera_core::totp::Destination::Existing { id, replace: true, title, username, .. } => {
                let old = self.value(&id.to_string(), "totpUri")?;
                tessera_core::totp::Totp::parse(&old)
                    .ok()
                    .map(|totp| totp.account_name(username.as_deref().filter(|name| !name.is_empty()).unwrap_or(title)))
            }
            _ => None,
        };
        Ok((destination, old_account))
    }

    pub fn save_entry(&self, request: &Value) -> Outcome<String> {
        let text = |name: &str| request.get(name).and_then(Value::as_str).unwrap_or_default();
        let wifi = text("kind") == "wifi";
        let kind = match text("kind") {
            "" | "login" | "wifi" => Kind::Login,
            "note" => Kind::Note,
            "card" => Kind::Card,
            "ssh" if features::SSH_KEYS => Kind::Ssh,
            _ => return Err(Failure::from("Unknown entry type")),
        };
        let original = text("originalPath");
        let group = text("group").trim().trim_matches('/').to_owned();
        let given = request.get("values");
        let string_value = |value: &Value| match value {
            Value::String(text) => text.clone(),
            Value::Null | Value::Bool(false) => String::new(),
            other => other.to_string(),
        };
        let mut values: BTreeMap<String, String> = BTreeMap::new();
        if let Some(Value::Object(entered)) = given {
            for (name, value) in entered {
                let known = form_fields(kind).any(|field| field == name);
                let custom = name.strip_prefix(CUSTOM_PREFIX).is_some_and(|custom| !custom.trim().is_empty());
                if known || custom {
                    values.insert(name.clone(), string_value(value));
                }
            }
        }
        if wifi {
            let network = values.get("username").map(|network| network.trim().to_owned());
            if network.as_ref().map_or(original.is_empty(), String::is_empty) {
                return Err(Failure::from("Network name is required"));
            }
            if let Some(urls) = values.get_mut("urls").filter(|urls| !urls.lines().any(is_settings_app)) {
                *urls = [SETTINGS_APP, urls.as_str()].join("\n").trim_end().to_owned();
            } else if original.is_empty() {
                values.insert("urls".into(), SETTINGS_APP.into());
            }
        }
        let title = text("title").trim().to_owned();
        let protected: Vec<String> = request
            .get("protected")
            .and_then(Value::as_array)
            .map(|names| names.iter().filter_map(Value::as_str).map(str::to_owned).collect())
            .unwrap_or_default();
        if title.is_empty() {
            return Err(Failure::from("Title is required"));
        }
        if group.contains('/') {
            return Err(Failure::from("Group names cannot contain /"));
        }
        let single =
            [&title, &group].into_iter().chain(values.iter().filter(|(name, _)| !MULTILINE_FIELDS.contains(&name.as_str())).map(|(_, value)| value));
        if single.into_iter().any(|value| value.contains(['\n', '\r'])) {
            return Err(Failure::from("Only notes and keys can span several lines"));
        }
        let number = |name: &str, default: i64| -> Outcome<i64> {
            match request.get(name) {
                None | Some(Value::Null) => Some(default),
                Some(Value::Number(number)) => {
                    number.as_i64().or_else(|| number.as_f64().filter(|value| value.fract() == 0.0).map(|value| value as i64))
                }
                Some(Value::String(text)) => text.trim().parse().ok(),
                Some(_) => None,
            }
            .ok_or_else(|| Failure::from("TOTP period and digits must be numbers"))
        };
        let algorithm = request.get("algorithm").and_then(Value::as_str).unwrap_or("SHA1");
        if values.contains_key("totp") {
            let normalized = totp::normalize(&values["totp"], &title, number("period", 30)?, number("digits", 6)?, algorithm)?;
            values.insert("totp".into(), normalized);
        }
        let field_inputs = |values: &BTreeMap<String, String>| -> Vec<FieldInput> {
            values
                .iter()
                .map(|(name, value)| FieldInput {
                    protected: SECRET_FIELDS.contains(&name.as_str()) || protected.contains(name),
                    value: (!value.is_empty()).then(|| Zeroizing::new(value.clone())),
                    name: name.clone(),
                })
                .collect()
        };
        let mut fields = field_inputs(&values);
        let remove_passkeys = request.get("removePasskey").and_then(Value::as_bool) == Some(true);
        if kind == Kind::Note
            && let Some(choice) = request.get("markdown").and_then(Value::as_str).filter(|choice| [option::ON, option::OFF].contains(choice))
        {
            fields.push(FieldInput { name: option::MARKDOWN.into(), value: Some(Zeroizing::new(choice.to_owned())), protected: false });
        }
        let mut session = guard(&self.session);
        let group = self.group_id(&mut session, &group, true)?;
        if original.is_empty() {
            fields.insert(0, FieldInput { name: "title".into(), value: Some(Zeroizing::new(title)), protected: false });
            let created: Created = self.call(&mut session, &Request::Create { kind, fields, group }, REQUEST_TIMEOUT).map_err(|failure| match failure {
                Failure::Duplicate { path, .. } => Failure::Duplicate {
                    message: crate::native::tr(if wifi {
                        "This Wi-Fi network is already saved. Change its name to keep both, or open the saved one instead."
                    } else if kind == Kind::Login {
                        "An entry with the same title and username is already saved. Change one of them to keep both, or open the saved one instead."
                    } else {
                        "An entry with the same title is already saved. Change the title to keep both, or open the saved one instead."
                    }),
                    path,
                },
                other => other,
            })?;
            return Ok(created.id.to_string());
        }
        let (item, _) = self.values(&mut session, original)?;
        if item.entry.kind != kind {
            return Err(Failure::from("The entry type cannot change"));
        }
        let expected = text("snapshot");
        if expected.is_empty() {
            return Err(Failure::from("The entry was not loaded completely. Reload it and try again."));
        }
        for input in fields.iter_mut().filter(|input| !input.name.starts_with(CUSTOM_PREFIX)) {
            input.protected |= input.value.is_some() && item.fields.iter().any(|field| field.protected && field.name == input.name);
        }
        if remove_passkeys {
            fields.extend(item.fields.iter().filter(|field| passkey_field(&field.name).is_some()).map(|field| FieldInput { name: field.name.clone(), value: None, protected: false }));
        }
        if title != item.entry.title {
            fields.insert(0, FieldInput { name: "title".into(), value: Some(Zeroizing::new(title)), protected: false });
        }
        self.call::<Value>(&mut session, &Request::Update { id: item.entry.id, fields, revision: Some(expected.to_owned()) }, REQUEST_TIMEOUT)?;
        self.call::<Value>(&mut session, &Request::Move { id: item.entry.id, group }, REQUEST_TIMEOUT)?;
        Ok(original.to_owned())
    }

    pub fn codes(&self) -> Outcome<Vec<Value>> {
        let mut session = guard(&self.session);
        let codes: Vec<SmsCode> = self.call(&mut session, &Request::Codes, REQUEST_TIMEOUT)?;
        Ok(codes
            .iter()
            .map(|code| json!({ "code": code.code.as_str(), "sender": code.sender, "received": code.received, "device": code.device }))
            .collect())
    }

    pub fn generate(&self, style: Style) -> Outcome<Secret> {
        let mut session = guard(&self.session);
        Ok(self.call::<Generated>(&mut session, &Request::Generate { style }, REQUEST_TIMEOUT)?.password)
    }

    pub fn generated(&self) -> Outcome<Vec<Value>> {
        let mut session = guard(&self.session);
        let kept: Vec<GeneratedView> = self.call(&mut session, &Request::Generated, REQUEST_TIMEOUT)?;
        Ok(kept
            .iter()
            .map(|kept| {
                json!({
                    "id": kept.id.to_string(),
                    "password": kept.password.as_str(),
                    "place": kept.place.clone().unwrap_or_default(),
                    "username": kept.username.clone().unwrap_or_default(),
                    "created": kept.created,
                })
            })
            .collect())
    }

    pub fn keep_generated(&self, password: &str, place: &str) -> Outcome<String> {
        let printable: String = place.chars().filter(|character| !character.is_control()).collect();
        let place: String = printable.trim().chars().take(256).collect();
        let mut session = guard(&self.session);
        let request = Request::KeepGenerated { password: Zeroizing::new(password.to_owned()), place: (!place.is_empty()).then_some(place) };
        Ok(self.call::<Created>(&mut session, &request, REQUEST_TIMEOUT)?.id.to_string())
    }

    pub fn forget_generated(&self, kept: &str) -> Outcome<()> {
        let mut session = guard(&self.session);
        self.call::<Value>(&mut session, &Request::ForgetGenerated { id: id(kept)? }, REQUEST_TIMEOUT).map(drop)
    }

    pub fn create_group(&self, group: &str) -> Outcome<()> {
        let name = group.trim().trim_matches('/');
        if name.is_empty() || name.contains('/') {
            return Err(Failure::from("Choose a group name without /"));
        }
        let mut session = guard(&self.session);
        self.refresh_groups(&mut session)?;
        if session.group(name).is_some() {
            return Err(Failure::from("This group already exists"));
        }
        self.call::<Value>(&mut session, &Request::CreateGroup { name: name.to_owned() }, REQUEST_TIMEOUT)?;
        self.refresh_groups(&mut session)
    }

    pub fn delete_entry(&self, path: &str) -> Outcome<()> {
        let mut session = guard(&self.session);
        if self.item(&mut session, path)?.entry.trashed.is_some() {
            return Err(Failure::from("The entry no longer exists"));
        }
        self.call::<Value>(&mut session, &Request::Trash { id: id(path)? }, REQUEST_TIMEOUT).map(drop)
    }

    pub fn delete_group(&self, group: &str, trash: bool, destination: Option<&str>) -> Outcome<usize> {
        let mut session = guard(&self.session);
        let Some(id) = self.group_id(&mut session, group, false)? else {
            return Err(Failure::from("The group no longer exists"));
        };
        let destination = match destination {
            Some(name) if !trash => self.group_id(&mut session, name, false)?,
            _ => None,
        };
        let moved: Moved = self.call(&mut session, &Request::DeleteGroup { id, to_trash: trash, group: destination }, REQUEST_TIMEOUT)?;
        self.refresh_groups(&mut session)?;
        Ok(moved.moved)
    }

    pub fn restore_group(&self, name: &str, paths: &[String]) -> Outcome<String> {
        let mut ids = Vec::with_capacity(paths.len());
        for path in paths {
            ids.push(id(path)?);
        }
        let mut session = guard(&self.session);
        let created: tessera_api::Created = self.call(&mut session, &Request::RestoreGroup { name: name.to_owned(), ids }, REQUEST_TIMEOUT)?;
        self.refresh_groups(&mut session)?;
        Ok(created.id.to_string())
    }

    pub fn trash_entries(&self, paths: &[String]) -> Outcome<usize> {
        let mut ids = Vec::with_capacity(paths.len());
        for path in paths {
            ids.push(id(path)?);
        }
        let mut session = guard(&self.session);
        let moved: Moved = self.call(&mut session, &Request::TrashMany { ids }, REQUEST_TIMEOUT)?;
        Ok(moved.moved)
    }

    pub fn restore_entries(&self, paths: &[String]) -> Outcome<usize> {
        let mut ids = Vec::with_capacity(paths.len());
        for path in paths {
            ids.push(id(path)?);
        }
        let mut session = guard(&self.session);
        let moved: Moved = self.call(&mut session, &Request::RestoreMany { ids }, REQUEST_TIMEOUT)?;
        Ok(moved.moved)
    }

    pub fn rename_group(&self, old: &str, new: &str) -> Outcome<()> {
        let new = new.trim().trim_matches('/');
        if new.is_empty() || new.contains('/') {
            return Err(Failure::from("Choose a group name without /"));
        }
        if old.trim() == new {
            return Ok(());
        }
        let mut session = guard(&self.session);
        let Some(id) = self.group_id(&mut session, old, false)? else {
            return Err(Failure::from("The group no longer exists"));
        };
        self.call::<Value>(&mut session, &Request::RenameGroup { id, name: new.to_owned() }, REQUEST_TIMEOUT)?;
        self.refresh_groups(&mut session)
    }


    fn alone<T: DeserializeOwned>(&self, request: &Request, timeout: Duration) -> Outcome<T> {
        let unavailable = || Failure::from("The Tessera daemon is not running");
        let stream = UnixStream::connect(&self.socket).map_err(|_| unavailable())?;
        let mut writer = stream.try_clone().map_err(|_| unavailable())?;
        let mut reader = BufReader::new(stream);
        let _ = writer.set_read_timeout(Some(timeout));
        let _ = writer.set_write_timeout(Some(timeout));
        let mut line = Zeroizing::new(serde_json::to_vec(request).expect("requests always serialize"));
        line.push(b'\n');
        writer.write_all(&line).map_err(|_| Failure::from("The Tessera daemon did not answer"))?;
        let reply = tessera_api::read_line(&mut reader).map_err(|_| Failure::from("The Tessera daemon did not answer"))?;
        match serde_json::from_slice::<Response>(&reply) {
            Ok(Response::Ok(value)) => serde_json::from_value(value).map_err(|_| Failure::from("The Tessera daemon sent an unreadable reply")),
            Ok(Response::Error(error)) => Err(daemon_failure(request, error)),
            Err(_) => Err(Failure::from("The Tessera daemon sent an unreadable reply")),
        }
    }

    pub fn status(&self) -> Outcome<Status> {
        let mut session = guard(&self.session);
        if session.connection.is_some() {
            match self.call::<Status>(&mut session, &Request::Status, UNLOCK_TIMEOUT) {
                Ok(status) => return Ok(status),
                Err(failure) if failure.locked() => {}
                Err(failure) => return Err(failure),
            }
        }
        self.alone(&Request::Status, UNLOCK_TIMEOUT)
    }

    pub fn listen(&self) -> Outcome<ListenView> {
        self.alone(&Request::Listen, UNLOCK_TIMEOUT)
    }

    pub fn set_listen(&self, enabled: bool, port: Option<u16>, temporary: bool) -> Outcome<ListenView> {
        let request = Request::SetListen { enabled, port, temporary };
        let mut session = guard(&self.session);
        if session.connection.is_some() {
            return self.call(&mut session, &request, REQUEST_TIMEOUT);
        }
        drop(session);
        self.alone(&request, REQUEST_TIMEOUT)
    }

    pub fn init(&self, password: &str, name: &str) -> Outcome<()> {
        let name = (!name.trim().is_empty()).then(|| name.trim().to_owned());
        self.alone::<Value>(&Request::Init { password: Zeroizing::new(password.to_owned()), name }, REQUEST_TIMEOUT).map(drop)
    }

    pub fn init_with_hidden(&self, password: &str, hidden: &str, name: &str) -> Outcome<()> {
        let name = (!name.trim().is_empty()).then(|| name.trim().to_owned());
        self.alone::<Value>(
            &Request::InitWithHidden { password: Zeroizing::new(password.to_owned()), hidden: Zeroizing::new(hidden.to_owned()), name },
            REQUEST_TIMEOUT,
        )
        .map(drop)
    }

    pub fn pair(&self, link: &str, name: &str) -> Outcome<()> {
        self.alone::<Value>(&Request::Pair { link: Zeroizing::new(link.to_owned()), name: name.to_owned() }, REQUEST_TIMEOUT).map(drop)
    }

    pub fn restore_backup(&self, path: &str, password: &str, name: &str) -> Outcome<()> {
        let unreadable = |_| Failure::Unreadable(crate::native::tr("This file cannot be read"));
        let size = fs::metadata(path).map_err(unreadable)?.len();
        if size > MAX_BACKUP_BYTES {
            return Err(Failure::TooLarge(crate::native::tr("This file is too big to be a backup")));
        }
        let bytes = fs::read(path).map_err(unreadable)?;
        let data = Zeroizing::new(STANDARD.encode(&bytes));
        self.alone::<Value>(
            &Request::RestoreBackup { data, password: Zeroizing::new(password.to_owned()), name: name.to_owned() },
            REQUEST_TIMEOUT,
        )
        .map(drop)
    }

    pub fn sync_now(&self) -> Outcome<SyncReport> {
        self.alone(&Request::Sync, REQUEST_TIMEOUT)
    }

    pub fn devices(&self) -> Outcome<Vec<DeviceView>> {
        let mut session = guard(&self.session);
        self.call(&mut session, &Request::Devices, REQUEST_TIMEOUT)
    }

    pub fn invite(&self, name: Option<&str>) -> Outcome<InviteView> {
        let mut session = guard(&self.session);
        self.call(&mut session, &Request::Invite { name: name.map(str::to_owned) }, REQUEST_TIMEOUT)
    }

    pub fn join(&self, request: Request) -> Outcome<JoinView> {
        let mut view: JoinView = self.alone(&request, REQUEST_TIMEOUT)?;
        view.detail = view.detail.map(|detail| crate::native::tr(&detail));
        Ok(view)
    }

    pub fn join_end(&self, request: Request) -> Outcome<()> {
        self.alone::<Value>(&request, REQUEST_TIMEOUT).map(drop)
    }

    pub fn guest(&self, request: Request) -> Outcome<Option<GuestView>> {
        let mut session = guard(&self.session);
        self.call(&mut session, &request, REQUEST_TIMEOUT)
    }

    pub fn rename_device(&self, fingerprint: &str, name: &str) -> Outcome<()> {
        let mut session = guard(&self.session);
        self.call::<Value>(&mut session, &Request::RenameDevice { fingerprint: fingerprint.to_owned(), name: name.to_owned() }, REQUEST_TIMEOUT).map(drop)
    }

    pub fn remove_device(&self, fingerprint: &str) -> Outcome<()> {
        let mut session = guard(&self.session);
        self.call::<Value>(&mut session, &Request::RemoveDevice { fingerprint: fingerprint.to_owned() }, REQUEST_TIMEOUT).map(drop)
    }

    pub fn browser_requests(&self) -> Outcome<Vec<BrowserPendingView>> {
        let mut session = guard(&self.session);
        self.call(&mut session, &Request::BrowserPending, REQUEST_TIMEOUT)
    }

    pub fn answer_browser(&self, code: &str, allow: bool) -> Outcome<()> {
        let mut session = guard(&self.session);
        self.call::<Value>(&mut session, &Request::BrowserAnswer { code: code.to_owned(), allow }, REQUEST_TIMEOUT).map(drop)
    }

    pub fn browsers(&self) -> Outcome<Vec<BrowserView>> {
        let mut session = guard(&self.session);
        self.call(&mut session, &Request::Browsers, REQUEST_TIMEOUT)
    }

    pub fn remove_browser(&self, id: &str) -> Outcome<()> {
        let mut session = guard(&self.session);
        self.call::<Value>(&mut session, &Request::RemoveBrowser { id: id.to_owned() }, REQUEST_TIMEOUT).map(drop)
    }

    pub fn history(&self, path: &str) -> Outcome<Vec<VersionView>> {
        let mut session = guard(&self.session);
        self.call(&mut session, &Request::History { id: id(path)? }, REQUEST_TIMEOUT)
    }

    pub fn history_view(&self, path: &str) -> Outcome<Value> {
        let versions = self.history(path)?;
        let mut session = guard(&self.session);
        let (item, current) = self.values(&mut session, path)?;
        let wifi = item.entry.tags.contains(&Tag::Wifi);
        let mut shown = Vec::new();
        for version in versions {
            let (fields, differs, protected) = self.version_fields(&mut session, path, &version, &current, wifi, false)?;
            shown.push(json!({ "version": version.version, "at": version.at, "differs": differs, "changes": shown_changes(version.changes.as_deref(), wifi), "fields": fields, "loaded": !protected }));
        }
        Ok(json!({ "path": path, "now": shown_changes(item.changes.as_deref(), wifi), "versions": shown }))
    }

    pub fn history_version(&self, path: &str, version: &str) -> Outcome<Vec<Value>> {
        let wanted: Stamp = serde_json::from_str(version).map_err(|_| Failure::from("That version is no longer there"))?;
        let versions = self.history(path)?;
        let Some(version) = versions.into_iter().find(|version| version.version == wanted) else {
            return Err(Failure::from("That version is no longer there"));
        };
        let mut session = guard(&self.session);
        let (item, current) = self.values(&mut session, path)?;
        let wifi = item.entry.tags.contains(&Tag::Wifi);
        let (fields, _, _) = self.version_fields(&mut session, path, &version, &current, wifi, true)?;
        Ok(fields)
    }

    fn version_fields(
        &self,
        session: &mut Session,
        path: &str,
        version: &VersionView,
        current: &BTreeMap<String, String>,
        wifi: bool,
        expose: bool,
    ) -> Outcome<(Vec<Value>, Vec<String>, bool)> {
        let mut values: BTreeMap<String, (Zeroizing<String>, bool)> = BTreeMap::new();
        for field in version.fields.iter().filter(|field| in_history(&field.name)) {
            let value = match &field.value {
                Some(value) => Zeroizing::new(value.clone()),
                None if field.protected => match self.reveal_at(session, path, &field.name, Some(version.version)) {
                    Ok(value) => value,
                    Err(failure) if failure.locked() => return Err(failure),
                    Err(_) => Zeroizing::new(String::new()),
                },
                None => Zeroizing::new(String::new()),
            };
            values.insert(field.name.clone(), (value, field.protected));
        }
        let mut names: Vec<&String> = values.keys().chain(current.keys().filter(|name| in_history(name))).collect();
        names.sort_by_key(|name| (name.as_str() != "title", order(name), name.to_string()));
        names.dedup();
        let mut differs = Vec::new();
        let mut fields = Vec::new();
        let mut hidden = false;
        for name in names {
            let now = current.get(name).map_or("", String::as_str);
            let then = values.get(name).map_or("", |(value, _)| value.as_str());
            let changed = now.trim_end() != then.trim_end();
            if changed {
                differs.push(field_label(name, wifi));
            }
            if !changed && then.is_empty() {
                continue;
            }
            let secret = values.get(name).is_some_and(|(_, protected)| *protected) || SECRET_FIELDS.contains(&name.as_str());
            let exposed = expose || !secret;
            if secret {
                hidden = true;
            }
            fields.push(json!({
                "name": name,
                "label": field_label(name, wifi),
                "value": if exposed { then.to_owned() } else { String::new() },
                "shown": if exposed { shown_value(name, then) } else { String::new() },
                "masked": masked_value(name, then),
                "secret": secret,
                "multiline": MULTILINE_FIELDS.contains(&name.as_str()) || then.contains('\n'),
                "differs": changed,
            }));
        }
        Ok((fields, differs, hidden))
    }

    pub fn revert(&self, path: &str, version: &str) -> Outcome<()> {
        let version: tessera_core::clock::Stamp = serde_json::from_str(version).map_err(|_| Failure::from("That version is no longer there"))?;
        let mut session = guard(&self.session);
        self.call::<Value>(&mut session, &Request::Revert { id: id(path)?, version }, REQUEST_TIMEOUT).map(drop)
    }

    pub fn trashed(&self) -> Outcome<Vec<Value>> {
        let mut session = guard(&self.session);
        let listed: Vec<Entry> = self.call(&mut session, &Request::Trashed, REQUEST_TIMEOUT)?;
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs_f64();
        Ok(listed
            .iter()
            .filter(|entry| editable_kind(entry.kind))
            .map(|entry| {
                let mut summary = summary(entry, now);
                summary["trashed"] = json!(entry.trashed.unwrap_or(0));
                summary
            })
            .collect())
    }

    pub fn restore_entry(&self, path: &str) -> Outcome<()> {
        let mut session = guard(&self.session);
        self.call::<Value>(&mut session, &Request::Restore { id: id(path)? }, REQUEST_TIMEOUT).map(drop)
    }

    pub fn purge_entry(&self, path: &str) -> Outcome<()> {
        let mut session = guard(&self.session);
        self.call::<Value>(&mut session, &Request::Purge { id: id(path)? }, REQUEST_TIMEOUT).map(drop)
    }

    pub fn health(&self) -> Outcome<HealthView> {
        let mut session = guard(&self.session);
        self.call(&mut session, &Request::Health, REQUEST_TIMEOUT)
    }

    pub fn change_password(&self, current: &str, new: &str) -> Outcome<()> {
        let mut session = guard(&self.session);
        self.call::<Value>(
            &mut session,
            &Request::ChangePassword { current: Zeroizing::new(current.to_owned()), new: Zeroizing::new(new.to_owned()) },
            REQUEST_TIMEOUT,
        )
        .map(drop)
    }

    pub fn create_hidden_space_open(&self, hidden: &str) -> Outcome<()> {
        let mut session = guard(&self.session);
        self.call::<Value>(&mut session, &Request::CreateHiddenSpaceOpen { hidden: Zeroizing::new(hidden.to_owned()) }, REQUEST_TIMEOUT).map(drop)
    }

    pub fn delete_hidden_space(&self, password: &str) -> Outcome<bool> {
        let mut session = guard(&self.session);
        let deleted: HiddenDeleted = self.call(&mut session, &Request::DeleteHiddenSpace { password: Zeroizing::new(password.to_owned()) }, UNLOCK_TIMEOUT)?;
        if deleted.closed {
            self.close(&mut session);
        }
        Ok(deleted.closed)
    }

    pub fn recover(&self, password: &str) -> Outcome<u64> {
        let mut session = guard(&self.session);
        self.call::<u64>(&mut session, &Request::Recover { password: Zeroizing::new(password.to_owned()) }, REQUEST_TIMEOUT)
    }

    pub fn move_group(&self, name: &str, index: usize) -> Outcome<()> {
        let mut session = guard(&self.session);
        self.refresh_groups(&mut session)?;
        let group = session.group(name).ok_or_else(|| Failure::from("The group no longer exists"))?;
        self.call::<Value>(&mut session, &Request::MoveGroup { id: group, index }, REQUEST_TIMEOUT)?;
        self.refresh_groups(&mut session)
    }

    pub fn move_entries(&self, moves: &Value) -> Outcome<usize> {
        #[derive(serde::Deserialize)]
        struct NamedMove {
            id: Id,
            #[serde(default)]
            group: Option<String>,
            #[serde(default, rename = "groupId")]
            group_id: Option<Id>,
        }
        let named: Vec<NamedMove> = serde_json::from_value(moves.clone()).map_err(|_| Failure::from("Unknown entry"))?;
        let mut session = guard(&self.session);
        self.refresh_groups(&mut session)?;
        let mut moves = Vec::with_capacity(named.len());
        for movement in named {
            let group = match movement.group_id {
                Some(group_id) => Some(if session.groups.iter().any(|group| group.id == group_id) {
                    group_id
                } else {
                    return Err(Failure::from("The group no longer exists"));
                }),
                None => match movement.group.as_deref().map(str::trim).filter(|name| !name.is_empty()) {
                    Some(name) => Some(session.group(name).ok_or_else(|| Failure::from("The group no longer exists"))?),
                    None => None,
                },
            };
            moves.push(MoveRef { id: movement.id, group });
        }
        let moved: Moved = self.call(&mut session, &Request::MoveMany { moves }, REQUEST_TIMEOUT)?;
        Ok(moved.moved)
    }

    pub fn group_ids(&self, names: &[Option<String>]) -> Vec<Option<Id>> {
        let session = guard(&self.session);
        names.iter().map(|name| name.as_deref().and_then(|name| session.group(name))).collect()
    }

    fn end(&self, session: &mut Session) {
        if self.open.load(Ordering::SeqCst) {
            self.ended.store(true, Ordering::SeqCst);
        }
        self.close(session);
    }

    fn close(&self, session: &mut Session) {
        session.connection = None;
        session.groups.clear();
        *guard(&self.stream) = None;
        self.open.store(false, Ordering::SeqCst);
    }

    fn call<T: DeserializeOwned>(&self, session: &mut Session, request: &Request, timeout: Duration) -> Outcome<T> {
        let cancelled = || Failure::Locked("Unlock the vault".into());
        if self.cancelled.load(Ordering::SeqCst) {
            return Err(cancelled());
        }
        let Some(connection) = session.connection.as_mut() else {
            return Err(cancelled());
        };
        let mut line = Zeroizing::new(serde_json::to_vec(request).expect("requests always serialize"));
        line.push(b'\n');
        let exchanged = connection
            .writer
            .set_read_timeout(Some(timeout))
            .and_then(|()| connection.writer.write_all(&line))
            .and_then(|()| tessera_api::read_line(&mut connection.reader));
        let reply = match exchanged {
            Ok(reply) if !reply.is_empty() => reply,
            _ => {
                self.end(session);
                return Err(Failure::Locked("The Tessera daemon closed the session; unlock again".into()));
            }
        };
        if self.cancelled.load(Ordering::SeqCst) {
            return Err(cancelled());
        }
        let Ok(response) = serde_json::from_slice::<Response>(&reply) else {
            self.close(session);
            return Err(Failure::from("The Tessera daemon sent an unreadable reply"));
        };
        match response {
            Response::Ok(value) => serde_json::from_value(value).map_err(|_| Failure::from("The Tessera daemon sent an unreadable reply")),
            Response::Error(error) if matches!(error.code, ErrorCode::Locked | ErrorCode::Rekeyed) => {
                self.end(session);
                Err(Failure::Locked(crate::native::tr(if error.message.is_empty() { "Unlock the vault" } else { &error.message })))
            }
            Response::Error(error) => match error.code {
                ErrorCode::Duplicate { id: duplicate } => Err(Failure::Duplicate {
                    message: crate::native::tr("This entry already exists. Open it from the list to change it."),
                    path: duplicate.to_string(),
                }),
                ErrorCode::Conflict => Err(Failure::Conflict(
                    crate::native::tr("Entry changed while it was being edited. Reload it and try again."),
                )),
                code => Err(daemon_failure(request, tessera_api::ApiError::new(code, error.message))),
            },
        }
    }

    fn refresh_groups(&self, session: &mut Session) -> Outcome<()> {
        session.groups = self.call(session, &Request::Groups, REQUEST_TIMEOUT)?;
        Ok(())
    }

    fn group_id(&self, session: &mut Session, name: &str, create: bool) -> Outcome<Option<Id>> {
        let name = name.trim();
        if name.is_empty() {
            return Ok(None);
        }
        if session.group(name).is_none() {
            self.refresh_groups(session)?;
        }
        if session.group(name).is_none() {
            if !create {
                return Err(Failure::from("The group no longer exists"));
            }
            self.call::<Value>(session, &Request::CreateGroup { name: name.to_owned() }, REQUEST_TIMEOUT)?;
            self.refresh_groups(session)?;
        }
        session.group(name).map(Some).ok_or_else(|| Failure::from("The group no longer exists"))
    }

    fn reveal(&self, session: &mut Session, path: &str, field: &str) -> Outcome<Secret> {
        self.reveal_at(session, path, field, None)
    }

    fn reveal_at(&self, session: &mut Session, path: &str, field: &str, version: Option<Stamp>) -> Outcome<Secret> {
        match self.call::<Revealed>(session, &Request::Reveal { id: id(path)?, field: field.to_owned(), version }, REQUEST_TIMEOUT) {
            Ok(revealed) => Ok(revealed.value),
            Err(Failure::Message { raw, .. }) if raw == "no such item" => Ok(Zeroizing::new(String::new())),
            Err(failure) => Err(failure),
        }
    }

    fn item(&self, session: &mut Session, path: &str) -> Outcome<ItemView> {
        match self.call(session, &Request::Item { id: id(path)? }, REQUEST_TIMEOUT) {
            Err(failure) if !failure.locked() => Err(Failure::from("The entry no longer exists")),
            item => item,
        }
    }

    fn values(&self, session: &mut Session, path: &str) -> Outcome<(ItemView, BTreeMap<String, String>)> {
        let item = self.item(session, path)?;
        let mut values = BTreeMap::new();
        for field in &item.fields {
            let value = match &field.value {
                Some(value) => value.clone(),
                None if field.protected => self.reveal(session, path, &field.name)?.to_string(),
                None => String::new(),
            };
            values.insert(field.name.clone(), value);
        }
        Ok((item, values))
    }
}

pub fn size_text(size: u64) -> String {
    match size {
        0..1024 => format!("{size} B"),
        1024..1_048_576 => format!("{:.1} KiB", size as f64 / 1024.0),
        _ => format!("{:.1} MiB", size as f64 / 1_048_576.0),
    }
}

fn summary(entry: &Entry, now: f64) -> Value {
    let last = entry.used.unwrap_or(0).max(entry.modified) as f64 / 1000.0;
    let tags: Vec<String> =
        entry.tags.iter().filter(|tag| shown_tag(**tag)).filter_map(|tag| serde_json::to_value(tag).ok()?.as_str().map(str::to_owned)).collect();
    json!({
        "path": entry.id.to_string(),
        "kind": serde_json::to_value(entry.kind).unwrap_or_default(),
        "title": entry.title,
        "url": entry.urls.first().cloned().unwrap_or_default(),
        "urls": entry.urls.join("\n"),
        "username": entry.username.clone().unwrap_or_default(),
        "group": entry.group.as_ref().map(|group| group.name.clone()).unwrap_or_default(),
        "hasPassword": entry.password,
        "hasTotp": entry.totp,
        "totpPeriod": entry.totp_period.unwrap_or(30),
        "totpDigits": 6,
        "totpAlgorithm": "SHA1",
        "recent": if now - last < RECENT_SECONDS { last } else { 0.0 },
        "modified": entry.modified,
        "tags": tags.join(","),
        "ending": "",
    })
}

fn passkey_line(passkey: &PasskeyView) -> String {
    if passkey.user_name.is_empty() { passkey.rp_id.clone() } else { format!("{}  ·  {}", passkey.rp_id, passkey.user_name) }
}

fn editable_kind(kind: Kind) -> bool {
    match kind {
        Kind::Login | Kind::Note | Kind::Card => true,
        Kind::Ssh => features::SSH_KEYS,
        _ => false,
    }
}

fn shown_tag(tag: Tag) -> bool {
    match tag {
        Tag::Ssh => features::SSH_KEYS,
        Tag::Files => features::FILES,
        _ => true,
    }
}

fn form_fields(kind: Kind) -> impl Iterator<Item = &'static str> {
    let own: &[&str] = match kind {
        Kind::Login => &["username", "password", "urls"],
        Kind::Card => &["card.holder", "card.number", "card.expiry", "card.cvv", "card.pin", "urls"],
        Kind::Ssh => &["ssh.public", "ssh.private", "ssh.passphrase"],
        Kind::Note => &["urls"],
        _ => &[],
    };
    let billing: &[&str] = if kind == Kind::Card { &BILLING_FIELDS } else { &[] };
    own.iter().chain(billing).copied().chain(COMMON_FIELDS)
}

fn order(name: &str) -> usize {
    match DETAIL_ORDER.iter().position(|known| *known == name) {
        Some(position) => position,
        None if name.starts_with(CUSTOM_PREFIX) => DETAIL_ORDER.len() + 1,
        None => DETAIL_ORDER.len(),
    }
}

fn field_label(name: &str, wifi: bool) -> String {
    if let Some(custom) = name.strip_prefix(CUSTOM_PREFIX) {
        return custom.to_owned();
    }
    let raw = match name {
        "username" if wifi => "Network",
        "title" => "Title",
        "totp" => "2FA secret",
        "urls" => "Websites",
        "option.markdown" => "Markdown",
        "passkey" => "Passkey",
        _ => label(name),
    };
    crate::native::tr(raw)
}

fn shown_changes(changes: Option<&[FieldChange]>, wifi: bool) -> Option<Vec<Value>> {
    changes.map(|changes| {
        changes
            .iter()
            .filter(|change| in_history(&change.name))
            .map(|change| json!({ "name": change.name, "label": field_label(&change.name, wifi), "kind": change.kind }))
            .collect()
    })
}

fn in_history(name: &str) -> bool {
    !matches!(name, "group" | "trashed") && !name.starts_with("passkey.")
}

fn is_settings_app(website: &str) -> bool {
    tessera_core::site::app(website).is_some_and(|package| package == "com.android.settings")
}

fn label(field: &str) -> &str {
    LABELS.iter().find(|(name, _)| *name == field).map_or(field, |(_, label)| label)
}

fn id(path: &str) -> Outcome<Id> {
    path.parse().map_err(|_| Failure::from("The entry no longer exists"))
}

fn guard<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;
    use std::thread;
    use std::time::{Duration, Instant};

    use serde_json::{Map, json};

    use super::*;
    use crate::testing::{Daemon, MASTER};

    const TOTP: &str = "otpauth://totp/Mail?secret=JBSWY3DPEHPK3PXP";

    struct Vault {
        daemon: Daemon,
        client: Client,
    }

    impl Vault {
        fn new() -> Self {
            let daemon = Daemon::start();
            let client = daemon.client();
            Self { daemon, client }
        }

        fn save(&self, title: &str, kind: &str, group: &str, path: &str, snapshot: &str, values: Value) -> Outcome<String> {
            self.client
                .save_entry(&json!({ "originalPath": path, "kind": kind, "group": group, "title": title, "values": values, "snapshot": snapshot }))
        }

        fn add(&self, title: &str, group: &str, username: &str, url: &str, totp: &str) -> String {
            let values = json!({ "username": username, "password": format!("secret-{title}"), "urls": url, "totp": totp });
            self.save(title, "login", group, "", "", values).unwrap()
        }

        fn entries(&self) -> Vec<Value> {
            self.client.entries().unwrap().0
        }

        fn stored(&self, path: &str) -> Map<String, Value> {
            let item = self.daemon.unlocked(&[json!({ "op": "item", "id": path })]);
            item["ok"]["fields"]
                .as_array()
                .unwrap()
                .iter()
                .map(|field| (field["name"].as_str().unwrap().to_owned(), field["value"].clone()))
                .collect()
        }
    }

    fn titles(entries: &[Value], key: &str) -> Vec<Value> {
        entries.iter().map(|entry| entry[key].clone()).collect()
    }

    #[test]
    fn a_sync_with_silent_computers_and_their_codes_hold_up_no_answer() {
        let vault = Vault::new();
        let path = vault.add("Mail", "", "me", "mail.example.com", "");
        let mut silent = Vec::new();
        for name in ["laptop", "tower"] {
            let mut other = Daemon::empty();
            let invited = vault.daemon.unlocked(&[json!({ "op": "invite", "name": name })]);
            let paired = other.request(&[json!({ "op": "pair", "link": invited["ok"]["link"], "name": name })]);
            assert!(paired.get("ok").is_some(), "{paired}");
            let deadline = Instant::now() + Duration::from_secs(20);
            let address = loop {
                let known = vault.client.devices().unwrap().into_iter().find(|device| device.name == name).and_then(|device| device.addresses.first().cloned());
                if let Some(address) = known {
                    break address;
                }
                assert!(Instant::now() < deadline, "the address of {name} never came");
                std::thread::sleep(Duration::from_millis(100));
            };
            other.kill();
            silent.push(std::net::TcpListener::bind(address).unwrap());
        }
        std::thread::scope(|scope| {
            let syncing = scope.spawn(|| vault.client.sync_now());
            for _ in 0..3 {
                scope.spawn(|| vault.client.codes());
                let quick = |what: &str, asked: Instant| assert!(asked.elapsed() < Duration::from_millis(200), "{what} took {:?}", asked.elapsed());
                let asked = Instant::now();
                assert_eq!(vault.client.value(&path, "password").unwrap().as_str(), "secret-Mail");
                quick("the password", asked);
                let asked = Instant::now();
                vault.client.details(&path).unwrap();
                quick("the details", asked);
                let asked = Instant::now();
                assert_eq!(vault.client.entries().unwrap().0.len(), 1);
                quick("the list", asked);
                std::thread::sleep(Duration::from_millis(100));
            }
            assert!(!syncing.is_finished(), "the other computers were still being asked");
        });
    }

    #[test]
    fn history_lists_what_each_version_held_and_what_differs_from_now() {
        let vault = Vault::new();
        let path = vault.add("Mail", "", "me", "mail.example.com", "");
        let first = vault.client.editable(&path).unwrap();
        vault.save("Mail", "login", "", &path, &first.snapshot, json!({ "username": "me@example.com" })).unwrap();
        let second = vault.client.editable(&path).unwrap();
        vault.save("Mail", "login", "", &path, &second.snapshot, json!({ "password": "changed" })).unwrap();

        let history = vault.client.history_view(&path).unwrap();
        assert_eq!(history["path"], path.as_str());
        let versions = history["versions"].as_array().unwrap();
        assert_eq!(versions.len(), 2, "{history}");
        assert_eq!(versions[0]["differs"], json!(["Password"]));
        assert_eq!(versions[1]["differs"], json!(["Username", "Password"]));
        assert_eq!(versions[0]["changes"], json!([{ "name": "username", "label": "Username", "kind": "changed" }]), "a version says what the save that made it changed");
        assert!(versions[1]["changes"].is_null(), "the oldest kept version has nothing to compare with: {}", versions[1]["changes"]);
        assert_eq!(history["now"], json!([{ "name": "password", "label": "Password", "kind": "changed" }]), "the latest save is named too");
        let field = |version: &Value, name: &str| version["fields"].as_array().unwrap().iter().find(|field| field["name"] == name).cloned().unwrap();
        assert_eq!(field(&versions[1], "username")["value"], "me");
        assert_eq!(field(&versions[1], "username")["differs"], true);
        assert_eq!(field(&versions[1], "title")["differs"], false);
        let password = field(&versions[1], "password");
        assert_eq!(password["value"], "", "old protected values are not sent until a version is opened");
        assert_eq!(versions[1]["loaded"], false);
        assert_eq!(password["secret"], true);
        assert_eq!(password["masked"], "••••••••••");
        let opened = vault.client.history_version(&path, &serde_json::to_string(&versions[1]["version"]).unwrap()).unwrap();
        let opened_password = opened.iter().find(|field| field["name"] == "password").unwrap();
        assert_eq!(opened_password["value"], "secret-Mail", "an old protected value is revealed when that version is opened");
        assert_eq!(opened_password["shown"], "secret-Mail");
        assert_eq!(field(&versions[0], "username")["value"], "me@example.com");
        assert!(versions.iter().all(|version| version["at"].as_u64().unwrap() > 0 && version["version"]["m"].as_u64().is_some()));
    }

    #[test]
    fn a_wifi_entry_hides_the_android_settings_app_and_names_the_network() {
        let vault = Vault::new();
        let path = vault.add("Wi-Fi Studio", "", "Studio", "androidapp://com.android.settings", "");
        let (fields, _) = vault.client.details(&path).unwrap();
        assert!(fields.iter().all(|field| field["app"].is_null()), "{fields:?}");
        assert!(fields.iter().any(|field| field["name"] == "username" && field["label"] == "Network"), "{fields:?}");
    }

    #[test]
    fn a_wifi_network_saved_on_the_desktop_is_a_wifi_entry_on_every_device() {
        let vault = Vault::new();
        let home = vault.save("Wi-Fi Home 5G", "wifi", "", "", "", json!({ "username": "Home 5G", "password": "correct horse", "urls": "", "notes": "" })).unwrap();
        let stored = vault.stored(&home);
        assert_eq!(stored["username"], "Home 5G");
        assert_eq!(vault.client.value(&home, "password").unwrap().as_str(), "correct horse");
        assert_eq!(stored["urls"], SETTINGS_APP);
        let entry = vault.entries().into_iter().find(|entry| entry["path"] == home.as_str()).unwrap();
        assert_eq!((&entry["kind"], &entry["tags"]), (&json!("login"), &json!("wifi")));

        let cafe = vault.save("Cafe", "wifi", "", "", "", json!({ "username": "Cafe Guest", "urls": "https://cafe.example.com" })).unwrap();
        assert_eq!(vault.stored(&cafe)["urls"], format!("{SETTINGS_APP}\nhttps://cafe.example.com"));
        assert_eq!(vault.save("Office", "wifi", "", "", "", json!({ "username": " ", "password": "x" })).unwrap_err().message(), "Network name is required");
        assert_eq!(vault.save("Office", "wifi", "", "", "", json!({ "password": "x" })).unwrap_err().message(), "Network name is required");

        let editable = vault.client.editable(&home).unwrap();
        vault.save("Wi-Fi Home 5G", "wifi", "", &home, &editable.snapshot, json!({ "password": "battery staple" })).unwrap();
        assert_eq!(vault.client.value(&home, "password").unwrap().as_str(), "battery staple");
        assert_eq!(vault.stored(&home)["urls"], SETTINGS_APP, "an edit keeps the entry a Wi-Fi network");
        let editable = vault.client.editable(&home).unwrap();
        assert_eq!(
            vault.save("Wi-Fi Home 5G", "wifi", "", &home, &editable.snapshot, json!({ "username": "" })).unwrap_err().message(),
            "Network name is required",
            "an edit cannot take the network name away"
        );

        match vault.save("Wi-Fi Home 5G", "wifi", "", "", "", json!({ "username": "Home 5G", "password": "other" })).unwrap_err() {
            Failure::Duplicate { path, message } => {
                assert_eq!(path, home);
                assert_eq!(message, "This Wi-Fi network is already saved. Change its name to keep both, or open the saved one instead.");
            }
            other => panic!("expected a duplicate, got {other:?}"),
        }
    }

    #[test]
    fn a_browser_is_paired_only_after_its_code_is_allowed_and_can_be_removed() {
        let vault = Vault::new();
        let ask = |name: &str, token: &str| vault.daemon.request(&[json!({ "op": "browser-pair", "name": name, "token": token })])["ok"]["code"].as_str().unwrap().to_owned();
        let firefox = ask("Firefox", "abcdefghijklmnopqrstuvwxyz0123456789ABCDEFG");
        let brave = ask("Brave", "0123456789abcdefghijklmnopqrstuvwxyzABCDEFG");

        let pending = vault.client.browser_requests().unwrap();
        assert_eq!(pending.iter().map(|request| (request.code.as_str(), request.name.as_str())).collect::<Vec<_>>(), [(firefox.as_str(), "Firefox"), (brave.as_str(), "Brave")]);
        vault.client.answer_browser(&firefox, true).unwrap();
        vault.client.answer_browser(&brave, false).unwrap();
        assert!(vault.client.browser_requests().unwrap().is_empty(), "answered requests are no longer pending");

        let paired = vault.client.browsers().unwrap();
        assert_eq!(paired.iter().map(|browser| browser.name.as_str()).collect::<Vec<_>>(), ["Firefox"], "only the allowed browser is paired");
        assert!(paired[0].added > 0);
        assert_eq!(vault.client.answer_browser(&firefox, true).unwrap_err().message(), "This pairing request has expired. Ask again from the browser.");

        vault.client.remove_browser(&paired[0].id).unwrap();
        assert!(vault.client.browsers().unwrap().is_empty());
        assert_eq!(vault.client.remove_browser(&paired[0].id).unwrap_err().message(), "This browser was already removed.");
    }

    #[test]
    fn a_hidden_space_waiting_for_devices_names_them() {
        let error = tessera_api::ApiError::new(ErrorCode::Invalid, "devices to update before the hidden space can change: Old laptop, Pixel 7");
        let failure = daemon_failure(&Request::Sync, error);
        assert_eq!(failure.message(), "Update these devices to change this hidden space: Old laptop, Pixel 7.");
        assert_eq!(failure.raw(), "devices to update before the hidden space can change: Old laptop, Pixel 7");
    }

    #[test]
    fn a_backup_that_cannot_be_restored_says_why_in_a_sentence() {
        let restore = Request::RestoreBackup { data: String::new().into(), password: String::new().into(), name: String::new() };
        let cases = [
            (ErrorCode::Invalid, "this is not a Tessera backup", "This file is not a Tessera backup, or it is damaged.", "file"),
            (ErrorCode::Corrupt, "the data is corrupt", "This file is not a Tessera backup, or it is damaged.", "file"),
            (ErrorCode::WrongPassword, "wrong password", "This password does not open the backup.", "password"),
            (ErrorCode::Invalid, "this backup was made by a newer Tessera (format 9)", "This backup was made by a newer Tessera. Update Tessera on this computer first.", "file"),
            (ErrorCode::Invalid, "a vault already exists", "a vault already exists", ""),
        ];
        for (code, raw, shown, field) in cases {
            let failure = daemon_failure(&restore, tessera_api::ApiError::new(code, raw));
            assert_eq!(failure.message(), shown);
            assert_eq!(failure.restore_field(), field, "{raw}");
        }
    }

    #[test]
    fn a_port_conflict_while_listening_is_explained_plainly() {
        let error = tessera_api::ApiError::new(ErrorCode::Network, "cannot listen on port 7700: Address already in use (os error 98)");
        let failure = daemon_failure(&Request::SetListen { enabled: true, port: None, temporary: false }, error);
        assert_eq!(failure.message(), "Tessera could not accept connections on this computer. Another program may be using the port.");
        assert_eq!(failure.raw(), "cannot listen on port 7700: Address already in use (os error 98)");
    }

    #[test]
    fn entries_untouched_for_a_month_are_not_recent() {
        let now = 2_000_000_000.0;
        let entry = |used: f64, modified: f64| -> Entry {
            serde_json::from_value(json!({
                "id": Id([1; 16]), "kind": "login", "title": "Mail", "username": null, "urls": [], "group": null, "password": true,
                "totp": false, "attachments": 0, "created": 0, "modified": modified as u64, "trashed": null, "used": used as u64,
            }))
            .unwrap()
        };
        assert!(summary(&entry((now - 60.0) * 1000.0, 0.0), now)["recent"].as_f64().unwrap() > 0.0);
        let old = entry((now - RECENT_SECONDS - 60.0) * 1000.0, (now - RECENT_SECONDS - 120.0) * 1000.0);
        assert_eq!(summary(&old, now)["recent"].as_f64(), Some(0.0));
    }

    #[test]
    fn new_and_used_entries_come_back_as_recent() {
        let vault = Vault::new();
        let mail = vault.add("Mail", "", "", "", "");
        thread::sleep(Duration::from_millis(10));
        vault.add("Bank", "", "", "", "");
        let recent = |title: &str| vault.entries().into_iter().find(|entry| entry["title"] == title).unwrap()["recent"].as_f64().unwrap();
        assert!(recent("Bank") > recent("Mail"), "the newest entry is the most recent one");
        assert!(recent("Mail") > 0.0);
        thread::sleep(Duration::from_millis(10));
        vault.client.mark_used(&mail).unwrap();
        assert!(recent("Mail") > recent("Bank"), "using an entry lifts it above a newer one");
    }

    #[test]
    fn unlock_needs_the_right_password_and_a_running_daemon() {
        let vault = Vault::new();
        assert!(Client::new(&vault.daemon.socket).unlock("not it").unwrap_err().message().contains("Wrong password"));
        let missing = vault.daemon.socket.with_file_name("missing.sock");
        assert_eq!(Client::new(missing).unlock(MASTER).unwrap_err().message(), "The Tessera daemon is not running");
    }

    #[test]
    fn entries_carry_searchable_metadata_and_every_group() {
        let vault = Vault::new();
        vault.add("Mail", "Work", "me@example.com", "https://mail.example.com", TOTP);
        vault.add("Bank", "", "", "", "");
        vault.save("Wi-Fi", "note", "", "", "", json!({ "notes": "ASUS" })).unwrap();
        vault.client.create_group("Empty").unwrap();
        let (entries, groups) = vault.client.entries().unwrap();
        assert_eq!(titles(&entries, "title"), ["Bank", "Mail", "Wi-Fi"]);
        let mail = &entries[1];
        for (key, value) in [
            ("kind", json!("login")),
            ("url", json!("https://mail.example.com")),
            ("username", json!("me@example.com")),
            ("group", json!("Work")),
            ("hasPassword", json!(true)),
            ("hasTotp", json!(true)),
            ("totpPeriod", json!(30)),
        ] {
            assert_eq!(mail[key], value, "{key}");
        }
        assert_eq!(entries[0]["group"], "");
        assert_eq!((&entries[2]["kind"], &entries[2]["hasPassword"]), (&json!("note"), &json!(false)));
        assert_eq!(titles(&entries, "tags"), ["", "totp", "note"]);
        assert_eq!(groups, ["Empty", "Work"]);
        let listed = vault.daemon.unlocked(&[json!({ "op": "groups" })]);
        vault.daemon.unlocked(&[json!({ "op": "move-group", "id": listed["ok"][1]["id"], "index": 0 })]);
        assert_eq!(vault.client.entries().unwrap().1, ["Work", "Empty"], "groups come in the order the vault keeps");
    }

    #[test]
    fn a_wifi_entry_shows_its_network_name() {
        let vault = Vault::new();
        let router = vault.add("Wi-Fi .", "", ".", "androidapp://com.android.settings", "");
        let mail = vault.add("Mail", "", "me@example.com", "https://mail.example.com", "");
        let tags: Vec<(Value, Value)> = vault.entries().iter().map(|entry| (entry["title"].clone(), entry["tags"].clone())).collect();
        assert_eq!(tags, [(json!("Mail"), json!("")), (json!("Wi-Fi ."), json!("wifi"))]);
        let username = |path: &str| vault.client.details(path).unwrap().0.into_iter().find(|field| field["name"] == "username").unwrap();
        assert_eq!((&username(&router)["label"], &username(&router)["value"]), (&json!("Network"), &json!(".")));
        assert_eq!(username(&mail)["label"], "Username");
    }

    #[test]
    fn values_come_one_at_a_time() {
        let vault = Vault::new();
        let path = vault.add("Mail", "", "me", "", TOTP);
        assert_eq!(vault.client.value(&path, "password").unwrap().as_str(), "secret-Mail");
        assert_eq!(vault.client.value(&path, "username").unwrap().as_str(), "me");
        let code = vault.client.value(&path, "totp").unwrap();
        assert!(code.len() == 6 && code.chars().all(|digit| digit.is_ascii_digit()));
        assert!(vault.client.value(&path, "totpUri").unwrap().starts_with("otpauth://totp/"));
        let bare = vault.add("Bare", "", "", "", "");
        assert_eq!(vault.client.value(&bare, "totpUri").unwrap().as_str(), "");
        assert!(vault.client.value(&bare, "username").unwrap_err().message().contains("no username"));
        assert!(vault.client.value(&bare, "notes").unwrap_err().message().contains("Unsupported"));
        let card = vault
            .save("Bank", "card", "", "", "", json!({ "card.number": "4111 1111 1111 1111", "card.expiry": "08/29", "card.cvv": "123" }))
            .unwrap();
        assert_eq!(vault.client.value(&card, "card.number").unwrap().as_str(), "4111 1111 1111 1111");
        assert_eq!(vault.client.value(&card, "card.expiry").unwrap().as_str(), "08/29");
        assert_eq!(vault.client.value(&card, "card.cvv").unwrap().as_str(), "123");
        assert!(vault.client.value(&card, "card.pin").unwrap_err().message().contains("no pin"));
    }

    #[test]
    fn every_website_is_edited_gets_https_and_moves_between_groups() {
        let vault = Vault::new();
        let path = vault.add("Mail", "Work", "", "one.example.com", "");
        let reply = vault.daemon.unlocked(&[json!({
            "op": "update", "id": path, "fields": [{ "name": "urls", "value": "https://one.example.com\nhttps://two.example.com" }],
        })]);
        assert!(reply.get("ok").is_some());
        let editable = vault.client.editable(&path).unwrap();
        assert_eq!(editable.values["urls"], "https://one.example.com\nhttps://two.example.com");
        let websites = " new.example.com/login \n\nhttp://plain.example.com\nNEW.example.com/login\nandroidapp://com.example\nhttps://\n";
        vault.save("Mail", "login", "", &path, &editable.snapshot, json!({ "username": "me", "password": "new", "urls": websites })).unwrap();
        let entry = &vault.entries()[0];
        assert_eq!((&entry["group"], &entry["username"], &entry["url"]), (&json!(""), &json!("me"), &json!("https://new.example.com/login")));
        assert_eq!(entry["urls"], "https://new.example.com/login\nhttp://plain.example.com\nandroidapp://com.example");
        assert_eq!(vault.stored(&path)["urls"], entry["urls"]);
        let fields = vault.client.details(&path).unwrap().0;
        let websites: Vec<(Value, Value)> = fields
            .iter()
            .filter(|field| field["label"] == "Website")
            .map(|field| (field["name"].clone(), field["value"].clone()))
            .collect();
        assert_eq!(
            websites,
            [
                (json!("website:1"), json!("https://new.example.com/login")),
                (json!("website:2"), json!("http://plain.example.com")),
            ]
        );
        let app = fields.into_iter().find(|field| field["name"] == "website:3").unwrap();
        assert_eq!(
            (&app["label"], &app["value"], &app["secondary"], &app["app"]),
            (&json!("App"), &json!("Example"), &json!("com.example"), &json!("com.example"))
        );
    }

    #[test]
    fn app_links_show_the_synced_name_and_icon_and_keep_the_package_secondary() {
        let vault = Vault::new();
        let path = vault.add("Slack", "", "me@slack.test", "androidapp://com.slack", "");
        let app_field = |vault: &Vault| {
            vault.client.details(&path).unwrap().0.into_iter().find(|field| field["name"] == "website:1").unwrap()
        };
        let before = app_field(&vault);
        assert_eq!(
            (&before["label"], &before["value"], &before["secondary"], &before["app"], &before["copy"]),
            (&json!("App"), &json!("Slack"), &json!("com.slack"), &json!("com.slack"), &json!("androidapp://com.slack"))
        );
        assert_eq!(before["appIcon"], json!(""));

        let mut core = tessera_core::Vault::unlock(&vault.daemon.state().join("replica.db"), MASTER.as_bytes()).unwrap();
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(64, 64, image::Rgba([200, 30, 30, 255]))
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        assert!(core.remember_app("com.slack", "Slack Workspace", Some(&png.into_inner())).unwrap());
        drop(core);

        let after = app_field(&vault);
        assert_eq!((&after["value"], &after["secondary"]), (&json!("Slack Workspace"), &json!("com.slack")));
        let icon = after["appIcon"].as_str().unwrap().to_owned();
        assert!(icon.starts_with("iVBORw0KGgo"), "the synced app tile comes through as base64 PNG");
        let entries = vault.entries();
        let slack = entries.iter().find(|entry| entry["title"] == "Slack").unwrap();
        assert_eq!((&slack["appName"], &slack["appIcon"]), (&json!("Slack Workspace"), &json!(icon)));
    }

    #[test]
    fn a_partial_edit_keeps_the_fields_the_editor_did_not_touch() {
        let vault = Vault::new();
        let path = vault.add("Mail", "Work", "old", "https://mail.example.com", TOTP);
        let before = vault.client.editable(&path).unwrap();
        vault.save("Mail", "login", "Work", &path, &before.snapshot, json!({ "username": "new" })).unwrap();
        let after = vault.client.editable(&path).unwrap();
        assert_eq!(after.values["username"], "new");
        assert_eq!(after.values["password"], before.values["password"]);
        assert_eq!(after.values["totp"], before.values["totp"]);
        assert_eq!(after.values["urls"], before.values["urls"]);
    }

    #[test]
    fn a_fault_of_the_disk_is_told_in_plain_words() {
        let told = |message: &str| daemon_failure(&Request::Status, tessera_api::ApiError::new(ErrorCode::Internal, message)).message().to_owned();
        assert!(told("storage: database or disk is full").starts_with("There is no space left on the disk"));
        let other = told("storage: attempt to write a readonly database");
        assert!(other.contains("could not be read or written") && !other.contains("storage"), "{other}");
        let failure = daemon_failure(&Request::Status, tessera_api::ApiError::new(ErrorCode::Internal, "storage: database or disk is full"));
        assert_eq!(failure.import_kind(), "storage", "a full disk is not a fault of the file that is imported");
    }

    #[test]
    fn two_open_editors_do_not_overwrite_each_other() {
        let vault = Vault::new();
        let path = vault.add("Mail", "", "old", "", "");
        let first = vault.client.editable(&path).unwrap();
        let second = vault.client.editable(&path).unwrap();
        vault.save("Mail", "login", "", &path, &first.snapshot, json!({ "username": "first" })).unwrap();
        let conflict = vault.save("Mail", "login", "", &path, &second.snapshot, json!({ "password": "second" })).unwrap_err();
        assert!(matches!(conflict, Failure::Conflict(_)));
        let kept = vault.client.editable(&path).unwrap();
        assert_eq!(kept.values["username"], "first");
        assert_eq!(kept.values["password"], "secret-Mail");
        vault.save("Mail", "login", "", &path, &kept.snapshot, json!({ "password": "second" })).unwrap();
        let after = vault.client.editable(&path).unwrap();
        assert_eq!(after.values["username"], "first");
        assert_eq!(after.values["password"], "second");
    }

    #[test]
    fn edits_made_elsewhere_are_not_overwritten() {
        let vault = Vault::new();
        let path = vault.add("Mail", "", "", "", "");
        let snapshot = vault.client.editable(&path).unwrap().snapshot;
        vault.daemon.unlocked(&[json!({ "op": "update", "id": path, "fields": [{ "name": "notes", "value": "changed elsewhere" }] })]);
        let conflict = vault.save("Mail", "login", "", &path, &snapshot, json!({ "password": "mine" })).unwrap_err();
        assert!(matches!(conflict, Failure::Conflict(_)));
        assert_eq!(vault.client.value(&path, "password").unwrap().as_str(), "secret-Mail");
        let partial = vault.save("Mail", "login", "", &path, "", json!({ "password": "mine" })).unwrap_err();
        assert!(partial.message().contains("not loaded completely"));
        let fresh = vault.client.editable(&path).unwrap().snapshot;
        assert!(vault.save("Mail", "note", "", &path, &fresh, json!({})).unwrap_err().message().contains("type cannot change"));
    }

    #[test]
    fn invalid_entries_are_refused_before_reaching_the_daemon() {
        let vault = Vault::new();
        for (title, kind, group, values, message) in [
            (" ", "login", "", json!({}), "Title is required"),
            ("Mail", "login", "", json!({ "username": "a\nb" }), "several lines"),
            ("Card", "card", "", json!({ "card.number": "4111\n1111" }), "several lines"),
            ("Mail", "login", "Work/Due", json!({}), "cannot contain /"),
            ("Mail", "group", "", json!({}), "Unknown entry type"),
        ] {
            assert!(vault.save(title, kind, group, "", "", values).unwrap_err().message().contains(message), "{message}");
        }
        assert!(vault.entries().is_empty());
        vault.save("Without password", "login", "", "", "", json!({})).unwrap();
        assert_eq!(vault.entries()[0]["hasPassword"], false);
        let duplicate = vault.save("without password ", "login", "", "", "", json!({ "password": "other" })).unwrap_err();
        assert!(duplicate.message().contains("already saved"), "{duplicate}");
        assert_eq!(vault.entries().len(), 1);
    }

    #[test]
    fn an_edit_that_adds_a_totp_saves_and_one_title_keeps_its_logins_distinct() {
        let vault = Vault::new();
        let path = vault.add("Mail", "", "me", "https://mail.example.com", "");
        let snapshot = vault.client.editable(&path).unwrap().snapshot;
        vault
            .save(
                "Mail",
                "login",
                "",
                &path,
                &snapshot,
                json!({ "username": "me", "password": "secret-Mail", "urls": "https://mail.example.com", "totp": "otpauth://totp/Mail?secret=JBSWY3DPEHPK3PXP" }),
            )
            .unwrap();
        let uri = vault.client.value(&path, "totpUri").unwrap();
        assert!(uri.as_str().contains("JBSWY3DPEHPK3PXP"), "{:?}", uri);
        vault.add("Mail", "", "spouse", "https://mail.example.com", "");
        assert_eq!(vault.entries().len(), 2, "a login with another username is a different entry");
        let cross_group = vault.save("Mail", "login", "Home", "", "", json!({ "username": "me", "password": "x" })).unwrap_err();
        assert!(cross_group.message().contains("already saved"), "{cross_group}");
    }

    #[test]
    fn groups_rename_and_delete_without_losing_entries() {
        let vault = Vault::new();
        let path = vault.add("Mail", "Work", "", "", "");
        assert!(vault.client.create_group("Work").unwrap_err().message().contains("already exists"));
        vault.client.rename_group("Work", "Job").unwrap();
        assert_eq!(vault.entries()[0]["group"], "Job");
        vault.client.delete_group("Job", false, None).unwrap();
        let (entries, groups) = vault.client.entries().unwrap();
        assert!(groups.is_empty());
        assert_eq!((&entries[0]["path"], &entries[0]["group"]), (&json!(path), &json!("")));
        assert!(vault.client.delete_group("Job", false, None).unwrap_err().message().contains("no longer exists"));
    }

    #[test]
    fn entries_move_to_the_named_group_and_back_to_general() {
        let vault = Vault::new();
        let mail = vault.add("Mail", "", "", "", "");
        let bank = vault.add("Bank", "", "", "", "");
        vault.client.create_group("Personal").unwrap();
        vault.client.create_group("Archive").unwrap();
        let moved = vault.client.move_entries(&json!([
            { "id": mail, "group": "Archive" },
            { "id": bank, "group": "Archive" },
        ])).unwrap();
        assert_eq!(moved, 2);
        let grouped: Vec<(Value, Value)> = vault.entries().into_iter().map(|entry| (entry["title"].clone(), entry["group"].clone())).collect();
        assert_eq!(grouped, [(json!("Bank"), json!("Archive")), (json!("Mail"), json!("Archive"))]);
        vault.client.move_entries(&json!([{ "id": mail, "group": "Personal" }])).unwrap();
        let mail_group = vault.entries().into_iter().find(|entry| entry["path"] == mail).unwrap()["group"].clone();
        assert_eq!(mail_group, json!("Personal"));
        vault.client.move_entries(&json!([{ "id": mail, "group": null }])).unwrap();
        let mail_group = vault.entries().into_iter().find(|entry| entry["path"] == mail).unwrap()["group"].clone();
        assert_eq!(mail_group, json!(""));
        assert!(vault.client.move_entries(&json!([{ "id": mail, "group": "Missing" }])).unwrap_err().message().contains("no longer exists"));
        assert_eq!(vault.entries().into_iter().find(|entry| entry["path"] == mail).unwrap()["group"], json!(""));
    }

    #[test]
    fn group_names_are_unique_by_case_and_moves_land_in_the_chosen_group() {
        let vault = Vault::new();
        let mail = vault.add("Mail", "", "", "", "");
        vault.client.create_group("Work").unwrap();
        assert!(vault.client.create_group("work").unwrap_err().message().contains("already exists"));
        vault.client.create_group("Home").unwrap();
        assert!(vault.client.rename_group("Home", "WORK").unwrap_err().message().contains("already exists"));
        vault.client.move_entries(&json!([{ "id": mail, "group": "work" }])).unwrap();
        let entries = vault.entries();
        assert_eq!(entries.iter().find(|entry| entry["path"] == mail).unwrap()["group"], json!("Work"));
    }

    #[test]
    fn deleted_entries_go_to_the_trash() {
        let vault = Vault::new();
        let path = vault.add("Mail", "", "", "", "");
        vault.client.delete_entry(&path).unwrap();
        assert!(vault.entries().is_empty());
        let trash = vault.daemon.unlocked(&[json!({ "op": "trashed" })]);
        assert_eq!(titles(trash["ok"].as_array().unwrap(), "id"), [json!(path)]);
        assert!(vault.client.delete_entry(&path).unwrap_err().message().contains("no longer exists"));
    }

    #[test]
    fn any_totp_format_the_daemon_reads_is_accepted() {
        let vault = Vault::new();
        for value in ["key=JBSWY3DPEHPK3PXP&step=30&size=6", "steam://JBSWY3DPEHPK3PXP", "3132333435363738393031323334353637383930"] {
            assert_eq!(totp::normalize(value, "Example", 30, 6, "SHA1").unwrap(), value);
            let path = vault.add(&format!("Format {}", &value[..5]), "", "", "", value);
            assert!(vault.client.value(&path, "totpUri").unwrap().starts_with("otpauth://totp/"), "{value}");
            assert!(!vault.client.value(&path, "totp").unwrap().is_empty(), "{value}");
        }
        let broken = vault.save("Broken", "login", "", "", "", json!({ "password": "secret", "totp": "otpauth://totp/x?secret=not!base32" }));
        assert!(broken.unwrap_err().message().contains("2FA key"));
    }

    #[test]
    fn a_billing_address_is_saved_shown_after_the_card_and_cleared_field_by_field() {
        let vault = Vault::new();
        let card = vault
            .save(
                "Visa",
                "card",
                "",
                "",
                "",
                json!({ "card.number": "4111 1111 1111 1111", "card.billing.country": "Germany", "card.billing.line1": "Unter den Linden 1", "card.billing.postal": "10117", "notes": "Daily card" }),
            )
            .unwrap();
        let fields = vault.client.details(&card).unwrap().0;
        let shown: Vec<(&str, &str)> = fields.iter().map(|field| (field["name"].as_str().unwrap(), field["label"].as_str().unwrap())).collect();
        assert_eq!(
            shown,
            [
                ("card.number", "Card number"),
                ("card.billing.line1", "Address line 1"),
                ("card.billing.postal", "Postal code"),
                ("card.billing.country", "Country"),
                ("notes", "Notes"),
            ]
        );
        assert!(fields.iter().filter(|field| field["name"].as_str().unwrap().starts_with("card.billing.")).all(|field| field["secret"] == false));
        let editable = vault.client.editable(&card).unwrap();
        assert_eq!(editable.values["card.billing.postal"], "10117");
        vault.save("Visa", "card", "", &card, &editable.snapshot, json!({ "card.billing.postal": "", "card.billing.city": "Berlin" })).unwrap();
        let values = vault.client.editable(&card).unwrap().values;
        assert_eq!((values["card.billing.postal"].as_str(), values["card.billing.city"].as_str()), ("", "Berlin"));
        assert_eq!(values["card.billing.line1"], "Unter den Linden 1", "an untouched line stays");
    }

    #[test]
    fn ticking_a_checklist_item_saves_the_note_and_a_stale_view_is_refused() {
        let vault = Vault::new();
        let note = vault.save("Trip", "note", "", "", "", json!({ "notes": "# Rome\n- [ ] Passport\n- [x] Tickets" })).unwrap();
        let notes = vault.client.details(&note).unwrap().0.into_iter().find(|field| field["name"] == "notes").unwrap();
        assert_eq!(notes["markdown"], true);
        let revision = notes["revision"].as_str().unwrap().to_owned();
        assert!(!revision.is_empty(), "a formatted note carries the revision it was shown at");
        let fresh = vault.client.mark_task(&note, &revision, 1, true).unwrap();
        assert_ne!(fresh, revision);
        assert_eq!(vault.client.editable(&note).unwrap().values["notes"], "# Rome\n- [x] Passport\n- [x] Tickets");
        assert!(matches!(vault.client.mark_task(&note, &revision, 2, false), Err(Failure::Conflict(_))), "a tick on an outdated view is refused");
        vault.client.mark_task(&note, &fresh, 2, false).unwrap();
        assert_eq!(vault.client.editable(&note).unwrap().values["notes"], "# Rome\n- [x] Passport\n- [ ] Tickets");
        let plain = vault.save("Plain", "login", "", "", "", json!({ "username": "me", "notes": "- [ ] not a note" })).unwrap();
        let notes = vault.client.details(&plain).unwrap().0.into_iter().find(|field| field["name"] == "notes").unwrap();
        assert_eq!(notes["revision"], "", "only a formatted note can be ticked");
    }

    #[test]
    fn a_note_keeps_its_websites_like_a_login_and_names_them_in_history() {
        let vault = Vault::new();
        let note = vault.save("Recovery", "note", "", "", "", json!({ "notes": "Codes in the safe", "urls": "github.com\nhttps://github.com/settings" })).unwrap();
        let entry = vault.entries().into_iter().find(|entry| entry["path"] == note.as_str()).unwrap();
        assert_eq!((&entry["kind"], &entry["url"]), (&json!("note"), &json!("https://github.com")), "the list knows the site, so the icon follows the login scheme");
        assert_eq!(entry["urls"], "https://github.com\nhttps://github.com/settings");
        assert_eq!(entry["hasPassword"], false, "a note is never offered for typing");
        let websites: Vec<Value> = vault.client.details(&note).unwrap().0.into_iter().filter(|field| field["name"].as_str().is_some_and(|name| name.starts_with("website:"))).map(|field| field["value"].clone()).collect();
        assert_eq!(websites, [json!("https://github.com"), json!("https://github.com/settings")]);
        let editable = vault.client.editable(&note).unwrap();
        assert_eq!(editable.values["urls"], "https://github.com\nhttps://github.com/settings");
        vault.save("Recovery", "note", "", &note, &editable.snapshot, json!({ "urls": "" })).unwrap();
        let entry = vault.entries().into_iter().find(|entry| entry["path"] == note.as_str()).unwrap();
        assert_eq!(entry["url"], "", "without websites the note shows its own tile again");
        let history = vault.client.history_view(&note).unwrap();
        assert_eq!(history["now"], json!([{ "name": "urls", "label": "Websites", "kind": "removed" }]));
    }

    #[test]
    fn notes_and_cards_round_trip_with_websites_and_custom_fields() {
        let vault = Vault::new();
        let note = vault.save("Wi-Fi", "note", "", "", "", json!({ "notes": "ASUS\ncorrect horse", "totp": TOTP })).unwrap();
        let card = vault
            .save(
                "Visa",
                "card",
                "Bank",
                "",
                "",
                json!({
                    "card.holder": "J DOE", "card.number": "4111 1111 1111 1111", "card.expiry": "04/29", "card.cvv": "123",
                    "card.pin": "0000", "urls": "bank.example.com", "notes": "Daily card",
                }),
            )
            .unwrap();
        vault.daemon.unlocked(&[json!({ "op": "update", "id": card, "fields": [{ "name": "custom.Bank phone", "value": "+1 555" }] })]);
        let entries = vault.entries();
        let kinds: Vec<(Value, Value, Value)> =
            entries.iter().map(|entry| (entry["title"].clone(), entry["kind"].clone(), entry["hasTotp"].clone())).collect();
        assert_eq!(kinds, [(json!("Visa"), json!("card"), json!(false)), (json!("Wi-Fi"), json!("note"), json!(true))]);
        assert_eq!(entries[0]["url"], "https://bank.example.com");
        assert_eq!(entries[0]["ending"], "•••• •••• •••• 1111");
        assert_eq!(entries[1]["ending"], "");

        let fields = vault.client.details(&card).unwrap().0;
        let shown: Vec<(Value, Value, Value)> =
            fields.iter().map(|field| (field["name"].clone(), field["label"].clone(), field["secret"].clone())).collect();
        assert_eq!(
            shown,
            [
                (json!("card.holder"), json!("Card holder"), json!(false)),
                (json!("card.number"), json!("Card number"), json!(true)),
                (json!("card.expiry"), json!("Expiry"), json!(false)),
                (json!("card.cvv"), json!("CVV"), json!(true)),
                (json!("card.pin"), json!("PIN"), json!(true)),
                (json!("website:1"), json!("Website"), json!(false)),
                (json!("notes"), json!("Notes"), json!(false)),
                (json!("custom.Bank phone"), json!("Bank phone"), json!(false)),
            ]
        );
        assert_eq!(fields[1]["value"], "4111 1111 1111 1111");
        assert_eq!(fields[1]["masked"], "•••• •••• •••• 1111");
        assert_eq!(fields[3]["masked"], "•••");
        assert_eq!(fields[4]["masked"], "••••");
        let note_fields = vault.client.details(&note).unwrap().0;
        assert_eq!(
            note_fields.iter().map(|field| (field["name"].clone(), field["multiline"].clone())).collect::<Vec<_>>(),
            [(json!("notes"), json!(true))]
        );

        let editable = vault.client.editable(&card).unwrap();
        let expected: BTreeMap<String, String> = [
            ("card.holder", "J DOE"),
            ("card.number", "4111 1111 1111 1111"),
            ("card.expiry", "04/29"),
            ("card.cvv", "123"),
            ("card.pin", "0000"),
            ("card.billing.name", ""),
            ("card.billing.email", ""),
            ("card.billing.phone", ""),
            ("card.billing.line1", ""),
            ("card.billing.line2", ""),
            ("card.billing.city", ""),
            ("card.billing.region", ""),
            ("card.billing.postal", ""),
            ("card.billing.country", ""),
            ("urls", "https://bank.example.com"),
            ("notes", "Daily card"),
            ("totp", ""),
            ("custom.Bank phone", "+1 555"),
        ]
        .into_iter()
        .map(|(name, value)| (name.to_owned(), value.to_owned()))
        .collect();
        assert_eq!(editable.values, expected);
        let mut changed = serde_json::to_value(&editable.values).unwrap();
        changed["card.pin"] = json!("");
        changed["card.number"] = json!("5500 0000 0000 0004");
        vault.save("Visa", "card", "Bank", &card, &editable.snapshot, changed).unwrap();
        let values: BTreeMap<String, Value> = vault
            .client
            .details(&card)
            .unwrap()
            .0
            .into_iter()
            .map(|field| (field["name"].as_str().unwrap().to_owned(), field["value"].clone()))
            .collect();
        assert!(!values.contains_key("card.pin"));
        assert_eq!(values["card.number"], "5500 0000 0000 0004");
        assert_eq!(values["custom.Bank phone"], "+1 555");
        assert_eq!(vault.client.editable(&note).unwrap().values["notes"], "ASUS\ncorrect horse");
        assert!(vault.client.editable(&note).unwrap().values["totp"].starts_with("otpauth://totp/"));
    }

    #[test]
    fn hidden_custom_fields_round_trip_and_a_duplicate_points_to_the_saved_entry() {
        let vault = Vault::new();
        let first = vault
            .client
            .save_entry(&json!({
                "originalPath": "", "kind": "login", "group": "", "title": "Bank",
                "values": { "username": "u", "password": "p", "custom.Codes": "1234", "custom.Note": "one" },
                "protected": ["custom.Codes"]
            }))
            .unwrap();
        let details = vault.client.details(&first).unwrap().0;
        let codes = details.iter().find(|field| field["name"] == "custom.Codes").unwrap();
        assert_eq!(codes["secret"], true);
        assert_eq!(codes["label"], "Codes");
        let editable = vault.client.editable(&first).unwrap();
        assert!(editable.protected.contains(&"custom.Codes".to_owned()));
        assert_eq!(editable.values["custom.Codes"], "1234");
        assert_eq!(editable.values["custom.Note"], "one");

        let duplicate = vault
            .client
            .save_entry(&json!({ "originalPath": "", "kind": "login", "group": "", "title": "Bank", "values": { "username": "u", "password": "p" } }))
            .unwrap_err();
        match duplicate {
            Failure::Duplicate { path, message } => {
                assert_eq!(path, first);
                assert!(message.contains("already saved"));
            }
            other => panic!("expected a duplicate, got {other:?}"),
        }

        let mut values = serde_json::to_value(&editable.values).unwrap();
        values["custom.Note"] = json!("");
        vault
            .client
            .save_entry(&json!({
                "originalPath": first, "kind": "login", "group": "", "title": "Bank",
                "values": values, "protected": ["custom.Codes"], "snapshot": editable.snapshot
            }))
            .unwrap();
        let after = vault.client.details(&first).unwrap().0;
        assert!(after.iter().all(|field| field["name"] != "custom.Note"));
        assert_eq!(after.iter().find(|field| field["name"] == "custom.Codes").unwrap()["secret"], true);

        let wrong = vault.client.recover("wrong password").unwrap_err();
        assert!(!wrong.message().is_empty());
    }

    #[test]
    fn ssh_keys_and_files_show_only_while_their_feature_is_on() {
        let vault = Vault::new();
        let mail = vault.add("Mail", "", "", "", "");
        let key = vault.daemon.unlocked(&[json!({ "op": "create", "kind": "ssh", "fields": [{ "name": "title", "value": "Deploy" }] })]);
        assert!(key["ok"]["id"].is_string());
        vault.daemon.unlocked(&[json!({ "op": "attach", "id": mail, "name": "mail.png", "data": "aGVsbG8=" })]);
        let entries = vault.entries();
        assert_eq!(titles(&entries, "title").contains(&json!("Deploy")), features::SSH_KEYS);
        let mail_tags = &entries.iter().find(|entry| entry["title"] == "Mail").unwrap()["tags"];
        assert_eq!(mail_tags == "files", features::FILES);
        assert_eq!(vault.client.details(&mail).unwrap().1.is_empty(), !features::FILES);
        assert_eq!(vault.save("Key", "ssh", "", "", "", json!({})).is_ok(), features::SSH_KEYS);
    }

    #[test]
    fn passkeys_show_as_one_line_and_survive_edits() {
        let vault = Vault::new();
        let path = vault.add("Shop", "", "me@shop.test", "https://shop.test", "");
        let passkey = json!([
            { "name": "passkey.rp", "value": "shop.test" }, { "name": "passkey.id", "value": "AAEC" },
            { "name": "passkey.user", "value": "dXNlcg" }, { "name": "passkey.name", "value": "me@shop.test" },
            { "name": "passkey.key", "value": "AQID", "protected": true },
        ]);
        vault.daemon.unlocked(&[json!({ "op": "update", "id": path, "fields": passkey })]);
        let fields = vault.client.details(&path).unwrap().0;
        let passkeys: Vec<(Value, Value)> = fields
            .iter()
            .filter(|field| field["name"].as_str().unwrap().starts_with("passkey") && field["name"] != "passkey.added")
            .map(|field| (field["name"].clone(), field["value"].clone()))
            .collect();
        assert_eq!(
            passkeys,
            [(json!("passkey"), json!("shop.test  ·  me@shop.test")), (json!("passkey.id"), json!("AAEC")), (json!("passkey.actions"), json!(""))],
            "the key's account is the entry's username, so it is not repeated"
        );
        let added = fields.iter().find(|field| field["name"] == "passkey.added").expect("the day the key was added");
        assert_eq!(added["label"], "Added");
        assert!(added["value"].as_str().is_some_and(|day| day.len() >= 8), "{added}");
        vault.daemon.unlocked(&[json!({ "op": "update", "id": path, "fields": [{ "name": "passkey.discoverable", "value": "false" }] })]);
        let fields = vault.client.details(&path).unwrap().0;
        assert_eq!(fields.iter().find(|field| field["name"] == "passkey.use").map(|field| field["value"].clone()), Some(json!("Only for the second step")));
        assert!(!Value::from(fields).to_string().contains("AQID"), "the private key never reaches the window");
        let second = json!([
            { "name": "passkey.AAED.rp", "value": "shop.test" }, { "name": "passkey.AAED.id", "value": "AAED" },
            { "name": "passkey.AAED.user", "value": "dXNlcg" }, { "name": "passkey.AAED.name", "value": "me@shop.test" },
            { "name": "passkey.AAED.key", "value": "AQIE" },
        ]);
        vault.daemon.unlocked(&[json!({ "op": "update", "id": path, "fields": second })]);
        vault.client.name_passkey(&path, "AAED", "  Laptop ").unwrap();
        let fields = vault.client.details(&path).unwrap().0;
        let rows: Vec<(&str, &str)> = fields.iter().filter(|field| field["passkeyRow"] == true).map(|field| (field["name"].as_str().unwrap(), field["label"].as_str().unwrap())).collect();
        assert_eq!(rows, [("passkey", "Passkey"), ("passkey:1", "Laptop")], "the first key looks as before, a named one shows its name");
        assert_eq!(fields.iter().filter(|field| field["credential"] == "AAED").count(), 4, "the second key brings its own detail rows");
        assert!(!Value::from(fields.clone()).to_string().contains("AQIE"), "no private key reaches the window, the second one included");
        assert!(fields.iter().all(|field| !field["name"].as_str().unwrap().starts_with("passkey.AAED")), "raw key fields never show as custom fields");
        let folder = tempfile::tempdir().unwrap();
        let chosen = folder.path().join("Laptop.passkey");
        vault.client.export_passkey(&path, "AAED", MASTER, chosen.to_str().unwrap()).unwrap();
        assert!(fs::read_to_string(&chosen).unwrap().contains("\"credentialId\": \"AAED\""), "the chosen key is exported");
        vault.client.remove_passkey(&path, "AAED").unwrap();
        assert!(vault.stored(&path).get("passkey.AAED.key").is_none());
        assert_eq!(vault.stored(&path)["passkey.id"], "AAEC", "removing one key keeps the other");
        let editable = vault.client.editable(&path).unwrap();
        let mut values = serde_json::to_value(&editable.values).unwrap();
        values["password"] = json!("changed");
        vault.save("Shop", "login", "", &path, &editable.snapshot, values).unwrap();
        assert_eq!(vault.stored(&path)["passkey.rp"], "shop.test");
        assert_eq!(vault.client.value(&path, "password").unwrap().as_str(), "changed");

        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("Shop.passkey");
        let file = file.to_str().unwrap();
        assert!(vault.client.export_passkey(&path, "", "wrong horse", file).is_err(), "a wrong master password exports nothing");
        assert!(!std::path::Path::new(file).exists());
        vault.client.export_passkey(&path, "", MASTER, file).unwrap();
        assert!(fs::read_to_string(file).unwrap().contains("\"relyingParty\": \"shop.test\""));
        assert_eq!(fs::metadata(file).unwrap().permissions().mode() & 0o777, 0o600, "only the owner reads the file");

        let editable = vault.client.editable(&path).unwrap();
        assert_eq!(editable.values["passkey"], "shop.test  ·  me@shop.test");
        let values = serde_json::to_value(&editable.values).unwrap();
        vault
            .client
            .save_entry(&json!({ "originalPath": path, "kind": "login", "group": "", "title": "Shop", "values": values, "snapshot": editable.snapshot, "removePasskey": true }))
            .unwrap();
        assert!(vault.stored(&path).get("passkey.rp").is_none(), "the editor removes the passkey");
        assert_eq!(vault.client.value(&path, "password").unwrap().as_str(), "changed");
    }

    #[test]
    fn sms_codes_are_read_only_by_an_unlocked_session() {
        let vault = Vault::new();
        assert!(vault.client.codes().unwrap().is_empty());
        vault.client.lock_session();
        assert!(vault.client.codes().unwrap_err().locked());
    }

    #[test]
    fn generated_passwords_are_kept_until_a_login_takes_them() {
        let vault = Vault::new();
        let strong = vault.client.generate(Style::Strong).unwrap();
        let groups: Vec<&str> = strong.split('-').collect();
        assert!(groups.len() == 3 && groups.iter().all(|group| group.len() == 6 && group.chars().all(|character| character.is_ascii_alphanumeric())));
        let place = format!("Sign up \u{2014} Shop\n{}", "x".repeat(400));
        vault.client.keep_generated(&strong, &place).unwrap();
        vault.client.keep_generated("other-secret", "  ").unwrap();
        let kept = vault.client.generated().unwrap();
        assert_eq!(titles(&kept, "password"), [json!("other-secret"), json!(strong.as_str())]);
        assert_eq!(kept[0]["place"], "");
        let expected: String = format!("Sign up \u{2014} Shop{}", "x".repeat(400)).chars().take(256).collect();
        assert_eq!(kept[1]["place"], expected);
        vault.save("Shop", "login", "", "", "", json!({ "password": strong.as_str() })).unwrap();
        assert_eq!(titles(&vault.client.generated().unwrap(), "password"), [json!("other-secret")]);
        vault.client.forget_generated(kept[0]["id"].as_str().unwrap()).unwrap();
        assert!(vault.client.generated().unwrap().is_empty());
        vault.client.lock_session();
        assert!(vault.client.generated().unwrap_err().locked());
    }

    #[test]
    fn qr_import_sets_the_totp_of_an_entry() {
        let vault = Vault::new();
        let path = vault.add("Mail", "", "", "", "");
        assert_eq!(vault.client.import_totp(&path, "jbsw y3dp ehpk 3pxp").unwrap(), "otpauth://totp/TOTP?secret=JBSWY3DPEHPK3PXP");
        assert_eq!(vault.entries()[0]["hasTotp"], true);
        assert_eq!(vault.client.import_totp(&path, "otpauth://totp/Google:me%40example.com?secret=JBSWY3DPEHPK3PXP&issuer=Google").unwrap(), "otpauth://totp/Google%3Ame%40example.com?secret=JBSWY3DPEHPK3PXP&issuer=Google");
    }

    #[test]
    fn ssh_keys_are_listed_as_skipped_and_unreadable_or_damaged_files_are_named() {
        let vault = Vault::new();
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures");
        let bitwarden = fixtures.join("bitwarden.json");
        let preview = vault.client.preview_import(bitwarden.to_str().unwrap(), "", "").unwrap();
        if features::SSH_KEYS {
            assert_eq!(preview.ssh, 1);
        } else {
            assert_eq!(preview.ssh, 0);
            assert_eq!(preview.skipped.iter().map(|item| (item.title.as_str(), item.reason.as_str())).collect::<Vec<_>>(), [("My ssh key", "ssh")]);
        }
        let report = vault.client.import_file(bitwarden.to_str().unwrap(), "", "", Placement::KeepFolders).unwrap();
        if features::SSH_KEYS {
            assert!(report.skipped.is_empty());
        } else {
            assert!(report.skipped.iter().any(|item| item.title == "My ssh key" && item.reason == "ssh"));
            assert!(vault.entries().iter().all(|entry| entry["kind"] != "ssh"));
        }

        let missing = fixtures.join("there-is-no-such-export.xml");
        assert_eq!(vault.client.preview_import(missing.to_str().unwrap(), "", "").unwrap_err().import_kind(), "unreadable");

        let folder = tempfile::tempdir().unwrap();
        let damaged = folder.path().join("damaged.tessera");
        let kdf = tessera_core::crypto::KdfParams::with_cost(
            tessera_core::crypto::KdfParams::MIN_MEMORY_KIB,
            tessera_core::crypto::KdfParams::MIN_ITERATIONS,
            1,
        )
        .unwrap();
        let sealed = tessera_core::backup::seal(&tessera_core::backup::Backup::default(), b"correct horse", kdf, 42).unwrap();
        let mut damaged_bytes = sealed.clone();
        *damaged_bytes.last_mut().unwrap() ^= 1;
        fs::write(&damaged, &damaged_bytes).unwrap();
        let failure = vault.client.preview_import(damaged.to_str().unwrap(), "correct horse", "").unwrap_err();
        assert_eq!(failure.import_kind(), "damaged", "{failure}");
        assert_eq!(vault.client.preview_import(damaged.to_str().unwrap(), "wrong horse", "").unwrap_err().import_kind(), "wrong-password");
    }

    #[test]
    fn an_old_backup_without_the_check_value_reports_damage_as_wrong_password() {
        let vault = Vault::new();
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures");
        let folder = tempfile::tempdir().unwrap();
        let damaged = folder.path().join("damaged.tessera");
        let bytes = fs::read(fixtures.join("backup.tessera")).unwrap();
        fs::write(&damaged, &bytes[..bytes.len() / 2]).unwrap();
        let failure = vault.client.preview_import(damaged.to_str().unwrap(), "correct horse", "").unwrap_err();
        assert_eq!(failure.import_kind(), "wrong-password", "backups made before the check value keep the old wording");
    }

    #[test]
    fn a_file_larger_than_the_limit_is_refused_before_it_is_read() {
        let vault = Vault::new();
        let folder = tempfile::tempdir().unwrap();
        let large = folder.path().join("large.json");
        let file = fs::File::create(&large).unwrap();
        file.set_len(tessera_core::import::MAX_FILE as u64 + 1).unwrap();
        let failure = vault.client.preview_import(large.to_str().unwrap(), "", "").unwrap_err();
        assert_eq!(failure.import_kind(), "too-large");
        assert_eq!(failure.message(), "This file is too large");
        let data = folder.path().join("data.json");
        fs::write(&data, b"{}").unwrap();
        let key = folder.path().join("large.key");
        let key_file = fs::File::create(&key).unwrap();
        key_file.set_len(tessera_core::import::MAX_FILE as u64 + 1).unwrap();
        let failure = vault.client.preview_import(data.to_str().unwrap(), "", key.to_str().unwrap()).unwrap_err();
        assert_eq!(failure.import_kind(), "too-large");
    }

    #[test]
    fn a_firefox_profile_that_misses_a_file_is_unreadable_not_too_large() {
        let vault = Vault::new();
        let folder = tempfile::tempdir().unwrap();
        let profile = folder.path().join("profile.default");
        fs::create_dir(&profile).unwrap();
        fs::write(profile.join("logins.json"), b"{\"logins\":[]}").unwrap();
        let failure = vault.client.preview_import(profile.to_str().unwrap(), "", "").unwrap_err();
        assert_eq!(failure.import_kind(), "unreadable", "a profile without key4.db says it cannot be read: {failure}");
        let without_logins = folder.path().join("other.default");
        fs::create_dir(&without_logins).unwrap();
        fs::write(without_logins.join("key4.db"), b"").unwrap();
        let failure = vault.client.preview_import(without_logins.to_str().unwrap(), "", "").unwrap_err();
        assert_eq!(failure.import_kind(), "unreadable", "a profile without logins.json says it cannot be read: {failure}");
    }

    #[test]
    fn files_are_previewed_imported_undone_exported_and_logged() {
        let vault = Vault::new();
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures");
        let xml = fixtures.join("keepassxc.xml");
        let xml = xml.to_str().unwrap();
        let preview = vault.client.preview_import(xml, "", "").unwrap();
        assert_eq!(preview.format, tessera_api::ImportFormat::KeepassXml);
        let total = preview.total;
        let recycled = preview.rows.iter().filter(|row| row.in_recycle_bin).count();
        let importable = total - recycled;
        assert!(total > 10 && recycled == 1 && preview.rows.len() == total);
        assert!(!preview.needs_password);
        assert!(preview.rows.iter().any(|row| row.in_recycle_bin && !row.checked_by_default));

        let kdbx = fixtures.join("keepassxc-keyfile-argon2id.kdbx");
        let key = fixtures.join("keepassxc-keyfile.key");
        let preview = vault.client.preview_import(kdbx.to_str().unwrap(), "probe-pass", key.to_str().unwrap()).unwrap();
        assert_eq!(preview.format, tessera_api::ImportFormat::Kdbx);
        assert!(preview.needs_password);
        assert_eq!(preview.total, 20);
        assert!(vault.client.preview_import(kdbx.to_str().unwrap(), "wrong", key.to_str().unwrap()).is_err());
        assert_eq!(vault.client.preview_import(kdbx.to_str().unwrap(), "", "").unwrap_err().import_kind(), "wrong-password", "a KeePassXC file asks for its password before anything is typed");

        let pux = fixtures.join("onepassword.1pux");
        let preview = vault.client.preview_import(pux.to_str().unwrap(), "", "").unwrap();
        assert_eq!(preview.format, tessera_api::ImportFormat::OnePux);
        assert_eq!(preview.source, "1password");
        assert_eq!(preview.total, if features::SSH_KEYS { 28 } else { 27 });

        let chrome = fixtures.join("chrome.csv");
        let preview = vault.client.preview_import(chrome.to_str().unwrap(), "", "").unwrap();
        assert_eq!((preview.format, preview.source.as_str(), preview.total), (tessera_api::ImportFormat::ChromeCsv, "chrome", 6));
        let profile = fixtures.join("firefox-profile");
        let preview = vault.client.preview_import(profile.to_str().unwrap(), "", "").unwrap();
        assert_eq!((preview.format, preview.source.as_str(), preview.total), (tessera_api::ImportFormat::FirefoxCsv, "firefox", 5));
        let apple = fixtures.join("apple.csv");
        let preview = vault.client.preview_import(apple.to_str().unwrap(), "", "").unwrap();
        assert_eq!((preview.format, preview.source.as_str(), preview.total), (tessera_api::ImportFormat::AppleCsv, "apple", 6));
        assert!(preview.warnings.iter().any(|warning| warning.kind == "totp"));

        let placement = Placement::Group { name: "KeePassXC".into() };
        let report = vault.client.import_file(xml, "", "", placement.clone()).unwrap();
        assert_eq!(report.added, importable);
        assert_eq!(report.duplicates, 0);
        assert!(vault.entries().iter().any(|entry| entry["title"] == "Mail" && entry["group"] == "KeePassXC"));
        let again = vault.client.import_file(xml, "", "", placement).unwrap();
        assert_eq!(again.added, 0);
        assert_eq!(again.duplicates, importable);

        let activity = vault.client.activity().unwrap();
        let first = activity.iter().find(|item| item.id == report.activity).unwrap();
        assert_eq!(first.action, "import");
        assert!(first.outcome.contains(&format!("{importable} added")));
        assert!(activity[0].outcome.contains("0 added"));
        let id = report.activity.to_string();
        let preview = vault.client.undo_preview(&id).unwrap();
        assert_eq!(preview.entries, importable);
        assert_eq!(preview.edited, 0);
        assert_eq!(preview.restored, 0);
        assert!(!preview.undone);

        let folder = tempfile::tempdir().unwrap();
        let backup = folder.path().join("backup.tessera");
        let backup_path = backup.to_str().unwrap();
        let wrong = vault.client.export_file("wrong password", backup_path, false).unwrap_err();
        assert!(!wrong.locked());
        assert!(!Path::new(backup_path).exists(), "a wrong password writes nothing");
        vault.client.export_file(MASTER, backup_path, false).unwrap();
        assert!(fs::metadata(&backup).unwrap().len() > 0);
        assert_eq!(fs::metadata(&backup).unwrap().permissions().mode() & 0o777, 0o600);
        let refused = vault.client.export_file(MASTER, backup_path, false).unwrap_err();
        assert!(refused.message().contains("already exists"));
        vault.client.export_file(MASTER, backup_path, true).unwrap();
        let activity = vault.client.activity().unwrap();
        assert_eq!(activity[0].action, "export");
        assert!(activity[0].outcome.contains("entries exported"));

        let undone = vault.client.undo_import(&id).unwrap();
        assert_eq!(undone.trashed, importable);
        assert_eq!(vault.client.undo_import(&id).unwrap().trashed, 0);
        assert!(vault.entries().iter().all(|entry| entry["title"] != "Mail"));
        let activity = vault.client.activity().unwrap();
        assert!(activity.iter().find(|item| item.id.to_string() == id).unwrap().undone.is_some());
    }

    #[test]
    fn locking_cancelling_and_a_restarted_daemon_require_unlocking() {
        let mut vault = Vault::new();
        let path = vault.add("Mail", "", "", "", "");
        vault.client.lock_session();
        assert!(!vault.client.unlocked());
        assert!(vault.client.value(&path, "password").unwrap_err().locked());
        vault.client.unlock(MASTER).unwrap();
        vault.client.cancel();
        assert!(vault.client.entries().unwrap_err().locked());
        vault.client.unlock(MASTER).unwrap();
        vault.daemon.kill();
        assert!(vault.client.entries().unwrap_err().locked());
        assert!(!vault.client.unlocked());
    }
}
