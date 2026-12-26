mod apple;
mod bitwarden;
mod browser;
mod chrome;
mod firefox;
mod keepassxc;
mod onepassword;
mod tessera;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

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
    Chrome,
    Firefox,
    Apple,
    FirefoxDevice,
    ChromeDevice,
}

impl Source {
    pub fn name(self) -> &'static str {
        match self {
            Self::Tessera => "Tessera",
            Self::KeePassXc => "KeePassXC",
            Self::OnePassword => "1Password",
            Self::Bitwarden => "Bitwarden",
            Self::Chrome | Self::ChromeDevice => "Chrome",
            Self::Firefox | Self::FirefoxDevice => "Firefox",
            Self::Apple => "Apple Passwords",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Tessera => "tessera",
            Self::KeePassXc => "keepassxc",
            Self::OnePassword => "1password",
            Self::Bitwarden => "bitwarden",
            Self::Chrome => "chrome",
            Self::Firefox => "firefox",
            Self::Apple => "apple",
            Self::FirefoxDevice => "firefox-device",
            Self::ChromeDevice => "chrome-device",
        }
    }
}

/// How a client gets the file for a source. File sources are picked by the user;
/// found-on-device sources are located by the client and offered next to the file sources.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceOrigin {
    File,
    FoundOnDevice,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    Desktop,
    Android,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Browser {
    Chrome,
    Chromium,
    Firefox,
    LibreWolf,
    Brave,
    Vivaldi,
    Edge,
    Opera,
    SamsungInternet,
    DuckDuckGo,
    Vanadium,
}

