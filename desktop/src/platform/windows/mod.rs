pub mod autostart;
pub mod browser_apps;
pub mod camera;
mod capture;
mod daemon;
pub mod file_dialog;
pub mod guard;
pub mod hotkey;
mod instance;
mod target;
mod typing;
mod watch;

use std::path::PathBuf;
use std::ptr;
use std::sync::Arc;
use std::time::Duration;

use windows_sys::Win32::Foundation::{ERROR_BUFFER_OVERFLOW, ERROR_SUCCESS};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST, GetAdaptersAddresses, IF_TYPE_PPP, IF_TYPE_PROP_VIRTUAL, IF_TYPE_TUNNEL, IP_ADAPTER_ADDRESSES_LH,
};
use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows_sys::Win32::Networking::WinSock::AF_UNSPEC;
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows_sys::Win32::System::SystemInformation::GetTickCount64;
use windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;

use super::{Event, SINK, Sink};

pub use target::still_active;
pub use typing::Typer;

const FADE: Duration = Duration::from_millis(250);
const THEME: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
const APP: &str = "dev.panzer.tessera.Desktop";
pub const DEFAULT_SHORTCUT: &str = "Super+Shift+K";

unsafe extern "C" {
    fn tesseraConfirmQuit(title: *const u16, text: *const u16, quit: *const u16, cancel: *const u16, silence: *const u16) -> bool;
    fn tesseraNotify(summary: *const u16, body: *const u16);
    fn tesseraRaise(quick: bool);
}

fn home() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from).join("Tessera")
}

pub fn config_dir() -> PathBuf {
    home().join("Desktop")
}

pub fn cache_dir() -> PathBuf {
    home().join("Cache")
}

pub fn register_app() {
    unsafe { SetCurrentProcessExplicitAppUserModelID(tessera_core::windows::wide(APP).as_ptr()) };
}

pub fn running() -> bool {
    instance::running()
}

pub fn show_running() -> bool {
    instance::send("show", "").is_ok()
}

pub fn quick_running() -> bool {
    instance::send("quick", "").is_ok()
}

pub fn quit_running() -> bool {
    instance::send("quit", "").is_ok()
}

pub fn raise_running() -> bool {
    instance::send("open", "").is_ok()
}

pub fn open_running(path: &str) -> bool {
    let path = std::path::absolute(path).map_or_else(|_| path.to_owned(), |path| path.to_string_lossy().into_owned());
    instance::send("file", &path).is_ok()
}

pub fn import_totp(uri: &str) -> Result<(), String> {
    instance::send("totp", uri).map_err(|error| error.to_string())
}

pub fn system_dark() -> Option<bool> {
    let (mut light, mut size) = (0u32, size_of::<u32>() as u32);
    let (key, name) = (tessera_core::windows::wide(THEME), tessera_core::windows::wide("AppsUseLightTheme"));
    let status = unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_DWORD, ptr::null_mut(), ptr::from_mut(&mut light).cast(), &mut size) };
    (status == ERROR_SUCCESS).then_some(light == 0)
}

pub fn tried_install() -> Option<String> {
    None
}

pub fn permissions() -> Vec<serde_json::Value> {
    Vec::new()
}

pub fn open_permission(_id: &str) {}

pub fn confirm_quit() -> bool {
    let [title, text, quit, cancel, silence] = [
        "Quit Tessera?",
        "Sync and filling in your browsers stop until you open Tessera again.",
        "Quit",
        "Cancel",
        "Do not ask again",
    ]
    .map(|text| tessera_core::windows::wide(crate::native::tr(text)));
    unsafe { tesseraConfirmQuit(title.as_ptr(), text.as_ptr(), quit.as_ptr(), cancel.as_ptr(), silence.as_ptr()) }
}

pub fn newer_install() -> Option<String> {
    None
}

pub fn notify(summary: &str, body: &str) {
    if let Err(error) = guard::check("desktop notifications") {
        eprintln!("{error}");
        return;
    }
    let (summary, body) = (tessera_core::windows::wide(summary), tessera_core::windows::wide(body));
    unsafe { tesseraNotify(summary.as_ptr(), body.as_ptr()) };
}

pub fn notify_open(summary: &str, body: &str, _action: &str) {
    notify(summary, body);
}

pub fn uptime() -> Duration {
    Duration::from_millis(unsafe { GetTickCount64() })
}

pub fn hold_focus(_window: &str) {}

pub fn return_focus(window: &str) {
    target::give_back_focus(window);
}

pub fn release_focus() {}

pub fn raise_main() {
    unsafe { tesseraRaise(false) };
}

pub fn raise_quick() {
    unsafe { tesseraRaise(true) };
}

pub fn on_vpn() -> bool {
    let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
    let mut size = 16 * 1024;
    for _ in 0..3 {
        let mut buffer = vec![0u64; (size as usize).div_ceil(size_of::<u64>())];
        let first = buffer.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        match unsafe { GetAdaptersAddresses(u32::from(AF_UNSPEC), flags, ptr::null(), first, &mut size) } {
            0 => {
                let mut adapter = first.cast_const();
                while let Some(found) = unsafe { adapter.as_ref() } {
                    if found.OperStatus == IfOperStatusUp && [IF_TYPE_PPP, IF_TYPE_PROP_VIRTUAL, IF_TYPE_TUNNEL].contains(&found.IfType) {
                        return true;
                    }
                    adapter = found.Next;
                }
                return false;
            }
            ERROR_BUFFER_OVERFLOW => {}
            _ => return false,
        }
    }
    false
}

pub fn screenshot(_interactive: bool) -> Result<Option<PathBuf>, String> {
    guard::check("the screen capture")?;
    std::thread::sleep(FADE);
    capture::screens().map(Some).map_err(|error| {
        eprintln!("Screenshot failed: {error}");
        crate::native::tr("Could not capture the QR code.")
    })
}

pub struct Desktop {
    sink: Sink,
    _daemon: Option<daemon::Daemon>,
}

impl Desktop {
    pub fn start(sink: impl Fn(Event) + Send + Sync + 'static) -> Result<Self, String> {
        guard::check("Tessera Desktop")?;
        let sink: Sink = Arc::new(sink);
        instance::serve(sink.clone()).map_err(|error| format!("Another Tessera already runs: {error}"))?;
        let daemon = daemon::Daemon::start().unwrap_or_else(|error| {
            eprintln!("The Tessera daemon did not start: {error}");
            None
        });
        let _ = SINK.set(sink.clone());
        watch::start(sink.clone());
        Ok(Self { sink, _daemon: daemon })
    }

    pub fn stop(&self) {}

    pub fn hand_over(&self) -> impl FnOnce(&str) -> Result<(), String> + Send + 'static {
        |_| Err("this system installs updates by itself".to_owned())
    }

    pub fn follows_windows(&self) -> bool {
        true
    }

    pub fn events(&self) -> Arc<dyn Fn(Event) + Send + Sync> {
        self.sink.clone()
    }
}
