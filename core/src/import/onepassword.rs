use std::collections::HashMap;
use std::io::Read;

use flate2::read::DeflateDecoder;
use serde_json::{Map, Value};
use zeroize::Zeroizing;

use crate::error::Result;
use crate::import::{Draft, Format, Lost, Parsed, Warning, corrupt, entry_limit};
use crate::item::{Kind, field};
use crate::vault::Change;

use super::keepassxc::{content_key, csv_rows};

const MAX_ENTRY: usize = crate::import::MAX_FILE;

struct Found {
    kind: Kind,
    title: String,
    username: String,
    password: Option<Zeroizing<String>>,
    urls: Vec<String>,
    notes: String,
    otp: Option<Zeroizing<String>>,
    custom: Vec<(String, Zeroizing<String>, bool)>,
    recycle: bool,
    tags: bool,
    history: bool,
    attachments: bool,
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
            recycle: false,
            tags: false,
            history: false,
            attachments: false,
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

pub(super) fn zip_format(bytes: &[u8]) -> Option<Format> {
    let entries = zip_entries(bytes)?;
    if entries.iter().any(|entry| entry.name.trim_start_matches("./") == "export.data") {
        return Some(Format::OnePassword1pux);
    }
    if entries.iter().any(|entry| entry.name.to_ascii_lowercase().ends_with(".1pif")) {
        return Some(Format::OnePassword1pif);
    }
    None
}

pub(super) fn looks_like_csv(first: &str) -> bool {
    let columns = csv_rows(first);
    let Some(header) = columns.first() else {
        return false;
    };
    let names: Vec<String> = header.iter().map(|name| name.trim().to_lowercase()).collect();
    let has = |wanted: &str| names.iter().any(|name| name == wanted);
    has("title") && has("username") && has("password") && (has("url") || has("website"))
}

pub(super) fn looks_like_pif(text: &str) -> bool {
    let mut lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
    let Some(first) = lines.next() else {
        return false;
    };
    if first.starts_with("***") && first.ends_with("***") && first.len() > 6 {
        return true;
    }
    first.starts_with('{') && first.contains("\"typeName\"") && (first.contains("\"secureContents\"") || first.contains("\"openContents\""))
}

pub(super) fn pux(bytes: &[u8]) -> Result<Parsed> {
    let data = zip_read(bytes, "export.data")?.ok_or_else(|| corrupt("1Password 1PUX export"))?;
    let root: Value = serde_json::from_slice(&data).map_err(|_| corrupt("1Password 1PUX export"))?;
    let accounts = root
        .get("accounts")
        .and_then(Value::as_array)
        .ok_or_else(|| corrupt("1Password 1PUX export"))?;
    let several = accounts.len() > 1;
    let mut entries = Vec::new();
    for account in accounts {
        let attrs = account.get("attrs");
        let account_uuid = text_at(attrs, "uuid");
        let account_name = text_at(attrs, "accountName")
            .or_else(|| text_at(attrs, "name"))
            .or_else(|| text_at(attrs, "email"))
            .unwrap_or_default();
        let Some(vaults) = account.get("vaults").and_then(Value::as_array) else {
            continue;
        };
        for vault in vaults {
            let vault_attrs = vault.get("attrs");
            let vault_uuid = text_at(vault_attrs, "uuid");
            let vault_name = text_at(vault_attrs, "name").unwrap_or_default();
            let group = if several && !account_name.is_empty() {
                if vault_name.is_empty() {
                    Some(account_name.clone())
                } else {
                    Some(format!("{account_name} / {vault_name}"))
                }
            } else {
                (!vault_name.is_empty()).then(|| vault_name.clone())
            };
            let Some(items) = vault.get("items").and_then(Value::as_array) else {
                continue;
            };
            for item in items {
                let found = pux_item(item);
                let key = text_at(Some(item), "uuid").filter(|uuid| !uuid.is_empty()).map(|uuid| {
                    format!(
                        "1pux:{}:{}:{uuid}",
                        account_uuid.as_deref().unwrap_or_default(),
                        vault_uuid.as_deref().unwrap_or_default()
                    )
                });
                entries.push(Entry { group: group.clone(), found, key });
            }
        }
    }
    finish(entries, Format::OnePassword1pux)
}

fn pux_item(item: &Value) -> Found {
    let category = text_at(Some(item), "categoryUuid").unwrap_or_default();
    let kind = match category.as_str() {
        "002" => Kind::Card,
        "003" | "004" | "006" | "100" | "101" | "102" | "103" | "104" | "105" | "106" | "107" | "108" | "109" | "113" | "115" => Kind::Note,
        "114" => Kind::Ssh,
        "001" | "005" | "110" | "111" | "112" => Kind::Login,
        other if other.len() == 3 && other.chars().all(|character| character.is_ascii_digit()) => Kind::Note,
        _ => Kind::Login,
    };
    let mut found = Found::new(kind);
    let overview = item.get("overview");
    found.title = text_at(overview, "title").unwrap_or_default();
    if let Some(tags) = overview.and_then(|overview| overview.get("tags")).and_then(Value::as_array) {
        found.tags = tags.iter().any(|tag| tag.as_str().is_some_and(|tag| !tag.trim().is_empty()));
    }
    if let Some(urls) = overview.and_then(|overview| overview.get("urls")).and_then(Value::as_array) {
        for entry in urls {
            if let Some(url) = text_at(Some(entry), "url") {
                found.push_url(&url);
            }
        }
    }
    if let Some(url) = text_at(overview, "url") {
        found.push_url(&url);
    }
    let state = text_at(Some(item), "state").unwrap_or_default().to_lowercase();
    let trashed = item.get("trashed").and_then(Value::as_bool).unwrap_or(false);
    found.recycle = trashed || matches!(state.as_str(), "archived" | "trashed" | "deleted");
    let details = item.get("details");
    if let Some(details) = details {
        if let Some(notes) = text_at(Some(details), "notesPlain") {
            found.notes = notes;
        }
        if let Some(password) = text_at(Some(details), "password")
            && found.kind == Kind::Login
        {
            found.password = Some(Zeroizing::new(password));
        }
        if details
            .get("passwordHistory")
            .and_then(Value::as_array)
            .is_some_and(|history| !history.is_empty())
        {
            found.history = true;
        }
        if details.get("documentAttributes").is_some_and(|attributes| attributes.is_object()) {
            found.attachments = true;
        }
        let credentials = matches!(category.as_str(), "110" | "111" | "112");
        if let Some(fields) = details.get("loginFields").and_then(Value::as_array) {
            for field in fields {
                let designation = text_at(Some(field), "designation").unwrap_or_default().to_lowercase();
                let value = text_at(Some(field), "value").unwrap_or_default();
                if value.is_empty() {
                    continue;
                }
                match designation.as_str() {
                    "username" => {
                        if found.username.is_empty() {
                            found.username = value;
                        }
                    }
                    "password" => {
                        if found.password.is_none() {
                            found.password = Some(Zeroizing::new(value));
                        }
                    }
                    _ => {
                        let field_type = text_at(Some(field), "fieldType").unwrap_or_default();
                        let name = text_at(Some(field), "name")
                            .filter(|name| !name.is_empty())
                            .or_else(|| text_at(Some(field), "id").filter(|name| !name.is_empty()))
                            .unwrap_or_default();
                        if field_type.eq_ignore_ascii_case("C") {
                            continue;
                        }
                        if field_type.eq_ignore_ascii_case("U") && found.kind == Kind::Login {
                            found.push_url(&value);
                        } else {
                            found.add_custom(&name, &value, field_type.eq_ignore_ascii_case("P"));
                        }
                    }
                }
            }
        }
        if let Some(sections) = details.get("sections").and_then(Value::as_array) {
            for section in sections {
                let Some(fields) = section.get("fields").and_then(Value::as_array) else {
                    continue;
                };
                for field in fields {
                    let title = text_at(Some(field), "title").unwrap_or_default();
                    let id = text_at(Some(field), "id").unwrap_or_default();
                    let Some(value) = field.get("value").filter(|value| !value.is_null()) else {
                        continue;
                    };
                    pux_field(&mut found, credentials, &title, &id, value);
                }
            }
        }
        if found.kind == Kind::Note
            && found.notes.is_empty()
            && let Some(name) = details
                .get("documentAttributes")
                .and_then(Value::as_object)
                .and_then(|document| document.get("fileName"))
                .and_then(Value::as_str)
        {
            found.notes = name.to_owned();
        }
    }
    found
}

fn pux_field(found: &mut Found, credentials: bool, title: &str, id: &str, value: &Value) {
    let object = value.as_object();
    if let Some(totp) = object.and_then(|object| object.get("totp")).and_then(Value::as_str)
        && !totp.trim().is_empty()
    {
        if found.otp.is_none() {
            found.otp = Some(Zeroizing::new(totp.to_owned()));
        } else {
            found.add_custom(if title.is_empty() { "one-time password" } else { title }, totp, true);
        }
        return;
    }
    if object.is_some_and(|object| object.contains_key("file")) {
        found.attachments = true;
        return;
    }
    if let Some(ssh) = object.and_then(|object| object.get("sshKey")) {
        if found.kind == Kind::Ssh {
            map_ssh_key(found, ssh);
        } else if let Some(private) = ssh.get("privateKey").and_then(Value::as_str) {
            found.put("ssh.private", private, true);
            if let Some(public) = ssh.get("metadata").and_then(|metadata| metadata.get("publicKey")).and_then(Value::as_str) {
                found.put("ssh.public", public, false);
            }
        }
        return;
    }
    let label = if !title.trim().is_empty() {
        title.trim()
    } else if !id.trim().is_empty() {
        id.trim()
    } else {
        "field"
    };
    let lower = label.to_lowercase();
    let id_lower = id.trim().to_lowercase();
    if found.kind == Kind::Card {
        card_field(found, &id_lower, &lower, value, object);
        return;
    }
    if found.kind == Kind::Ssh {
        if (id_lower.contains("public") || lower.contains("public key"))
            && let Some((text, _)) = value_text(value)
        {
            found.put("ssh.public", &text, false);
            return;
        }
        if (id_lower.contains("private") || lower.contains("private key"))
            && let Some((text, _)) = value_text(value)
        {
            found.put("ssh.private", &text, true);
            return;
        }
    }
    if credentials && found.kind == Kind::Login {
        if (id_lower == "username" || lower == "username" || lower == "user name")
            && found.username.is_empty()
            && let Some((text, _)) = value_text(value)
        {
            found.username = text;
            return;
        }
        if (matches!(id_lower.as_str(), "password" | "credential" | "secret" | "token")
            || matches!(lower.as_str(), "password" | "credential" | "secret" | "token" | "api secret" | "api key"))
            && found.password.is_none()
            && let Some((text, _)) = value_text(value)
        {
            found.password = Some(Zeroizing::new(text));
            return;
        }
        if (matches!(id_lower.as_str(), "url" | "hostname" | "host" | "website")
            || matches!(lower.as_str(), "url" | "hostname" | "host" | "website"))
            && let Some((text, _)) = value_text(value)
            && (text.contains("://") || text.contains('.'))
        {
            found.push_url(&text);
            return;
        }
    }
    if let Some((text, protected)) = value_text(value) {
        found.add_custom(label, &text, protected);
    }
}

fn card_field(found: &mut Found, id: &str, title: &str, value: &Value, object: Option<&Map<String, Value>>) {
    let number_value = object.and_then(|object| object.get("creditCardNumber")).and_then(Value::as_str);
    if id == "cardholder" || title.contains("cardholder") || title.contains("card holder") || title == "name on card" {
        if let Some((text, _)) = value_text(value) {
            found.put(field::CARD_HOLDER, &text, false);
        }
        return;
    }
    if id == "ccnum" || title == "number" || title.contains("card number") || number_value.is_some() {
        if let Some(text) = number_value.map(str::to_owned).or_else(|| value_text(value).map(|(text, _)| text)) {
            let digits: String = text.chars().filter(char::is_ascii_digit).collect();
            let number = if digits.len() >= 12 { digits } else { text };
            found.put(field::CARD_NUMBER, &number, true);
        }
        return;
    }
    if id == "cvv" || title.contains("cvv") || title.contains("verification number") || title == "security code" {
        if let Some((text, _)) = value_text(value) {
            found.put(field::CARD_CVV, &text, true);
        }
        return;
    }
    if id == "pin" || title == "pin" {
        if let Some((text, _)) = value_text(value) {
            found.put(field::CARD_PIN, &text, true);
        }
        return;
    }
    if id == "expiry" || title.contains("expiry") || title.contains("expiration") {
        if let Some(number) = object.and_then(|object| object.get("monthYear")).and_then(Value::as_u64) {
            found.put(field::CARD_EXPIRY, &card_expiry(number), true);
        } else if let Some((text, _)) = value_text(value) {
            if let Some(expiry) = crate::format::Expiry::parse(&text) {
                found.put(field::CARD_EXPIRY, &format!("{:02}/{:02}", expiry.month, expiry.year % 100), true);
            } else {
                found.add_custom(title, &text, true);
            }
        }
        return;
    }
    if id == "type" || title == "type" {
        return;
    }
    if let Some((text, protected)) = value_text(value) {
        found.add_custom(title, &text, protected);
    }
}

fn card_expiry(month_year: u64) -> String {
    format!("{:02}{:02}", month_year % 100, (month_year / 100) % 100)
}

fn map_ssh_key(found: &mut Found, key: &Value) {
    let metadata = key.get("metadata");
    let private = metadata
        .and_then(|metadata| metadata.get("privateKey"))
        .and_then(Value::as_str)
        .or_else(|| key.get("privateKey").and_then(Value::as_str));
    if let Some(private) = private.filter(|private| !private.trim().is_empty()) {
        found.put(field::SSH_PRIVATE, private, true);
    }
    let public = metadata
        .and_then(|metadata| metadata.get("publicKey"))
        .and_then(Value::as_str)
        .or_else(|| key.get("publicKey").and_then(Value::as_str));
    if let Some(public) = public.filter(|public| !public.trim().is_empty()) {
        found.put(field::SSH_PUBLIC, public, false);
    }
}

fn value_text(value: &Value) -> Option<(String, bool)> {
    let object = value.as_object()?;
    if let Some(text) = object.get("string").and_then(Value::as_str) {
        return (!text.is_empty()).then(|| (text.to_owned(), false));
    }
    if let Some(text) = object.get("concealed").and_then(Value::as_str) {
        return (!text.is_empty()).then(|| (text.to_owned(), true));
    }
    if let Some(text) = object.get("creditCardNumber").and_then(Value::as_str) {
        return (!text.is_empty()).then(|| (text.to_owned(), true));
    }
    for key in ["creditCardType", "url", "phone", "menu", "gender", "reference"] {
        if let Some(text) = object.get(key).and_then(Value::as_str) {
            return (!text.is_empty()).then(|| (text.to_owned(), false));
        }
    }
    if let Some(email) = object.get("email") {
        if let Some(text) = email.as_str() {
            return (!text.is_empty()).then(|| (text.to_owned(), false));
        }
        if let Some(text) = email.get("email_address").and_then(Value::as_str) {
            return (!text.is_empty()).then(|| (text.to_owned(), false));
        }
    }
    if let Some(address) = object.get("address").and_then(Value::as_object) {
        let parts: Vec<&str> = ["street", "city", "state", "zip", "country"]
            .iter()
            .filter_map(|key| address.get(*key).and_then(Value::as_str))
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .collect();
        if !parts.is_empty() {
            return Some((parts.join(", "), false));
        }
    }
    if let Some(month_year) = object.get("monthYear").and_then(Value::as_u64) {
        return Some((format!("{:02}/{:04}", month_year % 100, month_year / 100), false));
    }
    if let Some(date) = object.get("date").and_then(Value::as_i64) {
        return Some((date.to_string(), false));
    }
    None
}

pub(super) fn csv(bytes: &[u8]) -> Result<Parsed> {
    let text = std::str::from_utf8(bytes).map_err(|_| corrupt("1Password CSV"))?;
    let rows = csv_rows(text.trim_start_matches('\u{feff}'));
    let Some((header, rows)) = rows.split_first() else {
        return Err(corrupt("1Password CSV"));
    };
    let columns: Vec<String> = header.iter().map(|name| name.trim().to_lowercase()).collect();
    let column = |wanted: &[&str]| columns.iter().position(|name| wanted.contains(&name.as_str()));
    let title_column = column(&["title", "name"]).ok_or_else(|| corrupt("1Password CSV"))?;
    let url_column = column(&["url", "website"]);
    let username_column = column(&["username"]);
    let password_column = column(&["password"]);
    if url_column.is_none() && username_column.is_none() && password_column.is_none() {
        return Err(corrupt("1Password CSV"));
    }
    let otp_column = column(&["otpauth"]);
    let archived_column = column(&["archived"]);
    let tags_column = column(&["tags"]);
    let notes_column = column(&["notes", "note"]);
    let mut entries = Vec::with_capacity(rows.len());
    for row in rows {
        if row.iter().all(|cell| cell.trim().is_empty()) {
            continue;
        }
        let cell = |index: Option<usize>| index.and_then(|index| row.get(index)).map_or("", String::as_str);
        let mut found = Found::new(Kind::Login);
        found.title = cell(Some(title_column)).to_owned();
        found.username = cell(username_column).to_owned();
        if !cell(password_column).is_empty() {
            found.password = Some(Zeroizing::new(cell(password_column).to_owned()));
        }
        if !cell(notes_column).is_empty() {
            found.notes = cell(notes_column).to_owned();
        }
        found.push_url(cell(url_column));
        if !cell(otp_column).is_empty() {
            found.otp = Some(Zeroizing::new(cell(otp_column).to_owned()));
        }
        found.recycle = cell(archived_column).trim().eq_ignore_ascii_case("true");
        found.tags = !cell(tags_column).trim().is_empty();
        entries.push(Entry { group: None, found, key: None });
    }
    finish(entries, Format::OnePasswordCsv)
}

pub(super) fn pif(bytes: &[u8]) -> Result<Parsed> {
    let bytes = if zip_entries(bytes).is_some() {
        match zip_read_matching(bytes, |name| name.to_ascii_lowercase().ends_with(".1pif"))? {
            Some(data) => data,
            None => return Err(corrupt("1Password 1PIF export")),
        }
    } else {
        Zeroizing::new(bytes.to_vec())
    };
    let text = std::str::from_utf8(&bytes).map_err(|_| corrupt("1Password 1PIF export"))?;
    let mut records = Vec::new();
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        if line.starts_with("***") && line.ends_with("***") {
            continue;
        }
        if !line.starts_with('{') {
            return Err(corrupt("1Password 1PIF export"));
        }
        let record: Value = serde_json::from_str(line).map_err(|_| corrupt("1Password 1PIF export"))?;
        records.push(record);
    }
    if records.is_empty() {
        return Err(corrupt("1Password 1PIF export"));
    }
    let mut folders = HashMap::new();
    for record in &records {
        if text_at(Some(record), "typeName").as_deref() == Some("system.folder.Regular")
            && let (Some(uuid), Some(title)) = (text_at(Some(record), "uuid"), text_at(Some(record), "title"))
        {
            folders.insert(uuid, title);
        }
    }
    let mut entries = Vec::new();
    for record in &records {
        let type_name = text_at(Some(record), "typeName").unwrap_or_default();
        if type_name.starts_with("system.") {
            continue;
        }
        let found = pif_item(record, &type_name);
        let group = text_at(Some(record), "folderUuid").and_then(|uuid| folders.get(&uuid).cloned());
        let key = text_at(Some(record), "uuid")
            .filter(|uuid| !uuid.is_empty())
            .map(|uuid| format!("1pif:{uuid}"));
        entries.push(Entry { group, found, key });
    }
    finish(entries, Format::OnePassword1pif)
}