impl Browser {
    pub const DESKTOP_ORDER: &'static [Self] = &[
        Self::Firefox,
        Self::LibreWolf,
        Self::Chrome,
        Self::Chromium,
        Self::Brave,
        Self::Vivaldi,
        Self::Edge,
        Self::Opera,
    ];

    pub const ANDROID_ORDER: &'static [Self] = &[
        Self::Chrome,
        Self::Firefox,
        Self::Brave,
        Self::SamsungInternet,
        Self::Edge,
        Self::Opera,
        Self::Vivaldi,
        Self::DuckDuckGo,
        Self::Vanadium,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Chrome => "chrome",
            Self::Chromium => "chromium",
            Self::Firefox => "firefox",
            Self::LibreWolf => "librewolf",
            Self::Brave => "brave",
            Self::Vivaldi => "vivaldi",
            Self::Edge => "edge",
            Self::Opera => "opera",
            Self::SamsungInternet => "samsung-internet",
            Self::DuckDuckGo => "duckduckgo",
            Self::Vanadium => "vanadium",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        [
            Self::Chrome,
            Self::Chromium,
            Self::Firefox,
            Self::LibreWolf,
            Self::Brave,
            Self::Vivaldi,
            Self::Edge,
            Self::Opera,
            Self::SamsungInternet,
            Self::DuckDuckGo,
            Self::Vanadium,
        ]
        .into_iter()
        .find(|browser| browser.key() == key)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Chrome => "Chrome",
            Self::Chromium => "Chromium",
            Self::Firefox => "Firefox",
            Self::LibreWolf => "LibreWolf",
            Self::Brave => "Brave",
            Self::Vivaldi => "Vivaldi",
            Self::Edge => "Edge",
            Self::Opera => "Opera",
            Self::SamsungInternet => "Samsung Internet",
            Self::DuckDuckGo => "DuckDuckGo",
            Self::Vanadium => "Vanadium",
        }
    }

    pub fn title_key(self) -> &'static str {
        match self {
            Self::Chrome => "import_source_chrome",
            Self::Chromium => "import_source_chromium",
            Self::Firefox => "import_source_firefox",
            Self::LibreWolf => "import_source_librewolf",
            Self::Brave => "import_source_brave",
            Self::Vivaldi => "import_source_vivaldi",
            Self::Edge => "import_source_edge",
            Self::Opera => "import_source_opera",
            Self::SamsungInternet => "import_source_samsung_internet",
            Self::DuckDuckGo => "import_source_duckduckgo",
            Self::Vanadium => "import_source_vanadium",
        }
    }

    pub fn help_key(self) -> &'static str {
        match self {
            Self::Chrome => "import_source_chrome_subtitle",
            Self::Chromium => "import_source_chromium_subtitle",
            Self::Firefox => "import_source_firefox_subtitle",
            Self::LibreWolf => "import_source_librewolf_subtitle",
            Self::Brave => "import_source_brave_subtitle",
            Self::Vivaldi => "import_source_vivaldi_subtitle",
            Self::Edge => "import_source_edge_subtitle",
            Self::Opera => "import_source_opera_subtitle",
            Self::SamsungInternet => "import_source_samsung_internet_subtitle",
            Self::DuckDuckGo => "import_source_duckduckgo_subtitle",
            Self::Vanadium => "import_source_vanadium_subtitle",
        }
    }

    pub fn device_key(self) -> &'static str {
        match self {
            Self::Chrome => "chrome-device",
            Self::Chromium => "chromium-device",
            Self::Firefox => "firefox-device",
            Self::LibreWolf => "librewolf-device",
            Self::Brave => "brave-device",
            Self::Vivaldi => "vivaldi-device",
            Self::Edge => "edge-device",
            Self::Opera => "opera-device",
            other => other.key(),
        }
    }

    pub fn device_title_key(self) -> &'static str {
        match self {
            Self::Chrome => "import_source_chrome_device",
            Self::Chromium => "import_source_chromium_device",
            Self::Firefox => "import_source_firefox_device",
            Self::LibreWolf => "import_source_librewolf_device",
            Self::Brave => "import_source_brave_device",
            Self::Vivaldi => "import_source_vivaldi_device",
            Self::Edge => "import_source_edge_device",
            Self::Opera => "import_source_opera_device",
            other => other.title_key(),
        }
    }

    pub fn device_help_key(self) -> &'static str {
        match self {
            Self::Firefox => "import_source_firefox_device_subtitle",
            Self::LibreWolf => "import_source_librewolf_device_subtitle",
            other => other.help_key(),
        }
    }

    pub fn format(self) -> Format {
        match self {
            Self::Firefox | Self::LibreWolf => Format::FirefoxCsv,
            _ => Format::ChromeCsv,
        }
    }

    pub fn formats(self) -> &'static [Format] {
        match self.format() {
            Format::FirefoxCsv => &[Format::FirefoxCsv],
            _ => &[Format::ChromeCsv],
        }
    }

    pub fn direct_profile(self) -> bool {
        matches!(self, Self::Firefox | Self::LibreWolf)
    }

    pub fn android_packages(self) -> &'static [&'static str] {
        match self {
            Self::Chrome => &[
                "com.android.chrome",
                "com.chrome.beta",
                "com.chrome.dev",
                "com.chrome.canary",
                "org.chromium.chrome",
                "com.google.android.apps.chrome",
            ],
            Self::Chromium => &[],
            Self::Firefox => &["org.mozilla.firefox", "org.mozilla.firefox_beta", "org.mozilla.fenix"],
            Self::LibreWolf => &[],
            Self::Brave => &["com.brave.browser", "com.brave.browser_beta", "com.brave.browser_nightly"],
            Self::Vivaldi => &["com.vivaldi.browser", "com.vivaldi.browser.snapshot", "com.vivaldi.browser.sopranos"],
            Self::Edge => &["com.microsoft.emmx", "com.microsoft.emmx.beta", "com.microsoft.emmx.canary", "com.microsoft.emmx.dev"],
            Self::Opera => &["com.opera.browser", "com.opera.browser.beta"],
            Self::SamsungInternet => &["com.sec.android.app.sbrowser", "com.sec.android.app.sbrowser.beta"],
            Self::DuckDuckGo => &["com.duckduckgo.mobile.android", "com.duckduckgo.mobile.android.debug"],
            Self::Vanadium => &["app.vanadium.browser"],
        }
    }

    fn desktop_binaries(self) -> &'static [&'static str] {
        match self {
            Self::Firefox => &["firefox"],
            Self::LibreWolf => &["librewolf"],
            Self::Chrome => &["google-chrome", "google-chrome-stable"],
            Self::Chromium => &["chromium", "chromium-browser"],
            Self::Brave => &["brave-browser", "brave"],
            Self::Vivaldi => &["vivaldi", "vivaldi-stable"],
            Self::Edge => &["microsoft-edge", "microsoft-edge-stable"],
            Self::Opera => &["opera"],
            _ => &[],
        }
    }

    #[cfg(windows)]
    fn desktop_profile_bases(self) -> &'static [&'static str] {
        match self {
            Self::Firefox => &["AppData/Roaming/Mozilla/Firefox"],
            Self::LibreWolf => &["AppData/Roaming/librewolf"],
            Self::Chrome => &["AppData/Local/Google/Chrome/User Data"],
            Self::Chromium => &["AppData/Local/Chromium/User Data"],
            Self::Brave => &["AppData/Local/BraveSoftware/Brave-Browser/User Data"],
            Self::Vivaldi => &["AppData/Local/Vivaldi/User Data"],
            Self::Edge => &["AppData/Local/Microsoft/Edge/User Data"],
            Self::Opera => &["AppData/Roaming/Opera Software/Opera Stable"],
            _ => &[],
        }
    }

    #[cfg(not(windows))]
    fn desktop_profile_bases(self) -> &'static [&'static str] {
        match self {
            Self::Firefox => &[
                ".mozilla/firefox",
                ".config/mozilla/firefox",
                "snap/firefox/common/.mozilla/firefox",
                "snap/firefox/common/.config/mozilla/firefox",
                ".var/app/org.mozilla.firefox/.mozilla/firefox",
                ".var/app/org.mozilla.firefox/config/mozilla/firefox",
            ],
            Self::LibreWolf => &[
                ".librewolf",
                ".config/librewolf/librewolf",
                "snap/librewolf/common/.librewolf",
                ".var/app/io.gitlab.librewolf-community/.librewolf",
            ],
            Self::Chrome => &[".config/google-chrome", ".var/app/com.google.Chrome/config/google-chrome"],
            Self::Chromium => &[
                ".config/chromium",
                ".config/chromium-browser",
                ".var/app/org.chromium.Chromium/config/chromium",
                "snap/chromium/common/chromium",
                "snap/chromium/common/config/chromium",
            ],
            Self::Brave => &[
                ".config/BraveSoftware/Brave-Browser",
                ".var/app/com.brave.Browser/config/BraveSoftware/Brave-Browser",
                "snap/brave/current/.config/BraveSoftware/Brave-Browser",
                "snap/brave/common/.config/BraveSoftware/Brave-Browser",
            ],
            Self::Vivaldi => &[".config/vivaldi", ".var/app/com.vivaldi.Vivaldi/config/vivaldi"],
            Self::Edge => &[".config/microsoft-edge", ".var/app/com.microsoft.Edge/config/microsoft-edge"],
            Self::Opera => &[".config/opera", ".var/app/com.opera.Opera/config/opera"],
            _ => &[],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfileChoice {
    pub name: String,
    pub path: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DetectedBrowser {
    pub browser: Browser,
    /// Preferred profile for display or direct reading, if one was found.
    pub profile: Option<String>,
    /// Profiles that hold logins, the default or most recently used one first.
    pub profiles: Vec<ProfileChoice>,
    /// Path to the browser's installed desktop icon, when the icon theme has one.
    pub icon: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceEntry {
    pub id: &'static str,
    pub logo: &'static str,
    pub title_key: &'static str,
    pub help_key: &'static str,
    pub formats: &'static [Format],
    pub origin: SourceOrigin,
    pub installed: bool,
    pub path: String,
    pub profiles: Vec<ProfileChoice>,
    pub icon: Option<String>,
}

fn base_logo(source: Source) -> &'static str {
    match source {
        Source::Tessera => "tessera",
        Source::KeePassXc => "keepassxc",
        Source::OnePassword => "1password",
        Source::Bitwarden => "bitwarden",
        Source::Apple => "apple",
        Source::Chrome | Source::ChromeDevice => "chrome",
        Source::Firefox | Source::FirefoxDevice => "firefox",
    }
}

/// Builds the source list every client renders: one row per product, installed
/// browsers first in platform order, then every other source once.
pub fn available_sources(platform: Platform, detected: &[DetectedBrowser]) -> Vec<SourceEntry> {
    let mut entries = Vec::new();
    let order = match platform {
        Platform::Desktop => Browser::DESKTOP_ORDER,
        Platform::Android => Browser::ANDROID_ORDER,
    };
    for browser in order {
        let Some(found) = detected.iter().find(|found| found.browser == *browser) else {
            continue;
        };
        if platform == Platform::Desktop {
            if browser.direct_profile() && !found.profiles.is_empty() {
                entries.push(SourceEntry {
                    id: browser.device_key(),
                    logo: browser.key(),
                    title_key: browser.title_key(),
                    help_key: browser.device_help_key(),
                    formats: browser.formats(),
                    origin: SourceOrigin::FoundOnDevice,
                    installed: true,
                    path: found.profiles[0].path.clone(),
                    profiles: found.profiles.clone(),
                    icon: found.icon.clone(),
                });
            } else if browser.direct_profile() {
                entries.push(SourceEntry {
                    id: browser.key(),
                    logo: browser.key(),
                    title_key: browser.title_key(),
                    help_key: browser.help_key(),
                    formats: browser.formats(),
                    origin: SourceOrigin::File,
                    installed: true,
                    path: found.profile.clone().unwrap_or_default(),
                    profiles: Vec::new(),
                    icon: found.icon.clone(),
                });
            } else {
                entries.push(SourceEntry {
                    id: browser.device_key(),
                    logo: browser.key(),
                    title_key: browser.title_key(),
                    help_key: browser.help_key(),
                    formats: browser.formats(),
                    origin: SourceOrigin::File,
                    installed: true,
                    path: found.profile.clone().unwrap_or_default(),
                    profiles: Vec::new(),
                    icon: found.icon.clone(),
                });
            }
        } else {
            entries.push(SourceEntry {
                id: browser.key(),
                logo: browser.key(),
                title_key: browser.title_key(),
                help_key: browser.help_key(),
                formats: browser.formats(),
                origin: SourceOrigin::File,
                installed: true,
                path: String::new(),
                profiles: Vec::new(),
                icon: None,
            });
        }
    }
    for source in [Source::Tessera, Source::Bitwarden, Source::OnePassword, Source::KeePassXc, Source::Apple] {
        let Some(info) = SOURCES.iter().find(|info| info.source == source) else {
            continue;
        };
        entries.push(SourceEntry {
            id: info.source.key(),
            logo: base_logo(info.source),
            title_key: info.title_key,
            help_key: info.help_key,
            formats: info.formats,
            origin: info.origin,
            installed: false,
            path: String::new(),
            profiles: Vec::new(),
            icon: None,
        });
    }
    for browser in order {
        if detected.iter().any(|found| found.browser == *browser) {
            continue;
        }
        entries.push(SourceEntry {
            id: browser.key(),
            logo: browser.key(),
            title_key: browser.title_key(),
            help_key: browser.help_key(),
            formats: browser.formats(),
            origin: SourceOrigin::File,
            installed: false,
            path: String::new(),
            profiles: Vec::new(),
            icon: None,
        });
    }
    entries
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
    SourceInfo {
        source: Source::Chrome,
        title_key: "import_source_chrome",
        help_key: "import_source_chrome_subtitle",
        formats: &[Format::ChromeCsv],
        origin: SourceOrigin::File,
    },
    SourceInfo {
        source: Source::Firefox,
        title_key: "import_source_firefox",
        help_key: "import_source_firefox_subtitle",
        formats: &[Format::FirefoxCsv],
        origin: SourceOrigin::File,
    },
    SourceInfo {
        source: Source::Apple,
        title_key: "import_source_apple",
        help_key: "import_source_apple_subtitle",
        formats: &[Format::AppleCsv],
        origin: SourceOrigin::File,
    },
    SourceInfo {
        source: Source::FirefoxDevice,
        title_key: "import_source_firefox_device",
        help_key: "import_source_firefox_device_subtitle",
        formats: &[Format::FirefoxCsv],
        origin: SourceOrigin::FoundOnDevice,
    },
    SourceInfo {
        source: Source::ChromeDevice,
        title_key: "import_source_chrome_device",
        help_key: "import_source_chrome_device_subtitle",
        formats: &[Format::ChromeCsv],
        origin: SourceOrigin::FoundOnDevice,
    },
];

pub fn known_sources() -> &'static [SourceInfo] {
    SOURCES
}

pub fn source_info(source: Source) -> Option<&'static SourceInfo> {
    SOURCES.iter().find(|info| info.source == source)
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
    ChromeCsv,
    FirefoxCsv,
    AppleCsv,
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
            Format::ChromeCsv => Source::Chrome,
            Format::FirefoxCsv => Source::Firefox,
            Format::AppleCsv => Source::Apple,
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
            Self::ChromeCsv => "chrome csv",
            Self::FirefoxCsv => "firefox csv",
            Self::AppleCsv => "apple passwords csv",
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
    Ssh,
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
    if let Some(format) = apple::zip_format(bytes) {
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
        if chrome::looks_like_csv(first) {
            return Some(Format::ChromeCsv);
        }
        if firefox::looks_like_csv(first) {
            return Some(Format::FirefoxCsv);
        }
        if apple::looks_like_csv(first) {
            return Some(Format::AppleCsv);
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
        Format::ChromeCsv => chrome::csv(bytes)?,
        Format::FirefoxCsv => firefox::csv(bytes)?,
        Format::AppleCsv => apple::csv(bytes)?,
    };
    if format != Format::TesseraBackup {
        unify_line_breaks(&mut parsed.drafts);
    }
    mark_oversize(&mut parsed);
    if !crate::SSH_KEYS {
        let (ssh, kept): (Vec<Draft>, Vec<Draft>) = std::mem::take(&mut parsed.drafts).into_iter().partition(|draft| draft.kind == Kind::Ssh);
        parsed.drafts = kept;
        for draft in ssh {
            let title = draft
                .changes
                .iter()
                .find(|change| change.name == field::TITLE)
                .and_then(|change| change.value.clone())
                .unwrap_or_default();
            parsed.skipped.push(Skipped { title, reason: SkipReason::Ssh });
        }
    }
    Ok(parsed)
}

fn unify_line_breaks(drafts: &mut [Draft]) {
    for change in drafts.iter_mut().flat_map(|draft| &mut draft.changes).filter(|change| change.name != field::PASSWORD) {
        if let Some(value) = change.value.as_mut().filter(|value| value.contains("\r\n")) {
            *value = value.replace("\r\n", "\n");
        }
    }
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


pub fn read_firefox_profile(directory: &Path, password: Option<&[u8]>) -> Result<Parsed> {
    firefox::profile(directory, password)
}

pub fn read_firefox_profile_bytes(logins: &[u8], database: &[u8], password: Option<&[u8]>) -> Result<Parsed> {
    let mut parsed = firefox::profile_bytes(logins, database, password)?;
    mark_oversize(&mut parsed);
    Ok(parsed)
}

pub fn local_browsers() -> Vec<DetectedBrowser> {
    let Some(home) = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from) else {
        return Vec::new();
    };
    desktop_browsers_in(&home)
}

pub fn desktop_browsers_in(home: &Path) -> Vec<DetectedBrowser> {
    let mut found = Vec::new();
    for browser in Browser::DESKTOP_ORDER {
        let profiles = if browser.direct_profile() { firefox_profile_choices(home, *browser) } else { Vec::new() };
        let preferred = if browser.direct_profile() {
            profiles.first().map(|profile| profile.path.clone()).or_else(|| firefox_any_profile(home, *browser).map(|path| path.to_string_lossy().into_owned()))
        } else {
            chrome_preferred_profile(home, *browser).map(|path| path.to_string_lossy().into_owned())
        };
        let installed = preferred.is_some() || binary_installed(home, *browser) || !profiles.is_empty();
        if !installed {
            continue;
        }
        found.push(DetectedBrowser {
            browser: *browser,
            profile: preferred,
            profiles,
            icon: desktop_icon(home, *browser),
        });
    }
    found
}

fn nix_profile_binaries(home: &Path) -> Vec<PathBuf> {
    [
        home.join(".nix-profile/bin"),
        home.join(".local/state/nix/profiles/profile/bin"),
        home.join(".local/state/nix/profiles/home-manager/home-path/bin"),
        home.join(".local/bin"),
    ]
    .into_iter()
    .collect()
}

fn binary_installed(home: &Path, browser: Browser) -> bool {
    let roots = nix_profile_binaries(home);
    browser.desktop_binaries().iter().any(|name| roots.iter().any(|root| root.join(name).is_file()))
}

fn firefox_profile_choices(home: &Path, browser: Browser) -> Vec<ProfileChoice> {
    let mut candidates: Vec<(String, String, bool, u64)> = Vec::new();
    let mut seen: std::collections::HashSet<PathBuf> = std::collections::HashSet::new();
    for base in browser.desktop_profile_bases() {
        let base = home.join(base);
        if !base.is_dir() {
            continue;
        }
        let mut listed: std::collections::HashSet<PathBuf> = std::collections::HashSet::new();
        if let Ok(ini) = std::fs::read_to_string(base.join("profiles.ini")) {
            for block in ini.split('[').skip(1) {
                let Some((name, body)) = block.split_once(']') else {
                    continue;
                };
                if !name.trim().starts_with("Profile") {
                    continue;
                }
                let mut values: HashMap<&str, &str> = HashMap::new();
                for line in body.lines() {
                    if let Some((key, value)) = line.split_once('=') {
                        values.insert(key.trim(), value.trim());
                    }
                }
                let Some(path) = values.get("Path").filter(|path| !path.is_empty()) else {
                    continue;
                };
                let relative = values.get("IsRelative").is_none_or(|value| *value != "0");
                let path = if relative { base.join(path) } else { PathBuf::from(path) };
                let key = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
                listed.insert(key.clone());
                let Some(path_text) = usable_firefox_path(&path) else {
                    continue;
                };
                if !seen.insert(key) {
                    continue;
                }
                let default = values.get("Default").is_some_and(|value| *value == "1");
                let name = values
                    .get("Name")
                    .filter(|name| !name.is_empty())
                    .map(|name| (*name).to_owned())
                    .or_else(|| path.file_name().map(|name| name.to_string_lossy().into_owned()))
                    .unwrap_or_else(|| "Profile".into());
                candidates.push((name, path_text, default, logins_modified(&path)));
            }
        }
        let mut directories: Vec<PathBuf> = std::fs::read_dir(profile_folder(&base))
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_dir())
            .collect();
        directories.sort();
        for path in directories {
            let key = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
            if listed.contains(&key) || !seen.insert(key.clone()) {
                continue;
            }
            let Some(path_text) = usable_firefox_path(&path) else {
                continue;
            };
            let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| "Profile".into());
            candidates.push((name, path_text, false, logins_modified(&path)));
        }
    }
    candidates.sort_by(|left, right| {
        right.2.cmp(&left.2).then_with(|| right.3.cmp(&left.3)).then_with(|| left.0.cmp(&right.0)).then_with(|| left.1.cmp(&right.1))
    });
    candidates
        .into_iter()
        .map(|(name, path, _, _)| ProfileChoice { name, path })
        .collect()
}

