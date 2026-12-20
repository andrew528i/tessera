use std::collections::HashSet;
use std::io::Cursor;

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use keepass::{Database, DatabaseKey};
use zeroize::Zeroizing;

use crate::error::{Error, Result, invalid};
use crate::import::{Draft, Format, Parsed, Skipped, SkipReason, Unlock, Warning, entry_limit, missing};
use crate::item::{Kind, field};
use crate::vault::Change;

const RECYCLE_BIN: &str = "Recycle Bin";
const ZERO_UUID: &str = "AAAAAAAAAAAAAAAAAAAAAA==";
const FILETIME_EPOCH: i64 = 116_444_736_000_000_000;

struct Found {
    title: String,
    username: String,
    password: Option<Zeroizing<String>>,
    urls: Vec<String>,
    extra_urls: Vec<(usize, String)>,
    notes: String,
    otp: Option<Zeroizing<String>>,
    custom: Vec<(String, Zeroizing<String>, bool)>,
    passkey: Option<Passkey>,
    uuid: Option<String>,
    recycle: bool,
    expired: bool,
    tags: bool,
    history: bool,
    attachments: bool,
    icon: bool,
}

struct Passkey {
    rp: String,
    id: String,
    user: String,
    name: String,
    pem: Zeroizing<String>,
}

impl Found {
    fn new() -> Self {
        Self {
            title: String::new(),
            username: String::new(),
            password: None,
            urls: Vec::new(),
            extra_urls: Vec::new(),
            notes: String::new(),
            otp: None,
            custom: Vec::new(),
            passkey: None,
            uuid: None,
            recycle: false,
            expired: false,
            tags: false,
            history: false,
            attachments: false,
            icon: false,
        }
    }

    fn title(&self) -> &str {
        if !self.title.is_empty() {
            return &self.title;
        }
        if let Some(url) = self.urls.first()
            && let Some(host) = host(url)
        {
            return host;
        }
        if !self.username.is_empty() {
            return &self.username;
        }
        "Untitled"
    }

    fn attribute(&mut self, name: &str, value: &str, protected: bool) {
        if value.is_empty() {
            return;
        }
        match name {
            "Title" => self.title = value.to_owned(),
            "UserName" => self.username = value.to_owned(),
            "Password" => self.password = Some(Zeroizing::new(value.to_owned())),
            "URL" => self.urls.push(value.to_owned()),
            "Notes" => self.notes = value.to_owned(),
            "otp" => self.otp = Some(Zeroizing::new(value.to_owned())),
            "KP2A_URL" => self.extra_urls.push((0, value.to_owned())),
            other if other.starts_with("KP2A_URL_") => {
                let index = other["KP2A_URL_".len()..].parse().unwrap_or(usize::MAX);
                self.extra_urls.push((index + 1, value.to_owned()));
            }
            "KPEX_PASSKEY" | "_EXEC_CMD" | "KPEX_PASSKEY_FLAG_BE" | "KPEX_PASSKEY_FLAG_BS" | "KPEX_PASSKEY_GENERATED_USER_ID" => {}
            "KPEX_PASSKEY_RELYING_PARTY" => passkey_of(self).rp = value.to_owned(),
            "KPEX_PASSKEY_CREDENTIAL_ID" => passkey_of(self).id = value.to_owned(),
            "KPEX_PASSKEY_USER_HANDLE" => passkey_of(self).user = value.to_owned(),
            "KPEX_PASSKEY_USERNAME" | "KPXC_PASSKEY_USERNAME" => passkey_of(self).name = value.to_owned(),
            "KPEX_PASSKEY_PRIVATE_KEY_PEM" => passkey_of(self).pem = Zeroizing::new(value.to_owned()),
            _ => self.custom.push((name.to_owned(), Zeroizing::new(value.to_owned()), protected)),
        }
    }

    fn finish(&mut self) {
        self.extra_urls.sort_by_key(|(index, _)| *index);
        for (_, url) in self.extra_urls.drain(..) {
            self.urls.push(url);
        }
    }
}

