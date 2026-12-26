use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub use crate::platform::{DEFAULT_SHORTCUT, config_dir};

pub const OLD_DEFAULT_SHORTCUT: &str = "Super+P";
pub const CONSENTS: [&str; 5] = ["unasked", "requested", "asked", "granted", "declined"];
pub const DEFAULT_LOCK_AFTER: u32 = 24 * 60;
pub const DEFAULT_CLIPBOARD: u32 = 15;
pub const DEFAULT_GENERATOR_STYLE: &str = "strong";
pub const DEFAULT_GENERATOR_LENGTH: u32 = 20;
pub const LOCK_CHOICES: [u32; 5] = [15, 60, 240, 1440, 0];
pub const CLIPBOARD_CHOICES: [u32; 4] = [15, 30, 60, 120];
pub const LANGUAGES: [&str; 10] = ["system", "en", "de", "es", "fr", "it", "ja", "pl", "pt_BR", "ru"];
pub const THEMES: [&str; 3] = ["system", "light", "dark"];
pub const STEPS: [&str; 5] = ["phone", "browser", "import", "shortcut", "autostart"];
const SETTINGS_FILE: &str = "settings.ini";
const MANAGED_FILE: &str = "managed.ini";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub shortcut: String,
    pub shortcut_managed: bool,
    pub shortcut_chosen: bool,
    pub shortcut_consent: String,
    pub autostart: bool,
    pub autostart_managed: bool,
    pub tray_icon: bool,
    pub sidebar_narrow: bool,
    pub language: String,
    pub setup_done: bool,
    pub closed_steps: Vec<String>,
    pub background_notified: bool,
    pub lock_after: u32,
    pub lock_on_screen_lock: bool,
    pub clipboard_seconds: u32,
    pub generator_style: String,
    pub generator_length: u32,
    pub website_icons: bool,
    pub theme: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            shortcut: crate::platform::default_shortcut().to_owned(),
            shortcut_managed: false,
            shortcut_chosen: false,
            shortcut_consent: "unasked".to_owned(),
            autostart: false,
            autostart_managed: false,
            tray_icon: true,
            sidebar_narrow: false,
            language: "system".to_owned(),
            setup_done: false,
            closed_steps: Vec::new(),
            background_notified: false,
            lock_after: DEFAULT_LOCK_AFTER,
            lock_on_screen_lock: true,
            clipboard_seconds: DEFAULT_CLIPBOARD,
            generator_style: DEFAULT_GENERATOR_STYLE.to_owned(),
            generator_length: DEFAULT_GENERATOR_LENGTH,
            website_icons: true,
            theme: "system".to_owned(),
        }
    }
}

pub fn settings_path(directory: &Path) -> PathBuf {
    directory.join(SETTINGS_FILE)
}

pub fn managed_path(directory: &Path) -> PathBuf {
    directory.join(MANAGED_FILE)
}

#[derive(Default, Debug)]
struct Ini {
    sections: BTreeMap<String, BTreeMap<String, String>>,
}

impl Ini {
    fn parse(text: &str) -> Self {
        let mut ini = Self::default();
        let mut section = String::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            if let Some(name) = line.strip_prefix('[').and_then(|line| line.strip_suffix(']')) {
                section = name.trim().to_owned();
                ini.sections.entry(section.clone()).or_default();
                continue;
            }
            if let Some((key, value)) = line.split_once('=')
                && !section.is_empty()
            {
                ini.sections.entry(section.clone()).or_default().insert(key.trim().to_owned(), value.trim().to_owned());
            }
        }
        ini
    }

    fn get(&self, section: &str, key: &str) -> Option<&str> {
        self.sections.get(section).and_then(|section| section.get(key)).map(String::as_str)
    }

    fn flag(&self, section: &str, key: &str) -> Option<bool> {
        match self.get(section, key)?.to_ascii_lowercase().as_str() {
            "true" | "1" | "yes" | "on" => Some(true),
            "false" | "0" | "no" | "off" => Some(false),
            _ => None,
        }
    }

    fn number(&self, section: &str, key: &str) -> Option<u32> {
        self.get(section, key)?.parse().ok()
    }

    fn render(&self) -> String {
        let mut text = String::new();
        for (name, entries) in &self.sections {
            text.push('[');
            text.push_str(name);
            text.push_str("]\n");
            for (key, value) in entries {
                text.push_str(key);
                text.push('=');
                text.push_str(value);
                text.push('\n');
            }
        }
        text
    }
}

