use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::PathBuf;
use std::ptr;
use std::sync::{Mutex, PoisonError};

use windows_sys::Win32::Foundation::{HANDLE, HWND};
use windows_sys::Win32::Security::{GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TOKEN_MANDATORY_LABEL, TOKEN_QUERY, TokenIntegrityLevel};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyboardLayout, HKL};
use windows_sys::Win32::UI::WindowsAndMessaging::{GUITHREADINFO, GetClassNameW, GetForegroundWindow, GetGUIThreadInfo, GetWindowTextW, GetWindowThreadProcessId, SetForegroundWindow};

use crate::platform::Event;

const READ_KEY_CODES: [&str; 14] =
    ["anydesk", "msrdc", "mstsc", "parsecd", "qemu-system", "rustdesk", "teamviewer", "tvnviewer", "virtualboxvm", "vmconnect", "vmplayer", "vmware", "vncviewer", "wfica32"];
const TAKE_TEXT: [&str; 23] = [
    "applicationframewindow", "cascadia_hosting_window_class", "chrome_", "consolewindowclass", "edit", "gdkwindow", "hwndwrapper", "internet explorer", "mintty", "mozilla", "notepad", "opusapp", "putty",
    "qt", "richedit", "saluframe", "scintilla", "sunawt", "windows.ui", "windowsforms10.combobox", "windowsforms10.edit", "windowsforms10.richedit", "wxwindow",
];

const CONSOLE: &str = "ConsoleWindowClass";

static LAST: Mutex<Option<Window>> = Mutex::new(None);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Window {
    handle: usize,
    process: u32,
}

impl Window {
    fn of(handle: HWND) -> Option<Self> {
        let mut process = 0;
        unsafe { GetWindowThreadProcessId(handle, &mut process) };
        (process != 0).then(|| Self { handle: handle.expose_provenance(), process })
    }

    pub fn handle(&self) -> HWND {
        ptr::with_exposed_provenance_mut(self.handle)
    }

    fn name(&self) -> String {
        format!("{}:{}", self.handle, self.process)
    }

    fn caption(&self) -> String {
        let mut text = [0u16; 512];
        let length = unsafe { GetWindowTextW(self.handle(), text.as_mut_ptr(), text.len() as i32) };
        String::from_utf16_lossy(&text[..usize::try_from(length).unwrap_or(0)])
    }

    pub fn reads_key_codes(&self) -> bool {
        let program = self.program();
        READ_KEY_CODES.iter().any(|known| program.starts_with(known))
    }

    pub fn thread(&self) -> u32 {
        unsafe { GetWindowThreadProcessId(self.handle(), ptr::null_mut()) }
    }

    pub fn takes_text(&self) -> bool {
        [focused(self.handle()), self.handle()].into_iter().filter(|window| !window.is_null()).any(|window| takes_text(&class(window)))
    }

    fn program(&self) -> String {
        program(self.process).and_then(|path| path.file_stem().map(|name| name.to_string_lossy().to_lowercase())).unwrap_or_default()
    }
}

fn focused(window: HWND) -> HWND {
    let mut state = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    if unsafe { GetGUIThreadInfo(GetWindowThreadProcessId(window, ptr::null_mut()), &mut state) } != 0 { state.hwndFocus } else { ptr::null_mut() }
}

pub fn layout(window: HWND) -> HKL {
    let reads_keys = Some(focused(window)).filter(|focused| !focused.is_null()).unwrap_or(window);
    unsafe { GetKeyboardLayout(GetWindowThreadProcessId(reads_keys, ptr::null_mut())) }
}

fn class(window: HWND) -> String {
    let mut name = [0u16; 256];
    let length = unsafe { GetClassNameW(window, name.as_mut_ptr(), name.len() as i32) };
    String::from_utf16_lossy(&name[..usize::try_from(length).unwrap_or(0)])
}

pub fn hides_layout(window: HWND) -> bool {
    class(window) == CONSOLE
}

fn takes_text(class: &str) -> bool {
    let class = class.to_lowercase();
    TAKE_TEXT.iter().any(|known| class.starts_with(known))
}

fn active() -> Option<Window> {
    Window::of(unsafe { GetForegroundWindow() })
}

pub fn report() -> Option<Event> {
    let window = active().filter(|window| window.process != std::process::id())?;
    *LAST.lock().unwrap_or_else(PoisonError::into_inner) = Some(window.clone());
    Some(Event::Target { window: window.name(), caption: window.caption(), class: window.program(), desktop: String::new(), kind: "window".into() })
}

pub fn remembered() -> Option<Window> {
    LAST.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

pub fn still_active(window: &str) -> bool {
    active().is_some_and(|active| active.name() == window)
}

pub fn give_back_focus(window: &str) {
    let ours = active().is_some_and(|active| active.process == std::process::id());
    if ours && let Some(target) = remembered().filter(|target| target.name() == window) {
        unsafe { SetForegroundWindow(target.handle()) };
    }
}

pub fn out_of_reach(window: &Window) -> bool {
    match (open(window.process).and_then(|process| integrity(process.as_raw_handle())), integrity(unsafe { GetCurrentProcess() })) {
        (Some(theirs), Some(ours)) => theirs > ours,
        _ => false,
    }
}

fn open(process: u32) -> Option<OwnedHandle> {
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process) };
    (!handle.is_null()).then(|| unsafe { OwnedHandle::from_raw_handle(handle) })
}

fn program(process: u32) -> Option<PathBuf> {
    let process = open(process)?;
    let mut path = vec![0u16; 32 * 1024];
    let mut length = path.len() as u32;
    let read = unsafe { QueryFullProcessImageNameW(process.as_raw_handle(), PROCESS_NAME_WIN32, path.as_mut_ptr(), &mut length) };
    (read != 0).then(|| PathBuf::from(String::from_utf16_lossy(&path[..length as usize])))
}

fn integrity(process: HANDLE) -> Option<u32> {
    let mut token = ptr::null_mut();
    if unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) } == 0 {
        return None;
    }
    let token = unsafe { OwnedHandle::from_raw_handle(token) };
    let mut label = [0u64; 16];
    let mut length = 0;
    let read = unsafe { GetTokenInformation(token.as_raw_handle(), TokenIntegrityLevel, label.as_mut_ptr().cast(), size_of_val(&label) as u32, &mut length) };
    if read == 0 {
        return None;
    }
    unsafe {
        let sid = (*label.as_ptr().cast::<TOKEN_MANDATORY_LABEL>()).Label.Sid;
        let count = u32::from(*GetSidSubAuthorityCount(sid));
        Some(*GetSidSubAuthority(sid, count.checked_sub(1)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_that_take_text_are_known_by_their_class() {
        for class in ["Edit", "RichEdit50W", "Chrome_WidgetWin_1", "MozillaWindowClass", "WindowsForms10.EDIT.app.0.141b42a_r8_ad1", "HwndWrapper[fields.exe;;9f]", "Qt6112QWindowIcon", "CASCADIA_HOSTING_WINDOW_CLASS"] {
            assert!(takes_text(class), "{class}");
        }
        for class in ["", "UnityWndClass", "SDL_app", "GLFW30", "WindowsForms10.Window.8.app.0.141b42a_r8_ad1"] {
            assert!(!takes_text(class), "{class}");
        }
    }

    #[test]
    fn our_own_process_is_within_reach_and_has_a_name() {
        let own = Window { handle: 0, process: std::process::id() };
        assert!(integrity(unsafe { GetCurrentProcess() }).is_some());
        assert!(!out_of_reach(&own));
        assert!(!own.program().is_empty());
        assert!(!own.reads_key_codes());
    }
}