fn profile_folder(base: &Path) -> PathBuf {
    let folder = base.join("Profiles");
    if folder.is_dir() { folder } else { base.to_owned() }
}

fn usable_firefox_path(path: &Path) -> Option<String> {
    usable_firefox(path).then(|| path.to_string_lossy().into_owned())
}

fn logins_modified(path: &Path) -> u64 {
    std::fs::metadata(path.join("logins.json"))
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

fn firefox_was_used(base: &Path) -> bool {
    base.join("profiles.ini").is_file()
        || std::fs::read_dir(profile_folder(base)).into_iter().flatten().flatten().any(|entry| ["prefs.js", "logins.json", "key4.db"].iter().any(|name| entry.path().join(name).is_file()))
}

fn firefox_any_profile(home: &Path, browser: Browser) -> Option<PathBuf> {
    for base in browser.desktop_profile_bases() {
        let base = home.join(base);
        if !firefox_was_used(&base) {
            continue;
        }
        let mut profiles: Vec<(PathBuf, bool)> = Vec::new();
        if let Ok(ini) = std::fs::read_to_string(base.join("profiles.ini")) {
            for block in ini.split('[').skip(1) {
                let Some((name, body)) = block.split_once(']') else {
                    continue;
                };
                if !name.trim().starts_with("Profile") {
                    continue;
                }
                let mut values: HashMap<&str, &str> = HashMap::new();
                for line in body.lines() {
                    if let Some((key, value)) = line.split_once('=') {
                        values.insert(key.trim(), value.trim());
                    }
                }
                let Some(path) = values.get("Path").filter(|path| !path.is_empty()) else {
                    continue;
                };
                let relative = values.get("IsRelative").is_none_or(|value| *value != "0");
                let path = if relative { base.join(path) } else { PathBuf::from(path) };
                profiles.push((path, values.get("Default").is_some_and(|value| *value == "1")));
            }
        }
        if let Some((path, _)) = profiles.iter().find(|(path, default)| *default && path.is_dir()) {
            return Some(path.clone());
        }
        let mut directories: Vec<PathBuf> = std::fs::read_dir(profile_folder(&base))
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_dir())
            .collect();
        directories.sort();
        if let Some(path) = directories.iter().find(|path| path.file_name().is_some_and(|name| name.to_string_lossy().ends_with("default-release"))) {
            return Some(path.clone());
        }
        if let Some((path, _)) = profiles.into_iter().find(|(path, _)| path.is_dir()) {
            return Some(path);
        }
        if let Some(path) = directories.into_iter().next() {
            return Some(path);
        }
        return Some(base);
    }
    None
}