fn read(path: &Path) -> Ini {
    fs::read_to_string(path).map(|text| Ini::parse(&text)).unwrap_or_default()
}

fn choice(value: Option<u32>, choices: &[u32], fallback: u32) -> u32 {
    match value {
        Some(value) if choices.contains(&value) => value,
        _ => fallback,
    }
}

fn kept(shortcut: String, chosen: bool, default: &str) -> String {
    if !chosen && shortcut == DEFAULT_SHORTCUT { default.to_owned() } else { shortcut }
}

pub fn load(directory: &Path) -> Settings {
    let stored = read(&settings_path(directory));
    let managed = read(&managed_path(directory));
    let defaults = Settings::default();
    let managed_shortcut = managed.get("general", "shortcut").map(str::trim).filter(|value| !value.is_empty());
    let shortcut_managed = managed_shortcut.is_some();
    let older_release = stored.get("general", "shortcut-consent").is_none();
    let spelled = |value: &str| crate::platform::shortcut::normalize(value).unwrap_or_else(|| value.to_owned());
    let shortcut_chosen = stored.flag("general", "shortcut-chosen").unwrap_or(false);
    let shortcut = match (managed_shortcut, stored.get("general", "shortcut").map(str::trim)) {
        (Some(managed), _) => spelled(managed),
        (None, Some(OLD_DEFAULT_SHORTCUT)) if older_release => defaults.shortcut.clone(),
        (None, Some(value)) => kept(spelled(value), shortcut_chosen, &defaults.shortcut),
        (None, None) => defaults.shortcut.clone(),
    };
    let shortcut_consent = stored
        .get("general", "shortcut-consent")
        .filter(|value| CONSENTS.contains(value))
        .unwrap_or("unasked");
    let autostart_managed = managed.flag("general", "autostart").is_some();
    let language = stored.get("general", "language").filter(|value| LANGUAGES.contains(value)).unwrap_or("system");
    let style = stored.get("generator", "style").filter(|value| !value.is_empty()).unwrap_or(DEFAULT_GENERATOR_STYLE);
    let theme = stored.get("general", "theme").filter(|value| THEMES.contains(value)).unwrap_or("system");
    Settings {
        shortcut,
        shortcut_managed,
        shortcut_chosen,
        shortcut_consent: shortcut_consent.to_owned(),
        autostart: managed.flag("general", "autostart").or_else(|| stored.flag("general", "autostart")).unwrap_or(defaults.autostart),
        autostart_managed,
        tray_icon: stored.flag("general", "tray-icon").unwrap_or(defaults.tray_icon),
        sidebar_narrow: stored.flag("general", "sidebar-narrow").unwrap_or(defaults.sidebar_narrow),
        language: language.to_owned(),
        setup_done: stored.flag("general", "setup-done").unwrap_or(defaults.setup_done),
        closed_steps: stored.get("general", "closed-steps").unwrap_or_default().split(',').filter(|step| STEPS.contains(step)).map(str::to_owned).collect(),
        background_notified: stored.flag("general", "background-noticed").unwrap_or(defaults.background_notified),
        lock_after: choice(stored.number("security", "lock-after"), &LOCK_CHOICES, defaults.lock_after),
        lock_on_screen_lock: stored.flag("security", "lock-on-screen-lock").unwrap_or(defaults.lock_on_screen_lock),
        clipboard_seconds: choice(stored.number("security", "clipboard-seconds"), &CLIPBOARD_CHOICES, defaults.clipboard_seconds),
        generator_style: style.to_owned(),
        generator_length: stored.number("generator", "length").unwrap_or(defaults.generator_length),
        website_icons: stored.flag("passwords", "website-icons").unwrap_or(defaults.website_icons),
        theme: theme.to_owned(),
    }
}

