pub mod shortcut;

#[cfg(target_os = "linux")]
#[path = "linux/mod.rs"]
mod system;
#[cfg(windows)]
#[path = "windows/mod.rs"]
mod system;
#[cfg(target_os = "macos")]
#[path = "macos/mod.rs"]
mod system;

use std::sync::{Arc, OnceLock};

pub use system::{
    DEFAULT_SHORTCUT, Desktop, Typer, autostart, browser_apps, cache_dir, camera, config_dir, confirm_quit, file_dialog, guard, hold_focus, import_totp, newer_install, notify, notify_open, on_vpn, open_permission, open_running,
    permissions, quick_running, quit_running, raise_main, raise_quick, raise_running, register_app, release_focus, return_focus, running, screenshot, show_running, still_active, system_dark, tried_install, uptime,
};

#[cfg(target_os = "linux")]
pub use system::{default_shortcut, super_is_held};

#[cfg(not(target_os = "linux"))]
pub fn super_is_held() -> bool {
    false
}

#[cfg(not(target_os = "linux"))]
pub fn default_shortcut() -> &'static str {
    DEFAULT_SHORTCUT
}

type Sink = Arc<dyn Fn(Event) + Send + Sync>;

static SINK: OnceLock<Sink> = OnceLock::new();

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypeFailure {
    pub message: String,
    pub offer_copy: bool,
    pub permission: bool,
    pub focus_lost: bool,
}

impl TypeFailure {
    pub fn stop(message: String) -> Self {
        Self { message, offer_copy: false, permission: false, focus_lost: false }
    }

    pub fn offer(message: String) -> Self {
        Self { message, offer_copy: true, permission: false, focus_lost: false }
    }

    #[cfg(target_os = "macos")]
    pub fn permission(message: String) -> Self {
        Self { message, offer_copy: true, permission: true, focus_lost: false }
    }

    pub fn window_changed() -> Self {
        Self { message: crate::native::tr("Window changed during Auto-Type. Typing stopped."), offer_copy: true, permission: false, focus_lost: true }
    }
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub enum Event {
    Show,
    Quick,
    Close,
    Quit,
    Target { window: String, caption: String, class: String, desktop: String, kind: String },
    ImportTotp(String),
    OpenFile(String),
    Locked,
    Tray(String),
    ShortcutStatus(u64, shortcut::Status),
    Open(String),
    FocusPolicy { policy: String, reports_focus: bool },
    ReducedMotion(bool),
    SystemDark(Option<bool>),
    QuickDeactivated,
    #[cfg_attr(target_os = "linux", allow(dead_code))]
    TypingAllowed,
    Activation(String),
}

pub fn typeable(character: char) -> bool {
    character == '\n' || character == '\t' || !character.is_control()
}

pub fn tray_action(id: &str) {
    if let Some(sink) = SINK.get() {
        sink(Event::Tray(id.to_owned()));
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_characters_are_refused_rather_than_typed_as_keys() {
        assert!(typeable('\n') && typeable('\t') && typeable('a') && typeable('я') && typeable('€'));
        assert!(!typeable('\u{0000}') && !typeable('\u{0007}') && !typeable('\u{007f}') && !typeable('\u{0085}'));
    }
}
