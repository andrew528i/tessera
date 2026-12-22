use std::collections::HashMap;
use std::fs;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::thread;

use ashpd::desktop::ResponseError;
use ashpd::desktop::screenshot::Screenshot;
use futures_lite::{StreamExt, future};
use zbus::message::{Header, Type as MessageType};
use zbus::zvariant::Variant;
use zbus::{Connection, MatchRule, MessageStream};

use super::Event;

const SERVICE: &str = "dev.panzer.tessera.Desktop";
const PATH: &str = "/Desktop";
const SERVICE_FILE: &str = "dbus-1/services/dev.panzer.tessera.Desktop.service";
const KWIN_SCRIPT: &str = include_str!("../../data/kwin-target.js");
const KWIN_SCRIPT_NAME: &str = "tessera-desktop-target";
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
        let _ = TRAY_SINK.set(sink.clone());
        super::typing::repair_layout();
        super::x11::repair_keymap();
        let windows = snapshots || (kwin && follow_kwin(&connection, &reporter));
        Ok(Self { _connection: connection, windows, sink })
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

    #[zbus(name = "targetChanged")]
    fn target_changed(&self, window: String, caption: String, class: String, desktop: String) {
        (self.sink)(Event::Target { window, caption, class, desktop });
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
    let script = match write_kwin_script() {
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

fn write_kwin_script() -> std::io::Result<PathBuf> {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let directory = runtime.join("tessera-desktop");
    fs::DirBuilder::new().recursive(true).mode(0o700).create(&directory)?;
    fs::set_permissions(&directory, fs::Permissions::from_mode(0o700))?;
    let script = directory.join("kwin-target.js");
    fs::write(&script, KWIN_SCRIPT)?;
    Ok(script)
}

fn same(left: &Path, right: &Path) -> bool {
    fs::canonicalize(left).ok().zip(fs::canonicalize(right).ok()).is_some_and(|(left, right)| left == right)
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn the_installed_program_is_the_command_without_its_arguments() {
        let service = "[D-BUS Service]\nName=dev.panzer.tessera.Desktop\nExec=/nix/store/new/bin/tessera-desktop --service\n";
        assert_eq!(program(service), Some("/nix/store/new/bin/tessera-desktop"));
        assert_eq!(program("[D-BUS Service]\nExec = /usr/bin/tessera-desktop\n"), Some("/usr/bin/tessera-desktop"));
        assert_eq!(program("[D-BUS Service]\nName=dev.panzer.tessera.Desktop\n"), None);
        assert_eq!(program("[D-BUS Service]\nExec=\n"), None);
    }
}
