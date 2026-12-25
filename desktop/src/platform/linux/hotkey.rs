use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread;

use ashpd::desktop::global_shortcuts::{BindShortcutsOptions, GlobalShortcuts, NewShortcut};
use ashpd::desktop::{CreateSessionOptions, ResponseError};
use futures_lite::StreamExt;
use std::time::Duration;

use crate::platform::shortcut::{Backend, BindError, Capabilities, Combination, Reason, Status, normalize, parse};

const ANSWER_TIMEOUT: Duration = Duration::from_secs(120);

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

pub fn select(portal: bool, session: Session) -> Backend {
    if portal {
        Backend::Portal
    } else if session.x11 {
        Backend::System
    } else {
        Backend::Manual
    }
}

impl Combination {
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

pub fn portal_available() -> bool {
    if super::guard::check("GlobalShortcuts").is_err() {
        return false;
    }
    futures_lite::future::block_on(async {
        let Ok(portal) = GlobalShortcuts::new().await else {
            return false;
        };
        if portal.version() == 0 {
            return false;
        }
        // GlobalShortcuts::new() treats a failed version lookup as version 1,
        // so a session without the portal still looks available. Check the
        // service is actually on the bus before choosing the portal backend.
        let Ok(connection) = zbus::Connection::session().await else {
            return false;
        };
        let reply = connection
            .call_method(
                Some("org.freedesktop.DBus"),
                "/org/freedesktop/DBus",
                Some("org.freedesktop.DBus"),
                "NameHasOwner",
                &("org.freedesktop.portal.Desktop",),
            )
            .await;
        match reply {
            Ok(message) => message.body().deserialize::<bool>().unwrap_or(false),
            Err(_) => false,
        }
    })
}

fn detect() -> Capabilities {
    if portal_available() {
        let configure = futures_lite::future::block_on(async {
            GlobalShortcuts::new().await.map(|portal| portal.version() >= 2).unwrap_or(false)
        });
        return Capabilities { backend: Backend::Portal, configure };
    }
    let backend = select(false, Session::detect());
    Capabilities { backend, configure: false }
}

pub fn capabilities() -> Capabilities {
    static CAPABILITIES: OnceLock<Capabilities> = OnceLock::new();
    *CAPABILITIES.get_or_init(detect)
}

pub fn selected() -> Backend {
    capabilities().backend
}

pub struct Portal {
    running: Arc<AtomicBool>,
}

impl Portal {
    pub fn bind(
        shortcut: &str,
        sink: impl Fn() + Send + Sync + 'static,
        status: impl Fn(Status) + Send + Sync + 'static,
    ) -> Result<Self, BindError> {
        super::guard::check("GlobalShortcuts").map_err(|detail| BindError::new(Reason::Failed, detail))?;
        let combination = parse(shortcut).ok_or_else(|| BindError::new(Reason::Failed, "The shortcut needs Ctrl, Alt or Super and a key"))?;
        let portal = Self { running: Arc::new(AtomicBool::new(true)) };
        let trigger = combination.trigger();
        let running = portal.running.clone();
        let sink: Arc<dyn Fn() + Send + Sync> = Arc::new(sink);
        let status: Arc<dyn Fn(Status) + Send + Sync> = Arc::new(status);
        status(Status::Pending);
        thread::Builder::new()
            .name("tessera-shortcut".into())
            .spawn(move || {
                let bound = futures_lite::future::block_on(run_portal(&trigger, &running, sink, status.clone()));
                if let Err(error) = bound {
                    eprintln!("The global shortcut is not bound: {error}");
                    status(Status::Unbound(Reason::Failed));
                }
            })
            .map_err(|error| BindError::new(Reason::Failed, error.to_string()))?;
        Ok(portal)
    }

