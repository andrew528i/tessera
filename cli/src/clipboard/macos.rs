use objc2_app_kit::{NSPasteboard, NSPasteboardContentsOptions, NSPasteboardTypeString};
use objc2_foundation::NSString;

const MARKS: [&str; 2] = ["org.nspasteboard.ConcealedType", "org.nspasteboard.TransientType"];

pub struct Copied {
    change: isize,
}

impl Copied {
    pub fn copy(value: &str) -> Result<Self, String> {
        let pasteboard = NSPasteboard::generalPasteboard();
        pasteboard.prepareForNewContentsWithOptions(NSPasteboardContentsOptions::CurrentHostOnly);
        if !pasteboard.setString_forType(&NSString::from_str(value), unsafe { NSPasteboardTypeString }) {
            return Err("the pasteboard refused the value".to_owned());
        }
        for mark in MARKS {
            pasteboard.setString_forType(&NSString::from_str(""), &NSString::from_str(mark));
        }
        Ok(Self { change: pasteboard.changeCount() })
    }

    pub fn is_ours(&self) -> bool {
        NSPasteboard::generalPasteboard().changeCount() == self.change
    }

    pub fn clear(self) {
        NSPasteboard::generalPasteboard().clearContents();
    }
}
