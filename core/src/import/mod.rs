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

    fn desktop_profile_bases(self) -> &'static [&'static str] {
        match self {
            Self::Firefox => &[
                ".mozilla/firefox",
                "snap/firefox/common/.mozilla/firefox",
                ".var/app/org.mozilla.firefox/.mozilla/firefox",
            ],
            Self::LibreWolf => &[
                ".librewolf",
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
pub struct DetectedBrowser {
    pub browser: Browser,
    pub profile: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceEntry {
    pub id: &'static str,
    pub title_key: &'static str,
    pub help_key: &'static str,
    pub formats: &'static [Format],
    pub origin: SourceOrigin,
    pub installed: bool,
    pub path: String,
}

/// Builds the source list every client renders. Installed browsers come first
/// in the platform's order, then the shared file sources stay available lower down.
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
        let profile = found.profile.clone().unwrap_or_default();
        if platform == Platform::Desktop {
            if browser.direct_profile() && !profile.is_empty() && usable_firefox(Path::new(&profile)) {
                entries.push(SourceEntry {
                    id: browser.device_key(),
                    title_key: browser.device_title_key(),
                    help_key: browser.device_help_key(),
                    formats: browser.formats(),
                    origin: SourceOrigin::FoundOnDevice,
                    installed: true,
                    path: profile,
                });
            } else if browser.direct_profile() {
                entries.push(SourceEntry {
                    id: browser.key(),
                    title_key: browser.title_key(),
                    help_key: browser.help_key(),
                    formats: browser.formats(),
                    origin: SourceOrigin::File,
                    installed: true,
                    path: profile,
                });
            } else {
                entries.push(SourceEntry {
                    id: browser.device_key(),
                    title_key: browser.device_title_key(),
                    help_key: browser.help_key(),
                    formats: browser.formats(),
                    origin: SourceOrigin::File,
                    installed: true,
                    path: profile,
                });
            }
        } else {
            entries.push(SourceEntry {
                id: browser.key(),
                title_key: browser.title_key(),
                help_key: browser.help_key(),
                formats: browser.formats(),
                origin: SourceOrigin::File,
                installed: true,
                path: String::new(),
            });
        }
    }
    for info in SOURCES.iter().filter(|info| matches!(info.origin, SourceOrigin::File)) {
        if entries.iter().any(|entry| entry.id == info.source.key()) {
            continue;
        }
        entries.push(SourceEntry {
            id: info.source.key(),
            title_key: info.title_key,
            help_key: info.help_key,
            formats: info.formats,
            origin: info.origin,
            installed: false,
            path: String::new(),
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
        Format::BitwardenJson => bitwarden::json(bytes),
        Format::BitwardenCsv => bitwarden::csv(bytes),
        Format::BitwardenEncryptedJson => bitwarden::encrypted_json(bytes, secret),
        Format::BitwardenRestrictedJson => bitwarden::restricted_json(),
        Format::ChromeCsv => chrome::csv(bytes),
        Format::FirefoxCsv => firefox::csv(bytes),
        Format::AppleCsv => apple::csv(bytes),
    }
}

pub fn read_firefox_profile(directory: &Path, password: Option<&[u8]>) -> Result<Parsed> {
    firefox::profile(directory, password)
}

pub fn local_browsers() -> Vec<DetectedBrowser> {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return Vec::new();
    };
    desktop_browsers_in(&home)
}

pub fn desktop_browsers_in(home: &Path) -> Vec<DetectedBrowser> {
    let mut found = Vec::new();
    for browser in Browser::DESKTOP_ORDER {
        let profile = desktop_profile(home, *browser);
        let installed = browser
            .desktop_binaries()
            .iter()
            .any(|name| nix_profile_binaries(home).iter().any(|root| root.join(name).is_file()));
        if profile.is_some() || installed {
            found.push(DetectedBrowser { browser: *browser, profile: profile.map(|path| path.to_string_lossy().into_owned()) });
        }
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

fn desktop_profile(home: &Path, browser: Browser) -> Option<PathBuf> {
    for base in browser.desktop_profile_bases() {
        let base = home.join(base);
        let found = if browser.direct_profile() { firefox_profile_at(&base) } else { chrome_profile_at(&base) };
        if found.is_some() {
            return found;
        }
    }
    None
}

fn firefox_profile_at(base: &Path) -> Option<PathBuf> {
    if !base.is_dir() {
        return None;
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
            let default = values.get("Default").is_some_and(|value| *value == "1");
            profiles.push((path, default));
        }
    }
    if let Some((path, _)) = profiles.iter().find(|(path, default)| *default && usable_firefox(path)) {
        return Some(path.clone());
    }
    if let Some((path, _)) = profiles.iter().find(|(path, _)| usable_firefox(path)) {
        return Some(path.clone());
    }
    if let Some((path, _)) = profiles.iter().find(|(path, default)| *default && path.is_dir()) {
        return Some(path.clone());
    }
    let mut directories: Vec<PathBuf> = std::fs::read_dir(base)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    directories.sort();
    if let Some(path) = directories.iter().find(|path| usable_firefox(path)) {
        return Some(path.clone());
    }
    if let Some(path) = directories.iter().find(|path| path.file_name().is_some_and(|name| name.to_string_lossy().ends_with("default-release"))) {
        return Some(path.clone());
    }
    if let Some(path) = profiles.into_iter().find(|(path, _)| path.is_dir()).map(|(path, _)| path) {
        return Some(path);
    }
    directories.into_iter().next()
}

fn usable_firefox(path: &Path) -> bool {
    path.join("logins.json").is_file() && path.join("key4.db").is_file()
}

fn chrome_profile_at(base: &Path) -> Option<PathBuf> {
    if !base.is_dir() {
        return None;
    }
    let default = base.join("Default");
    if default.join("Login Data").is_file() {
        return Some(default);
    }
    let mut directories: Vec<PathBuf> = std::fs::read_dir(base)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir() && path.join("Login Data").is_file())
        .collect();
    directories.sort();
    if let Some(path) = directories.into_iter().next() {
        return Some(path);
    }
    if default.is_dir() {
        return Some(default);
    }
    Some(base.to_path_buf())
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
