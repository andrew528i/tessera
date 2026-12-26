use std::ffi::{CStr, CString, c_char, c_int, c_long, c_void};

mod ffi {
    use super::*;

    unsafe extern "C" {
        pub fn tesseraMacPrepare(home: *const c_char);
        pub fn tesseraMacStart(sink: extern "C" fn(c_int, *const c_char));
        pub fn tesseraMacActivate();
        pub fn tesseraMacAbout();
        pub fn tesseraMacConfirmQuit(title: *const c_char, body: *const c_char, quit: *const c_char, cancel: *const c_char, never: *const c_char) -> bool;
        pub fn tesseraMacConfirmRemoval(title: *const c_char, body: *const c_char, vault: *const c_char, remove: *const c_char, cancel: *const c_char) -> c_int;
        pub fn tesseraMacTrash(path: *const c_char) -> bool;
        pub fn tesseraMacFront(with_title: bool) -> *mut c_char;
        pub fn tesseraMacTrusted(ask: bool) -> bool;
        pub fn tesseraMacBuild() -> *mut c_char;
        pub fn tesseraMacOpenPane(pane: *const c_char);
        pub fn tesseraMacSecureInputOwner() -> c_int;
        pub fn tesseraMacProgramName(pid: c_int) -> *mut c_char;
        pub fn tesseraMacKeys() -> *mut c_void;
        pub fn tesseraMacFreeKeys(keys: *mut c_void);
        pub fn tesseraMacType(keys: *mut c_void, character: *const c_char) -> bool;
        pub fn tesseraMacFocusStillIn(pid: c_int, number: c_long) -> bool;
        pub fn tesseraMacBind(key: *const c_char, meta: bool, control: bool, option: bool, shift: bool) -> c_int;
        pub fn tesseraMacUnbind();
        pub fn tesseraMacNotifications() -> c_int;
        pub fn tesseraMacNotify(title: *const c_char, body: *const c_char, open: bool);
        pub fn tesseraMacLoginItem(enabled: bool) -> *mut c_char;
        pub fn tesseraMacComputerName() -> *mut c_char;
        pub fn tesseraMacBundleIdentifier() -> *mut c_char;
        pub fn tesseraMacChooseFile(save: bool, title: *const c_char, suggested: *const c_char, chosen: *mut *mut c_char) -> c_int;
        pub fn tesseraMacCaptureScreen(target: *const c_char) -> c_int;
    }
}

fn text(value: &str) -> CString {
    CString::new(value.replace('\0', "")).unwrap_or_default()
}

fn taken(value: *mut c_char) -> Option<String> {
    if value.is_null() {
        return None;
    }
    let owned = unsafe { CStr::from_ptr(value) }.to_string_lossy().into_owned();
    unsafe { libc::free(value.cast()) };
    Some(owned)
}

pub fn prepare(home: &str) {
    let home = text(home);
    unsafe { ffi::tesseraMacPrepare(home.as_ptr()) }
}

pub fn start(sink: extern "C" fn(c_int, *const c_char)) {
    unsafe { ffi::tesseraMacStart(sink) }
}

pub fn activate() {
    unsafe { ffi::tesseraMacActivate() }
}

pub fn about() {
    unsafe { ffi::tesseraMacAbout() }
}

pub fn confirm_quit(title: &str, body: &str, quit: &str, cancel: &str, never: &str) -> bool {
    let (title, body, quit, cancel, never) = (text(title), text(body), text(quit), text(cancel), text(never));
    unsafe { ffi::tesseraMacConfirmQuit(title.as_ptr(), body.as_ptr(), quit.as_ptr(), cancel.as_ptr(), never.as_ptr()) }
}

pub enum Removal {
    No,
    Program,
    ProgramAndVault,
}

pub fn confirm_removal(title: &str, body: &str, vault: Option<&str>, remove: &str, cancel: &str) -> Removal {
    let (title, body, vault, remove, cancel) = (text(title), text(body), vault.map(text), text(remove), text(cancel));
    let vault = vault.as_ref().map_or(std::ptr::null(), |vault| vault.as_ptr());
    match unsafe { ffi::tesseraMacConfirmRemoval(title.as_ptr(), body.as_ptr(), vault, remove.as_ptr(), cancel.as_ptr()) } {
        1 => Removal::Program,
        2 => Removal::ProgramAndVault,
        _ => Removal::No,
    }
}

