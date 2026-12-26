use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};

use super::cocoa;
use crate::platform::{Event, SINK};

const POLL: Duration = Duration::from_secs(1);
const FILE: &str = "permissions.json";
const ACCESSIBILITY: &str = "com.apple.preference.security?Privacy_Accessibility";
const NOTIFICATIONS: &str = "com.apple.Notifications-Settings.extension";
const LOCAL_NETWORK: &str = "com.apple.preference.security?Privacy_LocalNetwork";

static ASKED: AtomicBool = AtomicBool::new(false);
static WAITING: AtomicBool = AtomicBool::new(false);

pub fn ask_accessibility() {
    let first = !cocoa::trusted(false) && !ASKED.swap(true, Ordering::SeqCst);
    if first {
        forget();
    }
    if cocoa::trusted(first) || WAITING.swap(true, Ordering::SeqCst) {
        return;
    }
    thread::spawn(|| {
        while !cocoa::trusted(false) {
            thread::sleep(POLL);
        }
        WAITING.store(false, Ordering::SeqCst);
        remember();
        if let Some(sink) = SINK.get() {
            sink(Event::TypingAllowed);
        }
    });
}

fn allowed_build(file: &Path) -> Option<String> {
    let known: Value = serde_json::from_slice(&fs::read(file).ok()?).ok()?;
    Some(known["allowed"]["Accessibility"].as_str()?.to_owned())
}

fn remember_in(file: &Path, build: &str, trusted: bool) -> std::io::Result<()> {
    let same = allowed_build(file).is_some_and(|allowed| allowed == build);
    match (trusted, same) {
        (true, false) => {
            let fresh = file.with_extension("new");
            fs::write(&fresh, json!({ "allowed": { "Accessibility": build } }).to_string())?;
            fs::rename(&fresh, file)
        }
        (false, true) => fs::remove_file(file),
        _ => Ok(()),
    }
}

pub fn remember() {
    if let Some(build) = cocoa::build()
        && let Err(error) = remember_in(&tessera_api::home().join(FILE), &build, cocoa::trusted(false))
    {
        eprintln!("Tessera cannot remember the permissions of this build: {error}");
    }
}

pub fn forget() {
    let Some(identifier) = cocoa::bundle_identifier() else {
        return;
    };
    if let Err(error) = Command::new("/usr/bin/tccutil").args(["reset", "Accessibility", &identifier]).stdout(Stdio::null()).status() {
        eprintln!("The permission of an earlier Tessera cannot be cleared: {error}");
    }
}

pub fn permissions() -> Vec<Value> {
    if super::guard::check("the permissions").is_err() {
        return Vec::new();
    }
    vec![
        json!({ "id": "accessibility", "state": if cocoa::trusted(false) { "granted" } else { "off" } }),
        json!({ "id": "notifications", "state": cocoa::notifications() }),
    ]
}

pub fn open_permission(id: &str) {
    match id {
        "accessibility" => {
            ask_accessibility();
            cocoa::open_pane(ACCESSIBILITY);
        }
        "notifications" => cocoa::open_pane(NOTIFICATIONS),
        "network" => cocoa::open_pane(LOCAL_NETWORK),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_build_that_may_type_is_remembered_until_the_person_takes_that_back() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join(FILE);
        remember_in(&file, "one", false).unwrap();
        assert!(!file.exists(), "never allowed, nothing to remember");
        remember_in(&file, "one", true).unwrap();
        assert_eq!(allowed_build(&file).as_deref(), Some("one"));
        remember_in(&file, "two", false).unwrap();
        assert_eq!(allowed_build(&file).as_deref(), Some("one"), "an update that lost the permission still knows it was there");
        remember_in(&file, "two", true).unwrap();
        assert_eq!(allowed_build(&file).as_deref(), Some("two"));
        remember_in(&file, "two", false).unwrap();
        assert!(!file.exists(), "switched off on purpose");
    }
}