    pub fn stop(&self) {
        self.running.store(false, Ordering::SeqCst);
    }
}

fn shortcut_id(trigger: &str) -> String {
    if parse(crate::settings::DEFAULT_SHORTCUT).is_some_and(|default| default.trigger() == trigger) {
        return "toggle".to_owned();
    }
    format!("open-{}", trigger.to_ascii_lowercase().replace('+', "-"))
}

async fn run_portal(trigger: &str, running: &AtomicBool, sink: Arc<dyn Fn() + Send + Sync>, status: Arc<dyn Fn(Status) + Send + Sync>) -> Result<(), String> {
    super::guard::check("GlobalShortcuts")?;
    let portal = GlobalShortcuts::new().await.map_err(|error| error.to_string())?;
    let session = portal.create_session(CreateSessionOptions::default()).await.map_err(|error| error.to_string())?;
    let id = shortcut_id(trigger);
    let shortcut = NewShortcut::new(id.as_str(), "Open Tessera").preferred_trigger(Some(trigger));
    let answer = futures_lite::future::or(async { Some(portal.bind_shortcuts(&session, &[shortcut], None, BindShortcutsOptions::default()).await) }, async {
        let started = std::time::Instant::now();
        while running.load(Ordering::SeqCst) && started.elapsed() < ANSWER_TIMEOUT {
            async_io::Timer::after(Duration::from_millis(200)).await;
        }
        None
    })
    .await;
    let bound = match answer.map(|request| request.and_then(|request| request.response())) {
        Some(Ok(response)) => match response.shortcuts().iter().find(|shortcut| shortcut.id() == id) {
            Some(shortcut) if !shortcut.trigger_description().trim().is_empty() => Ok(shortcut.trigger_description().trim().to_owned()),
            Some(_) => Err(Reason::NoKeys),
            None => Err(Reason::Declined),
        },
        Some(Err(ashpd::Error::Response(ResponseError::Cancelled))) => Err(Reason::Declined),
        Some(Err(ashpd::Error::Response(ResponseError::Other))) => Err(Reason::Failed),
        Some(Err(error)) => {
            let _ = session.close().await;
            return Err(error.to_string());
        }
        None => Err(Reason::NotAnswered),
    };
    let trigger = match bound {
        Ok(trigger) => trigger,
        Err(reason) => {
            if running.load(Ordering::SeqCst) {
                status(Status::Unbound(reason));
            }
            if let Err(error) = session.close().await {
                eprintln!("Cannot close the shortcut session: {error}");
            }
            return Ok(());
        }
    };
    status(Status::Bound(trigger));
    let mut activated = portal.receive_activated().await.map_err(|error| error.to_string())?;
    while running.load(Ordering::SeqCst) {
        let next = futures_lite::future::or(async { activated.next().await.map(Some) }, async {
            while running.load(Ordering::SeqCst) {
                async_io::Timer::after(Duration::from_millis(200)).await;
            }
            Some(None)
        })
        .await;
        match next {
            Some(Some(event)) if event.shortcut_id() == id => sink(),
            Some(Some(_)) => {}
            Some(None) => break,
            None => {
                eprintln!("The desktop ended the global shortcut session");
                status(Status::Unbound(Reason::Stopped));
                break;
            }
        }
    }
    if let Err(error) = session.close().await {
        eprintln!("Cannot close the shortcut session: {error}");
    }
    Ok(())
}

pub fn configure() -> Result<(), String> {
    futures_lite::future::block_on(configure_portal())
}

async fn configure_portal() -> Result<(), String> {
    super::guard::check("GlobalShortcuts")?;
    let portal = GlobalShortcuts::new().await.map_err(|error| error.to_string())?;
    if portal.version() < 2 {
        return Err("This desktop does not offer shortcut settings".to_owned());
    }
    let session = portal.create_session(CreateSessionOptions::default()).await.map_err(|error| error.to_string())?;
    let configured = portal.configure_shortcuts(&session, None, Default::default()).await.map_err(|error| error.to_string());
    let _ = session.close().await;
    configured
}

fn keysym(key: &str) -> Option<u32> {
    let upper = key.to_ascii_uppercase();
    if upper.len() == 1 && upper.chars().next().is_some_and(|character| character.is_ascii_alphanumeric()) {
        return Some(upper.as_bytes()[0] as u32);
    }
    let symbol = match upper.as_str() {
        "SPACE" => 0x0020,
        "RETURN" | "ENTER" => 0xff0d,
        "ESC" | "ESCAPE" => 0xff1b,
        "TAB" => 0xff09,
        "BACKSPACE" => 0xff08,
        "DELETE" => 0xffff,
        "INSERT" => 0xff63,
        "HOME" => 0xff50,
        "END" => 0xff57,
        "PGUP" | "PAGEUP" | "PAGE_UP" => 0xff55,
        "PGDOWN" | "PAGEDOWN" | "PAGE_DOWN" => 0xff56,
        "UP" => 0xff52,
        "DOWN" => 0xff54,
        "LEFT" => 0xff51,
        "RIGHT" => 0xff53,
        "PRINT" => 0xff61,
        _ => {
            if let Some(number) = upper.strip_prefix('F').and_then(|rest| rest.parse::<u8>().ok()).filter(|number| (1..=12).contains(number)) {
                0xffbe + u32::from(number - 1)
            } else {
                return None;
            }
        }
    };
    Some(symbol)
}

pub struct X11Grab {
    running: Arc<AtomicBool>,
    handle: std::sync::Mutex<Option<thread::JoinHandle<()>>>,
}

impl X11Grab {
    pub fn bind(shortcut: &str, sink: impl Fn() + Send + Sync + 'static, failed: impl Fn(Status) + Send + Sync + 'static) -> Result<Self, BindError> {
        super::guard::check("the X11 shortcut grab").map_err(|detail| BindError::new(Reason::Failed, detail))?;
        let combination = parse(shortcut).ok_or_else(|| BindError::new(Reason::Failed, "The shortcut needs Ctrl, Alt or Super and a key"))?;
        let symbol = keysym(&combination.key).ok_or_else(|| BindError::new(Reason::Failed, format!("The shortcut key {} is not supported on X11", combination.key)))?;
        let running = Arc::new(AtomicBool::new(true));
        let flag = running.clone();
        let sink: Arc<dyn Fn() + Send + Sync> = Arc::new(sink);
        let (ready, wait) = std::sync::mpsc::channel::<Result<(), BindError>>();
        let handle = thread::Builder::new()
            .name("tessera-x11-shortcut".into())
            .spawn(move || {
                if let Err(error) = run_x11(&combination, symbol, &flag, sink, &ready) {
                    eprintln!("The global shortcut is not bound: {}", error.detail);
                    if ready.send(Err(error)).is_err() && flag.load(Ordering::SeqCst) {
                        failed(Status::Unbound(Reason::Failed));
                    }
                }
            })
            .map_err(|error| BindError::new(Reason::Failed, error.to_string()))?;
        match wait.recv_timeout(Duration::from_secs(5)) {
            Ok(Ok(())) => Ok(Self { running, handle: std::sync::Mutex::new(Some(handle)) }),
            Ok(Err(error)) => {
                running.store(false, Ordering::SeqCst);
                let _ = handle.join();
                Err(error)
            }
            Err(_) => {
                running.store(false, Ordering::SeqCst);
                let _ = handle.join();
                Err(BindError::new(Reason::Failed, "The X11 connection did not answer"))
            }
        }
    }

