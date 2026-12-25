use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;

use crate::platform::browser_apps;

const FIREFOX_ID: &str = "tessera@panzer.dev";
const CHROMIUM_ID: &str = "fmjicmdijbdlkanalofapibkigndflbh";
const SIGNED: &str = "tessera-firefox.xpi";
const CHROMIUM_STORE: &str = "";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Engine {
    Firefox,
    Chromium,
}

#[derive(Clone, Debug)]
pub struct Place {
    pub name: &'static str,
    pub engine: Engine,
    pub profiles: Vec<PathBuf>,
    pub program: Option<PathBuf>,
    pub apart: Option<&'static str>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Installed,
    Missing,
    Unknown,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Browser {
    pub name: &'static str,
    pub state: State,
    pub installs: bool,
    pub apart: Option<&'static str>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Found {
    pub state: State,
    pub browsers: Vec<&'static str>,
    pub found: Vec<Browser>,
}

pub fn here() -> Found {
    browser_apps::connect();
    look(&browser_apps::places(), offer(Engine::Firefox).is_some(), offer(Engine::Chromium).is_some())
}

fn offer(engine: Engine) -> Option<PathBuf> {
    match engine {
        Engine::Firefox => signed_file(),
        Engine::Chromium => (!CHROMIUM_STORE.is_empty()).then(|| PathBuf::from(CHROMIUM_STORE)),
    }
}

pub fn install(browser: &str) -> bool {
    let place = browser_apps::places().into_iter().find(|place| place.name == browser);
    let Some((program, file)) = place.and_then(|place| place.program.zip(offer(place.engine))) else { return false };
    match browser_apps::open(&program, &file) {
        Ok(()) => true,
        Err(error) => {
            eprintln!("{browser} did not start: {error}");
            false
        }
    }
}

fn look(places: &[Place], signed: bool, store: bool) -> Found {
    let found: Vec<Browser> = places
        .iter()
        .map(|place| Browser { name: place.name, state: state_in(place), installs: place.apart.is_none() && place.program.is_some() && if place.engine == Engine::Firefox { signed } else { store }, apart: place.apart })
        .zip(places)
        .filter(|(browser, place)| place.program.is_some() || place.apart.is_some() || browser.state == State::Installed)
        .map(|(browser, _)| browser)
        .collect();
    let browsers: Vec<&'static str> = found.iter().filter(|browser| browser.state == State::Installed).map(|browser| browser.name).collect();
    let state = if !browsers.is_empty() {
        State::Installed
    } else if !found.is_empty() && found.iter().all(|browser| browser.state == State::Missing) {
        State::Missing
    } else {
        State::Unknown
    };
    Found { state, browsers, found }
}

fn signed_file() -> Option<PathBuf> {
    browser_apps::shipped().map(|folder| folder.join(SIGNED)).filter(|file| file.is_file())
}

fn state_in(place: &Place) -> State {
    let profiles = place.profiles.iter().flat_map(|base| subfolders(base));
    let told: Vec<State> = match place.engine {
        Engine::Firefox => profiles.filter(|profile| profile.join("extensions.json").exists()).map(|profile| in_firefox(&profile)).collect(),
        Engine::Chromium => profiles.filter(|profile| profile.join("Preferences").exists()).map(|profile| in_chromium(&profile)).collect(),
    };
    if told.contains(&State::Installed) {
        State::Installed
    } else if told.contains(&State::Unknown) {
        State::Unknown
    } else {
        State::Missing
    }
}

fn subfolders(base: &Path) -> impl Iterator<Item = PathBuf> + use<> {
    fs::read_dir(base).into_iter().flatten().flatten().map(|entry| entry.path()).filter(|path| path.is_dir())
}

fn read(file: PathBuf) -> Option<Value> {
    serde_json::from_slice(&fs::read(file).ok()?).ok()
}

fn in_firefox(profile: &Path) -> State {
    match read(profile.join("extensions.json")).as_ref().and_then(|list| list["addons"].as_array()) {
        Some(addons) if addons.iter().any(|addon| addon["id"] == FIREFOX_ID && addon["active"] == true) => State::Installed,
        Some(_) => State::Missing,
        None => State::Unknown,
    }
}

fn in_chromium(profile: &Path) -> State {
    let mut known = None;
    let mut readable = false;
    for file in ["Secure Preferences", "Preferences"] {
        let Some(preferences) = read(profile.join(file)) else { continue };
        readable = true;
        if let Some(entry) = preferences["extensions"]["settings"].get(CHROMIUM_ID).filter(|entry| entry["path"].is_string()) {
            known = Some(if turned_off(entry) { State::Missing } else { State::Installed });
        }
    }
    let opened = || ["Extensions", "Local Extension Settings"].iter().any(|kept| profile.join(kept).join(CHROMIUM_ID).exists());
    match known {
        Some(state) => state,
        None if opened() => State::Installed,
        None if readable && !cfg!(target_os = "linux") => State::Missing,
        None => State::Unknown,
    }
}

fn turned_off(entry: &Value) -> bool {
    match &entry["disable_reasons"] {
        Value::Array(reasons) => !reasons.is_empty(),
        reasons => reasons.as_u64().is_some_and(|reasons| reasons != 0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(base: &Path, name: &'static str, engine: Engine) -> Place {
        Place { name, engine, profiles: vec![base.join(name)], program: Some(base.join("program")), apart: None }
    }

    fn write(base: &Path, file: &str, content: &str) {
        let file = base.join(file);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, content).unwrap();
    }

    #[test]
    fn an_extension_in_any_profile_counts_as_installed() {
        let base = tempfile::tempdir().unwrap();
        let places = [place(base.path(), "Firefox", Engine::Firefox), place(base.path(), "Brave", Engine::Chromium)];
        write(base.path(), "Firefox/a/extensions.json", r#"{"addons":[{"id":"other@example.com","active":true}]}"#);
        write(base.path(), "Firefox/b/extensions.json", r#"{"addons":[{"id":"tessera@panzer.dev","active":true}]}"#);
        write(base.path(), "Brave/Default/Preferences", "{}");
        fs::create_dir_all(base.path().join("Brave/Default/Local Extension Settings").join(CHROMIUM_ID)).unwrap();
        assert_eq!(
            serde_json::to_value(look(&places, true, false)).unwrap(),
            serde_json::json!({ "state": "installed", "browsers": ["Firefox", "Brave"], "found": [
                { "name": "Firefox", "state": "installed", "installs": true, "apart": null },
                { "name": "Brave", "state": "installed", "installs": false, "apart": null },
            ] })
        );
    }

    #[test]
    fn a_firefox_extension_is_missing_when_turned_off_or_never_added() {
        let base = tempfile::tempdir().unwrap();
        let places = [place(base.path(), "Firefox", Engine::Firefox)];
        assert_eq!(look(&places, true, false).state, State::Missing, "a browser that never ran has no extension");
        write(base.path(), "Firefox/a/extensions.json", r#"{"addons":[{"id":"tessera@panzer.dev","active":false}]}"#);
        assert_eq!(look(&places, true, false).state, State::Missing, "an extension that is turned off cannot connect");
        write(base.path(), "Firefox/a/extensions.json", "damaged");
        assert_eq!(look(&places, true, false).state, State::Unknown);
    }

    #[test]
    fn chromium_preferences_name_an_extension_that_was_never_opened() {
        let base = tempfile::tempdir().unwrap();
        let places = [place(base.path(), "Brave", Engine::Chromium)];
        let entry = |more: &str| format!(r#"{{"extensions":{{"settings":{{"{CHROMIUM_ID}":{{"path":"/tessera"{more}}}}}}}}}"#);
        write(base.path(), "Brave/Default/Preferences", "{}");
        write(base.path(), "Brave/Default/Secure Preferences", &entry(""));
        assert_eq!(look(&places, true, false).browsers, ["Brave"]);
        for reasons in [r#","disable_reasons":1"#, r#","disable_reasons":[1]"#] {
            write(base.path(), "Brave/Default/Secure Preferences", &entry(reasons));
            assert_eq!(look(&places, true, false).state, State::Missing, "{reasons}");
        }
    }

    #[test]
    fn a_browser_that_is_not_on_the_computer_is_not_listed() {
        let base = tempfile::tempdir().unwrap();
        let gone = Place { program: None, ..place(base.path(), "Firefox", Engine::Firefox) };
        write(base.path(), "Firefox/a/extensions.json", r#"{"addons":[]}"#);
        assert_eq!(look(&[gone], true, false), Found { state: State::Unknown, browsers: Vec::new(), found: Vec::new() });
    }
}
