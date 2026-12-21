use std::collections::HashMap;
use std::fs;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::thread;
use std::time::Duration;

use ashpd::desktop::remote_desktop::{DeviceType, KeyState, RemoteDesktop, SelectDevicesOptions, StartOptions};
use ashpd::desktop::screenshot::Screenshot;
use ashpd::desktop::{CreateSessionOptions, PersistMode, ResponseError};
use futures_lite::{StreamExt, future};
use zbus::message::Type as MessageType;
use zbus::zvariant::Variant;
use zbus::{Connection, MatchRule, MessageStream};
use zeroize::Zeroizing;

use super::Event;
use super::keys::{keysym, supported};

const SERVICE: &str = "dev.panzer.tessera.Desktop";
const PATH: &str = "/Desktop";
const SERVICE_FILE: &str = "dbus-1/services/dev.panzer.tessera.Desktop.service";
const KWIN_SCRIPT: &str = include_str!("../../data/kwin-target.js");
const KWIN_SCRIPT_NAME: &str = "tessera-desktop-target";
const KWIN_RAISE: &str = include_str!("../../data/kwin-raise.js");
const KWIN_RAISE_NAME: &str = "tessera-desktop-raise";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
const KEY_PAUSE: Duration = Duration::from_millis(25);
const SETTLE: Duration = Duration::from_millis(100);
const LINGER: Duration = Duration::from_millis(500);
const SCREEN_LOCKS: [&str; 3] = ["org.freedesktop.ScreenSaver", "org.kde.screensaver", "org.gnome.ScreenSaver"];

type Sink = Arc<dyn Fn(Event) + Send + Sync>;

pub fn register_app() {
    if let Err(error) = super::guard::check("the desktop portal registration") {
        eprintln!("{error}");
        return;
    }
    let registered = future::block_on(async {
        let app = ashpd::AppID::try_from(SERVICE).map_err(|error| error.to_string())?;
        ashpd::register_host_app(app).await.map_err(|error| error.to_string())
    });
    if let Err(error) = registered {
        eprintln!("The desktop portal cannot tell Tessera apart from other apps: {error}");
    }
}

pub fn running() -> bool {
    if super::guard::check("the running Desktop service").is_err() {
        return false;
    }
    future::block_on(async { owned(&Connection::session().await?).await }).unwrap_or(false)
}

pub fn show_running() -> bool {
    if super::guard::check("the running Desktop service").is_err() {
        return false;
    }
    future::block_on(async {
        let connection = Connection::session().await?;
        if !owned(&connection).await? {
            return Ok(false);
        }
        connection.call_method(Some(SERVICE), PATH, Some(SERVICE), "show", &()).await?;
        zbus::Result::Ok(true)
    })
    .unwrap_or(false)
}

pub fn raise_running() -> bool {
    if super::guard::check("the running Desktop service").is_err() {
        return false;
    }
    future::block_on(async {
        let connection = Connection::session().await?;
        if !owned(&connection).await? {
            return Ok(false);
        }
        let token = std::env::var("XDG_ACTIVATION_TOKEN").unwrap_or_default();
        if let Err(error) = connection.call_method(Some(SERVICE), PATH, Some(SERVICE), "open", &(token,)).await {
            eprintln!("The running Tessera did not open its window: {error}");
        }
        zbus::Result::Ok(true)
    })
    .unwrap_or(false)
}

pub fn open_running(path: &str) -> bool {
    if super::guard::check("the running Desktop service").is_err() {
        return false;
    }
    future::block_on(async {
        let connection = Connection::session().await?;
        if !owned(&connection).await? {
            return Ok(false);
        }
        if let Err(error) = connection.call_method(Some(SERVICE), PATH, Some(SERVICE), "openFile", &(path,)).await {
            eprintln!("The running Tessera did not accept the file ({error}); showing its window");
            connection.call_method(Some(SERVICE), PATH, Some(SERVICE), "show", &()).await?;
        }
        zbus::Result::Ok(true)
    })
    .unwrap_or(false)
}

async fn owned(connection: &Connection) -> zbus::Result<bool> {
    let reply = connection
        .call_method(Some("org.freedesktop.DBus"), "/org/freedesktop/DBus", Some("org.freedesktop.DBus"), "NameHasOwner", &(SERVICE,))
        .await?;
    reply.body().deserialize()
}