fn pif_item(record: &Value, type_name: &str) -> Found {
    let kind = match type_name {
        "securenotes.SecureNote" | "identities.Identity" | "wallet.computer.License" => Kind::Note,
        "wallet.financial.CreditCard" => Kind::Card,
        name if name.to_ascii_lowercase().contains("ssh") => Kind::Ssh,
        _ => Kind::Login,
    };
    let mut found = Found::new(kind);
    found.title = text_at(Some(record), "title").unwrap_or_default();
    found.recycle = record.get("trashed").and_then(Value::as_bool).unwrap_or(false)
        || record.get("trashed").and_then(Value::as_str).is_some_and(|flag| flag.eq_ignore_ascii_case("true"));
    if let Some(tags) = record
        .get("openContents")
        .and_then(|open| open.get("tags"))
        .and_then(Value::as_array)
    {
        found.tags = tags.iter().any(|tag| tag.as_str().is_some_and(|tag| !tag.trim().is_empty()));
    }
    let contents = record.get("secureContents");
    if let Some(contents) = contents {
        if let Some(notes) = text_at(Some(contents), "notesPlain") {
            found.notes = notes;
        }
        if contents
            .get("passwordHistory")
            .and_then(Value::as_array)
            .is_some_and(|history| !history.is_empty())
        {
            found.history = true;
        }
        if contents.get("attachments").and_then(Value::as_array).is_some_and(|files| !files.is_empty()) {
            found.attachments = true;
        }
    }
    if let Some(location) = text_at(Some(record), "location") {
        found.push_url(&location);
    }
    if let Some(contents) = contents
        && let Some(urls) = contents.get("URLs").and_then(Value::as_array)
    {
        for entry in urls {
            if let Some(url) = text_at(Some(entry), "url") {
                found.push_url(&url);
            }
        }
    }
    match type_name {
        "wallet.financial.CreditCard" => {
            if let Some(contents) = contents {
                pif_card(&mut found, contents);
            }
        }
        "securenotes.SecureNote" | "identities.Identity" | "wallet.computer.License" => {
            if let Some(contents) = contents {
                pif_fields(&mut found, contents, false);
            }
        }
        name if name.to_ascii_lowercase().contains("ssh") => {
            if let Some(contents) = contents {
                pif_ssh(&mut found, contents);
                pif_fields(&mut found, contents, false);
            }
        }
        "passwords.Password" => {
            if let Some(contents) = contents {
                if let Some(password) = scalar_at(contents, "password") {
                    found.password = Some(Zeroizing::new(password));
                }
                pif_fields(&mut found, contents, false);
            }
        }
        _ => {
            if let Some(contents) = contents {
                pif_fields(&mut found, contents, kind == Kind::Login);
            }
        }
    }
    found
}

