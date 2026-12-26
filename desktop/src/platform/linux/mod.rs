mod atspi;
pub mod autostart;
pub mod browser_apps;
pub mod camera;
pub mod file_dialog;
pub mod guard;
pub mod hotkey;
mod keymap;
mod typing;
mod x11;

use std::collections::HashMap;
use std::fs;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use ashpd::desktop::ResponseError;
use ashpd::desktop::screenshot::Screenshot;
use ashpd::desktop::settings::{ColorScheme, ReducedMotion, Settings};
use futures_lite::{StreamExt, future};
use rustix::time::{ClockId, clock_gettime};
use zbus::fdo::{DBusProxy, RequestNameFlags};
use zbus::message::{Header, Type as MessageType};
use zbus::names::WellKnownName;
use zbus::zvariant::Variant;
use zbus::{Connection, MatchRule, MessageStream};

use super::{Event, SINK, Sink};

const SCRIPT_BEAT: Duration = Duration::from_secs(1);
const SCRIPT_SILENCE: Duration = Duration::from_secs(4);
pub use typing::Typer;

pub const DEFAULT_SHORTCUT: &str = "Super+Shift+P";
const SHORTCUT_WITHOUT_SUPER: &str = "Ctrl+Alt+P";
const SERVICE: &str = "dev.panzer.tessera.Desktop";
const PATH: &str = "/Desktop";
const SERVICE_FILE: &str = "dbus-1/services/dev.panzer.tessera.Desktop.service";
const KWIN_SCRIPT: &str = include_str!("../../../data/kwin-target.js");
const KWIN_SCRIPT_NAME: &str = "tessera-desktop-target";
const KWIN_RAISE: &str = include_str!("../../../data/kwin-raise.js");
const KWIN_RAISE_NAME: &str = "tessera-desktop-raise";
const KWIN_RAISE_QUICK: &str = include_str!("../../../data/kwin-raise-quick.js");
const KWIN_RAISE_QUICK_NAME: &str = "tessera-desktop-raise-quick";
const SNAPSHOT_WAIT: Duration = Duration::from_millis(250);
const KWIN_RELOAD_TRIES: u32 = 10;
const KWIN_RELOAD_PAUSE: Duration = Duration::from_millis(500);
const GTK_SETTINGS: &str = "org.gnome.desktop.interface";
const GTK_THEME: &str = "gtk-theme";
const GNOME_WINDOWS: &str = "org.gnome.desktop.wm.preferences";
const GNOME_FOCUS_MODE: &str = "focus-mode";
const SCHEME_WAIT: Duration = Duration::from_millis(500);
const TRIED_INSTALL: &str = "tried-install";
const SHORTCUT_RELEASE: Duration = Duration::from_millis(500);
const SETTLE: Duration = Duration::from_secs(2);
const SCREEN_LOCKS: [&str; 3] = ["org.freedesktop.ScreenSaver", "org.kde.screensaver", "org.gnome.ScreenSaver"];

static SNAPSHOTS: AtomicU64 = AtomicU64::new(0);

pub fn config_dir() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .unwrap_or_else(std::env::temp_dir)
        .join("tessera-desktop")
}

pub fn cache_dir() -> PathBuf {
    std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".cache")))
        .unwrap_or_else(std::env::temp_dir)
        .join("tessera-desktop")
}

