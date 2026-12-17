use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;

use ashpd::desktop::global_shortcuts::{BindShortcutsOptions, GlobalShortcuts, NewShortcut};
use ashpd::desktop::{CreateSessionOptions, ResponseError};
use futures_lite::StreamExt;

pub const SHORTCUT_ID: &str = "toggle";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backend {
    Portal,
    Manual,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Combination {
    pub meta: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub key: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Session {
    pub wayland: bool,
    pub x11: bool,
}

impl Session {
    pub fn detect() -> Self {
        let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|value| !value.is_empty());
        let x11 = std::env::var_os("DISPLAY").is_some_and(|value| !value.is_empty());
        Self { wayland, x11 }
    }
}

pub fn select(portal: bool, _session: Session) -> Backend {
    if portal { Backend::Portal } else { Backend::Manual }
}

fn key_name(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    let upper = raw.to_ascii_uppercase();
    if upper.len() == 1 && upper.chars().next().is_some_and(|character| character.is_ascii_alphanumeric()) {
        return Some(upper);
    }
    let named = match upper.as_str() {
        "SPACE" => "Space",
        "ESC" | "ESCAPE" => "Escape",
        "TAB" => "Tab",
        "RETURN" | "ENTER" => "Return",
        "BACKSPACE" => "Backspace",
        "DELETE" | "DEL" => "Delete",
        "INSERT" | "INS" => "Insert",
        "HOME" => "Home",
        "END" => "End",
        "PGUP" | "PAGEUP" | "PAGE_UP" => "PageUp",
        "PGDOWN" | "PAGEDOWN" | "PAGE_DOWN" => "PageDown",
        "UP" => "Up",
        "DOWN" => "Down",
        "LEFT" => "Left",
        "RIGHT" => "Right",
        "PRINT" => "Print",
        _ => {
            if let Some(rest) = upper.strip_prefix('F')
                && let Ok(number) = rest.parse::<u8>()
                && (1..=12).contains(&number)
            {
                return Some(format!("F{number}"));
            }
            return None;
        }
    };
    Some(named.to_owned())
}

pub fn parse(text: &str) -> Option<Combination> {
    let parts: Vec<&str> = text.split('+').map(str::trim).filter(|part| !part.is_empty()).collect();
    let (key, modifiers) = parts.split_last()?;
    let mut combination = Combination { meta: false, ctrl: false, alt: false, shift: false, key: key_name(key)? };
    for modifier in modifiers {
        match modifier.to_ascii_lowercase().as_str() {
            "meta" | "super" | "super_l" | "super_r" | "mod4" | "win" | "logo" | "cmd" => combination.meta = true,
            "ctrl" | "control" | "ctrl_l" | "ctrl_r" => combination.ctrl = true,
            "alt" | "alt_l" | "alt_r" | "option" => combination.alt = true,
            "shift" | "shift_l" | "shift_r" => combination.shift = true,
            _ => return None,
        }
    }
    if !combination.meta && !combination.ctrl && !combination.alt {
        return None;
    }
    Some(combination)
}

impl Combination {
    pub fn normalize(&self) -> String {
        let mut parts = Vec::new();
        if self.meta {
            parts.push("Meta".to_owned());
        }
        if self.ctrl {
            parts.push("Ctrl".to_owned());
        }
        if self.alt {
            parts.push("Alt".to_owned());
        }
        if self.shift {
            parts.push("Shift".to_owned());
        }
        parts.push(self.key.clone());
        parts.join("+")
    }

    pub fn trigger(&self) -> String {
        let mut parts = Vec::new();
        if self.meta {
            parts.push("LOGO".to_owned());
        }
        if self.ctrl {
            parts.push("CTRL".to_owned());
        }
        if self.alt {
            parts.push("ALT".to_owned());
        }
        if self.shift {
            parts.push("SHIFT".to_owned());
        }
        parts.push(self.key.clone());
        parts.join("+")
    }
}

pub fn normalize(text: &str) -> Option<String> {
    parse(text).map(|combination| combination.normalize())
}

pub fn portal_available() -> bool {
    futures_lite::future::block_on(async {
        let Ok(portal) = GlobalShortcuts::new().await else {
            return false;
        };
        portal.version() > 0
    })
}

pub fn selected() -> Backend {
    select(portal_available(), Session::detect())
}

pub struct Portal {
    running: Arc<AtomicBool>,
}

impl Portal {
    pub fn bind(shortcut: &str, sink: impl Fn() + Send + Sync + 'static) -> Result<Self, String> {
        let combination = parse(shortcut).ok_or_else(|| "The shortcut needs Ctrl, Alt or Meta and a key".to_owned())?;
        let portal = Self { running: Arc::new(AtomicBool::new(true)) };
        let trigger = combination.trigger();
        let running = portal.running.clone();
        let sink: Arc<dyn Fn() + Send + Sync> = Arc::new(sink);
        thread::Builder::new()
            .name("tessera-shortcut".into())
            .spawn(move || {
                let bound = futures_lite::future::block_on(run_portal(&trigger, &running, sink));
                if let Err(error) = bound {
                    eprintln!("The global shortcut is not bound: {error}");
                }
            })
            .map_err(|error| error.to_string())?;
        Ok(portal)
    }

    pub fn stop(&self) {
        self.running.store(false, Ordering::SeqCst);
    }

    pub fn configure(&self) -> Result<(), String> {
        futures_lite::future::block_on(configure_portal())
    }
}

async fn run_portal(trigger: &str, running: &AtomicBool, sink: Arc<dyn Fn() + Send + Sync>) -> Result<(), String> {
    let portal = GlobalShortcuts::new().await.map_err(|error| error.to_string())?;
    let session = portal.create_session(CreateSessionOptions::default()).await.map_err(|error| error.to_string())?;
    let shortcut = NewShortcut::new(SHORTCUT_ID, "Open Tessera").preferred_trigger(Some(trigger));
    let request = portal
        .bind_shortcuts(&session, &[shortcut], None, BindShortcutsOptions::default())
        .await
        .map_err(|error| error.to_string())?;
    match request.response() {
        Ok(_) => {}
        Err(ashpd::Error::Response(ResponseError::Cancelled)) => return Ok(()),
        Err(error) => return Err(error.to_string()),
    }
    let mut activated = portal.receive_activated().await.map_err(|error| error.to_string())?;
    while running.load(Ordering::SeqCst) {
        let next = futures_lite::future::or(
            async { activated.next().await },
            async {
                while running.load(Ordering::SeqCst) {
                    async_io::Timer::after(std::time::Duration::from_millis(200)).await;
                }
                None
            },
        )
        .await;
        match next {
            Some(event) if event.shortcut_id() == SHORTCUT_ID => sink(),
            Some(_) => {}
            None => break,
        }
    }
    if let Err(error) = session.close().await {
        eprintln!("Cannot close the shortcut session: {error}");
    }
    Ok(())
}

async fn configure_portal() -> Result<(), String> {
    let portal = GlobalShortcuts::new().await.map_err(|error| error.to_string())?;
    let session = portal.create_session(CreateSessionOptions::default()).await.map_err(|error| error.to_string())?;
    let request = portal
        .list_shortcuts(&session, Default::default())
        .await
        .map_err(|error| error.to_string())?;
    request.response().map_err(|error| error.to_string())?;
    let configured = portal.configure_shortcuts(&session, None, Default::default()).await.map_err(|error| error.to_string());
    let _ = session.close().await;
    configured
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_are_normalized_to_one_spelling() {
        assert_eq!(normalize("Super+P").as_deref(), Some("Meta+P"));
        assert_eq!(normalize("meta+p").as_deref(), Some("Meta+P"));
        assert_eq!(normalize("Ctrl+Alt+t").as_deref(), Some("Ctrl+Alt+T"));
        assert_eq!(normalize("shift+control+alt+F5").as_deref(), Some("Ctrl+Alt+Shift+F5"));
        assert_eq!(normalize("Super+Space").as_deref(), Some("Meta+Space"));
        assert_eq!(normalize("Alt+Print").as_deref(), Some("Alt+Print"));
        assert_eq!(normalize("Ctrl+Return").as_deref(), Some("Ctrl+Return"));
        assert_eq!(normalize("Ctrl+P").as_deref(), Some("Ctrl+P"));
    }

    #[test]
    fn the_default_shortcut_and_its_portal_trigger() {
        let combination = parse("Super+P").unwrap();
        assert!(combination.meta && combination.key == "P");
        assert_eq!(combination.trigger(), "LOGO+P");
        assert_eq!(parse("Ctrl+Alt+Shift+P").unwrap().trigger(), "CTRL+ALT+SHIFT+P");
    }

    #[test]
    fn unusable_combinations_are_refused() {
        assert_eq!(normalize(""), None);
        assert_eq!(normalize("P"), None, "a bare key would swallow the keyboard");
        assert_eq!(normalize("Shift+P"), None);
        assert_eq!(normalize("Super+"), None);
        assert_eq!(normalize("Super+Hyper+P"), None);
        assert_eq!(normalize("Ctrl+Unicorns"), None);
        assert_eq!(normalize("Ctrl+F13"), None);
    }

    #[test]
    fn the_portal_is_preferred_and_without_it_the_user_binds_the_command() {
        let wayland = Session { wayland: true, x11: false };
        let x11 = Session { wayland: false, x11: true };
        assert_eq!(select(true, wayland), Backend::Portal);
        assert_eq!(select(true, x11), Backend::Portal);
        assert_eq!(select(false, wayland), Backend::Manual);
        assert_eq!(select(false, x11), Backend::Manual);
    }
}