pub fn import_totp(uri: &str) -> Result<(), String> {
    super::guard::check("the running Desktop service")?;
    future::block_on(async {
        let connection = Connection::session().await?;
        connection.call_method(Some(SERVICE), PATH, Some(SERVICE), "importTotp", &(uri,)).await
    })
    .map(drop)
    .map_err(|error| error.to_string())
}

pub fn hand_over() {
    if let Err(error) = super::guard::check("the running Desktop service") {
        eprintln!("{error}");
        return;
    }
    let reloaded = future::block_on(async {
        let connection = Connection::session().await?;
        connection.call_method(Some("org.freedesktop.DBus"), "/org/freedesktop/DBus", Some("org.freedesktop.DBus"), "ReloadConfig", &()).await
    });
    if let Err(error) = reloaded {
        eprintln!("Cannot ask D-Bus to reload its services: {error}");
    }
}

pub fn newer_install() -> Option<String> {
    let own = std::env::current_exe().ok()?;
    let share = own.parent()?.parent()?.join("share");
    let directories = std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    let installed = directories
        .split(':')
        .filter(|directory| !same(Path::new(directory), &share))
        .find_map(|directory| fs::read_to_string(Path::new(directory).join(SERVICE_FILE)).ok())?;
    let program = program(&installed)?;
    (!same_package(Path::new(program), &own)).then(|| program.to_owned())
}

fn same_package(program: &Path, own: &Path) -> bool {
    program.parent().zip(own.parent()).is_some_and(|(theirs, ours)| same(theirs, ours))
}

fn program(service: &str) -> Option<&str> {
    service
        .lines()
        .find_map(|line| line.split_once('=').filter(|(key, _)| key.trim() == "Exec").and_then(|(_, value)| value.split_whitespace().next()))
}

pub fn notify(message: &str) {
    if let Err(error) = super::guard::check("desktop notifications") {
        eprintln!("{error}");
        return;
    }
    let sent = future::block_on(async {
        let connection = Connection::session().await?;
        let hints: HashMap<&str, Variant<'_>> = HashMap::new();
        connection
            .call_method(
                Some("org.freedesktop.Notifications"),
                "/org/freedesktop/Notifications",
                Some("org.freedesktop.Notifications"),
                "Notify",
                &("Tessera", 0u32, SERVICE, "Tessera", message, Vec::<&str>::new(), hints, -1i32),
            )
            .await
    });
    if let Err(error) = sent {
        eprintln!("{message} ({error})");
    }
}

pub fn on_vpn() -> bool {
    let Ok(interfaces) = fs::read_dir("/sys/class/net") else {
        return false;
    };
    interfaces.flatten().any(|interface| {
        let read = |name: &str| fs::read_to_string(interface.path().join(name)).unwrap_or_default();
        read("type").trim() == "65534" && read("operstate").trim() != "down"
    })
}

pub fn screenshot(interactive: bool) -> Result<Option<PathBuf>, String> {
    super::guard::check("the screen capture portal")?;
    let taken = future::block_on(async { Screenshot::request().interactive(interactive).modal(true).send().await?.response() });
    match taken {
        Ok(screenshot) => url::Url::parse(screenshot.uri().as_str())
            .ok()
            .and_then(|address| address.to_file_path().ok())
            .map(Some)
            .ok_or_else(|| crate::native::tr("The screen capture is empty.")),
        Err(ashpd::Error::Response(ResponseError::Cancelled)) if interactive => Ok(None),
        Err(error) => {
            eprintln!("Screenshot failed: {error}");
            Err(crate::native::tr("Could not capture the QR code."))
        }
    }
}

static TRAY_SINK: OnceLock<Sink> = OnceLock::new();

pub fn tray_action(id: &str) {
    if let Some(sink) = TRAY_SINK.get() {
        sink(Event::Tray(id.to_owned()));
    }
}

pub struct Desktop {
    _connection: Connection,
    windows: bool,
}

impl Desktop {
    pub fn start(sink: impl Fn(Event) + Send + Sync + 'static) -> Result<Self, String> {
        super::guard::check("the Desktop service")?;
        let sink: Sink = Arc::new(sink);
        let service = Service { sink: sink.clone() };
        let connection = future::block_on(zbus::connection::Builder::session().name(SERVICE).serve_at(PATH, service).build())
            .map_err(|error| format!("Cannot register the {SERVICE} service: {error}"))?;
        watch_locks(sink.clone());
        let _ = TRAY_SINK.set(sink);
        let windows = follow_windows(&connection);
        Ok(Self { _connection: connection, windows })
    }

