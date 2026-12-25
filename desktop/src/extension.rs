use std::fs;
use std::path::Path;

use serde::Serialize;

const FIREFOX_ID: &str = "tessera@panzer.dev";
const CHROMIUM_ID: &str = "fmjicmdijbdlkanalofapibkigndflbh";
const FIREFOX_FOLDERS: [(&str, &str); 3] = [("Firefox", ".mozilla/firefox"), ("Firefox", ".config/mozilla/firefox"), ("LibreWolf", ".librewolf")];
const CHROMIUM_FOLDERS: [(&str, &str); 3] = [("Brave", ".config/BraveSoftware/Brave-Browser"), ("Chromium", ".config/chromium"), ("Chrome", ".config/google-chrome")];

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum Extension {
    Installed { browsers: Vec<&'static str> },
    Missing,
    Unknown,
}

pub fn look(home: &Path) -> Extension {
    let mut browsers = Vec::new();
    let mut certain = true;
    let mut profiles = 0;
    for (name, folder) in FIREFOX_FOLDERS {
        for profile in subfolders(&home.join(folder)).filter(|profile| profile.join("extensions.json").exists()) {
            profiles += 1;
            match listed_in_firefox(&profile) {
                Some(true) => browsers.push(name),
                Some(false) => {}
                None => certain = false,
            }
        }
    }
    for (name, folder) in CHROMIUM_FOLDERS {
        let base = home.join(folder);
        certain &= !base.exists();
        if subfolders(&base).any(|profile| ["Extensions", "Local Extension Settings"].iter().any(|kept| profile.join(kept).join(CHROMIUM_ID).exists())) {
            browsers.push(name);
        }
    }
    browsers.dedup();
    if !browsers.is_empty() {
        Extension::Installed { browsers }
    } else if certain && profiles > 0 {
        Extension::Missing
    } else {
        Extension::Unknown
    }
}

fn subfolders(base: &Path) -> impl Iterator<Item = std::path::PathBuf> {
    fs::read_dir(base).into_iter().flatten().flatten().map(|entry| entry.path()).filter(|path| path.is_dir())
}

fn listed_in_firefox(profile: &Path) -> Option<bool> {
    let list: serde_json::Value = serde_json::from_slice(&fs::read(profile.join("extensions.json")).ok()?).ok()?;
    Some(list["addons"].as_array()?.iter().any(|addon| addon["id"] == FIREFOX_ID && addon["active"] == true))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn firefox(home: &Path, profile: &str, list: &str) {
        let folder = home.join(".mozilla/firefox").join(profile);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("extensions.json"), list).unwrap();
    }

    #[test]
    fn an_extension_in_any_profile_counts_as_installed() {
        let home = tempfile::tempdir().unwrap();
        firefox(home.path(), "a", r#"{"addons":[{"id":"other@example.com","active":true}]}"#);
        firefox(home.path(), "b", r#"{"addons":[{"id":"tessera@panzer.dev","active":true}]}"#);
        firefox(home.path(), "c", r#"{"addons":[{"id":"tessera@panzer.dev","active":true}]}"#);
        fs::create_dir_all(home.path().join(".config/BraveSoftware/Brave-Browser/Default/Local Extension Settings").join(CHROMIUM_ID)).unwrap();
        assert_eq!(look(home.path()), Extension::Installed { browsers: vec!["Firefox", "Brave"] });
        assert_eq!(serde_json::to_value(look(home.path())).unwrap(), serde_json::json!({ "state": "installed", "browsers": ["Firefox", "Brave"] }));
    }

    #[test]
    fn it_is_missing_only_when_every_browser_can_tell() {
        let home = tempfile::tempdir().unwrap();
        assert_eq!(look(home.path()), Extension::Unknown, "no browser was found");
        firefox(home.path(), "a", r#"{"addons":[{"id":"tessera@panzer.dev","active":false}]}"#);
        assert_eq!(look(home.path()), Extension::Missing, "an extension that is turned off cannot connect");
        fs::create_dir_all(home.path().join(".config/chromium/Default")).unwrap();
        assert_eq!(look(home.path()), Extension::Unknown, "Chromium does not tell about an extension that was never opened");
        let home = tempfile::tempdir().unwrap();
        firefox(home.path(), "a", "damaged");
        assert_eq!(look(home.path()), Extension::Unknown);
    }
}
