#[cfg(target_os = "linux")]
pub mod atspi;
#[cfg(target_os = "linux")]
pub mod autostart;
#[cfg(target_os = "linux")]
pub mod browsers;
#[cfg(target_os = "linux")]
pub mod camera;
#[cfg(target_os = "linux")]
pub mod file_dialog;
#[cfg(target_os = "linux")]
pub mod guard;
#[cfg(target_os = "linux")]
mod keymap;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub mod shortcut;
#[cfg(target_os = "linux")]
mod typing;
#[cfg(target_os = "linux")]
pub mod x11;

#[cfg(target_os = "linux")]
pub use linux::{
    Desktop, hand_over, hold_focus_on_kwin, import_totp, newer_install, notify, notify_open, on_vpn, open_running, quick_running, raise_on_kwin, raise_quick_on_kwin, raise_running, register_app, release_focus_on_kwin, running,
    screenshot, show_running, still_active, system_dark, tray_action, tried_install, uptime,
};
#[cfg(target_os = "linux")]
pub use typing::Typer;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypeFailure {
    pub message: String,
    pub offer_copy: bool,
    pub focus_lost: bool,
}

impl TypeFailure {
    pub fn stop(message: String) -> Self {
        Self { message, offer_copy: false, focus_lost: false }
    }

    pub fn offer(message: String) -> Self {
        Self { message, offer_copy: true, focus_lost: false }
    }

    pub fn focus_lost(message: String) -> Self {
        Self { message, offer_copy: true, focus_lost: true }
    }
}

pub enum Event {
    Show,
    Quick,
    Close,
    Target { window: String, caption: String, class: String, desktop: String, external: bool },
    ImportTotp(String),
    OpenFile(String),
    Locked,
    Tray(String),
    ShortcutStatus(u64, shortcut::Status),
    Open(String),
    FocusFollowsMouse(bool),
    ReducedMotion(bool),
    SystemDark(Option<bool>),
    QuickDeactivated,
    Activation(String),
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
