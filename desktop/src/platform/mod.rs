#[cfg(target_os = "linux")]
pub mod autostart;
#[cfg(target_os = "linux")]
pub mod file_dialog;
#[cfg(target_os = "linux")]
pub mod guard;
#[cfg(target_os = "linux")]
mod keys;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub mod shortcut;

#[cfg(target_os = "linux")]
pub use linux::{
    Desktop, Typer, hand_over, import_totp, newer_install, notify, on_vpn, open_running, raise_on_kwin, raise_running, register_app, running, screenshot, show_running, tray_action,
};

pub enum Event {
    Show,
    Close,
    Target { window: String, caption: String, class: String, desktop: String },
    ImportTotp(String),
    OpenFile(String),
    Locked,
    Tray(String),
    Open(String),
    FocusFollowsMouse(bool),
    QuickDeactivated,
}

pub fn tray_available() -> bool {
    if guard::check("the tray watcher").is_err() {
        return false;
    }
    crate::native::ffi::tray_available()
}

pub fn tray_show(labels: &str, tooltip: &str, icon_state: i32) {
    if guard::check("the tray watcher").is_err() {
        return;
    }
    crate::native::ffi::tray_show(&crate::native::QString::from(labels), &crate::native::QString::from(tooltip), icon_state);
}

pub fn tray_hide() {
    if guard::check("the tray watcher").is_err() {
        return;
    }
    crate::native::ffi::tray_hide();
}
