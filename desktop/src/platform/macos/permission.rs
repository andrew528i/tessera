use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};

use super::cocoa;
use crate::platform::{Event, SINK};

const POLL: Duration = Duration::from_secs(1);
const ACCESSIBILITY: &str = "com.apple.preference.security?Privacy_Accessibility";
const NOTIFICATIONS: &str = "com.apple.Notifications-Settings.extension";
const LOCAL_NETWORK: &str = "com.apple.preference.security?Privacy_LocalNetwork";

static ASKED: AtomicBool = AtomicBool::new(false);
static WAITING: AtomicBool = AtomicBool::new(false);

pub fn ask_accessibility() {
    let first = !cocoa::trusted(false) && !ASKED.swap(true, Ordering::SeqCst);
    if first {
        forget_other_builds();
    }
    if cocoa::trusted(first) || WAITING.swap(true, Ordering::SeqCst) {
        return;
    }
    thread::spawn(|| {
        while !cocoa::trusted(false) {
            thread::sleep(POLL);
        }
        WAITING.store(false, Ordering::SeqCst);
        if let Some(sink) = SINK.get() {
            sink(Event::TypingAllowed);
        }
    });
}

fn forget_other_builds() {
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