    pub fn stop(&self) {
        self.running.store(false, Ordering::SeqCst);
        if let Some(handle) = self.handle.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take() {
            let _ = handle.join();
        }
    }
}

fn run_x11(
    combination: &Combination,
    symbol: u32,
    running: &AtomicBool,
    sink: Arc<dyn Fn() + Send + Sync>,
    ready: &std::sync::mpsc::Sender<Result<(), BindError>>,
) -> Result<(), BindError> {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{ConnectionExt, GrabMode, ModMask};
    use x11rb::protocol::Event;
    let (connection, screen_number) = x11rb::connect(None).map_err(|error| BindError::new(Reason::Failed, error.to_string()))?;
    let setup = connection.setup();
    let screen = &setup.roots[screen_number];
    let root = screen.root;
    let count = u32::from(setup.max_keycode - setup.min_keycode) + 1;
    let mapping = connection
        .get_keyboard_mapping(setup.min_keycode, count as u8)
        .map_err(|error| BindError::new(Reason::Failed, error.to_string()))?
        .reply()
        .map_err(|error| BindError::new(Reason::Failed, error.to_string()))?;
    let per = usize::from(mapping.keysyms_per_keycode).max(1);
    let keycode = mapping
        .keysyms
        .chunks(per)
        .enumerate()
        .find(|(_, keysyms)| keysyms.contains(&symbol))
        .map(|(index, _)| setup.min_keycode + index as u8)
        .or_else(|| us_keycode(&combination.key))
        .ok_or_else(|| BindError::new(Reason::Failed, "The chosen key is not on the keyboard"))?;
    let mut mods = 0u16;
    if combination.meta {
        mods |= u16::from(ModMask::M4);
    }
    if combination.ctrl {
        mods |= u16::from(ModMask::CONTROL);
    }
    if combination.alt {
        mods |= u16::from(ModMask::M1);
    }
    if combination.shift {
        mods |= u16::from(ModMask::SHIFT);
    }
    let locks = [0u16, 2, 16, 8, 128, 2 | 16, 2 | 8, 16 | 8, 2 | 16 | 8];
    for extra in locks {
        connection
            .grab_key(false, root, (mods | extra).into(), keycode, GrabMode::ASYNC, GrabMode::ASYNC)
            .map_err(|error| BindError::new(Reason::Failed, error.to_string()))?
            .check()
            .map_err(|error| BindError::new(Reason::Conflict, format!("Another program already holds this shortcut ({error})")))?;
    }
    connection.flush().map_err(|error| BindError::new(Reason::Failed, error.to_string()))?;
    let _ = ready.send(Ok(()));
    while running.load(Ordering::SeqCst) {
        match connection.poll_for_event() {
            Ok(Some(Event::KeyPress(event))) if event.detail == keycode && (u16::from(event.state) & mods) == mods => sink(),
            Ok(_) => thread::sleep(Duration::from_millis(15)),
            Err(error) => return Err(BindError::new(Reason::Failed, error.to_string())),
        }
    }
    for extra in locks {
        let _ = connection.ungrab_key(keycode, root, (mods | extra).into());
    }
    let _ = connection.flush();
    Ok(())
}

fn us_keycode(key: &str) -> Option<u8> {
    let us = super::keymap::Table::compile(&super::keymap::Layout::new("us", ""), "pc105", "")?;
    let name = if key.chars().count() == 1 { key.to_ascii_lowercase() } else { key.to_owned() };
    u8::try_from(us.plain_key(&name)? + 8).ok()
}

pub enum Binding {
    Portal(Portal),
    X11(X11Grab),
}

impl Binding {
    pub fn bind(
        shortcut: &str,
        sink: impl Fn() + Send + Sync + 'static,
        status: impl Fn(Status) + Send + Sync + 'static,
    ) -> Result<Self, BindError> {
        match selected() {
            Backend::Portal => Portal::bind(shortcut, sink, status).map(Binding::Portal),
            Backend::System => {
                let status = Arc::new(status);
                let failed = status.clone();
                X11Grab::bind(shortcut, sink, move |change| failed(change)).map(|grab| {
                    status(Status::Bound(normalize(shortcut).unwrap_or_else(|| shortcut.to_owned())));
                    Binding::X11(grab)
                })
            }
            Backend::Manual => Err(BindError::new(Reason::Failed, "This desktop has no global shortcut service")),
        }
    }