fn passkey_of(found: &mut Found) -> &mut Passkey {
    found.passkey.get_or_insert_with(|| Passkey { rp: String::new(), id: String::new(), user: String::new(), name: String::new(), pem: Zeroizing::new(String::new()) })
}

pub(super) fn kdbx(bytes: &[u8], secret: Option<&Unlock>) -> Result<Parsed> {
    let secret = secret.ok_or_else(|| missing("a password or a key file"))?;
    if secret.password.is_none_or(|password| password.is_empty()) && secret.key_file.is_none() {
        return Err(missing("a password or a key file"));
    }
    let mut key = DatabaseKey::new();
    if let Some(password) = secret.password.filter(|password| !password.is_empty()) {
        key = key.with_password(&String::from_utf8_lossy(password));
    }
    if let Some(key_file) = secret.key_file {
        key = key.with_keyfile(&mut Cursor::new(key_file)).map_err(|_| Error::Corrupt)?;
    }
    if !readable_kdbx(bytes) {
        return Err(crate::import::corrupt("KeePassXC database"));
    }
    let database = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| Database::parse(bytes, key))) {
        Ok(Ok(database)) => database,
        Ok(Err(error)) => {
            return Err(match error {
                keepass::db::DatabaseOpenError::Key(_) => Error::WrongPassword,
                _ => crate::import::corrupt("KeePassXC database"),
            });
        }
        Err(_) => return Err(crate::import::corrupt("KeePassXC database")),
    };
    let recycle = database.recycle_bin().map(subtree).unwrap_or_default();
    let mut collected: Vec<(Vec<String>, Found)> = Vec::new();
    let skipped = Vec::new();
    let mut paths: Vec<String> = Vec::new();
    let root = database.root().id();
    walk(&database, root, &mut paths, &recycle, &mut collected);
    finish(collected, skipped, Format::Kdbx)
}

fn walk(
    database: &Database,
    group: keepass::db::GroupId,
    paths: &mut Vec<String>,
    recycle: &HashSet<keepass::db::GroupId>,
    collected: &mut Vec<(Vec<String>, Found)>,
) {
    let Some(reference) = database.group(group) else {
        return;
    };
    let in_recycle = recycle.contains(&group);
    for entry in reference.entries() {
        let mut found = Found::new();
        found.uuid = Some(entry.id().to_string());
        found.recycle = in_recycle;
        let mut fields: Vec<(&String, &keepass::db::Value<String>)> = entry.fields.iter().collect();
        fields.sort_by(|left, right| left.0.cmp(right.0));
        for (name, value) in fields {
            found.attribute(name, value.get(), value.is_protected());
        }
        found.expired = entry.times.expires == Some(true) && entry.times.expiry.and_utc().timestamp_millis() <= now_millis();
        found.tags = !entry.tags.is_empty();
        found.history = entry.history.as_ref().is_some_and(|history| !history.get_entries().is_empty());
        found.attachments = entry.attachments().count() > 0;
        found.icon = !matches!(entry.icon(), None | Some(keepass::db::Icon::BuiltIn(0)));
        collected.push((paths.clone(), found));
    }
    for child in reference.groups() {
        if !in_recycle {
            paths.push(child.name.clone());
        }
        walk(database, child.id(), paths, recycle, collected);
        if !in_recycle {
            paths.pop();
        }
    }
}

fn subtree(group: keepass::db::GroupRef<'_>) -> HashSet<keepass::db::GroupId> {
    let mut ids = HashSet::from([group.id()]);
    for child in group.groups() {
        ids.extend(subtree(child));
    }
    ids
}

