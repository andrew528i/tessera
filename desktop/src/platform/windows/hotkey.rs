use std::ptr;
use std::sync::mpsc;
use std::thread;

use windows_sys::Win32::Foundation::{ERROR_HOTKEY_ALREADY_REGISTERED, GetLastError};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, RegisterHotKey, UnregisterHotKey, VK_BACK, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_F1, VK_HOME, VK_INSERT, VK_LEFT,
    VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SNAPSHOT, VK_SPACE, VK_TAB, VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetMessageW, MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, WM_HOTKEY, WM_QUIT};

use crate::platform::guard;
use crate::platform::shortcut::{Backend, BindError, Capabilities, Combination, Reason, Status, parse};

const ID: i32 = 1;

pub fn capabilities() -> Capabilities {
    Capabilities { backend: Backend::System, configure: false }
}

pub fn configure() -> Result<(), String> {
    Err("Windows has no page for this shortcut".into())
}

fn virtual_key(key: &str) -> Option<u16> {
    if let [letter] = key.as_bytes()
        && letter.is_ascii_alphanumeric()
    {
        return Some(u16::from(letter.to_ascii_uppercase()));
    }
    if let Some(number) = key.strip_prefix('F').and_then(|number| number.parse::<u16>().ok()) {
        return (1..=12).contains(&number).then(|| VK_F1 + number - 1);
    }
    Some(match key {
        "Space" => VK_SPACE,
        "Escape" => VK_ESCAPE,
        "Tab" => VK_TAB,
        "Return" => VK_RETURN,
        "Backspace" => VK_BACK,
        "Delete" => VK_DELETE,
        "Insert" => VK_INSERT,
        "Home" => VK_HOME,
        "End" => VK_END,
        "PageUp" => VK_PRIOR,
        "PageDown" => VK_NEXT,
        "Up" => VK_UP,
        "Down" => VK_DOWN,
        "Left" => VK_LEFT,
        "Right" => VK_RIGHT,
        "Print" => VK_SNAPSHOT,
        _ => return None,
    })
}

fn modifiers(combination: &Combination) -> u32 {
    [(combination.meta, MOD_WIN), (combination.ctrl, MOD_CONTROL), (combination.alt, MOD_ALT), (combination.shift, MOD_SHIFT)]
        .into_iter()
        .filter_map(|(held, modifier)| held.then_some(modifier))
        .fold(MOD_NOREPEAT, |all, modifier| all | modifier)
}

pub struct Binding {
    thread: u32,
}

impl Binding {
    pub fn bind(shortcut: &str, sink: impl Fn() + Send + Sync + 'static, status: impl Fn(Status) + Send + Sync + 'static) -> Result<Self, BindError> {
        guard::check("the global shortcut").map_err(|error| BindError::new(Reason::Failed, error))?;
        let unusable = || BindError::new(Reason::NoKeys, format!("{shortcut} is not a usable shortcut"));
        let combination = parse(shortcut).ok_or_else(unusable)?;
        let key = virtual_key(&combination.key).ok_or_else(unusable)?;
        let held = modifiers(&combination);
        let (ready, registered) = mpsc::sync_channel(1);
        thread::spawn(move || {
            let mut message = MSG::default();
            unsafe { PeekMessageW(&mut message, ptr::null_mut(), 0, 0, PM_NOREMOVE) };
            if unsafe { RegisterHotKey(ptr::null_mut(), ID, held, u32::from(key)) } == 0 {
                let _ = ready.send(Err(unsafe { GetLastError() }));
                return;
            }
            let _ = ready.send(Ok(unsafe { GetCurrentThreadId() }));
            while unsafe { GetMessageW(&mut message, ptr::null_mut(), 0, 0) } > 0 {
                if message.message == WM_HOTKEY {
                    sink();
                }
            }
            unsafe { UnregisterHotKey(ptr::null_mut(), ID) };
        });
        match registered.recv() {
            Ok(Ok(thread)) => {
                status(Status::Bound(combination.normalize()));
                Ok(Self { thread })
            }
            Ok(Err(ERROR_HOTKEY_ALREADY_REGISTERED)) => Err(BindError::new(Reason::Conflict, format!("another program uses {shortcut}"))),
            Ok(Err(code)) => Err(BindError::new(Reason::Failed, format!("Windows refused {shortcut} with code {code}"))),
            Err(_) => Err(BindError::new(Reason::Stopped, "the shortcut thread stopped")),
        }
    }

    pub fn stop(&self) {
        unsafe { PostThreadMessageW(self.thread, WM_QUIT, 0, 0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_the_recorder_offers_has_a_windows_key() {
        for key in [
            "A", "Z", "0", "9", "F1", "F12", "Space", "Escape", "Tab", "Return", "Backspace", "Delete", "Insert", "Home", "End", "PageUp", "PageDown", "Up", "Down", "Left", "Right", "Print",
        ] {
            let combination = parse(&format!("Ctrl+{key}")).unwrap();
            assert!(virtual_key(&combination.key).is_some(), "{key}");
        }
        assert_eq!(virtual_key("F12"), Some(VK_F1 + 11));
        assert_eq!(virtual_key("F13"), None);
    }

    #[test]
    fn holding_the_keys_does_not_open_the_window_again_and_again() {
        let held = modifiers(&parse("Ctrl+Shift+K").unwrap());
        assert_eq!(held, MOD_NOREPEAT | MOD_CONTROL | MOD_SHIFT);
    }
}