    pub fn stop(&self) {
        match self {
            Binding::Portal(portal) => portal.stop(),
            Binding::X11(grab) => grab.stop(),
        }
    }

}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_shortcut_and_its_portal_trigger() {
        let combination = parse("Super+Shift+P").unwrap();
        assert!(combination.meta && combination.shift && combination.key == "P");
        assert_eq!(combination.trigger(), "LOGO+SHIFT+P");
        assert_eq!(parse("Ctrl+Alt+Shift+P").unwrap().trigger(), "CTRL+ALT+SHIFT+P");
        assert_eq!(shortcut_id("LOGO+SHIFT+P"), "toggle", "the default keeps the id the desktop already knows");
        assert_eq!(shortcut_id("LOGO+ALT+K"), "open-logo-alt-k", "a changed shortcut is a new desktop shortcut, so the desktop applies the new keys");
    }

    #[test]
    fn the_portal_is_preferred_and_without_it_the_user_binds_the_command() {
        let wayland = Session { wayland: true, x11: false };
        let x11 = Session { wayland: false, x11: true };
        assert_eq!(select(true, wayland), Backend::Portal);
        assert_eq!(select(true, x11), Backend::Portal);
        assert_eq!(select(false, wayland), Backend::Manual);
        assert_eq!(select(false, x11), Backend::System);
    }

