use super::cocoa::{self, Bound};
use crate::platform::shortcut::{Backend, BindError, Capabilities, Reason, Status, normalize, parse};

pub fn capabilities() -> Capabilities {
    Capabilities { backend: Backend::System, configure: false }
}

pub fn configure() -> Result<(), String> {
    Err("macOS has no shortcut settings for this program".to_owned())
}

pub struct Binding;

impl Binding {
    pub fn bind(shortcut: &str, _sink: impl Fn() + Send + Sync + 'static, status: impl Fn(Status) + Send + Sync + 'static) -> Result<Self, BindError> {
        super::guard::check("the global shortcut").map_err(|detail| BindError::new(Reason::Failed, detail))?;
        let combination = parse(shortcut).ok_or_else(|| BindError::new(Reason::Failed, "The shortcut needs Ctrl, Alt or Super and a key"))?;
        match cocoa::bind(&combination.key, combination.meta, combination.ctrl, combination.alt, combination.shift) {
            Bound::Yes => {
                status(Status::Bound(normalize(shortcut).unwrap_or_else(|| shortcut.to_owned())));
                Ok(Self)
            }
            Bound::Taken => Err(BindError::new(Reason::Conflict, "macOS or another program already holds this shortcut")),
            Bound::NoKey => Err(BindError::new(Reason::Failed, format!("The key {} is not on this keyboard", combination.key))),
            Bound::Failed => Err(BindError::new(Reason::Failed, "macOS did not register the shortcut")),
        }
    }

    pub fn stop(&self) {
        cocoa::unbind();
    }
}
