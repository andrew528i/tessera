use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use zeroize::Zeroizing;

use crate::activity::{Activity, Action};
use crate::crypto::KdfParams;
use crate::error::Result;
use crate::id::Id;
use crate::item::{Item, field};
use crate::vault::{Group, Vault};

const FILETIME_EPOCH: i64 = 116_444_736_000_000_000;
const ZERO_UUID: &str = "AAAAAAAAAAAAAAAAAAAAAA==";
const ROOT_UUID: &str = "dGVzc2VyYS1yb290LWlkAA==";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportFormat {
    KeePassXml,
    TesseraBackup,
}

impl ExportFormat {
    pub fn name(self) -> &'static str {
        match self {
            Self::KeePassXml => "keepass xml",
            Self::TesseraBackup => "tessera backup",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportLoss {
    Attachments(usize),
    History(usize),
}

impl ExportLoss {
    pub fn kind(self) -> &'static str {
        match self {
            Self::Attachments(_) => "attachments",
            Self::History(_) => "history",
        }
    }

    pub fn count(self) -> usize {
        match self {
            Self::Attachments(count) | Self::History(count) => count,
        }
    }
}

pub struct Exported {
    pub activity: Id,
    pub data: Zeroizing<Vec<u8>>,
    pub lost: Vec<ExportLoss>,
}

impl Vault {
    fn format_losses(&mut self, format: ExportFormat) -> Result<Vec<ExportLoss>> {
        self.refresh()?;
        if format == ExportFormat::TesseraBackup {
            return Ok(Vec::new());
        }
        let entries = self.entries()?;
        let attachments: usize = entries.iter().map(|item| item.live_attachments().count()).sum();
        let history: usize = entries.iter().filter(|item| !item.history.is_empty()).count();
        let mut lost = Vec::new();
        if attachments > 0 {
            lost.push(ExportLoss::Attachments(attachments));
        }
        if history > 0 {
            lost.push(ExportLoss::History(history));
        }
        Ok(lost)
    }

    pub fn export_losses(&mut self, password: &[u8], format: ExportFormat) -> Result<Vec<ExportLoss>> {
        self.header()?.unlock(password)?;
        self.format_losses(format)
    }

