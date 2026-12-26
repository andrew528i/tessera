pub mod autostart;
pub mod browser_apps;
mod browsers;
#[path = "../no_camera.rs"]
pub mod camera;
mod cocoa;
pub mod file_dialog;
pub mod guard;
pub mod hotkey;
mod instance;
mod permission;
mod removal;
mod service;
mod typing;

use std::ffi::{CStr, c_char, c_int};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use self::cocoa::Capture;
use self::instance::Instance;
use self::service::Service;
use super::{Event, SINK, Sink};
use crate::backend::{OPEN_AT_START, OPEN_FILE};

pub use permission::{open_permission, permissions};
pub use typing::Typer;

pub const DEFAULT_SHORTCUT: &str = "Super+Ctrl+P";

const FIRST_COPY_WAIT: Duration = Duration::from_secs(5);
const POLL: Duration = Duration::from_millis(50);

static OPEN_AFTER_LAUNCH: AtomicBool = AtomicBool::new(false);
static KNOWN_WINDOWS: Mutex<String> = Mutex::new(String::new());

pub fn config_dir() -> PathBuf {
    tessera_api::home()
}

pub fn cache_dir() -> PathBuf {
    if std::env::var_os("TESSERA_HOME").is_some() {
        return tessera_api::home().join("cache");
    }
    std::env::home_dir().map_or_else(std::env::temp_dir, |home| home.join("Library/Caches/dev.panzer.tessera.Desktop"))
}

pub fn register_app() {
    OPEN_AFTER_LAUNCH.store(OPEN_AT_START.swap(false, Ordering::SeqCst), Ordering::SeqCst);
    cocoa::prepare(&tessera_api::home().to_string_lossy());
}

fn asked(request: &str) -> bool {
    guard::check("the running Desktop").is_ok() && instance::ask(request).is_ok()
}

pub fn running() -> bool {
    asked("ping")
}

pub fn show_running() -> bool {
    asked("show")
}

pub fn quick_running() -> bool {
    asked("quick")
}

pub fn quit_running() -> bool {
    asked("quit")
}

pub fn raise_running() -> bool {
    asked("open")
}

pub fn open_running(path: &str) -> bool {
    let path = std::path::absolute(path).map_or_else(|_| path.to_owned(), |path| path.to_string_lossy().into_owned());
    asked(&format!("openFile\t{path}"))
}

pub fn import_totp(uri: &str) -> Result<(), String> {
    guard::check("the running Desktop")?;
    instance::ask(&format!("importTotp\t{uri}")).map_err(|error| error.to_string())
}

pub fn system_dark() -> Option<bool> {
    None
}

pub fn tried_install() -> Option<String> {
    None
}

pub fn newer_install() -> Option<String> {
    None
}

pub fn notify(summary: &str, body: &str) {
    match guard::check("desktop notifications") {
        Ok(()) => cocoa::notify(summary, body, false),
        Err(error) => eprintln!("{error}"),
    }
}

pub fn notify_open(summary: &str, body: &str, _action: &str) {
    match guard::check("desktop notifications") {
        Ok(()) => cocoa::notify(summary, body, true),
        Err(error) => eprintln!("{error}"),
    }
}

pub fn on_vpn() -> bool {
    let mut first = std::ptr::null_mut();
    if unsafe { libc::getifaddrs(&mut first) } != 0 {
        return false;
    }
    let mut found = false;
    let mut next = first;
    while let Some(interface) = unsafe { next.as_ref() } {
        let name = unsafe { CStr::from_ptr(interface.ifa_name) }.to_bytes();
        let family = unsafe { interface.ifa_addr.as_ref() }.map(|address| i32::from(address.sa_family));
        found |= name.starts_with(b"utun") && family == Some(libc::AF_INET) && interface.ifa_flags & libc::IFF_UP as u32 != 0;
        next = interface.ifa_next;
    }
    unsafe { libc::freeifaddrs(first) };
    found
}

pub fn screenshot(_interactive: bool) -> Result<Option<PathBuf>, String> {
    guard::check("the screen capture")?;
    instance::prepare_home().map_err(|error| error.to_string())?;
    let target = tessera_api::home().join(format!("capture-{}.png", std::process::id()));
    let failed = || crate::native::tr("Could not capture the QR code.");
    match cocoa::capture_screen(&target.to_string_lossy()) {
        Capture::Taken => Ok(Some(target)),
        Capture::Cancelled => Ok(None),
        Capture::UseTool => {
            let taken = Command::new("/usr/sbin/screencapture").args(["-i", "-x"]).arg(&target).status().map_err(|_| failed())?;
            if !taken.success() {
                return Err(failed());
            }
            Ok(target.is_file().then_some(target))
        }
        Capture::NotAllowed => Err(crate::native::tr("Allow Tessera to record the screen in the macOS privacy settings, then scan again.")),
        Capture::Failed => Err(failed()),
    }
}