pub fn register_app() {
    if let Err(error) = guard::check("the desktop portal registration") {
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
    if guard::check("the running Desktop service").is_err() {
        return false;
    }
    future::block_on(async { owned(&Connection::session().await?).await }).unwrap_or(false)
}

pub fn show_running() -> bool {
    if guard::check("the running Desktop service").is_err() {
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

pub fn quick_running() -> bool {
    if guard::check("the running Desktop service").is_err() {
        return false;
    }
    future::block_on(async {
        let connection = Connection::session().await?;
        if !owned(&connection).await? {
            return Ok(false);
        }
        let token = std::env::var("XDG_ACTIVATION_TOKEN").unwrap_or_default();
        if token.is_empty() || connection.call_method(Some(SERVICE), PATH, Some(SERVICE), "quickActivated", &(token,)).await.is_err() {
            connection.call_method(Some(SERVICE), PATH, Some(SERVICE), "quick", &()).await?;
        }
        zbus::Result::Ok(true)
    })
    .unwrap_or(false)
}

pub fn quit_running() -> bool {
    if guard::check("the running Desktop service").is_err() {
        return false;
    }
    future::block_on(async {
        let connection = Connection::session().await?;
        if !owned(&connection).await? {
            return Ok(false);
        }
        connection.call_method(Some(SERVICE), PATH, Some(SERVICE), "quit", &()).await?;
        zbus::Result::Ok(true)
    })
    .unwrap_or(false)
}

pub fn raise_running() -> bool {
    if guard::check("the running Desktop service").is_err() {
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
    if guard::check("the running Desktop service").is_err() {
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
    guard::check("the running Desktop service")?;
    future::block_on(async {
        let connection = Connection::session().await?;
        connection.call_method(Some(SERVICE), PATH, Some(SERVICE), "importTotp", &(uri,)).await
    })
    .map(drop)
    .map_err(|error| error.to_string())
}

pub fn permissions() -> Vec<serde_json::Value> {
    Vec::new()
}

pub fn open_permission(_id: &str) {}

pub fn confirm_quit() -> bool {
    true
}

fn hand_over(connection: &Connection, program: &str) -> Result<(), String> {
    guard::check("the running Desktop service")?;
    future::block_on(async {
        let bus = DBusProxy::new(connection).await.map_err(|error| error.to_string())?;
        bus.reload_config().await.map_err(|error| error.to_string())?;
        async_io::Timer::after(SHORTCUT_RELEASE).await;
        write_runtime(TRIED_INSTALL, program).map_err(|error| error.to_string())?;
        connection.release_name(SERVICE).await.map_err(|error| error.to_string())?;
        let started = start_installed(&bus, program).await;
        if started.is_err() && connection.request_name_with_flags(SERVICE, RequestNameFlags::DO_NOT_QUEUE).await.is_err() {
            eprintln!("Another Tessera runs already");
            return Ok(());
        }
        started
    })
}

fn own_name() -> zbus::connection::Builder<'static> {
    zbus::connection::Builder::session().name(SERVICE).allow_name_replacements(false).replace_existing_names(false)
}

async fn start_installed(bus: &DBusProxy<'_>, program: &str) -> Result<(), String> {
    let service = WellKnownName::try_from(SERVICE).map_err(|error| error.to_string())?;
    bus.start_service_by_name(service.clone(), 0).await.map_err(|error| error.to_string())?;
    async_io::Timer::after(SETTLE).await;
    if bus.name_has_owner(service.into()).await.unwrap_or(false) { Ok(()) } else { Err(format!("{program} ended right after its start")) }
}

pub fn tried_install() -> Option<String> {
    fs::read_to_string(runtime_dir().join(TRIED_INSTALL)).ok()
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

pub fn notify(summary: &str, body: &str) {
    if let Err(error) = guard::check("desktop notifications") {
        eprintln!("{error}");
        return;
    }
    let sent = future::block_on(async {
        let connection = Connection::session().await?;
        let hints: HashMap<&str, Variant<'_>> = HashMap::from([("desktop-entry", Variant::from(SERVICE))]);
        connection
            .call_method(
                Some("org.freedesktop.Notifications"),
                "/org/freedesktop/Notifications",
                Some("org.freedesktop.Notifications"),
                "Notify",
                &("Tessera", 0u32, SERVICE, summary, body, Vec::<&str>::new(), hints, -1i32),
            )
            .await
    });
    if let Err(error) = sent {
        eprintln!("{summary} {body} ({error})");
    }
}

pub fn notify_open(summary: &str, body: &str, action: &str) {
    if let Err(error) = guard::check("desktop notifications") {
        eprintln!("{error}");
        return;
    }
    let shown = future::block_on(async {
        let connection = Connection::session().await?;
        let rule = MatchRule::builder().msg_type(MessageType::Signal).interface("org.freedesktop.Notifications").build()?;
        let mut signals = MessageStream::for_match_rule(rule, &connection, None).await?;
        let hints: HashMap<&str, Variant<'_>> = HashMap::from([("desktop-entry", Variant::from(SERVICE))]);
        let reply = connection
            .call_method(
                Some("org.freedesktop.Notifications"),
                "/org/freedesktop/Notifications",
                Some("org.freedesktop.Notifications"),
                "Notify",
                &("Tessera", 0u32, SERVICE, summary, body, vec!["default", action], hints, -1i32),
            )
            .await?;
        let id: u32 = reply.body().deserialize()?;
        let mut token = String::new();
        while let Some(message) = signals.next().await {
            let Ok(message) = message else {
                continue;
            };
            let member = message.header().member().map(|member| member.as_str().to_owned()).unwrap_or_default();
            match member.as_str() {
                "ActivationToken" => {
                    if let Ok((got, given)) = message.body().deserialize::<(u32, String)>()
                        && got == id
                    {
                        token = given;
                    }
                }
                "ActionInvoked" => {
                    if let Ok((got, _)) = message.body().deserialize::<(u32, String)>()
                        && got == id
                    {
                        if let Some(sink) = SINK.get() {
                            sink(Event::Open(std::mem::take(&mut token)));
                        }
                        break;
                    }
                }
                "NotificationClosed" => {
                    if message.body().deserialize::<(u32, u32)>().is_ok_and(|(got, _)| got == id) {
                        break;
                    }
                }
                _ => {}
            }
        }
        zbus::Result::Ok(())
    });
    if let Err(error) = shown {
        eprintln!("{summary} {body} ({error})");
    }
}

pub fn uptime() -> Duration {
    let now = clock_gettime(ClockId::Boottime);
    Duration::new(now.tv_sec.unsigned_abs(), u32::try_from(now.tv_nsec).unwrap_or_default())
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
    guard::check("the screen capture portal")?;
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
            Err(capture_failure(&error))
        }
    }
}

fn capture_failure(error: &ashpd::Error) -> String {
    match error {
        ashpd::Error::Response(_) if on_kde() => crate::native::tr("Tessera was not allowed to read the screen. Allow screenshots for Tessera in the KDE System Settings under Application Permissions, or enter the setup key from the website."),
        ashpd::Error::Response(_) => crate::native::tr("Tessera was not allowed to read the screen. Allow screenshots for Tessera in the system settings, or enter the setup key from the website."),
        _ => crate::native::tr("Could not capture the QR code."),
    }
}

pub struct Desktop {
    connection: Connection,
    windows: bool,
    kwin: bool,
    sink: Sink,
}

impl Desktop {
    pub fn start(sink: impl Fn(Event) + Send + Sync + 'static) -> Result<Self, String> {
        guard::check("the Desktop service")?;
        let kwin = kwin_running();
        let snapshots = !kwin && (x11::available() || atspi::available());
        let sink: Sink = if snapshots { with_snapshots(Arc::new(sink)) } else { Arc::new(sink) };
        let reporter = Arc::new(Mutex::new(String::new()));
        let service = Service { sink: sink.clone(), reporter: reporter.clone() };
        let connection = future::block_on(own_name().serve_at(PATH, service).build())
            .map_err(|error| format!("Cannot register the {SERVICE} service: {error}"))?;
        watch_locks(sink.clone());
        watch_motion(sink.clone());
        watch_scheme(sink.clone());
        if !kwin && on_gnome() {
            watch_focus_mode(sink.clone());
        }
        let _ = SINK.set(sink.clone());
        typing::repair_layout();
        x11::repair_keymap();
        let kwin = kwin && follow_kwin(&connection, &reporter);
        if kwin {
            watch_kwin(connection.clone(), reporter, sink.clone());
        }
        Ok(Self { connection, windows: snapshots || kwin, kwin, sink })
    }

    pub fn stop(&self) {
        if !self.kwin {
            return;
        }
        let unloaded = future::block_on(async {
            let scripting = zbus::Proxy::new(&self.connection, "org.kde.KWin", "/Scripting", "org.kde.kwin.Scripting").await?;
            scripting.call_method("unloadScript", &(KWIN_SCRIPT_NAME,)).await?;
            if POINTER_CALMED.swap(false, Ordering::SeqCst) {
                reload_kwin_options(&self.connection).await?;
            }
            zbus::Result::Ok(())
        });
        if let Err(error) = unloaded {
            eprintln!("Cannot unload the KWin script: {error}");
        }
    }

    pub fn hand_over(&self) -> impl FnOnce(&str) -> Result<(), String> + Send + 'static {
        let connection = self.connection.clone();
        move |program| hand_over(&connection, program)
    }

    pub fn follows_windows(&self) -> bool {
        self.windows
    }

    pub fn events(&self) -> Arc<dyn Fn(Event) + Send + Sync> {
        self.sink.clone()
    }
}

struct Typing {
    window: String,
    left: bool,
}

static TYPING: Mutex<Typing> = Mutex::new(Typing { window: String::new(), left: false });
static POINTER_CALMED: AtomicBool = AtomicBool::new(false);
static SCRIPT_HEARD: Mutex<Option<Instant>> = Mutex::new(None);

fn script_heard() {
    *SCRIPT_HEARD.lock().unwrap_or_else(PoisonError::into_inner) = Some(Instant::now());
}

fn free_an_abandoned_pointer() {
    while POINTER_CALMED.load(Ordering::SeqCst) {
        thread::sleep(SCRIPT_BEAT);
        let heard = SCRIPT_HEARD.lock().unwrap_or_else(PoisonError::into_inner).is_some_and(|heard| heard.elapsed() < SCRIPT_SILENCE);
        if !heard && POINTER_CALMED.swap(false, Ordering::SeqCst) {
            eprintln!("The KWin script is gone, KWin reads its focus settings again");
            let _ = future::block_on(async { reload_kwin_options(&Connection::session().await?).await });
        }
    }
}

struct Service {
    sink: Sink,
    reporter: Arc<Mutex<String>>,
}

#[zbus::interface(name = "dev.panzer.tessera.Desktop")]
impl Service {
    #[zbus(name = "show")]
    fn show(&self) {
        (self.sink)(Event::Show);
    }

    #[zbus(name = "quick")]
    fn quick(&self) {
        (self.sink)(Event::Quick);
    }

    #[zbus(name = "quickActivated")]
    fn quick_activated(&self, token: String) {
        (self.sink)(Event::Activation(token));
        (self.sink)(Event::Quick);
    }

    #[zbus(name = "close")]
    fn close(&self) {
        (self.sink)(Event::Close);
    }

    #[zbus(name = "quit")]
    fn quit(&self) {
        (self.sink)(Event::Quit);
    }

    #[zbus(name = "open")]
    fn open(&self, token: String) {
        (self.sink)(Event::Open(token));
    }

    #[zbus(name = "targetChanged")]
    fn target_changed(&self, #[zbus(header)] header: Header<'_>, window: String, caption: String, class: String, desktop: String, kind: String) {
        let reporter = self.reporter.lock().unwrap_or_else(PoisonError::into_inner).clone();
        if reporter.is_empty() || header.sender().map(|sender| sender.as_str()) != Some(reporter.as_str()) {
            eprintln!("Ignored a window report that did not come from KWin");
            return;
        }
        (self.sink)(Event::Target { window, caption, class, desktop, kind });
    }

    #[zbus(name = "focusPolicy")]
    fn focus_policy(&self, policy: String) {
        (self.sink)(Event::FocusPolicy { policy, reports_focus: true });
    }

    #[zbus(name = "pointerCalmed")]
    fn pointer_calmed(&self, calmed: bool) {
        script_heard();
        if !POINTER_CALMED.swap(calmed, Ordering::SeqCst) && calmed {
            thread::spawn(free_an_abandoned_pointer);
        }
    }

    #[zbus(name = "typingInto")]
    fn typing_into(&self) -> String {
        script_heard();
        typing().window.clone()
    }

    #[zbus(name = "typingLeft")]
    fn typing_left(&self, kind: String) {
        eprintln!("Auto-Type loses its window, the focus goes to: {kind}");
        typing().left = true;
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

fn watch_motion(sink: Sink) {
    thread::spawn(move || {
        let watched = future::block_on(async {
            let settings = Settings::new().await?;
            if let Ok(motion) = settings.reduced_motion().await {
                sink(Event::ReducedMotion(motion == ReducedMotion::ReducedMotion));
            }
            let mut changes = settings.receive_reduced_motion_changed().await?;
            while let Some(motion) = changes.next().await {
                sink(Event::ReducedMotion(motion == ReducedMotion::ReducedMotion));
            }
            ashpd::Result::Ok(())
        });
        if let Err(error) = watched {
            eprintln!("The desktop's animation setting cannot be watched: {error}");
        }
    });
}

pub fn system_dark() -> Option<bool> {
    guard::check("the desktop's appearance").ok()?;
    let asked = async { scheme(&Settings::new().await.ok()?).await };
    let late = async {
        async_io::Timer::after(SCHEME_WAIT).await;
        None
    };
    future::block_on(future::or(asked, late))
}

async fn scheme(settings: &Settings) -> Option<bool> {
    match settings.color_scheme().await.ok()? {
        ColorScheme::PreferDark => Some(true),
        ColorScheme::PreferLight => Some(false),
        ColorScheme::NoPreference if on_gnome() => Some(false),
        ColorScheme::NoPreference => settings.read::<String>(GTK_SETTINGS, GTK_THEME).await.ok().map(|theme| dark_theme(&theme)),
    }
}

fn on_kde() -> bool {
    std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|desktop| desktop.split(':').any(|name| name == "KDE"))
}

fn on_gnome() -> bool {
    std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|desktop| desktop.split(':').any(|name| name == "GNOME"))
}

fn dark_theme(name: &str) -> bool {
    name.to_lowercase().split(['-', '_', ':', ' ']).any(|part| part == "dark")
}

fn watch_scheme(sink: Sink) {
    thread::spawn(move || {
        let watched = future::block_on(async {
            let settings = Settings::new().await?;
            let mut changes = settings.receive_color_scheme_changed().await?.map(drop).boxed();
            if let Ok(themes) = settings.receive_setting_changed_with_args::<String>(GTK_SETTINGS, GTK_THEME).await {
                changes = changes.or(themes.map(drop)).boxed();
            }
            sink(Event::SystemDark(scheme(&settings).await));
            while changes.next().await.is_some() {
                sink(Event::SystemDark(scheme(&settings).await));
            }
            ashpd::Result::Ok(())
        });
        if let Err(error) = watched {
            eprintln!("The desktop's light or dark setting cannot be watched: {error}");
        }
    });
}

fn watch_focus_mode(sink: Sink) {
    thread::spawn(move || {
        let watched = future::block_on(async {
            let settings = Settings::new().await?;
            let mut changes = settings.receive_setting_changed_with_args::<String>(GNOME_WINDOWS, GNOME_FOCUS_MODE).await?;
            loop {
                if let Ok(mode) = settings.read::<String>(GNOME_WINDOWS, GNOME_FOCUS_MODE).await {
                    let policy = focus_policy(&mode).to_owned();
                    sink(Event::FocusPolicy { reports_focus: policy != "0", policy });
                }
                if changes.next().await.is_none() {
                    break;
                }
            }
            ashpd::Result::Ok(())
        });
        if let Err(error) = watched {
            eprintln!("The desktop's focus setting cannot be watched: {error}");
        }
    });
}

fn focus_policy(gnome: &str) -> &'static str {
    match gnome {
        "sloppy" => "1",
        "mouse" => "2",
        _ => "0",
    }
}

fn with_snapshots(sink: Sink) -> Sink {
    Arc::new(move |event: Event| {
        if !matches!(event, Event::Show | Event::Quick | Event::Close) {
            sink(event);
            return;
        }
        let number = SNAPSHOTS.fetch_add(1, Ordering::SeqCst) + 1;
        if matches!(event, Event::Close) {
            sink(event);
            return;
        }
        let sink = sink.clone();
        thread::spawn(move || {
            let (sender, receiver) = mpsc::channel();
            thread::spawn(move || {
                let _ = sender.send(snapshot());
            });
            match receiver.recv_timeout(SNAPSHOT_WAIT) {
                Ok(target) => {
                    sink(target);
                    sink(event);
                }
                Err(_) => {
                    sink(target(None));
                    sink(event);
                    if let Ok(target) = receiver.recv()
                        && SNAPSHOTS.load(Ordering::SeqCst) == number
                    {
                        sink(target);
                    }
                }
            }
        });
    })
}

fn target(found: Option<(String, String, String, String)>) -> Event {
    let (window, caption, class, desktop) = found.unwrap_or_default();
    Event::Target { window, caption, class, desktop, kind: "window".into() }
}

fn snapshot() -> Event {
    let found = if x11::available() {
        x11::active_target()
    } else {
        atspi::active_target().map(|found| found.map(|(window, caption, class)| (window, caption, class, String::new())))
    };
    target(found.flatten())
}

pub fn still_active(window: &str) -> bool {
    if window.starts_with("x11:") {
        x11::is_active(window)
    } else if window.starts_with("atspi:") {
        atspi::is_active(window)
    } else {
        !typing_left()
    }
}

fn kwin_running() -> bool {
    if guard::check("the KWin window script").is_err() {
        return false;
    }
    future::block_on(async { owner(&Connection::session().await?, "org.kde.KWin").await }).is_ok()
}

async fn owner(connection: &Connection, name: &str) -> zbus::Result<String> {
    let reply = connection
        .call_method(Some("org.freedesktop.DBus"), "/org/freedesktop/DBus", Some("org.freedesktop.DBus"), "GetNameOwner", &(name,))
        .await?;
    reply.body().deserialize()
}

async fn reload_kwin_options(connection: &Connection) -> zbus::Result<()> {
    connection.call_method(Some("org.kde.KWin"), "/KWin", Some("org.kde.KWin"), "reconfigure", &()).await.map(drop)
}

fn follow_kwin(connection: &Connection, reporter: &Mutex<String>) -> bool {
    let script = match write_runtime("kwin-target.js", &kwin_script()) {
        Ok(script) => script,
        Err(error) => {
            eprintln!("Cannot prepare the KWin script: {error}");
            return false;
        }
    };
    let loaded = future::block_on(async {
        *reporter.lock().unwrap_or_else(PoisonError::into_inner) = owner(connection, "org.kde.KWin").await?;
        let scripting = zbus::Proxy::new(connection, "org.kde.KWin", "/Scripting", "org.kde.kwin.Scripting").await?;
        if scripting.call_method("unloadScript", &(KWIN_SCRIPT_NAME,)).await?.body().deserialize::<bool>()? {
            reload_kwin_options(connection).await?;
        }
        scripting.call_method("loadScript", &(script.to_string_lossy().as_ref(), KWIN_SCRIPT_NAME)).await?;
        scripting.call_method("start", &()).await
    });
    if let Err(error) = &loaded {
        eprintln!("KWin does not report the active window, so search ignores it and Auto-Type cannot check it: {error}");
    }
    loaded.is_ok()
}

fn watch_kwin(connection: Connection, reporter: Arc<Mutex<String>>, sink: Sink) {
    thread::spawn(move || {
        let watched = future::block_on(async {
            let rule = MatchRule::builder()
                .msg_type(MessageType::Signal)
                .sender("org.freedesktop.DBus")
                .interface("org.freedesktop.DBus")
                .member("NameOwnerChanged")
                .add_arg("org.kde.KWin")
                .build()?;
            let mut changes = MessageStream::for_match_rule(rule, &connection, None).await?;
            while let Some(message) = changes.next().await {
                let Ok((_, _, owner)) = message.and_then(|message| message.body().deserialize::<(String, String, String)>()) else {
                    continue;
                };
                reporter.lock().unwrap_or_else(PoisonError::into_inner).clear();
                sink(Event::Target { window: String::new(), caption: String::new(), class: String::new(), desktop: String::new(), kind: "none".into() });
                if owner.is_empty() {
                    continue;
                }
                let reloaded = (0..KWIN_RELOAD_TRIES).any(|_| {
                    let loaded = follow_kwin(&connection, &reporter);
                    if !loaded {
                        thread::sleep(KWIN_RELOAD_PAUSE);
                    }
                    loaded
                });
                if reloaded {
                    eprintln!("KWin restarted, its window reports are followed again");
                }
            }
            zbus::Result::Ok(())
        });
        if let Err(error) = watched {
            eprintln!("KWin restarts cannot be watched, so window reports stop after one: {error}");
        }
    });
}

fn kwin_script() -> String {
    KWIN_SCRIPT.replace("__TESSERA_PID__", &std::process::id().to_string())
}

pub fn raise_main() {
    run_kwin_once("kwin-raise.js", KWIN_RAISE, KWIN_RAISE_NAME);
}

pub fn raise_quick() {
    run_kwin_once("kwin-raise-quick.js", KWIN_RAISE_QUICK, KWIN_RAISE_QUICK_NAME);
}

fn typing() -> MutexGuard<'static, Typing> {
    TYPING.lock().unwrap_or_else(PoisonError::into_inner)
}