    pub fn export(&mut self, password: &[u8], format: ExportFormat, kdf: KdfParams, device_name: &str, now: u64) -> Result<Exported> {
        self.header()?.unlock(password)?;
        let lost = self.format_losses(format)?;
        let old = crate::activity::old_activities(self)?;
        match format {
            ExportFormat::TesseraBackup => {
                let count = self.entries()?.len();
                let data = Zeroizing::new(self.backup(password, kdf, now)?);
                let outcome = format!("{count} entries exported");
                let activity = self.write(|batch| {
                    let action = Activity::new(Action::Export, now, device_name, format.name(), &outcome, "");
                    crate::activity::save(batch, action, &old)
                })?;
                Ok(Exported { activity, data, lost })
            }
            ExportFormat::KeePassXml => {
                let entries: Vec<Item> = self.entries()?.into_iter().cloned().collect();
                let groups = self.groups()?;
                let data = Zeroizing::new(keepass_xml(&entries, &groups).into_bytes());
                let outcome = format!("{} entries exported", entries.len());
                let activity = self.write(|batch| {
                    let action = Activity::new(Action::Export, now, device_name, format.name(), &outcome, "");
                    crate::activity::save(batch, action, &old)
                })?;
                Ok(Exported { activity, data, lost })
            }
        }
    }
}

fn keepass_xml(entries: &[Item], groups: &[Group]) -> String {
    let mut xml = String::new();
    xml.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<KeePassFile>\n");
    xml.push_str("\t<Meta>\n");
    xml.push_str("\t\t<Generator>Tessera</Generator>\n");
    xml.push_str("\t\t<DatabaseName>Tessera</DatabaseName>\n");
    xml.push_str(&format!("\t\t<DatabaseNameChanged>{}</DatabaseNameChanged>\n", qt_time(0)));
    xml.push_str("\t\t<DatabaseDescription/>\n");
    xml.push_str(&format!("\t\t<DatabaseDescriptionChanged>{}</DatabaseDescriptionChanged>\n", qt_time(0)));
    xml.push_str("\t\t<DefaultUserName/>\n");
    xml.push_str(&format!("\t\t<DefaultUserNameChanged>{}</DefaultUserNameChanged>\n", qt_time(0)));
    xml.push_str("\t\t<MaintenanceHistoryDays>365</MaintenanceHistoryDays>\n");
    xml.push_str("\t\t<Color/>\n");
    xml.push_str(&format!("\t\t<MasterKeyChanged>{}</MasterKeyChanged>\n", qt_time(0)));
    xml.push_str("\t\t<MasterKeyChangeRec>-1</MasterKeyChangeRec>\n");
    xml.push_str("\t\t<MasterKeyChangeForce>-1</MasterKeyChangeForce>\n");
    xml.push_str("\t\t<MemoryProtection>\n");
    xml.push_str("\t\t\t<ProtectTitle>False</ProtectTitle>\n");
    xml.push_str("\t\t\t<ProtectUserName>False</ProtectUserName>\n");
    xml.push_str("\t\t\t<ProtectPassword>True</ProtectPassword>\n");
    xml.push_str("\t\t\t<ProtectURL>False</ProtectURL>\n");
    xml.push_str("\t\t\t<ProtectNotes>False</ProtectNotes>\n");
    xml.push_str("\t\t</MemoryProtection>\n");
    xml.push_str("\t\t<CustomIcons/>\n");
    xml.push_str("\t\t<RecycleBinEnabled>False</RecycleBinEnabled>\n");
    xml.push_str(&format!("\t\t<RecycleBinUUID>{ZERO_UUID}</RecycleBinUUID>\n"));
    xml.push_str(&format!("\t\t<RecycleBinChanged>{}</RecycleBinChanged>\n", qt_time(0)));
    xml.push_str(&format!("\t\t<EntryTemplatesGroup>{ZERO_UUID}</EntryTemplatesGroup>\n"));
    xml.push_str(&format!("\t\t<EntryTemplatesGroupChanged>{}</EntryTemplatesGroupChanged>\n", qt_time(0)));
    xml.push_str(&format!("\t\t<LastSelectedGroup>{ZERO_UUID}</LastSelectedGroup>\n"));
    xml.push_str(&format!("\t\t<LastTopVisibleGroup>{ZERO_UUID}</LastTopVisibleGroup>\n"));
    xml.push_str("\t\t<HistoryMaxItems>10</HistoryMaxItems>\n");
    xml.push_str("\t\t<HistoryMaxSize>6291456</HistoryMaxSize>\n");
    xml.push_str(&format!("\t\t<SettingsChanged>{}</SettingsChanged>\n", qt_time(0)));
    xml.push_str("\t</Meta>\n");
    xml.push_str("\t<Root>\n");
    xml.push_str("\t\t<Group>\n");
    xml.push_str(&format!("\t\t\t<UUID>{ROOT_UUID}</UUID>\n"));
    xml.push_str("\t\t\t<Name>Tessera</Name>\n");
    xml.push_str("\t\t\t<Notes/>\n");
    xml.push_str("\t\t\t<IconID>48</IconID>\n");
    xml_group_meta(&mut xml, 3, 0);
    for entry in entries.iter().filter(|entry| group_of(entry, groups).is_none()) {
        write_entry(&mut xml, 3, entry);
    }
    for group in groups {
        xml.push_str("\t\t\t<Group>\n");
        xml.push_str(&format!("\t\t\t\t<UUID>{}</UUID>\n", uuid(&group.id)));
        xml.push_str(&format!("\t\t\t\t<Name>{}</Name>\n", escape(&group.name)));
        xml.push_str("\t\t\t\t<Notes/>\n");
        xml.push_str("\t\t\t\t<IconID>48</IconID>\n");
        xml_group_meta(&mut xml, 4, 0);
        for entry in entries.iter().filter(|entry| entry.group() == Some(group.id)) {
            write_entry(&mut xml, 4, entry);
        }
        xml.push_str("\t\t\t</Group>\n");
    }
    xml.push_str("\t\t</Group>\n");
    xml.push_str("\t\t<DeletedObjects/>\n");
    xml.push_str("\t</Root>\n");
    xml.push_str("</KeePassFile>\n");
    xml
}

fn group_of(entry: &Item, groups: &[Group]) -> Option<Id> {
    entry.group().filter(|id| groups.iter().any(|group| group.id == *id))
}

fn xml_group_meta(xml: &mut String, depth: usize, millis: u64) {
    let pad = "\t".repeat(depth);
    let time = qt_time(millis);
    xml.push_str(&format!("{pad}<Times>\n"));
    xml.push_str(&format!("{pad}\t<LastModificationTime>{time}</LastModificationTime>\n"));
    xml.push_str(&format!("{pad}\t<CreationTime>{time}</CreationTime>\n"));
    xml.push_str(&format!("{pad}\t<LastAccessTime>{time}</LastAccessTime>\n"));
    xml.push_str(&format!("{pad}\t<ExpiryTime>{time}</ExpiryTime>\n"));
    xml.push_str(&format!("{pad}\t<Expires>False</Expires>\n"));
    xml.push_str(&format!("{pad}\t<UsageCount>0</UsageCount>\n"));
    xml.push_str(&format!("{pad}\t<LocationChanged>{time}</LocationChanged>\n"));
    xml.push_str(&format!("{pad}</Times>\n"));
    xml.push_str(&format!("{pad}<IsExpanded>True</IsExpanded>\n"));
    xml.push_str(&format!("{pad}<DefaultAutoTypeSequence/>\n"));
    xml.push_str(&format!("{pad}<EnableAutoType>null</EnableAutoType>\n"));
    xml.push_str(&format!("{pad}<EnableSearching>null</EnableSearching>\n"));
    xml.push_str(&format!("{pad}<LastTopVisibleEntry>{ZERO_UUID}</LastTopVisibleEntry>\n"));
}

fn write_entry(xml: &mut String, depth: usize, item: &Item) {
    let pad = "\t".repeat(depth);
    let time = item.created.millis;
    xml.push_str(&format!("{pad}<Entry>\n"));
    xml.push_str(&format!("{pad}\t<UUID>{}</UUID>\n", uuid(&item.id)));
    xml.push_str(&format!("{pad}\t<IconID>0</IconID>\n"));
    xml.push_str(&format!("{pad}\t<ForegroundColor/>\n"));
    xml.push_str(&format!("{pad}\t<BackgroundColor/>\n"));
    xml.push_str(&format!("{pad}\t<OverrideURL/>\n"));
    xml.push_str(&format!("{pad}\t<Tags/>\n"));
    xml.push_str(&format!("{pad}\t<Times>\n"));
    xml.push_str(&format!("{pad}\t\t<LastModificationTime>{}</LastModificationTime>\n", qt_time(time)));
    xml.push_str(&format!("{pad}\t\t<CreationTime>{}</CreationTime>\n", qt_time(time)));
    xml.push_str(&format!("{pad}\t\t<LastAccessTime>{}</LastAccessTime>\n", qt_time(time)));
    xml.push_str(&format!("{pad}\t\t<ExpiryTime>{}</ExpiryTime>\n", qt_time(time)));
    xml.push_str(&format!("{pad}\t\t<Expires>False</Expires>\n"));
    xml.push_str(&format!("{pad}\t\t<UsageCount>0</UsageCount>\n"));
    xml.push_str(&format!("{pad}\t\t<LocationChanged>{}</LocationChanged>\n", qt_time(time)));
    xml.push_str(&format!("{pad}\t</Times>\n"));
    for (key, value, protected) in attributes(item) {
        write_string(xml, depth + 1, &key, &value, protected);
    }
    xml.push_str(&format!("{pad}\t<AutoType>\n"));
    xml.push_str(&format!("{pad}\t\t<Enabled>True</Enabled>\n"));
    xml.push_str(&format!("{pad}\t\t<DataTransferObfuscation>0</DataTransferObfuscation>\n"));
    xml.push_str(&format!("{pad}\t\t<DefaultSequence/>\n"));
    xml.push_str(&format!("{pad}\t</AutoType>\n"));
    xml.push_str(&format!("{pad}\t<History/>\n"));
    xml.push_str(&format!("{pad}</Entry>\n"));
}

fn write_string(xml: &mut String, depth: usize, key: &str, value: &str, protected: bool) {
    let pad = "\t".repeat(depth);
    xml.push_str(&format!("{pad}<String>\n"));
    xml.push_str(&format!("{pad}\t<Key>{}</Key>\n", escape(key)));
    let attribute = if protected { " ProtectInMemory=\"True\"" } else { "" };
    xml.push_str(&format!("{pad}\t<Value{attribute}>{}</Value>\n", escape(value)));
    xml.push_str(&format!("{pad}</String>\n"));
}

fn attributes(item: &Item) -> Vec<(String, String, bool)> {
    let mut out = Vec::new();
    let content = item.content();
    let simple = |name: &str| content.get(name).map(|value| (value.value.clone(), value.protected));
    if let Some((title, _)) = simple(field::TITLE) {
        out.push(("Title".to_owned(), title, false));
    }
    if let Some((username, _)) = simple(field::USERNAME) {
        out.push(("UserName".to_owned(), username, false));
    }
    if let Some((password, _)) = simple(field::PASSWORD) {
        out.push(("Password".to_owned(), password, true));
    }
    if let Some((urls, _)) = simple(field::URLS) {
        let lines: Vec<&str> = urls.lines().map(str::trim).filter(|line| !line.is_empty()).collect();
        if let Some((first, rest)) = lines.split_first() {
            out.push(("URL".to_owned(), (*first).to_owned(), false));
            for (index, url) in rest.iter().enumerate() {
                let key = if index == 0 { "KP2A_URL".to_owned() } else { format!("KP2A_URL_{index}") };
                out.push((key, (*url).to_owned(), false));
            }
        }
    }
    if let Some((notes, _)) = simple(field::NOTES) {
        out.push(("Notes".to_owned(), notes, false));
    }
    if let Some((totp, _)) = simple(field::TOTP) {
        out.push(("otp".to_owned(), totp, true));
    }
    if let Some((rp, _)) = simple(field::PASSKEY_RP) {
        out.push(("KPEX_PASSKEY_RELYING_PARTY".to_owned(), rp, false));
    }
    if let Some((id, _)) = simple(field::PASSKEY_ID) {
        out.push(("KPEX_PASSKEY_CREDENTIAL_ID".to_owned(), id, false));
    }
    if let Some((user, _)) = simple(field::PASSKEY_USER) {
        out.push(("KPEX_PASSKEY_USER_HANDLE".to_owned(), user, false));
    }
    if let Some((name, _)) = simple(field::PASSKEY_NAME) {
        out.push(("KPEX_PASSKEY_USERNAME".to_owned(), name, false));
    }
    if let Some((key, _)) = simple(field::PASSKEY_KEY)
        && let Some(pem) = pem_from_key(&key)
    {
        out.push(("KPEX_PASSKEY_PRIVATE_KEY_PEM".to_owned(), pem, true));
    }
    for (name, value) in content {
        if matches!(
            name.as_str(),
            field::TITLE
                | field::USERNAME
                | field::PASSWORD
                | field::URLS
                | field::NOTES
                | field::TOTP
                | field::PASSKEY_RP
                | field::PASSKEY_ID
                | field::PASSKEY_USER
                | field::PASSKEY_NAME
                | field::PASSKEY_KEY
        ) {
            continue;
        }
        let protected = value.protected || crate::item::is_secret_field(&name);
        out.push((name, value.value.clone(), protected));
    }
    out
}

fn pem_from_key(key: &str) -> Option<String> {
    let der = Zeroizing::new(URL_SAFE_NO_PAD.decode(key.trim_end_matches('=')).ok()?);
    let encoded = Zeroizing::new(STANDARD.encode(&*der));
    let mut pem = Zeroizing::new(String::from("-----BEGIN PRIVATE KEY-----\n"));
    for chunk in encoded.as_bytes().chunks(64) {
        pem.push_str(std::str::from_utf8(chunk).ok()?);
        pem.push('\n');
    }
    pem.push_str("-----END PRIVATE KEY-----");
    Some((*pem).clone())
}

fn uuid(id: &Id) -> String {
    STANDARD.encode(id.as_bytes())
}

fn qt_time(millis: u64) -> String {
    let ticks = FILETIME_EPOCH.saturating_add(i64::try_from(millis).unwrap_or(i64::MAX / 10_000).saturating_mul(10_000));
    STANDARD.encode(ticks.to_le_bytes())
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}