pub fn save(directory: &Path, settings: &Settings) -> std::io::Result<()> {
    let mut ini = Ini::default();
    let mut general = BTreeMap::new();
    if !settings.shortcut_managed {
        general.insert("shortcut".to_owned(), settings.shortcut.clone());
    }
    general.insert("shortcut-chosen".to_owned(), settings.shortcut_chosen.to_string());
    general.insert("shortcut-consent".to_owned(), settings.shortcut_consent.clone());
    if !settings.autostart_managed {
        general.insert("autostart".to_owned(), settings.autostart.to_string());
    }
    general.insert("tray-icon".to_owned(), settings.tray_icon.to_string());
    general.insert("sidebar-narrow".to_owned(), settings.sidebar_narrow.to_string());
    general.insert("language".to_owned(), settings.language.clone());
    general.insert("setup-done".to_owned(), settings.setup_done.to_string());
    general.insert("closed-steps".to_owned(), settings.closed_steps.join(","));
    general.insert("background-noticed".to_owned(), settings.background_notified.to_string());
    general.insert("theme".to_owned(), settings.theme.clone());
    ini.sections.insert("general".to_owned(), general);
    let mut security = BTreeMap::new();
    security.insert("lock-after".to_owned(), settings.lock_after.to_string());
    security.insert("lock-on-screen-lock".to_owned(), settings.lock_on_screen_lock.to_string());
    security.insert("clipboard-seconds".to_owned(), settings.clipboard_seconds.to_string());
    ini.sections.insert("security".to_owned(), security);
    let mut passwords = BTreeMap::new();
    passwords.insert("website-icons".to_owned(), settings.website_icons.to_string());
    ini.sections.insert("passwords".to_owned(), passwords);
    let mut generator = BTreeMap::new();
    generator.insert("style".to_owned(), settings.generator_style.clone());
    generator.insert("length".to_owned(), settings.generator_length.to_string());
    ini.sections.insert("generator".to_owned(), generator);
    fs::create_dir_all(directory)?;
    let target = settings_path(directory);
    let target = fs::canonicalize(&target).unwrap_or(target);
    let mut fresh = target.clone().into_os_string();
    fresh.push(".new");
    let written = fs::write(&fresh, ini.render()).and_then(|()| fs::rename(&fresh, &target));
    if written.is_err() {
        let _ = fs::remove_file(&fresh);
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_install_gets_sensible_defaults() {
        let directory = tempfile::tempdir().unwrap();
        let settings = load(directory.path());
        assert_eq!(settings, Settings::default());
        assert_eq!(settings.shortcut, DEFAULT_SHORTCUT);
        assert_eq!(settings.shortcut_consent, "unasked");
        assert_eq!(settings.lock_after, 1440);
        assert_eq!(settings.clipboard_seconds, 15);
        assert!(settings.tray_icon && settings.lock_on_screen_lock && settings.website_icons);
        assert_eq!(settings.language, "system");
    }

    #[test]
    fn a_save_that_fails_leaves_the_settings_as_they_were() {
        let directory = tempfile::tempdir().unwrap();
        let kept = Settings { theme: "dark".to_owned(), setup_done: true, ..Settings::default() };
        save(directory.path(), &kept).unwrap();
        fs::create_dir(directory.path().join("settings.ini.new")).unwrap();
        assert!(save(directory.path(), &Settings::default()).is_err(), "there is no room for the new settings");
        assert_eq!(load(directory.path()), kept);
    }

    #[test]
    fn the_old_generator_keys_are_read_and_written_back() {
        let directory = tempfile::tempdir().unwrap();
        fs::write(settings_path(directory.path()), "[generator]\nstyle=words\nlength=5\n").unwrap();
        let settings = load(directory.path());
        assert_eq!((settings.generator_style.as_str(), settings.generator_length), ("words", 5));
        assert_eq!(settings.shortcut, DEFAULT_SHORTCUT, "the old file has no shortcut, the new default fills it");
        save(directory.path(), &settings).unwrap();
        let text = fs::read_to_string(settings_path(directory.path())).unwrap();
        let generator = Ini::parse(&text);
        assert_eq!(generator.get("generator", "style"), Some("words"));
        assert_eq!(generator.get("generator", "length"), Some("5"));
        assert_eq!(load(directory.path()), settings);
    }

    #[test]
    fn settings_round_trip_through_the_file() {
        let directory = tempfile::tempdir().unwrap();
        let settings = Settings {
            shortcut: "Super+Shift+P".into(),
            shortcut_consent: "granted".into(),
            tray_icon: false,
            sidebar_narrow: true,
            language: "ru".into(),
            setup_done: true,
            closed_steps: vec!["phone".into(), "browser".into()],
            lock_after: 60,
            lock_on_screen_lock: false,
            clipboard_seconds: 120,
            generator_style: "pin".into(),
            generator_length: 8,
            website_icons: false,
            theme: "dark".into(),
            ..Settings::default()
        };
        save(directory.path(), &settings).unwrap();
        assert_eq!(load(directory.path()), settings);
    }

    #[test]
    fn unknown_values_fall_back_to_the_defaults() {
        let directory = tempfile::tempdir().unwrap();
        fs::write(
            settings_path(directory.path()),
            "[general]\nclosed-steps=phone,dance\nlanguage=klingon\ntray-icon=maybe\ntheme=neon\n[security]\nlock-after=7\nclipboard-seconds=999\n",
        )
        .unwrap();
        let settings = load(directory.path());
        assert_eq!(settings.language, "system");
        assert_eq!(settings.closed_steps, ["phone"]);
        assert!(settings.tray_icon);
        assert_eq!(settings.lock_after, DEFAULT_LOCK_AFTER);
        assert_eq!(settings.clipboard_seconds, DEFAULT_CLIPBOARD);
        assert_eq!(settings.theme, "system");
        let directory = tempfile::tempdir().unwrap();
        fs::write(settings_path(directory.path()), "[security]\nlock-after=0\n").unwrap();
        assert_eq!(load(directory.path()).lock_after, 0, "never is a real choice");
    }

    #[test]
    fn the_system_configuration_wins_and_is_marked_managed() {
        let directory = tempfile::tempdir().unwrap();
        let mut settings = load(directory.path());
        settings.shortcut = "Ctrl+Alt+L".into();
        settings.autostart = false;
        save(directory.path(), &settings).unwrap();
        fs::write(managed_path(directory.path()), "[general]\nshortcut=Super+P\nautostart=true\n").unwrap();
        let loaded = load(directory.path());
        assert_eq!(loaded.shortcut, "Super+P", "a managed shortcut is kept as written");
        assert!(loaded.shortcut_managed);
        assert!(loaded.autostart && loaded.autostart_managed);
        save(directory.path(), &loaded).unwrap();
        let stored = read(&settings_path(directory.path()));
        assert!(stored.get("general", "shortcut").is_none() && stored.get("general", "autostart").is_none());
        assert!(managed_path(directory.path()).exists());
        fs::write(managed_path(directory.path()), "[general]\nshortcut=\n").unwrap();
        let unmanaged = load(directory.path());
        assert!(!unmanaged.shortcut_managed);
        assert_eq!(unmanaged.shortcut, DEFAULT_SHORTCUT);
    }

    #[test]
    fn a_default_nobody_chose_follows_the_desktop() {
        assert_eq!(kept(DEFAULT_SHORTCUT.into(), false, "Ctrl+Alt+P"), "Ctrl+Alt+P");
        assert_eq!(kept(DEFAULT_SHORTCUT.into(), true, "Ctrl+Alt+P"), DEFAULT_SHORTCUT, "a choice stays, also when it is the usual default");
        assert_eq!(kept("Ctrl+Alt+K".into(), false, "Ctrl+Alt+P"), "Ctrl+Alt+K");
        let directory = tempfile::tempdir().unwrap();
        save(directory.path(), &Settings { shortcut_chosen: true, ..Settings::default() }).unwrap();
        assert!(load(directory.path()).shortcut_chosen);
    }

    #[test]
    fn only_the_untouched_old_default_moves_and_old_spellings_are_renamed() {
        let loaded = |text: &str| {
            let directory = tempfile::tempdir().unwrap();
            fs::write(settings_path(directory.path()), text).unwrap();
            load(directory.path())
        };
        assert_eq!(loaded("[general]\nshortcut=Super+P\n").shortcut, DEFAULT_SHORTCUT, "the old default of an older release moves off the desktop's key");
        assert_eq!(loaded("[general]\nshortcut=Meta+P\n").shortcut, "Super+P", "the older release saved every chosen shortcut as Meta+…");
        assert_eq!(loaded("[general]\nshortcut=Meta+Shift+K\n").shortcut, "Super+Shift+K");
        assert_eq!(loaded("[general]\nshortcut=Ctrl+Alt+P\n").shortcut, "Ctrl+Alt+P");
        assert_eq!(loaded("[general]\nshortcut=\n").shortcut, "", "no shortcut stays no shortcut");
        let chosen = loaded("[general]\nshortcut=Super+P\nshortcut-consent=granted\n");
        assert_eq!(chosen.shortcut, "Super+P", "Super+P chosen in this release is never replaced");
        let directory = tempfile::tempdir().unwrap();
        save(directory.path(), &chosen).unwrap();
        assert_eq!(load(directory.path()).shortcut, "Super+P", "and survives every later start");
    }

    #[test]
    fn unknown_consent_is_asked_again() {
        let directory = tempfile::tempdir().unwrap();
        fs::write(settings_path(directory.path()), "[general]\nshortcut-consent=yes\n").unwrap();
        assert_eq!(load(directory.path()).shortcut_consent, "unasked");
    }
}
