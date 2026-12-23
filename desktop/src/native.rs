pub use cxx_qt_lib::QString;

#[cxx_qt::bridge(namespace = "tessera")]
pub mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        #[namespace = ""]
        type QString = cxx_qt_lib::QString;

        include!("tessera-desktop/cpp/native.h");

        #[rust_name = "prepare_application"]
        fn prepareApplication();
        #[rust_name = "use_software_without_opengl"]
        fn useSoftwareWithoutOpenGL() -> bool;
        #[rust_name = "use_activation_token"]
        fn useActivationToken(token: &QString);
        #[rust_name = "watch_control_key"]
        fn watchControlKey();
        #[rust_name = "copy_text"]
        fn copyText(text: &QString);
        #[rust_name = "clear_clipboard_if"]
        fn clearClipboardIf(text: &QString) -> bool;
        #[rust_name = "any_window_active"]
        fn anyWindowActive() -> bool;
        #[rust_name = "grab_keyboard"]
        fn grabKeyboard(grab: bool) -> bool;
        #[rust_name = "focus_window_xid"]
        fn focusWindowXid() -> u64;
        #[rust_name = "open_url"]
        fn openUrl(url: &QString);
        fn quit();
        #[rust_name = "exec_application"]
        fn execApplication() -> i32;
        #[rust_name = "tray_available"]
        fn trayAvailable() -> bool;
        #[rust_name = "tray_show"]
        fn trayShow(labels: &QString, tooltip: &QString, icon_state: i32);
        #[rust_name = "tray_hide"]
        fn trayHide();
        #[rust_name = "apply_language"]
        fn applyLanguage(language: &QString) -> bool;
        #[rust_name = "apply_theme"]
        fn applyTheme(dark: bool);
        #[rust_name = "translate_text"]
        fn translate(context: &QString, text: &QString) -> QString;
    }

    extern "Rust" {
        fn tray_action(id: &QString);
    }
}

fn tray_action(id: &QString) {
    crate::platform::tray_action(&id.to_string());
}

const HIDDEN_WAITING: &str = "devices to update before the hidden space can change";
const HIDDEN_WAITING_GENERIC: &str = "every device needs to update before the hidden space can change";

fn source(text: &str) -> &str {
    if text.starts_with(HIDDEN_WAITING) { HIDDEN_WAITING_GENERIC } else { text }
}

pub fn tr(text: &str) -> String {
    ffi::translate_text(&QString::from("rust"), &QString::from(source(text))).to_string()
}

pub fn apply_language(language: &str) -> bool {
    ffi::apply_language(&QString::from(language))
}

pub fn apply_theme(dark: bool) {
    ffi::apply_theme(dark);
}

unsafe extern "C" {
    fn tesseraRememberEngine(engine: *mut std::ffi::c_void);
    fn tesseraRetranslate();
}

pub fn remember_engine(engine: *mut std::ffi::c_void) {
    unsafe { tesseraRememberEngine(engine) }
}

pub fn retranslate() {
    unsafe { tesseraRetranslate() }
}

pub fn trn(text: &str, args: &[&str]) -> String {
    let mut out = tr(text);
    for (index, arg) in args.iter().enumerate() {
        out = out.replace(&format!("%{}", index + 1), arg);
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_hidden_space_wait_with_device_names_finds_its_translated_generic_text() {
        assert_eq!(super::source("devices to update before the hidden space can change: Pixel 7, Old laptop"), "every device needs to update before the hidden space can change");
        assert_eq!(super::source("the group Work already exists"), "the group Work already exists");
    }
}
