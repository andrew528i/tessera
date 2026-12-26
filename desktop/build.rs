use std::path::Path;

use cxx_qt_build::{CxxQtBuilder, QmlModule};
use qt_build_utils::{QResource, QResourceFile, QResources};

#[cfg(windows)]
#[path = "windows/resource.rs"]
mod resource;

const QML: [&str; 94] = [
    "qml/AppDialog.qml",
    "qml/SteadyLabel.qml",
    "qml/ScrollRoom.qml",
    "qml/Main.qml",
    "qml/Overlay.qml",
    "qml/BankCard.qml",
    "qml/BrowserIcon.qml",
    "qml/BrowserPairing.qml",
    "qml/BrowsersPage.qml",
    "qml/ChipStrip.qml",
    "qml/Reveal.qml",
    "qml/HistoryView.qml",
    "qml/TesseraDialog.qml",
    "qml/Hint.qml",
    "qml/NetworkNote.qml",
    "qml/NetworkStep.qml",
    "qml/EntryDetails.qml",
    "qml/EntryForm.qml",
    "qml/MarkdownLinkDialog.qml",
    "qml/MarkdownNote.qml",
    "qml/MarkdownView.qml",
    "qml/EntryIcon.qml",
    "qml/DeviceIcon.qml",
    "qml/GeneratedPasswords.qml",
    "qml/GroupDeleteDialog.qml",
    "qml/GroupManager.qml",
    "qml/Mark.qml",
    "qml/OverlayButton.qml",
    "qml/TesseraPalette.qml",
    "qml/TesseraRadio.qml",
    "qml/ThemeState.qml",
    "qml/TotpBadge.qml",
    "qml/Pill.qml",
    "qml/ImportExport.qml",
    "qml/Activity.qml",
    "qml/MainWindow.qml",
    "qml/SearchBox.qml",
    "qml/AddDeviceDialog.qml",
    "qml/CameraPicture.qml",
    "qml/CameraScanner.qml",
    "qml/ConnectionHelp.qml",
    "qml/FirewallNote.qml",
    "qml/JoinPage.qml",
    "qml/QrCode.qml",
    "qml/ScanCodeDialog.qml",
    "qml/ShareNetworkDialog.qml",
    "qml/ChangePasswordDialog.qml",
    "qml/ChooseEntriesDialog.qml",
    "qml/DeleteConfirmDialog.qml",
    "qml/DevicesPage.qml",
    "qml/DuplicateDialog.qml",
    "qml/EmptyTrashDialog.qml",
    "qml/EntryPane.qml",
    "qml/GroupNameDialog.qml",
    "qml/HiddenSpacesPage.qml",
    "qml/HealthPage.qml",
    "qml/ImportExportPage.qml",
    "qml/JournalPage.qml",
    "qml/LabeledField.qml",
    "qml/NewerFormatDialog.qml",
    "qml/PageHeader.qml",
    "qml/PasswordsPage.qml",
    "qml/PurgeDialog.qml",
    "qml/RecoverDialog.qml",
    "qml/RemoveDeviceDialog.qml",
    "qml/RenameDeviceDialog.qml",
    "qml/RestoreVersionDialog.qml",
    "qml/SettingsActionRow.qml",
    "qml/SettingsCard.qml",
    "qml/Shake.qml",
    "qml/SettingsChoiceRow.qml",
    "qml/SettingsDivider.qml",
    "qml/SettingsPage.qml",
    "qml/SettingsRow.qml",
    "qml/Sidebar.qml",
    "qml/SidebarRow.qml",
    "qml/ToggleSwitch.qml",
    "qml/TotpOfferDialog.qml",
    "qml/TrashPage.qml",
    "qml/UndoImportDialog.qml",
    "qml/UnlockPage.qml",
    "qml/WelcomePage.qml",
    "qml/Banner.qml",
    "qml/EmptyState.qml",
    "qml/Icon.qml",
    "qml/TesseraBusyIndicator.qml",
    "qml/TesseraComboBox.qml",
    "qml/TesseraMenu.qml",
    "qml/TesseraMenuItem.qml",
    "qml/TesseraMenuSeparator.qml",
    "qml/TesseraScrollBar.qml",
    "qml/TesseraSlider.qml",
    "qml/TesseraSpinBox.qml",
    "qml/TesseraTextField.qml",
];

