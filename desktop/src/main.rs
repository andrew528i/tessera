mod backend;
mod client;
mod controller;
mod features;
mod icons;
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

use cxx_qt_lib::{QQmlApplicationEngine, QUrl};

const MAIN: &str = "qrc:/qt/qml/dev/panzer/tessera/desktop/qml/Main.qml";
const USAGE: &str = "Usage: tessera-desktop [--scan-qr | --service]\n\nWithout options it opens Tessera, or shows the copy that already runs.\n--scan-qr  reads a TOTP QR code from a part of the screen you select and adds it to an entry.\n--service  starts Tessera without opening its window, as D-Bus does on demand.";

static BROKEN: AtomicBool = AtomicBool::new(false);

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => run(true),
        ["--service"] => run(false),
        ["--scan-qr"] => scan(),
        ["--help" | "-h"] => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn run(open: bool) -> ExitCode {
    if (open && platform::show_running()) || (!open && platform::running()) {
        return ExitCode::SUCCESS;
    }
    backend::OPEN_AT_START.store(open, Ordering::SeqCst);
    native::ffi::prepare_application();
    native::apply_language(&crate::settings::load(&crate::settings::config_dir()).language);
    let mut engine = QQmlApplicationEngine::new();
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
    drop(engine);
    if BROKEN.load(Ordering::SeqCst) || code != 0 { ExitCode::FAILURE } else { ExitCode::SUCCESS }
}

fn scan() -> ExitCode {
    let uri = match qr::scan(true) {
        Ok(Some(uri)) => uri,
        Ok(None) => return ExitCode::SUCCESS,
        Err(error) => {
            platform::notify(&error);
            return ExitCode::FAILURE;
        }
    };
    match platform::import_totp(&uri) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            platform::notify(&format!("Could not import TOTP: {error}"));
            ExitCode::FAILURE
        }
    }
}
