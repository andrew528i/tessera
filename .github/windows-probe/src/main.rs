mod probe;

use std::process::ExitCode;

use cxx_qt_lib::{QGuiApplication, QQmlApplicationEngine, QUrl};

fn main() -> ExitCode {
    let mut app = QGuiApplication::new();
    let mut engine = QQmlApplicationEngine::new();
    if let Some(engine) = engine.as_mut() {
        engine.load(&QUrl::from("qrc:/qt/qml/dev/panzer/tessera/probe/qml/Main.qml"));
    }
    let code = app.as_mut().map_or(1, |app| app.exec());
    if code == 0 { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