fn main() {
    let native = match std::env::var("CARGO_CFG_TARGET_OS").as_deref() {
        Ok("linux") => "cpp/native_linux.cpp",
        Ok("windows") => "cpp/native_windows.cpp",
        Ok("macos") => "cpp/native_mac.mm",
        system => panic!("Tessera Desktop has no platform code for {system:?}"),
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut resources_files: Vec<QResourceFile> = [
        "qml/Search.js",
        "qml/Theme.js",
        "qml/Versions.js",
        "qml/Hints.js",
        "qml/Keys.js",
        "qml/Files.js",
        "qml/Groups.js",
        "qml/Icons.js",
        "qml/qr-code.png",
        "qml/icons/source-tessera.svg",
        "qml/icons/source-keepassxc.svg",
        "qml/icons/source-1password.svg",
        "qml/icons/source-bitwarden.svg",
        "qml/icons/source-apple.svg",
        "qml/icons/source-chrome.svg",
        "qml/icons/source-chromium.svg",
        "qml/icons/source-firefox.svg",
        "qml/icons/source-librewolf.svg",
        "qml/icons/source-brave.svg",
        "qml/icons/source-vivaldi.svg",
        "qml/icons/source-edge.svg",
        "qml/icons/source-opera.svg",
        "qml/icons/source-samsung-internet.svg",
        "qml/icons/source-duckduckgo.svg",
        "qml/icons/source-vanadium.svg",
        "qml/icons/source-browser.svg",
    ]
        .into_iter()
        .map(|file| QResourceFile::new(root.join(file)).alias(file))
        .collect();
    for language in ["de", "en", "es", "fr", "it", "ja", "pl", "pt_BR", "ru"] {
        let name = format!("translations/{language}.qm");
        println!("cargo::rerun-if-changed={name}");
        resources_files.push(QResourceFile::new(root.join(&name)).alias(&name));
    }
    let qml_files: Vec<String> = QML.iter().map(|file| root.join(file).to_string_lossy().into_owned()).collect();
    let _ = qml_files;
    let files = resources_files;
    let resources = QResources::new().resource(QResource::new().files(files));
    println!("cargo::rerun-if-changed=data/kwin-target.js");
    println!("cargo::rerun-if-changed=data/kwin-raise.js");
    if native == "cpp/native_linux.cpp" {
        println!("cargo::rustc-link-arg=-Wl,--push-state,--no-as-needed");
        println!("cargo::rustc-link-arg=-lQt6Widgets");
        println!("cargo::rustc-link-arg=-lQt6Quick");
        println!("cargo::rustc-link-arg=-Wl,--pop-state");
    }
    if native == "cpp/native_windows.cpp" {
        println!("cargo::rustc-link-lib=dwmapi");
        println!("cargo::rustc-link-lib=user32");
    }
    if native == "cpp/native_mac.mm" {
        println!("cargo::rerun-if-changed=cpp/native_mac.mm");
        println!("cargo::rerun-if-changed=cpp/platform.h");
        for framework in ["AppKit", "ApplicationServices", "Carbon", "ScreenCaptureKit", "Security", "ServiceManagement", "UserNotifications"] {
            println!("cargo::rustc-link-lib=framework={framework}");
        }
        println!("cargo::rustc-link-arg=-Wl,-rpath,@executable_path/../Frameworks");
    }
    let builder = CxxQtBuilder::new_qml_module(QmlModule::new("dev.panzer.tessera.desktop").qml_files(QML))
        .qt_module("Quick")
        .qt_module("Widgets")
        .files(["src/backend.rs", "src/native.rs"])
        .cpp_file("cpp/native.cpp")
        .cpp_file(native)
        .cpp_file("cpp/highlighter.cpp")
        .qrc_resources(resources);
    let builder = unsafe {
        builder.cc_builder(|compiler| {
            compiler.flag_if_supported("/utf-8");
            if native == "cpp/native_mac.mm" {
                compiler.flag("-fobjc-arc");
            }
        })
    };
    builder.build();
    #[cfg(windows)]
    resource::embed("..", "tessera-desktop", "Tessera");
}