fn chrome_preferred_profile(home: &Path, browser: Browser) -> Option<PathBuf> {
    let mut candidates: Vec<(bool, u64, PathBuf)> = Vec::new();
    let mut seen: std::collections::HashSet<PathBuf> = std::collections::HashSet::new();
    for base in browser.desktop_profile_bases() {
        let base = home.join(base);
        if !base.is_dir() {
            continue;
        }
        let mut found_here = false;
        let default = base.join("Default");
        if default.join("Login Data").is_file() {
            let key = std::fs::canonicalize(&default).unwrap_or_else(|_| default.clone());
            if seen.insert(key) {
                candidates.push((true, file_modified(&default.join("Login Data")), default.clone()));
            }
            found_here = true;
        }
        let mut directories: Vec<PathBuf> = std::fs::read_dir(profile_folder(&base))
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_dir() && path.join("Login Data").is_file())
            .collect();
        directories.sort();
        for path in directories {
            let key = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
            if !seen.insert(key) {
                continue;
            }
            found_here = true;
            candidates.push((path == default, file_modified(&path.join("Login Data")), path));
        }
        if !found_here && (default.is_dir() || base.join("Local State").is_file()) {
            let path = if default.is_dir() { default } else { base };
            let key = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
            if seen.insert(key) {
                candidates.push((path.ends_with("Default"), 0, path));
            }
        }
    }
    candidates.sort_by(|left, right| {
        right.0.cmp(&left.0).then_with(|| right.1.cmp(&left.1)).then_with(|| left.2.cmp(&right.2))
    });
    candidates.into_iter().next().map(|(_, _, path)| path)
}