fn pif_card(found: &mut Found, contents: &Value) {
    if let Some(holder) = scalar_at(contents, "cardholder") {
        found.put(field::CARD_HOLDER, &holder, false);
    }
    if let Some(number) = scalar_at(contents, "ccnum") {
        let digits: String = number.chars().filter(char::is_ascii_digit).collect();
        let number = if digits.len() >= 12 { digits } else { number };
        found.put(field::CARD_NUMBER, &number, true);
    }
    if let Some(cvv) = scalar_at(contents, "cvv") {
        found.put(field::CARD_CVV, &cvv, true);
    }
    if let Some(pin) = scalar_at(contents, "pin") {
        found.put(field::CARD_PIN, &pin, true);
    }
    let month = scalar_at(contents, "expiry_mm");
    let year = scalar_at(contents, "expiry_yy");
    if let (Some(month), Some(year)) = (month, year) {
        let month: String = month.chars().filter(char::is_ascii_digit).collect();
        let year: String = year.chars().filter(char::is_ascii_digit).collect();
        if !month.is_empty() && !year.is_empty() {
            let month = format!("{:0>2}", month);
            let year = if year.len() >= 2 { year[year.len() - 2..].to_owned() } else { format!("{year:0>2}") };
            found.put(field::CARD_EXPIRY, &format!("{month}{year}"), true);
        }
    }
    pif_fields(found, contents, false);
}

