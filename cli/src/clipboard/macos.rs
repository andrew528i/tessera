use std::time::{Duration, Instant};

use objc2_app_kit::{NSPasteboard, NSPasteboardContentsOptions, NSPasteboardTypeString};
use objc2_foundation::NSString;

pub const CLEAR_AFTER: Duration = Duration::from_secs(30);
const MARKS: [&str; 2] = ["org.nspasteboard.ConcealedType", "org.nspasteboard.TransientType"];

#[derive(Default)]
pub struct Clipboard {
    change: Option<isize>,
    expires: Option<Instant>,
}

impl Clipboard {
    pub fn copy(&mut self, value: &str) -> Result<(), String> {
        let pasteboard = NSPasteboard::generalPasteboard();
        pasteboard.prepareForNewContentsWithOptions(NSPasteboardContentsOptions::CurrentHostOnly);
        if !pasteboard.setString_forType(&NSString::from_str(value), unsafe { NSPasteboardTypeString }) {
            return Err("cannot copy: the pasteboard refused the value".to_owned());
        }
        for mark in MARKS {
            pasteboard.setString_forType(&NSString::from_str(""), &NSString::from_str(mark));
        }
        self.change = Some(pasteboard.changeCount());
        self.expires = Some(Instant::now() + CLEAR_AFTER);
        Ok(())
    }

    pub fn remaining(&self) -> Option<Duration> {
        self.expires.filter(|_| self.owns()).map(|expires| expires.saturating_duration_since(Instant::now()))
    }

    pub fn tick(&mut self) {
        if self.expires.is_some_and(|expires| Instant::now() >= expires) {
            self.clear();
        }
    }

    fn owns(&self) -> bool {
        self.change.is_some_and(|change| NSPasteboard::generalPasteboard().changeCount() == change)
    }

    fn clear(&mut self) {
        if self.owns() {
            NSPasteboard::generalPasteboard().clearContents();
        }
        self.change = None;
        self.expires = None;
    }
}

impl Drop for Clipboard {
    fn drop(&mut self) {
        self.clear();
    }
}