fn file_modified(path: &Path) -> u64 {
    std::fs::metadata(path)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

fn usable_firefox(path: &Path) -> bool {
    path.join("logins.json").is_file() && path.join("key4.db").is_file()
}

fn desktop_icon(home: &Path, browser: Browser) -> Option<String> {
    let dirs = application_dirs(home);
    for desktop_name in desktop_file_names(browser) {
        for dir in &dirs {
            let file = dir.join(desktop_name);
            let Ok(text) = std::fs::read_to_string(&file) else {
                continue;
            };
            let Some(icon) = text.lines().find_map(|line| line.trim().strip_prefix("Icon=")) else {
                continue;
            };
            let icon = icon.trim();
            if icon.is_empty() {
                continue;
            }
            if Path::new(icon).is_file() {
                return Some(icon.to_owned());
            }
            if let Some(found) = find_theme_icon(home, icon) {
                return Some(found);
            }
        }
    }
    None
}

fn application_dirs(home: &Path) -> Vec<PathBuf> {
    [
        home.join(".local/share/applications"),
        home.join(".local/share/flatpak/exports/share/applications"),
        home.join(".nix-profile/share/applications"),
        PathBuf::from("/run/current-system/sw/share/applications"),
        PathBuf::from("/usr/local/share/applications"),
        PathBuf::from("/usr/share/applications"),
        PathBuf::from("/var/lib/flatpak/exports/share/applications"),
        PathBuf::from("/var/lib/snapd/desktop/applications"),
    ]
    .into_iter()
    .collect()
}

fn desktop_file_names(browser: Browser) -> &'static [&'static str] {
    match browser {
        Browser::Firefox => &["firefox.desktop", "firefox-esr.desktop", "org.mozilla.firefox.desktop"],
        Browser::LibreWolf => &["librewolf.desktop", "io.gitlab.librewolf-community.desktop"],
        Browser::Chrome => &["google-chrome.desktop", "google-chrome-stable.desktop", "com.google.Chrome.desktop"],
        Browser::Chromium => &["chromium.desktop", "chromium-browser.desktop", "org.chromium.Chromium.desktop"],
        Browser::Brave => &["brave-browser.desktop", "brave.desktop", "com.brave.Browser.desktop"],
        Browser::Vivaldi => &["vivaldi-stable.desktop", "vivaldi.desktop", "com.vivaldi.Vivaldi.desktop"],
        Browser::Edge => &["microsoft-edge.desktop", "microsoft-edge-stable.desktop", "com.microsoft.Edge.desktop"],
        Browser::Opera => &["opera.desktop", "com.opera.Opera.desktop"],
        _ => &[],
    }
}