pub(super) fn xml(bytes: &[u8]) -> Result<Parsed> {
    use quick_xml::events::Event;
    use quick_xml::Reader;

    let text = std::str::from_utf8(bytes).map_err(|_| invalid("this is not a readable KeePassXC XML"))?;
    let mut reader = Reader::from_str(text);
    let mut recycle_uuid: Option<String> = None;
    let mut groups: Vec<GroupFrame> = Vec::new();
    let mut entry: Option<EntryFrame> = None;
    let mut in_string = false;
    let mut history = false;
    let mut history_entry = false;
    let mut key = String::new();
    let mut saw_root = false;
    let mut saw_end = false;
    let mut capture: Option<(Capture, String)> = None;
    let mut collected: Vec<(Vec<String>, Found)> = Vec::new();
    let skipped = Vec::new();
    let add_text = |capture: &mut Option<(Capture, String)>, text: &str| {
        if let Some((_, buffer)) = capture.as_mut() {
            buffer.push_str(text);
        }
    };
    loop {
        let event = reader.read_event().map_err(|_| invalid("this is not a readable KeePassXC XML"))?;
        match event {
            Event::Eof => break,
            Event::Text(text) => add_text(&mut capture, &text),
            Event::GeneralRef(reference) => {
                let entity = match reference.resolve_char_ref() {
                    Ok(Some(character)) => Some(character.to_string()),
                    Ok(None) => match reference.as_ref() {
                        "amp" => Some("&".to_owned()),
                        "lt" => Some("<".to_owned()),
                        "gt" => Some(">".to_owned()),
                        "quot" => Some("\"".to_owned()),
                        "apos" => Some("'".to_owned()),
                        other => Some(format!("&{other};")),
                    },
                    Err(_) => return Err(invalid("this is not a readable KeePassXC XML")),
                };
                if let Some(text) = entity {
                    add_text(&mut capture, &text);
                }
            }
            Event::Start(start) => {
                let name = start.name();
                let name: &str = name.as_ref();
                match name {
                    "KeePassFile" => saw_root = true,
                    "RecycleBinUUID" if entry.is_none() && !history => capture = Some((Capture::RecycleUuid, String::new())),
                    "Group" if entry.is_none() && !history => groups.push(GroupFrame::default()),
                    "Name" if entry.is_none() && !history && !groups.is_empty() => {
                        capture = Some((Capture::GroupName, String::new()));
                    }
                    "UUID" if entry.is_some() && !history => capture = Some((Capture::EntryUuid, String::new())),
                    "UUID" if entry.is_none() && !history && !groups.is_empty() => {
                        capture = Some((Capture::GroupUuid, String::new()));
                    }
                    "Entry" if history => history_entry = true,
                    "Entry" if entry.is_none() => entry = Some(EntryFrame::default()),
                    "History" if entry.is_some() && !history => {
                        history = true;
                        entry.as_mut().unwrap().history = true;
                    }
                    "String" if entry.is_some() && !history => in_string = true,
                    "Key" if entry.is_some() && !history && in_string => capture = Some((Capture::Key, String::new())),
                    "Value" if entry.is_some() && !history && in_string => {
                        capture = Some((Capture::Value(protected_attribute(&start)), String::new()));
                    }
                    "Tags" if entry.is_some() && !history => capture = Some((Capture::Tags, String::new())),
                    "IconID" if entry.is_some() && !history => capture = Some((Capture::Icon, String::new())),
                    "Expires" if entry.is_some() && !history => capture = Some((Capture::Expires, String::new())),
                    "ExpiryTime" if entry.is_some() && !history => capture = Some((Capture::Expiry, String::new())),
                    "Binary" if entry.is_some() && !history => entry.as_mut().unwrap().attachments = true,
                    _ => {}
                }
            }
            Event::Empty(start) => {
                let name = start.name();
                let name: &str = name.as_ref();
                if name == "Value" && entry.is_some() && !history && in_string {
                    let protected = protected_attribute(&start);
                    if let Some(entry) = entry.as_mut() {
                        entry.strings.push((std::mem::take(&mut key), String::new(), protected));
                    }
                }
            }
            Event::End(end) => {
                let name = end.name();
                let name: &str = name.as_ref();
                let taken = capture.take();
                match name {
                    "KeePassFile" => saw_end = true,
                    "RecycleBinUUID" => {
                        if let Some((Capture::RecycleUuid, uuid)) = taken {
                            recycle_uuid = Some(uuid);
                        }
                    }
                    "Name" => {
                        if let (Some(frame), Some((Capture::GroupName, name))) = (groups.last_mut(), taken) {
                            frame.name = name;
                        }
                    }
                    "UUID" => match taken {
                        Some((Capture::EntryUuid, uuid)) => {
                            if let Some(frame) = entry.as_mut() {
                                frame.uuid = Some(uuid);
                            }
                        }
                        Some((Capture::GroupUuid, uuid)) => {
                            if let Some(frame) = groups.last_mut() {
                                frame.recycle = uuid != ZERO_UUID && recycle_uuid.as_deref() == Some(uuid.as_str());
                            }
                        }
                        _ => {}
                    },
                    "String" if entry.is_some() && !history => in_string = false,
                    "Key" => {
                        if let Some((Capture::Key, taken)) = taken {
                            key = taken;
                        }
                    }
                    "Value" => {
                        if let Some((Capture::Value(protected), value)) = taken
                            && entry.is_some()
                            && !history
                            && in_string
                            && let Some(entry) = entry.as_mut()
                        {
                            entry.strings.push((std::mem::take(&mut key), value, protected));
                        }
                    }
                    "Tags" if entry.is_some() && !history => {
                        if let Some(entry) = entry.as_mut() {
                            entry.tags = taken.is_some_and(|(_, tags)| !tags.is_empty());
                        }
                    }
                    "IconID" if entry.is_some() && !history => {
                        if let Some(entry) = entry.as_mut() {
                            entry.icon = taken.is_some_and(|(_, icon)| icon != "0");
                        }
                    }
                    "Expires" if entry.is_some() && !history => {
                        if let Some(entry) = entry.as_mut() {
                            entry.expires = taken.is_some_and(|(_, expires)| expires.eq_ignore_ascii_case("true"));
                        }
                    }
                    "ExpiryTime" if entry.is_some() && !history => {
                        if let Some(entry) = entry.as_mut() {
                            entry.expiry = taken.and_then(|(_, at)| qt_time(&at));
                        }
                    }
                    "History" => history = false,
                    "Entry" => {
                        if history_entry {
                            history_entry = false;
                        } else if let Some(frame) = entry.take() {
                            let recycle = groups.iter().any(|group| group.recycle || group.name == RECYCLE_BIN);
                            let path: Vec<String> = groups.iter().skip(1).map(|group| group.name.clone()).collect();
                            let mut found = Found::new();
                            let mut strings = frame.strings;
                            strings.sort_by(|left, right| left.0.cmp(&right.0));
                            for (name, value, protected) in strings {
                                found.attribute(&name, &value, protected);
                            }
                            found.expired = frame.expires && frame.expiry.is_some_and(|at| at <= now_millis());
                            found.tags = frame.tags;
                            found.history = frame.history;
                            found.attachments = frame.attachments;
                            found.icon = frame.icon;
                            found.uuid = frame.uuid;
                            found.recycle = recycle;
                            collected.push((path, found));
                        }
                    }
                    "Group" if entry.is_none() && !history => {
                        groups.pop();
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    if !saw_root || !saw_end {
        return Err(crate::import::corrupt("KeePassXC XML"));
    }
    finish(collected, skipped, Format::KeePassXml)
}

fn protected_attribute(start: &quick_xml::events::BytesStart) -> bool {
    start.attributes().filter_map(|attribute| attribute.ok()).any(|attribute| {
        let key: &str = attribute.key.as_ref();
        (key == "ProtectValue" || key == "ProtectInMemory") && attribute.value.as_ref().eq_ignore_ascii_case("True")
    })
}

enum Capture {
    RecycleUuid,
    EntryUuid,
    GroupName,
    GroupUuid,
    Key,
    Value(bool),
    Tags,
    Icon,
    Expires,
    Expiry,
}

#[derive(Default)]
struct GroupFrame {
    name: String,
    recycle: bool,
}

#[derive(Default)]
struct EntryFrame {
    uuid: Option<String>,
    strings: Vec<(String, String, bool)>,
    tags: bool,
    icon: bool,
    expires: bool,
    expiry: Option<i64>,
    history: bool,
    attachments: bool,
}

fn qt_time(text: &str) -> Option<i64> {
    let bytes = STANDARD.decode(text.trim().as_bytes()).ok()?;
    let ticks = i64::from_le_bytes(bytes.get(..8)?.try_into().ok()?);
    Some((ticks - FILETIME_EPOCH) / 10_000)
}

pub(super) fn csv(bytes: &[u8]) -> Result<Parsed> {
    let text = std::str::from_utf8(bytes).map_err(|_| invalid("this is not a readable KeePassXC CSV"))?;
    let rows = csv_rows(text.trim_start_matches('\u{feff}'));
    const COLUMNS: [&str; 10] = ["Group", "Title", "Username", "Password", "URL", "Notes", "TOTP", "Icon", "Last Modified", "Created"];
    let Some((header, rows)) = rows.split_first() else {
        return Err(invalid("this is not a readable KeePassXC CSV"));
    };
    if header.len() < COLUMNS.len() || header.iter().zip(COLUMNS).any(|(got, want)| got != want) {
        return Err(invalid("this is not a KeePassXC CSV export"));
    }
    let mut collected: Vec<(Vec<String>, Found)> = Vec::new();
    let skipped = Vec::new();
    for row in rows {
        let cell = |index: usize| row.get(index).map_or("", String::as_str);
        let path: Vec<String> = cell(0).split('/').map(str::to_owned).skip(1).filter(|name| !name.is_empty()).collect();
        let mut found = Found::new();
        found.title = cell(1).to_owned();
        found.username = cell(2).to_owned();
        found.password = (!cell(3).is_empty()).then(|| Zeroizing::new(cell(3).to_owned()));
        found.notes = cell(5).to_owned();
        if !cell(4).is_empty() {
            found.urls.push(cell(4).to_owned());
        }
        if !cell(6).is_empty() {
            found.otp = Some(Zeroizing::new(cell(6).to_owned()));
        }
        found.icon = !cell(7).is_empty() && cell(7) != "0";
        found.recycle = path.iter().any(|name| name == RECYCLE_BIN);
        collected.push((path, found));
    }
    finish(collected, skipped, Format::KeePassCsv)
}

pub(super) fn csv_rows(text: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '"' if quoted && characters.peek() == Some(&'"') => {
                cell.push('"');
                characters.next();
            }
            '"' => quoted = !quoted,
            ',' if !quoted => row.push(std::mem::take(&mut cell)),
            '\n' if !quoted => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            '\r' if !quoted => {}
            _ => cell.push(character),
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows
}

pub(super) fn html(bytes: &[u8]) -> Result<Parsed> {
    let text = std::str::from_utf8(bytes).map_err(|_| invalid("this is not a readable KeePassXC HTML"))?;
    let head = text.get(..512.min(text.len())).unwrap_or(text).to_ascii_lowercase();
    if !head.contains("<!doctype html") && !head.contains("<html") {
        return Err(crate::import::corrupt("KeePassXC HTML"));
    }
    let mut collected: Vec<(Vec<String>, Found)> = Vec::new();
    let mut path: Vec<String> = Vec::new();
    let mut position = 0;
    while position < text.len() {
        let heading = find(text, position, "<h2>");
        let entry = find(text, position, "<table width=\"100%\">");
        let next = match (heading, entry) {
            (Some(heading), Some(entry)) => heading.min(entry),
            (Some(heading), None) => heading,
            (None, Some(entry)) => entry,
            (None, None) => break,
        };
        if Some(next) == heading.filter(|heading| entry.is_none_or(|entry| *heading <= entry)) {
            let (titles, end) = until(text, next + 4, "</h2>");
            path = decode(&titles).split("&rarr;").map(|name| name.trim().to_owned()).filter(|name| !name.is_empty()).collect();
            path.drain(..1);
            position = end;
        } else {
            let (mut found, resume) = html_entry(text, next);
            found.recycle = path.iter().any(|name| name == RECYCLE_BIN);
            collected.push((path.clone(), found));
            position = resume;
        }
    }
    finish(collected, Vec::new(), Format::KeePassHtml)
}

fn html_entry(text: &str, start: usize) -> (Found, usize) {
    let Some(close) = find(text, start, "</table>") else {
        return (Found::new(), text.len());
    };
    let table = &text[start..close];
    let mut found = Found::new();
    if let Some(caption) = find(table, 0, "<caption>") {
        let (title, _) = until(table, caption + 9, "</caption>");
        found.title = decode(&title);
    }
    let mut position = 0;
    while let Some(row) = find(table, position, "<tr>") {
        let Some(end) = find(table, row + 4, "</tr>") else {
            break;
        };
        html_row(&mut found, &table[row + 4..end]);
        position = end + 5;
    }
    (found, close + 8)
}

fn html_row(found: &mut Found, row: &str) {
    let Some(th) = find(row, 0, "<th>") else {
        return;
    };
    let (label, after_label) = until(row, th + 4, "</th>");
    let Some(td) = find(row, after_label, "<td") else {
        return;
    };
    let open = row[td..].find('>').map_or(row.len(), |found| td + found + 1);
    let (content, _) = until(row, open, "</td>");
    let value = match content.split_once("<a href=\"") {
        Some((_, rest)) => rest.split('"').next().unwrap_or_default().to_owned(),
        None => content.replace("<br>", "\n"),
    };
    let value = decode(&value);
    match &*label {
        "User name" => found.username = value,
        "Password" => found.password = (!value.is_empty()).then(|| Zeroizing::new(value)),
        "URL" => found.urls.push(value),
        "Notes" => found.notes = value,
        "otp" => found.otp = (!value.is_empty()).then(|| Zeroizing::new(value)),
        other => found.attribute(&decode(other), &value, false),
    }
}

fn find(text: &str, from: usize, needle: &str) -> Option<usize> {
    text.get(from..)?.find(needle).map(|found| from + found)
}

fn until(text: &str, from: usize, needle: &str) -> (String, usize) {
    match find(text, from, needle) {
        Some(end) => (text[from..end].to_owned(), end),
        None => (text[from..].to_owned(), text.len()),
    }
}

fn decode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(index) = rest.find('&') {
        out.push_str(&rest[..index]);
        let after = &rest[index + 1..];
        let Some(semicolon) = after.find(';') else {
            out.push('&');
            rest = after;
            continue;
        };
        match &after[..semicolon] {
            "amp" => out.push('&'),
            "lt" => out.push('<'),
            "gt" => out.push('>'),
            "quot" => out.push('"'),
            "apos" => out.push('\''),
            "nbsp" => out.push(' '),
            other => {
                out.push('&');
                out.push_str(other);
                out.push(';');
            }
        }
        rest = &rest[index + 1 + semicolon + 1..];
    }
    out.push_str(rest);
    out
}

pub(super) fn passkey(bytes: &[u8]) -> Result<Parsed> {
    let file: serde_json::Value = serde_json::from_slice(bytes).map_err(|_| invalid("this is not a readable passkey file"))?;
    let text = |name: &str| file.get(name).and_then(serde_json::Value::as_str).unwrap_or_default().to_owned();
    let mut found = Found::new();
    found.username = text("username");
    let url = text("url");
    if !url.is_empty() {
        found.urls.push(url);
    }
    found.passkey = Some(Passkey {
        rp: text("relyingParty"),
        id: text("credentialId"),
        user: text("userHandle"),
        name: found.username.clone(),
        pem: Zeroizing::new(text("privateKey")),
    });
    finish(vec![(Vec::new(), found)], Vec::new(), Format::Passkey)
}

fn finish(collected: Vec<(Vec<String>, Found)>, mut skipped: Vec<Skipped>, format: Format) -> Result<Parsed> {
    let mut drafts = Vec::with_capacity(collected.len());
    let mut warnings = Vec::new();
    for (position, (path, mut found)) in collected.into_iter().enumerate() {
        let (mut draft, lost, more) = to_draft(&mut found, &path);
        draft.key = match found.uuid.as_deref().filter(|uuid| !uuid.is_empty()) {
            Some(uuid) => format!("uuid:{uuid}"),
            None => content_key(position, &draft),
        };
        warnings.extend(more);
        drafts.push(draft);
        skipped.extend(lost);
    }
    entry_limit(drafts.len() + skipped.len())?;
    Ok(Parsed { format, drafts, skipped, warnings, backup: None })
}

pub(super) fn content_key(position: usize, draft: &Draft) -> String {
    let values: std::collections::BTreeMap<&str, &str> = draft
        .changes
        .iter()
        .filter_map(|change| change.value.as_deref().map(|value| (change.name.as_str(), value)))
        .collect();
    let canonical = zeroize::Zeroizing::new(serde_json::to_vec(&(draft.kind, values)).unwrap_or_default());
    let hash = aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, &canonical);
    let bytes = hash.as_ref();
    let hex: String = bytes.iter().take(16).map(|byte| format!("{byte:02x}")).collect();
    format!("pos:{position}:{hex}")
}

fn to_draft(found: &mut Found, path: &[String]) -> (Draft, Vec<Skipped>, Vec<Warning>) {
    found.finish();
    let title = found.title().to_owned();
    let mut changes = vec![Change::set(field::TITLE, title.clone())];
    if !found.username.is_empty() {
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
    let mut skipped = Vec::new();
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
    if let Some(passkey) = found.passkey.as_ref() {
        match passkey_key(passkey) {
            Some(key) => {
                if !passkey.rp.is_empty() {
                    changes.push(Change::set(field::PASSKEY_RP, passkey.rp.clone()));
                }
                if !passkey.id.is_empty() {
                    changes.push(Change::set(field::PASSKEY_ID, passkey.id.clone()));
                }
                if !passkey.user.is_empty() {
                    changes.push(Change::set(field::PASSKEY_USER, passkey.user.clone()));
                }
                if !passkey.name.is_empty() {
                    changes.push(Change::set(field::PASSKEY_NAME, passkey.name.clone()));
                }
                changes.push(Change::secret(field::PASSKEY_KEY, key));
            }
            None => skipped.push(Skipped { title: title.clone(), reason: SkipReason::Passkey }),
        }
    }
    for (name, value, protected) in &found.custom {
        let target = if crate::item::is_known_field(name) && !matches!(name.as_str(), field::GROUP | field::TRASHED) {
            name.clone()
        } else {
            format!("custom.{name}")
        };
        changes.push(if *protected { Change::secret(target.as_str(), value.as_str()) } else { Change::set(target.as_str(), value.as_str()) });
    }
    if found.expired {
        warnings.push(Warning::Expired(title.clone()));
    }
    for (held, what) in [
        (found.tags, crate::import::Lost::Tags),
        (found.history, crate::import::Lost::History),
        (found.attachments, crate::import::Lost::Attachments),
        (found.icon, crate::import::Lost::Icons),
    ] {
        if held {
            warnings.push(Warning::Lost { title: title.clone(), what });
        }
    }
    let kind = if found.custom.iter().any(|(name, _, _)| name.starts_with("card.")) {
        Kind::Card
    } else if found.custom.iter().any(|(name, _, _)| name.starts_with("ssh.")) {
        Kind::Ssh
    } else if !found.username.is_empty() || found.password.is_some() || !found.urls.is_empty() || found.otp.is_some() || found.passkey.is_some() {
        Kind::Login
    } else {
        Kind::Note
    };
    let group = (!path.is_empty()).then(|| path.join(" / "));
    let expired = found.expired;
    let recycle = found.recycle;
    (Draft { key: String::new(), kind, group, changes, recycle, expired, warnings: warnings.clone() }, skipped, warnings)
}

fn passkey_key(passkey: &Passkey) -> Option<String> {
    let body: Zeroizing<String> = Zeroizing::new(passkey.pem.lines().filter(|line| !line.starts_with('-')).collect::<Vec<_>>().join(""));
    let der = STANDARD.decode(body.as_bytes()).ok()?;
    Some(URL_SAFE_NO_PAD.encode(&der))
}

fn host(url: &str) -> Option<&str> {
    let without_scheme = url.split_once("://").map_or(url, |(_, rest)| rest);
    let host = without_scheme.split(['/', '?', '#', '\\']).next()?.trim_end_matches(':');
    let host = host.rsplit_once('@').map_or(host, |(_, host)| host);
    (!host.is_empty()).then_some(host)
}

fn readable_kdbx(data: &[u8]) -> bool {
    if data.len() < 12 || data.get(..4) != Some([0x03, 0xd9, 0xa2, 0x9a].as_slice()) {
        return false;
    }
    if data.get(4..8) != Some([0x67, 0xfb, 0x4b, 0xb5].as_slice()) {
        return true;
    }
    match u16::from_le_bytes([data[10], data[11]]) {
        4 => readable_header4(data),
        3 => readable_header3(data),
        _ => true,
    }
}

fn readable_header4(data: &[u8]) -> bool {
    let mut pos = 12usize;
    loop {
        let Some(&entry) = data.get(pos) else {
            return false;
        };
        let Some(length) = little_u32(data.get(pos + 1..pos + 5)) else {
            return false;
        };
        let Some(start) = pos.checked_add(5) else {
            return false;
        };
        let Some(end) = start.checked_add(length as usize) else {
            return false;
        };
        let Some(buffer) = data.get(start..end) else {
            return false;
        };
        pos = end;
        match entry {
            0 => return true,
            1 | 2 | 4 | 7 => {}
            3 => {
                if buffer.len() < 4 {
                    return false;
                }
            }
            11 | 12 => {
                if !readable_variant_dictionary(buffer) {
                    return false;
                }
            }
            _ => return false,
        }
    }
}

fn readable_header3(data: &[u8]) -> bool {
    let mut pos = 12usize;
    loop {
        let Some(&entry) = data.get(pos) else {
            return false;
        };
        let Some(length) = little_u16(data.get(pos + 1..pos + 3)) else {
            return false;
        };
        let Some(start) = pos.checked_add(3) else {
            return false;
        };
        let Some(end) = start.checked_add(length as usize) else {
            return false;
        };
        let Some(buffer) = data.get(start..end) else {
            return false;
        };
        pos = end;
        match entry {
            0 => return true,
            1 | 2 | 4 | 5 | 7 | 8 | 9 => {}
            3 | 10 => {
                if buffer.len() < 4 {
                    return false;
                }
            }
            6 => {
                if buffer.len() < 8 {
                    return false;
                }
            }
            _ => return false,
        }
    }
}

fn readable_variant_dictionary(buffer: &[u8]) -> bool {
    let Some(version) = little_u16(buffer.get(..2)) else {
        return false;
    };
    if version & 0xff00 != 0x0100 {
        return false;
    }
    let mut pos = 2usize;
    while pos + 9 < buffer.len() {
        let Some(&kind) = buffer.get(pos) else {
            return false;
        };
        pos += 1;
        let Some(key_length) = little_u32(buffer.get(pos..pos + 4)) else {
            return false;
        };
        pos += 4;
        let Some(key_end) = pos.checked_add(key_length as usize).filter(|end| *end <= buffer.len()) else {
            return false;
        };
        pos = key_end;
        let Some(value_length) = little_u32(buffer.get(pos..pos + 4)) else {
            return false;
        };
        pos += 4;
        let Some(value_end) = pos.checked_add(value_length as usize).filter(|end| *end <= buffer.len()) else {
            return false;
        };
        let Some(value) = buffer.get(pos..value_end) else {
            return false;
        };
        let readable = match kind {
            0x04 | 0x0c => value.len() >= 4,
            0x05 | 0x0d => value.len() >= 8,
            0x08 | 0x18 | 0x42 => true,
            _ => false,
        };
        if !readable {
            return false;
        }
        pos = value_end;
    }
    buffer.get(pos) == Some(&0)
}

fn little_u16(bytes: Option<&[u8]>) -> Option<u16> {
    let bytes: [u8; 2] = bytes?.try_into().ok()?;
    Some(u16::from_le_bytes(bytes))
}

fn little_u32(bytes: Option<&[u8]>) -> Option<u32> {
    let bytes: [u8; 4] = bytes?.try_into().ok()?;
    Some(u32::from_le_bytes(bytes))
}

fn now_millis() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_millis() as i64)
}