fn pif_ssh(found: &mut Found, contents: &Value) {
    for (name, value) in contents.as_object().into_iter().flatten() {
        let lower = name.to_ascii_lowercase();
        if lower.contains("private") {
            if let Some(text) = scalar_value(value) {
                found.put(field::SSH_PRIVATE, &text, true);
            }
        } else if lower.contains("public")
            && let Some(text) = scalar_value(value)
        {
            found.put(field::SSH_PUBLIC, &text, false);
        }
    }
    if let Some(fields) = contents.get("fields").and_then(Value::as_array) {
        for field in fields {
            let name = text_at(Some(field), "name")
                .or_else(|| text_at(Some(field), "id"))
                .or_else(|| text_at(Some(field), "n"))
                .unwrap_or_default()
                .to_ascii_lowercase();
            let title = text_at(Some(field), "title")
                .or_else(|| text_at(Some(field), "t"))
                .unwrap_or_default()
                .to_ascii_lowercase();
            let value = scalar_at(field, "value").or_else(|| scalar_at(field, "v"));
            let Some(value) = value else { continue };
            if name.contains("private") || title.contains("private key") {
                found.put(field::SSH_PRIVATE, &value, true);
            } else if name.contains("public") || title.contains("public key") {
                found.put(field::SSH_PUBLIC, &value, false);
            }
        }
    }
}

