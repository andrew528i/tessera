#[cfg(target_os = "linux")]
mod keys;
#[cfg(target_os = "linux")]
mod linux;

#[cfg(target_os = "linux")]
pub use linux::{Desktop, Typer, hand_over, import_totp, newer_install, notify, on_vpn, running, screenshot, show_running};

pub enum Event {
    Show,
    Close,
    Target { window: String, caption: String, class: String, desktop: String },
    ImportTotp(String),
    Locked,
}
