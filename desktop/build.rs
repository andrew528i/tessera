use std::path::Path;

use cxx_qt_build::{CxxQtBuilder, QmlModule};
use qt_build_utils::{QResource, QResourceFile, QResources};

const QML: [&str; 16] = [
    "qml/Main.qml",
    "qml/Overlay.qml",
    "qml/BankCard.qml",
    "qml/ChipStrip.qml",
    "qml/EntryDetails.qml",
    "qml/EntryForm.qml",
    "qml/EntryIcon.qml",
    "qml/GeneratedPasswords.qml",
    "qml/GroupManager.qml",
    "qml/Mark.qml",
    "qml/OverlayButton.qml",
    "qml/TesseraPalette.qml",
    "qml/TotpBadge.qml",
    "qml/ImportExport.qml",
    "qml/Activity.qml",
    "qml/MainWindow.qml",
];

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let files = ["qml/Search.js", "qml/Groups.js", "qml/qr-code.png"].map(|file| QResourceFile::new(root.join(file)).alias(file));
    let resources = QResources::new().resource(QResource::new().files(files));
    println!("cargo::rerun-if-changed=data/kwin-target.js");
    println!("cargo::rustc-link-arg=-Wl,--push-state,--no-as-needed");
    println!("cargo::rustc-link-arg=-lQt6Widgets");
    println!("cargo::rustc-link-arg=-Wl,--pop-state");
    CxxQtBuilder::new_qml_module(QmlModule::new("dev.panzer.tessera.desktop").qml_files(QML))
        .qt_module("Quick")
        .qt_module("Widgets")
        .files(["src/backend.rs", "src/native.rs"])
        .cpp_file("cpp/native.cpp")
        .qrc_resources(resources)
        .build();
}
