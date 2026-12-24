pub use super::system::hotkey::{Binding, capabilities, configure};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backend {
    Portal,
    System,
    Manual,
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    Declined,
    Conflict,
    Failed,
    NotAnswered,
    NoKeys,
    Stopped,
}

impl Reason {
    pub fn code(self) -> &'static str {
        match self {
            Reason::Declined => "declined",
            Reason::Conflict => "conflict",
            Reason::Failed => "failed",
            Reason::NotAnswered => "unanswered",
            Reason::NoKeys => "nokeys",
            Reason::Stopped => "stopped",
        }
    }
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Pending,
    Bound(String),
    Unbound(Reason),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BindError {
    pub reason: Reason,
    pub detail: String,
}

impl BindError {
    pub fn new(reason: Reason, detail: impl Into<String>) -> Self {
        Self { reason, detail: detail.into() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capabilities {
    pub backend: Backend,
    pub configure: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Combination {
    pub meta: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub key: String,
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
            "ctrl" | "control" | "primary" | "ctrl_l" | "ctrl_r" => combination.ctrl = true,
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
            parts.push("Super".to_owned());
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
}

pub fn normalize(text: &str) -> Option<String> {
    parse(text).map(|combination| combination.normalize())
}

pub fn display_trigger(description: &str) -> Option<String> {
    let description = description.trim();
    if let Some(shown) = normalize(description) {
        return Some(shown);
    }
    let mut rest = description.rsplit(' ').next().unwrap_or(description);
    let mut parts = Vec::new();
    while let Some(after) = rest.strip_prefix('<') {
        let (modifier, tail) = after.split_once('>')?;
        parts.push(modifier);
        rest = tail;
    }
    parts.push(rest);
    normalize(&parts.join("+"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_are_normalized_to_one_spelling() {
        assert_eq!(normalize("Super+P").as_deref(), Some("Super+P"));
        assert_eq!(normalize("meta+p").as_deref(), Some("Super+P"));
        assert_eq!(normalize("Ctrl+Alt+t").as_deref(), Some("Ctrl+Alt+T"));
        assert_eq!(normalize("shift+control+alt+F5").as_deref(), Some("Ctrl+Alt+Shift+F5"));
        assert_eq!(normalize("Super+Space").as_deref(), Some("Super+Space"));
        assert_eq!(normalize("Alt+Print").as_deref(), Some("Alt+Print"));
        assert_eq!(normalize("Ctrl+Return").as_deref(), Some("Ctrl+Return"));
        assert_eq!(normalize("Ctrl+P").as_deref(), Some("Ctrl+P"));
    }

    #[test]
    fn the_default_does_not_collide_with_desktop_defaults() {
        for taken in ["Super+P", "Super+Space", "Super+Tab", "Super+Home", "Super+D", "Super+End"] {
            assert_ne!(normalize(taken), normalize(crate::settings::DEFAULT_SHORTCUT));
        }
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
}
