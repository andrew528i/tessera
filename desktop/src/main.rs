#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod backend;
mod camera;
mod client;
mod controller;
mod extension;
#[cfg(test)]
mod scenario;
mod features;
mod icons;
mod markdown;
mod native;
mod platform;
mod qr;
mod settings;
mod tray;
#[cfg(test)]
mod testing;
mod totp;

use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use cxx_qt_lib::{QQmlApplicationEngine, QUrl};

const MAIN: &str = "qrc:/qt/qml/dev/panzer/tessera/desktop/qml/Main.qml";
const USAGE: &str = "Usage: tessera-desktop [--quick | --quit | --scan-qr | --service | --version] [FILE]\n\nWithout options it opens Tessera, or shows the copy that already runs.\nFILE  opens Tessera Desktop's import with that file.\n--quick  opens the quick overlay.\n--quit  ends the running Tessera, and fails when none runs.\n--scan-qr  reads a TOTP QR code from a part of the screen you select and adds it to an entry.\n--service  starts Tessera without opening its window, as D-Bus does on demand.\n--version  prints the version.";
const QUIT: Duration = Duration::from_secs(20);
const POLL: Duration = Duration::from_millis(100);

static BROKEN: AtomicBool = AtomicBool::new(false);

#[cfg(test)]
#[used]
#[cfg_attr(target_os = "linux", unsafe(link_section = ".init_array"))]
#[cfg_attr(target_os = "macos", unsafe(link_section = "__DATA,__mod_init_func"))]
#[cfg_attr(windows, unsafe(link_section = ".CRT$XCU"))]
static ISOLATION_GUARD: extern "C" fn() = stop_unless_isolated;

#[cfg(test)]
extern "C" fn stop_unless_isolated() {
    if let Err(error) = platform::guard::check("cargo test for desktop") {
        eprintln!("{error}");
        std::process::exit(1);
    }
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => run(true, None),
        ["--quick"] => quick(),
        ["--quit"] => quit(),
        ["--service"] => run(false, None),
        ["--scan-qr"] => scan(),
        ["--help" | "-h"] => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        ["--version" | "-V"] => {
            println!("tessera-desktop {}", tessera_core::RELEASE);
            ExitCode::SUCCESS
        }
        [file] if !file.starts_with('-') => match file_path(file) {
            Some(path) => run(true, Some(path)),
            None => {
                eprintln!("{USAGE}");
                ExitCode::from(2)
            }
        },
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn file_path(argument: &str) -> Option<String> {
    if argument.contains("://") {
        url::Url::parse(argument).ok()?.to_file_path().ok().map(|path| path.to_string_lossy().into_owned())
    } else {
        Some(argument.to_owned())
    }
}

fn run(open: bool, file: Option<String>) -> ExitCode {
    if open && file.as_deref().is_some_and(platform::open_running) {
        return ExitCode::SUCCESS;
    }
    if (open && file.is_none() && platform::raise_running()) || (!open && platform::running()) {
        return ExitCode::SUCCESS;
    }
    if let Some(path) = file {
        *backend::OPEN_FILE.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(path);
    }
    backend::OPEN_AT_START.store(open, Ordering::SeqCst);
    launch()
}

fn quick() -> ExitCode {
    if platform::quick_running() || (platform::running() && platform::show_running()) {
        return ExitCode::SUCCESS;
    }
    backend::OPEN_AT_START.store(false, Ordering::SeqCst);
    backend::OPEN_QUICK_AT_START.store(true, Ordering::SeqCst);
    launch()
}

fn quit() -> ExitCode {
    if !platform::quit_running() {
        return ExitCode::FAILURE;
    }
    let asked = Instant::now();
    while platform::running() {
        if asked.elapsed() > QUIT {
            eprintln!("The running Tessera did not end");
            return ExitCode::FAILURE;
        }
        thread::sleep(POLL);
    }
    ExitCode::SUCCESS
}

fn launch() -> ExitCode {
    platform::register_app();
    std::thread::spawn(platform::browser_apps::connect);
    native::ffi::prepare_application();
    if native::ffi::use_software_without_opengl() {
        eprintln!("OpenGL is not available, so Tessera draws its windows in software");
    }
    native::apply_language(&crate::settings::load(&crate::settings::config_dir()).language);
    let mut engine = QQmlApplicationEngine::new();
    native::remember_engine(engine.as_mut_ptr() as *mut std::ffi::c_void);
    if let Some(mut engine) = engine.as_mut() {
        engine
            .as_mut()
            .on_object_creation_failed(|_, url| {
                eprintln!("Cannot load the interface from {url}");
                BROKEN.store(true, Ordering::SeqCst);
                native::ffi::quit();
            })
            .release();
        engine.load(&QUrl::from(MAIN));
    }
    let code = native::ffi::exec_application();
    native::remember_engine(std::ptr::null_mut());
    drop(engine);
    if BROKEN.load(Ordering::SeqCst) || code != 0 { ExitCode::FAILURE } else { ExitCode::SUCCESS }
}

fn scan() -> ExitCode {
    platform::register_app();
    let uri = match qr::scan(true) {
        Ok(Some(uri)) => uri,
        Ok(None) => return ExitCode::SUCCESS,
        Err(error) => {
            platform::notify(&error, "");
            return ExitCode::FAILURE;
        }
    };
    match platform::import_totp(&uri) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            platform::notify("Could not import TOTP", &error);
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_desktop_crate_carries_the_product_release() {
        assert_eq!(env!("CARGO_PKG_VERSION"), tessera_core::RELEASE, "desktop/Cargo.toml repeats the version of the root Cargo.toml");
    }

    #[test]
    fn every_screen_file_is_built_into_the_app() {
        let build = include_str!("../build.rs");
        let files = std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/qml")).unwrap();
        let missing: Vec<String> = files
            .map(|file| file.unwrap().file_name().into_string().unwrap())
            .filter(|name| name.ends_with(".qml") || name.ends_with(".js"))
            .filter(|name| !build.contains(&format!("\"qml/{name}\"")))
            .collect();
        assert!(missing.is_empty(), "add them to desktop/build.rs: {missing:?}");
    }
}