fn menu_holds_super(desktop: &str) -> bool {
    desktop.split(':').any(|name| ["X-Cinnamon", "Cinnamon", "MATE"].iter().any(|holder| name.eq_ignore_ascii_case(holder)))
}

pub fn super_is_held() -> bool {
    std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|desktop| menu_holds_super(&desktop))
}

pub fn default_shortcut() -> &'static str {
    if super_is_held() { SHORTCUT_WITHOUT_SUPER } else { DEFAULT_SHORTCUT }
}

pub fn hold_focus(window: &str) {
    *typing() = Typing { window: window.to_owned(), left: false };
}

pub fn release_focus() {
    hold_focus("");
}

pub fn return_focus(_window: &str) {}

pub fn release_typing() {
    typing().window.clear();
}

pub fn typing_window() -> String {
    typing().window.clone()
}

pub fn typing_left() -> bool {
    typing().left
}

fn run_kwin_once(file: &str, content: &str, name: &str) {
    if guard::check("the KWin window script").is_err() {
        return;
    }
    let Ok(script) = write_runtime(file, content) else {
        return;
    };
    let _ = future::block_on(async {
        let connection = Connection::session().await?;
        let scripting = zbus::Proxy::new(&connection, "org.kde.KWin", "/Scripting", "org.kde.kwin.Scripting").await?;
        scripting.call_method("unloadScript", &(name,)).await?;
        scripting.call_method("loadScript", &(script.to_string_lossy().as_ref(), name)).await?;
        scripting.call_method("start", &()).await
    });
}