fn parts(window: &str) -> Option<(i32, i64)> {
    let (pid, number) = window.strip_prefix("mac:")?.split_once(':')?;
    Some((pid.parse().ok()?, number.parse().ok()?))
}

pub fn still_active(window: &str) -> bool {
    let (Some((pid, number)), Some([front, _, _, _, windows])) = (parts(window), cocoa::front(false)) else {
        return false;
    };
    if front == window {
        return true;
    }
    let known = KNOWN_WINDOWS.lock().unwrap_or_else(PoisonError::into_inner);
    popup_over(&front, pid, number, &windows, &known) && cocoa::focus_still_in(pid, number)
}

fn popup_over(front: &str, pid: i32, number: i64, windows: &str, known: &str) -> bool {
    let listed = |list: &str, wanted: i64| list.split(',').any(|entry| entry.parse() == Ok(wanted));
    parts(front).is_some_and(|(front_pid, top)| front_pid == pid && !listed(known, top)) && listed(windows, number)
}

pub fn uptime() -> Duration {
    let mut now = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut now) };
    Duration::new(now.tv_sec as u64, now.tv_nsec as u32)
}

pub fn hold_focus(_window: &str) {}

pub fn return_focus(_window: &str) {}

pub fn release_focus() {}

pub fn raise_main() {
    cocoa::activate();
}

pub fn raise_quick() {}

fn with_target(sink: Sink) -> Sink {
    Arc::new(move |event| {
        if matches!(event, Event::Show | Event::Quick) {
            let [window, caption, class, desktop, windows] = cocoa::front(true).unwrap_or_default();
            *KNOWN_WINDOWS.lock().unwrap_or_else(PoisonError::into_inner) = windows;
            sink(Event::Target { window, caption, class, desktop, kind: "window".into() });
        }
        sink(event);
    })
}

extern "C" fn signalled(kind: c_int, text: *const c_char) {
    let Some(sink) = SINK.get() else {
        return;
    };
    let text = unsafe { CStr::from_ptr(text) }.to_string_lossy().into_owned();
    match kind {
        0 => sink(Event::Show),
        1 => sink(Event::Locked),
        2 if OPEN_AFTER_LAUNCH.load(Ordering::SeqCst) && text == "person" => sink(Event::Open(String::new())),
        3 | 7 => sink(Event::Open(String::new())),
        4 => sink(Event::OpenFile(text)),
        5 => sink(Event::ReducedMotion(text == "1")),
        6 if text == "about" => cocoa::about(),
        6 if text == "remove" => {
            if removal::remove() {
                crate::native::ffi::quit();
            }
        }
        6 => sink(Event::Tray(text)),
        _ => {}
    }
}

fn show_first_copy() {
    let request = match OPEN_FILE.lock().unwrap_or_else(PoisonError::into_inner).take() {
        Some(path) => format!("openFile\t{path}"),
        None if OPEN_AFTER_LAUNCH.load(Ordering::SeqCst) => "open".to_owned(),
        None => return,
    };
    let started = Instant::now();
    while !asked(&request) && started.elapsed() < FIRST_COPY_WAIT {
        thread::sleep(POLL);
    }
}

pub struct Desktop {
    _instance: Instance,
    sink: Sink,
}

impl Desktop {
    pub fn start(sink: impl Fn(Event) + Send + Sync + 'static) -> Result<Self, String> {
        guard::check("the Desktop service")?;
        let sink = with_target(Arc::new(sink));
        let instance = Instance::take(sink.clone()).inspect_err(|_| show_first_copy())?;
        if std::env::var_os("TESSERA_SOCKET").is_none()
            && let Err(error) = Service::start()
        {
            eprintln!("{error}");
        }
        let _ = SINK.set(sink.clone());
        permission::remember();
        cocoa::start(signalled);
        browsers::connect();
        Ok(Self { _instance: instance, sink })
    }

    pub fn stop(&self) {
        permission::remember();
        Service::stop();
    }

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

pub fn confirm_quit() -> bool {
    cocoa::confirm_quit(
        &crate::native::tr("Quit Tessera?"),
        &crate::native::tr("Sync and filling in your browsers stop until you open Tessera again."),
        &crate::native::tr("Quit"),
        &crate::native::tr("Cancel"),
        &crate::native::tr("Do not ask again"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_goes_on_under_a_new_popup_but_stops_for_another_window() {
        assert!(popup_over("mac:7:30", 7, 10, "30,10,20", "10,20"), "a suggestion list opened over the window");
        assert!(!popup_over("mac:7:20", 7, 10, "20,10", "10,20"), "the person switched to another window of the same program");
        assert!(!popup_over("mac:8:30", 7, 10, "30", "10,20"), "another program is in front");
        assert!(!popup_over("mac:7:30", 7, 10, "30,20", "10,20"), "the window itself is gone");
    }
}