    #[test]
    fn x11_grab_receives_the_shortcut_under_a_real_display() {
        use x11rb::connection::Connection;
        use x11rb::protocol::xproto::ConnectionExt;
        use std::sync::atomic::AtomicUsize;
        use x11rb::protocol::xtest::ConnectionExt as XtestExt;
        if std::env::var_os("DISPLAY").is_none() || x11rb::connect(None).is_err() {
            return;
        }
        let hits = Arc::new(AtomicUsize::new(0));
        let counter = hits.clone();
        let grab = X11Grab::bind(
            "Super+P",
            move || {
                counter.fetch_add(1, Ordering::SeqCst);
            },
            |_| {},
        )
        .expect("the X11 shortcut binds");
        let (connection, screen) = x11rb::connect(None).expect("an X11 connection");
        let setup = connection.setup();
        let root = setup.roots[screen].root;
        let count = u32::from(setup.max_keycode - setup.min_keycode) + 1;
        let mapping = connection.get_keyboard_mapping(setup.min_keycode, count as u8).unwrap().reply().unwrap();
        let per = usize::from(mapping.keysyms_per_keycode);
        let keycode_for = |symbol: u32| -> u8 {
            mapping
                .keysyms
                .chunks(per)
                .enumerate()
                .find(|(_, keysyms)| keysyms.contains(&symbol))
                .map(|(index, _)| setup.min_keycode + index as u8)
                .expect("the key is mapped")
        };
        let (super_key, p_key) = (keycode_for(0xffeb), keycode_for(0x50));
        for (kind, key) in [(2u8, super_key), (2, p_key), (3, p_key), (3, super_key)] {
            connection.xtest_fake_input(kind, key, 0, root, 0, 0, 0).unwrap().check().unwrap();
        }
        connection.flush().unwrap();
        for _ in 0..100 {
            if hits.load(Ordering::SeqCst) > 0 {
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
        grab.stop();
        assert!(hits.load(Ordering::SeqCst) >= 1, "the sink sees Super+P");
    }

    #[test]
    fn a_shortcut_key_missing_from_a_cyrillic_only_keymap_is_bound_where_it_sits_on_a_us_keyboard() {
        assert_eq!(us_keycode("P"), Some(33));
        assert_eq!(us_keycode("Space"), Some(65));
        assert_eq!(us_keycode("F5"), Some(71));
        assert_eq!(us_keycode("Return"), Some(36));
    }

    #[test]
    fn x11_keysyms_cover_letters_and_named_keys() {
        assert_eq!(keysym("P"), Some(0x50));
        assert_eq!(keysym("Return"), Some(0xff0d));
        assert_eq!(keysym("F5"), Some(0xffc2));
        assert_eq!(keysym("Unicorns"), None);
    }
}