fn runtime_dir() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, PathBuf::from).join("tessera-desktop")
}

fn write_runtime(name: &str, content: &str) -> std::io::Result<PathBuf> {
    let directory = runtime_dir();
    fs::DirBuilder::new().recursive(true).mode(0o700).create(&directory)?;
    fs::set_permissions(&directory, fs::Permissions::from_mode(0o700))?;
    let script = directory.join(name);
    fs::write(&script, content)?;
    Ok(script)
}

fn same(left: &Path, right: &Path) -> bool {
    fs::canonicalize(left).ok().zip(fs::canonicalize(right).ok()).is_some_and(|(left, right)| left == right)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_cinnamon_and_mate_are_known_to_hold_super() {
        assert!(menu_holds_super("X-Cinnamon") && menu_holds_super("ubuntu:X-Cinnamon") && menu_holds_super("MATE"));
        assert!(!menu_holds_super("KDE") && !menu_holds_super("ubuntu:GNOME") && !menu_holds_super("XFCE") && !menu_holds_super(""));
    }

    #[test]
    fn a_refused_screen_capture_says_where_to_allow_it() {
        let refused = [ResponseError::Other, ResponseError::Cancelled].map(|response| capture_failure(&ashpd::Error::Response(response)));
        assert!(refused.iter().all(|text| text.to_lowercase().contains("system settings") && text.contains("setup key")), "{refused:?}");
        assert_eq!(capture_failure(&ashpd::Error::NoResponse), "Could not capture the QR code.");
    }

    #[test]
    fn the_kwin_script_knows_our_process() {
        let script = kwin_script();
        assert!(!script.contains("__TESSERA_PID__"));
        assert!(script.contains(&format!("var OWN_PID = {}", std::process::id())));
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
    fn the_name_stays_with_the_copy_that_took_it_first_also_when_a_new_version_cannot_start() {
        let connection = future::block_on(own_name().build()).unwrap();
        assert!(future::block_on(own_name().build()).is_err(), "a second copy learns that it is late");
        assert!(hand_over(&connection, "/nix/store/new/bin/tessera-desktop").is_err());
        let holder = future::block_on(owner(&connection, SERVICE)).unwrap();
        assert_eq!(Some(holder.as_str()), connection.unique_name().map(|name| name.as_str()));
        assert_eq!(tried_install().as_deref(), Some("/nix/store/new/bin/tessera-desktop"), "the next start does not try it again");
    }

    #[test]
    fn a_dark_theme_is_known_by_its_name() {
        for dark in ["Adwaita-dark", "Mint-Y-Dark-Aqua", "Yaru-blue-dark", "Adwaita:dark", "Arc-Dark"] {
            assert!(dark_theme(dark), "{dark}");
        }
        for light in ["Adwaita", "Mint-Y-Aqua", "Yaru", "Breeze", "Arc-Darker", ""] {
            assert!(!dark_theme(light), "{light}");
        }
    }

    #[test]
    fn the_installed_program_is_the_command_without_its_arguments() {
        let service = "[D-BUS Service]\nName=dev.panzer.tessera.Desktop\nExec=/nix/store/new/bin/tessera-desktop --service\n";
        assert_eq!(program(service), Some("/nix/store/new/bin/tessera-desktop"));
        assert_eq!(program("[D-BUS Service]\nExec = /usr/bin/tessera-desktop\n"), Some("/usr/bin/tessera-desktop"));
        assert_eq!(program("[D-BUS Service]\nName=dev.panzer.tessera.Desktop\n"), None);
        assert_eq!(program("[D-BUS Service]\nExec=\n"), None);
    }
}