    pub fn follows_windows(&self) -> bool {
        self.windows
    }
}

struct Service {
    sink: Sink,
}

#[zbus::interface(name = "dev.panzer.tessera.Desktop")]
impl Service {
    #[zbus(name = "show")]
    fn show(&self) {
        (self.sink)(Event::Show);
    }

    #[zbus(name = "close")]
    fn close(&self) {
        (self.sink)(Event::Close);
    }

    #[zbus(name = "open")]
    fn open(&self, token: String) {
        (self.sink)(Event::Open(token));
    }

    #[zbus(name = "targetChanged")]
    fn target_changed(&self, window: String, caption: String, class: String, desktop: String) {
        (self.sink)(Event::Target { window, caption, class, desktop });
    }

    #[zbus(name = "focusFollowsMouse")]
    fn focus_follows_mouse(&self, follows: bool) {
        (self.sink)(Event::FocusFollowsMouse(follows));
    }

    #[zbus(name = "quickDeactivated")]
    fn quick_deactivated(&self) {
        (self.sink)(Event::QuickDeactivated);
    }

    #[zbus(name = "importTotp")]
    fn import_totp(&self, uri: String) {
        (self.sink)(Event::ImportTotp(uri));
    }

    #[zbus(name = "openFile")]
    fn open_file(&self, path: String) {
        (self.sink)(Event::OpenFile(path));
    }
}

fn watch_locks(sink: Sink) {
    thread::spawn(move || {
        let watched = future::block_on(async {
            let session = Connection::session().await?;
            let system = Connection::system().await?;
            let screen = MatchRule::builder().msg_type(MessageType::Signal).member("ActiveChanged").build()?;
            let sleep =
                MatchRule::builder().msg_type(MessageType::Signal).interface("org.freedesktop.login1.Manager").member("PrepareForSleep").build()?;
            let mut signals =
                MessageStream::for_match_rule(screen, &session, None).await?.or(MessageStream::for_match_rule(sleep, &system, None).await?);
            while let Some(message) = signals.next().await {
                let Ok(message) = message else {
                    continue;
                };
                let header = message.header();
                let interface = header.interface().map(|interface| interface.as_str()).unwrap_or_default();
                let locking = SCREEN_LOCKS.contains(&interface) || interface == "org.freedesktop.login1.Manager";
                if locking && message.body().deserialize::<bool>().unwrap_or(false) {
                    sink(Event::Locked);
                }
            }
            zbus::Result::Ok(())
        });
        if let Err(error) = watched {
            eprintln!("Screen locks and sleep cannot be watched: {error}");
        }
    });
}

fn follow_windows(connection: &Connection) -> bool {
    if let Err(error) = super::guard::check("the KWin window script") {
        eprintln!("{error}");
        return false;
    }
    let script = match write_kwin_script("kwin-target.js", KWIN_SCRIPT) {
        Ok(script) => script,
        Err(error) => {
            eprintln!("Cannot prepare the KWin script: {error}");
            return false;
        }
    };
    let loaded = future::block_on(async {
        let scripting = zbus::Proxy::new(connection, "org.kde.KWin", "/Scripting", "org.kde.kwin.Scripting").await?;
        scripting.call_method("unloadScript", &(KWIN_SCRIPT_NAME,)).await?;
        scripting.call_method("loadScript", &(script.to_string_lossy().as_ref(), KWIN_SCRIPT_NAME)).await?;
        scripting.call_method("start", &()).await
    });
    if let Err(error) = &loaded {
        eprintln!("KWin does not report the active window, so search ignores it and Auto-Type cannot check it: {error}");
    }
    loaded.is_ok()
}

pub fn raise_on_kwin() {
    if super::guard::check("the KWin window script").is_err() {
        return;
    }
    let Ok(script) = write_kwin_script("kwin-raise.js", KWIN_RAISE) else {
        return;
    };
    let _ = future::block_on(async {
        let connection = Connection::session().await?;
        let scripting = zbus::Proxy::new(&connection, "org.kde.KWin", "/Scripting", "org.kde.kwin.Scripting").await?;
        scripting.call_method("unloadScript", &(KWIN_RAISE_NAME,)).await?;
        scripting.call_method("loadScript", &(script.to_string_lossy().as_ref(), KWIN_RAISE_NAME)).await?;
        scripting.call_method("start", &()).await
    });
}