fn pif_fields(found: &mut Found, contents: &Value, login: bool) {
    if let Some(fields) = contents.get("fields").and_then(Value::as_array) {
        for field in fields {
            let designation = text_at(Some(field), "designation").unwrap_or_default().to_lowercase();
            let value = scalar_at(field, "value").unwrap_or_default();
            if value.is_empty() {
                continue;
            }
            let field_type = text_at(Some(field), "type").unwrap_or_default().to_uppercase();
            match designation.as_str() {
                "username" => {
                    if found.username.is_empty() {
                        found.username = value;
                    }
                    continue;
                }
                "password" => {
                    if found.password.is_none() {
                        found.password = Some(Zeroizing::new(value));
                    }
                    continue;
                }
                _ => {}
            }
            if matches!(field_type.as_str(), "C" | "I" | "B") {
                continue;
            }
            let name = text_at(Some(field), "name")
                .filter(|name| !name.is_empty())
                .or_else(|| text_at(Some(field), "id").filter(|name| !name.is_empty()))
                .unwrap_or_default();
            if login && field_type == "U" && (value.contains("://") || value.contains('.')) {
                found.push_url(&value);
                continue;
            }
            found.add_custom(&name, &value, field_type == "P");
        }
    }
    if let Some(sections) = contents.get("sections").and_then(Value::as_array) {
        for section in sections {
            let Some(fields) = section.get("fields").and_then(Value::as_array) else {
                continue;
            };
            for field in fields {
                let kind = text_at(Some(field), "k").unwrap_or_default().to_lowercase();
                let name = text_at(Some(field), "n").unwrap_or_default();
                let title = text_at(Some(field), "t").unwrap_or_default();
                let Some(value) = scalar_at(field, "v") else {
                    continue;
                };
                if value.is_empty() {
                    continue;
                }
                if kind == "file" {
                    found.attachments = true;
                    continue;
                }
                let is_totp = name.to_ascii_uppercase().starts_with("TOTP")
                    || title.to_lowercase().contains("one-time")
                    || title.to_lowercase().contains("totp")
                    || value.starts_with("otpauth://");
                if is_totp {
                    if found.otp.is_none() {
                        found.otp = Some(Zeroizing::new(value));
                    } else {
                        found.add_custom(if title.is_empty() { "one-time password" } else { &title }, &value, true);
                    }
                    continue;
                }
                if found.kind == Kind::Ssh {
                    let lower = format!("{} {}", name.to_ascii_lowercase(), title.to_ascii_lowercase());
                    if lower.contains("private") {
                        found.put(field::SSH_PRIVATE, &value, true);
                        continue;
                    }
                    if lower.contains("public") {
                        found.put(field::SSH_PUBLIC, &value, false);
                        continue;
                    }
                }
                let label = if !title.trim().is_empty() { title.trim() } else { name.trim() };
                found.add_custom(label, &value, kind == "concealed");
            }
        }
    }
}

