#[cfg(target_os = "linux")]
pub mod autostart;
#[cfg(target_os = "linux")]
mod keys;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub mod shortcut;

#[cfg(target_os = "linux")]
pub use linux::{
    Desktop, Typer, focus_loss_is_explicit, hand_over, import_totp, newer_install, notify, on_vpn, open_running, register_app, running,
    screenshot, show_running, tray_action,
};

pub enum Event {
    Show,
    Close,
    Target { window: String, caption: String, class: String, desktop: String },
    ImportTotp(String),
    OpenFile(String),
    Locked,
    Tray(String),
    PointerPress,
}

pub fn tray_available() -> bool {
    crate::native::ffi::tray_available()
}

pub fn tray_show(labels: &str, tooltip: &str, icon_state: i32) {
    crate::native::ffi::tray_show(&crate::native::QString::from(labels), &crate::native::QString::from(tooltip), icon_state);
}

pub fn tray_hide() {
    crate::native::ffi::tray_hide();
}