fn write_kwin_script(name: &str, content: &str) -> std::io::Result<PathBuf> {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let directory = runtime.join("tessera-desktop");
    fs::DirBuilder::new().recursive(true).mode(0o700).create(&directory)?;
    fs::set_permissions(&directory, fs::Permissions::from_mode(0o700))?;
    let script = directory.join(name);
    fs::write(&script, content)?;
    Ok(script)
}

fn same(left: &Path, right: &Path) -> bool {
    fs::canonicalize(left).ok().zip(fs::canonicalize(right).ok()).is_some_and(|(left, right)| left == right)
}

#[derive(Clone, Default)]
pub struct Typer {
    generation: Arc<AtomicU64>,
    restore: Arc<Mutex<Option<String>>>,
}

impl Typer {
    pub fn cancel(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
    }

    pub fn type_text(
        &self,
        text: Zeroizing<String>,
        allowed: impl Fn() -> bool + Send + 'static,
        done: impl FnOnce(Result<(), String>) + Send + 'static,
    ) {
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let current = self.generation.clone();
        let restore = self.restore.clone();
        thread::spawn(move || {
            let live = || current.load(Ordering::SeqCst) == generation;
            let typed = future::block_on(type_into_portal(&text, &restore, &live, &allowed));
            if live() {
                done(typed);
            }
        });
    }
}

async fn type_into_portal(text: &str, restore: &Mutex<Option<String>>, live: &impl Fn() -> bool, allowed: &impl Fn() -> bool) -> Result<(), String> {
    super::guard::check("RemoteDesktop")?;
    if text.is_empty() {
        return Err(crate::native::tr("The selected value is empty"));
    }
    let portal = RemoteDesktop::new().await.map_err(described)?;
    let session = limited(portal.create_session(CreateSessionOptions::default())).await?;
    let typed = async {
        let token = restore.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let devices = SelectDevicesOptions::default()
            .set_devices(DeviceType::KEYBOARD)
            .set_persist_mode(PersistMode::Application)
            .set_restore_token(token.as_deref());
        limited(async { portal.select_devices(&session, devices).await?.response() }).await?;
        let started = limited(async { portal.start(&session, None, StartOptions::default()).await?.response() }).await?;
        *restore.lock().unwrap_or_else(PoisonError::into_inner) = started.restore_token().map(str::to_owned);
        async_io::Timer::after(SETTLE).await;
        let (portal, session) = (&portal, &session);
        let press = |symbol, state| async move { portal.notify_keyboard_keysym(session, symbol, state, Default::default()).await.map_err(described) };
        press_keys(text, live, allowed, press, KEY_PAUSE).await?;
        async_io::Timer::after(LINGER).await;
        Ok(())
    }
    .await;
    if let Err(error) = session.close().await {
        eprintln!("Cannot close the remote input session: {error}");
    }
    typed
}

async fn press_keys<Press, Pressed>(
    text: &str,
    live: &impl Fn() -> bool,
    allowed: &impl Fn() -> bool,
    press: Press,
    pause: Duration,
) -> Result<(), String>
where
    Press: Fn(i32, KeyState) -> Pressed,
    Pressed: Future<Output = Result<(), String>>,
{
    if text.chars().any(|character| !supported(character)) {
        return Err(crate::native::tr("Auto-Type cannot type this value. Copy it instead."));
    }
    for character in text.chars() {
        if !live() {
            return Ok(());
        }
        if !allowed() {
            return Err(crate::native::tr("Window changed during Auto-Type. Typing stopped."));
        }
        let symbol = keysym(character);
        press(symbol, KeyState::Pressed).await?;
        press(symbol, KeyState::Released).await?;
        async_io::Timer::after(pause).await;
    }
    Ok(())
}

async fn limited<T>(request: impl Future<Output = Result<T, ashpd::Error>>) -> Result<T, String> {
    let deadline = async {
        async_io::Timer::after(REQUEST_TIMEOUT).await;
        Err(crate::native::tr("Remote input request timed out"))
    };
    future::or(async { request.await.map_err(described) }, deadline).await
}