fn scalar_at(value: &Value, name: &str) -> Option<String> {
    value.get(name).and_then(scalar_value)
}

fn scalar_value(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(flag) => Some(flag.to_string()),
        Value::Array(_) | Value::Object(_) | Value::Null => None,
    }
}

fn text_at(value: Option<&Value>, name: &str) -> Option<String> {
    value.and_then(|value| value.get(name)).and_then(Value::as_str).map(str::to_owned).filter(|text| !text.is_empty())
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
    for (name, value, protected) in &found.custom {
        let target = if name.starts_with("custom.") || crate::item::is_known_field(name) {
            name.clone()
        } else {
            format!("custom.{name}")
        };
        changes.push(if *protected { Change::secret(target.as_str(), value.as_str()) } else { Change::set(target.as_str(), value.as_str()) });
    }
    for (held, what) in [
        (found.tags, Lost::Tags),
        (found.history, Lost::History),
        (found.attachments, Lost::Attachments),
    ] {
        if held {
            warnings.push(Warning::Lost { title: title.clone(), what });
        }
    }
    let group = group.map(str::trim).filter(|group| !group.is_empty()).map(str::to_owned);
    let draft = Draft { key: String::new(), kind: found.kind, group, changes, recycle: found.recycle, expired: false, warnings: warnings.clone() };
    (draft, warnings)
}