pub fn trash(path: &str) -> bool {
    let path = text(path);
    unsafe { ffi::tesseraMacTrash(path.as_ptr()) }
}

pub fn front(with_title: bool) -> Option<[String; 5]> {
    taken(unsafe { ffi::tesseraMacFront(with_title) }).and_then(|json| serde_json::from_str(&json).ok())
}

pub fn focus_still_in(pid: i32, number: i64) -> bool {
    unsafe { ffi::tesseraMacFocusStillIn(pid, number as c_long) }
}

pub fn trusted(ask: bool) -> bool {
    unsafe { ffi::tesseraMacTrusted(ask) }
}

pub fn build() -> Option<String> {
    taken(unsafe { ffi::tesseraMacBuild() })
}

pub fn open_pane(pane: &str) {
    let pane = text(pane);
    unsafe { ffi::tesseraMacOpenPane(pane.as_ptr()) }
}

pub fn secure_input_owner() -> Option<i32> {
    Some(unsafe { ffi::tesseraMacSecureInputOwner() }).filter(|pid| *pid != 0)
}

pub fn program_name(pid: i32) -> Option<String> {
    taken(unsafe { ffi::tesseraMacProgramName(pid) })
}

pub struct Keys(*mut c_void);

impl Keys {
    pub fn current() -> Self {
        Self(unsafe { ffi::tesseraMacKeys() })
    }

    pub fn press(&self, character: char) -> bool {
        let character = zeroize::Zeroizing::new(character.to_string());
        let typed = text(&character);
        let sent = unsafe { ffi::tesseraMacType(self.0, typed.as_ptr()) };
        drop(zeroize::Zeroizing::new(typed.into_bytes()));
        sent
    }
}

impl Drop for Keys {
    fn drop(&mut self) {
        unsafe { ffi::tesseraMacFreeKeys(self.0) }
    }
}

pub enum Bound {
    Yes,
    Taken,
    NoKey,
    Failed,
}

pub fn bind(key: &str, meta: bool, control: bool, option: bool, shift: bool) -> Bound {
    let key = text(key);
    match unsafe { ffi::tesseraMacBind(key.as_ptr(), meta, control, option, shift) } {
        0 => Bound::Yes,
        1 => Bound::Taken,
        2 => Bound::NoKey,
        _ => Bound::Failed,
    }
}

pub fn unbind() {
    unsafe { ffi::tesseraMacUnbind() }
}

pub fn notifications() -> &'static str {
    match unsafe { ffi::tesseraMacNotifications() } {
        0 => "unasked",
        1 => "denied",
        _ => "granted",
    }
}

pub fn notify(title: &str, body: &str, open: bool) {
    let (title, body) = (text(title), text(body));
    unsafe { ffi::tesseraMacNotify(title.as_ptr(), body.as_ptr(), open) }
}

pub fn login_item(enabled: bool) -> Result<(), String> {
    taken(unsafe { ffi::tesseraMacLoginItem(enabled) }).map_or(Ok(()), Err)
}

pub fn computer_name() -> Option<String> {
    taken(unsafe { ffi::tesseraMacComputerName() }).filter(|name| !name.trim().is_empty())
}

pub fn bundle_identifier() -> Option<String> {
    taken(unsafe { ffi::tesseraMacBundleIdentifier() }).filter(|identifier| !identifier.is_empty())
}

pub fn choose_file(save: bool, title: &str, suggested: &str) -> Option<String> {
    let (title, suggested) = (text(title), text(suggested));
    let mut chosen = std::ptr::null_mut();
    unsafe { ffi::tesseraMacChooseFile(save, title.as_ptr(), suggested.as_ptr(), &mut chosen) };
    taken(chosen)
}

pub enum Capture {
    Cancelled,
    Taken,
    Failed,
    UseTool,
    NotAllowed,
}

pub fn capture_screen(target: &str) -> Capture {
    let target = text(target);
    match unsafe { ffi::tesseraMacCaptureScreen(target.as_ptr()) } {
        0 => Capture::Cancelled,
        1 => Capture::Taken,
        3 => Capture::UseTool,
        4 => Capture::NotAllowed,
        _ => Capture::Failed,
    }
}