fn described(error: ashpd::Error) -> String {
    match error {
        ashpd::Error::Response(_) => crate::native::tr("Remote input was not allowed"),
        error => error.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use super::*;

    fn typed(text: &str, live: impl Fn() -> bool, allowed: impl Fn() -> bool) -> (Result<(), String>, Vec<(i32, bool)>) {
        let pressed = RefCell::new(Vec::new());
        let press = |symbol, state| {
            pressed.borrow_mut().push((symbol, state == KeyState::Pressed));
            async { Ok(()) }
        };
        let result = future::block_on(press_keys(text, &live, &allowed, press, Duration::ZERO));
        (result, pressed.into_inner())
    }

    #[test]
    fn a_wrapper_and_the_program_it_starts_are_one_install() {
        let store = tempfile::tempdir().unwrap();
        let (ours, theirs) = (store.path().join("ours/bin"), store.path().join("theirs/bin"));
        for directory in [&ours, &theirs] {
            fs::create_dir_all(directory).unwrap();
            fs::write(directory.join("tessera-desktop"), "").unwrap();
            fs::write(directory.join(".tessera-desktop-wrapped"), "").unwrap();
        }
        assert!(same_package(&ours.join("tessera-desktop"), &ours.join(".tessera-desktop-wrapped")));
        assert!(!same_package(&theirs.join("tessera-desktop"), &ours.join(".tessera-desktop-wrapped")));
        assert!(!same_package(&store.path().join("gone/bin/tessera-desktop"), &ours.join(".tessera-desktop-wrapped")));
    }

    #[test]
    fn the_installed_program_is_the_command_without_its_arguments() {
        let service = "[D-BUS Service]\nName=dev.panzer.tessera.Desktop\nExec=/nix/store/new/bin/tessera-desktop --service\n";
        assert_eq!(program(service), Some("/nix/store/new/bin/tessera-desktop"));
        assert_eq!(program("[D-BUS Service]\nExec = /usr/bin/tessera-desktop\n"), Some("/usr/bin/tessera-desktop"));
        assert_eq!(program("[D-BUS Service]\nName=dev.panzer.tessera.Desktop\n"), None);
        assert_eq!(program("[D-BUS Service]\nExec=\n"), None);
    }

    #[test]
    fn every_character_is_pressed_as_its_own_keysym_without_shift() {
        let (result, pressed) = typed("@\"#$&:<>?Aaz\u{044f}", || true, || true);
        assert_eq!(result, Ok(()));
        let expected: Vec<(i32, bool)> = "@\"#$&:<>?Aaz\u{044f}".chars().flat_map(|character| [(keysym(character), true), (keysym(character), false)]).collect();
        assert_eq!(pressed, expected);
        assert_eq!(pressed.iter().map(|(symbol, _)| *symbol).collect::<Vec<_>>(), [
            0x40, 0x40, 0x22, 0x22, 0x23, 0x23, 0x24, 0x24, 0x26, 0x26, 0x3A, 0x3A, 0x3C, 0x3C, 0x3E, 0x3E, 0x3F, 0x3F, 0x41, 0x41, 0x61, 0x61, 0x7A, 0x7A,
            0x0100_044F, 0x0100_044F
        ]);
    }

    #[test]
    fn an_untypeable_control_character_stops_before_anything_is_pressed() {
        let (result, pressed) = typed("ab\u{0007}c", || true, || true);
        assert_eq!(result, Err("Auto-Type cannot type this value. Copy it instead.".to_owned()));
        assert!(pressed.is_empty());
    }

    #[test]
    fn typing_stops_when_the_window_changes() {
        let checks = Cell::new(0);
        let (result, pressed) = typed(
            "ab",
            || true,
            || {
                checks.set(checks.get() + 1);
                checks.get() == 1
            },
        );
        assert_eq!(result, Err("Window changed during Auto-Type. Typing stopped.".to_owned()));
        assert_eq!(pressed, [('a' as i32, true), ('a' as i32, false)]);
    }

    #[test]
    fn a_cancelled_typing_presses_nothing_more() {
        let (result, pressed) = typed("secret", || false, || true);
        assert_eq!(result, Ok(()));
        assert!(pressed.is_empty());
    }
}