pub(super) struct ZipEntry {
    pub name: String,
    method: u16,
    compressed: usize,
    offset: usize,
}

pub(super) fn zip_entries(bytes: &[u8]) -> Option<Vec<ZipEntry>> {
    if bytes.len() < 22 || bytes.get(..4) != Some([0x50u8, 0x4b, 0x03, 0x04].as_slice()) {
        return None;
    }
    let start = bytes.len().saturating_sub(22 + 65_535);
    let end = bytes.len() - 22;
    let eocd = (start..=end).rev().find(|position| bytes[*position..*position + 4] == [0x50, 0x4b, 0x05, 0x06])?;
    let count = u16_at(bytes, eocd + 10)? as usize;
    let size = u32_at(bytes, eocd + 12)? as usize;
    let offset = u32_at(bytes, eocd + 16)? as usize;
    if count == 0xffff || offset == 0xffff_ffff || size == 0xffff_ffff {
        return None;
    }
    if offset.checked_add(size)? > bytes.len() {
        return None;
    }
    let end = offset + size;
    let mut entries = Vec::with_capacity(count);
    let mut position = offset;
    for _ in 0..count {
        if position + 46 > end || bytes.get(position..position + 4) != Some([0x50u8, 0x4b, 0x01, 0x02].as_slice()) {
            return None;
        }
        let method = u16_at(bytes, position + 10)?;
        let compressed = u32_at(bytes, position + 20)? as usize;
        let name_length = u16_at(bytes, position + 28)? as usize;
        let extra_length = u16_at(bytes, position + 30)? as usize;
        let comment_length = u16_at(bytes, position + 32)? as usize;
        let local = u32_at(bytes, position + 42)? as usize;
        let name_bytes = bytes.get(position + 46..position + 46 + name_length)?;
        let name = String::from_utf8_lossy(name_bytes).into_owned();
        entries.push(ZipEntry { name, method, compressed, offset: local });
        position = position.checked_add(46 + name_length + extra_length + comment_length)?;
    }
    Some(entries)
}