fn find_theme_icon(home: &Path, name: &str) -> Option<String> {
    if name.contains('/') || name.contains('\\') || name.contains("..") {
        return None;
    }
    let roots = [
        home.join(".local/share/icons"),
        home.join(".icons"),
        home.join(".local/share/flatpak/exports/share/icons"),
        home.join(".nix-profile/share/icons"),
        PathBuf::from("/run/current-system/sw/share/icons"),
        PathBuf::from("/usr/local/share/icons"),
        PathBuf::from("/usr/share/icons"),
        PathBuf::from("/var/lib/flatpak/exports/share/icons"),
        PathBuf::from("/var/lib/snapd/desktop/icons"),
    ];
    for extension in ["svg", "png", "xpm"] {
        let file_name = format!("{name}.{extension}");
        for root in &roots {
            let mut found = Vec::new();
            collect_icon_files(root, &file_name, 0, &mut found);
            found.sort();
            if let Some(path) = found.into_iter().next() {
                return Some(path);
            }
        }
    }
    None
}

fn collect_icon_files(directory: &Path, file_name: &str, depth: usize, found: &mut Vec<String>) {
    if depth > 4 || found.len() >= 8 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_icon_files(&path, file_name, depth + 1, found);
        } else if path.file_name().is_some_and(|name| name == file_name) {
            found.push(path.to_string_lossy().into_owned());
        }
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