fn zip_read(bytes: &[u8], wanted: &str) -> Result<Option<Zeroizing<Vec<u8>>>> {
    zip_read_matching(bytes, |name| name.trim_start_matches("./") == wanted)
}

pub(super) fn zip_read_matching(bytes: &[u8], wanted: impl Fn(&str) -> bool) -> Result<Option<Zeroizing<Vec<u8>>>> {
    let entries = zip_entries(bytes).ok_or_else(|| corrupt("1Password ZIP export"))?;
    let Some(entry) = entries.into_iter().find(|entry| wanted(&entry.name)) else {
        return Ok(None);
    };
    let offset = entry.offset;
    if bytes.get(offset..offset + 4) != Some([0x50u8, 0x4b, 0x03, 0x04].as_slice()) {
        return Err(corrupt("1Password ZIP export"));
    }
    let flags = u16_at(bytes, offset + 6).ok_or_else(|| corrupt("1Password ZIP export"))?;
    if flags & 1 != 0 {
        return Err(corrupt("1Password ZIP export"));
    }
    let name_length = u16_at(bytes, offset + 26).ok_or_else(|| corrupt("1Password ZIP export"))? as usize;
    let extra_length = u16_at(bytes, offset + 28).ok_or_else(|| corrupt("1Password ZIP export"))? as usize;
    let data_start = offset + 30 + name_length + extra_length;
    let compressed = bytes.get(data_start..data_start.checked_add(entry.compressed).ok_or_else(|| corrupt("1Password ZIP export"))?)
        .ok_or_else(|| corrupt("1Password ZIP export"))?;
    let data = match entry.method {
        0 => {
            if compressed.len() > MAX_ENTRY {
                return Err(crate::error::invalid(format!("the file is larger than {MAX_ENTRY} bytes")));
            }
            Zeroizing::new(compressed.to_vec())
        }
        8 => {
            let mut decoder = DeflateDecoder::new(compressed).take((MAX_ENTRY as u64) + 1);
            let mut data = Vec::new();
            decoder.read_to_end(&mut data).map_err(|_| corrupt("1Password ZIP export"))?;
            if data.len() > MAX_ENTRY {
                return Err(crate::error::invalid(format!("the file is larger than {MAX_ENTRY} bytes")));
            }
            Zeroizing::new(data)
        }
        _ => return Err(corrupt("1Password ZIP export")),
    };
    Ok(Some(data))
}

fn u16_at(bytes: &[u8], offset: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(offset..offset + 2)?.try_into().ok()?))
}

fn u32_at(bytes: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(offset..offset + 4)?.try_into().ok()?))
}
