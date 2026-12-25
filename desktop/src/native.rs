pub use cxx_qt_lib::QString;

#[cxx_qt::bridge(namespace = "tessera")]
pub mod ffi {
    struct CameraFrame {
        serial: u64,
        width: i32,
        height: i32,
        rgb: Vec<u8>,
    }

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
        #[rust_name = "set_quick_input_region"]
        fn setQuickInputRegion(x: i32, y: i32, width: i32, height: i32);
        #[rust_name = "focus_window_xid"]
        fn focusWindowXid() -> u64;
        #[rust_name = "open_url"]
        fn openUrl(url: &QString) -> bool;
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
        #[rust_name = "format_day"]
        fn formatDay(millis: i64) -> QString;
        #[rust_name = "downloads_folder"]
        fn downloadsFolder() -> QString;

        include!("tessera-desktop/cpp/highlighter.h");
        #[namespace = ""]
        type QQuickTextDocument;

        #[rust_name = "highlight_markdown"]
        unsafe fn highlightMarkdown(document: *mut QQuickTextDocument, colors: &QString);
    }

    extern "Rust" {
        fn tray_action(id: &QString);
        fn markdown_highlights(text: &QString) -> Vec<i32>;
        fn camera_frame(seen: u64) -> CameraFrame;
    }
}

fn tray_action(id: &QString) {
    crate::platform::tray_action(&id.to_string());
}

fn markdown_highlights(text: &QString) -> Vec<i32> {
    tessera_core::markdown::highlights_utf16(&text.to_string())
        .into_iter()
        .flat_map(|highlight| [highlight.style as i32, highlight.start as i32, highlight.end as i32])
        .collect()
}

fn camera_frame(seen: u64) -> ffi::CameraFrame {
    match crate::camera::newer(seen) {
        Some((serial, picture)) => ffi::CameraFrame { serial, width: picture.width as i32, height: picture.height as i32, rgb: picture.rgb },
        None => ffi::CameraFrame { serial: seen, width: 0, height: 0, rgb: Vec::new() },
    }
}

const HIDDEN_WAITING: &str = "devices to update before the hidden space can change: ";

pub fn tr(text: &str) -> String {
    if let Some(names) = text.strip_prefix(HIDDEN_WAITING) {
        return translate("Update these devices to change this hidden space: %1.").replace("%1", names);
    }
    translate(text)
}

fn translate(text: &str) -> String {
    ffi::translate_text(&QString::from("rust"), &QString::from(text)).to_string()
}

pub fn day(millis: u64) -> String {
    ffi::format_day(millis as i64).to_string()
}

pub fn downloads_folder() -> std::path::PathBuf {
    ffi::downloads_folder().to_string().into()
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
    use std::ffi::{CStr, CString, c_char};

    use serde_json::Value;

    unsafe extern "C" {
        fn tesseraDescribeMarkdownFormats(text: *const c_char, at: i32, inserted: *const c_char) -> *const c_char;
    }

    fn highlighted(text: &str, inserted: &str) -> Value {
        let at = i32::try_from(text.encode_utf16().count()).unwrap();
        let (text, inserted) = (CString::new(text).unwrap(), CString::new(inserted).unwrap());
        let described = unsafe { CStr::from_ptr(tesseraDescribeMarkdownFormats(text.as_ptr(), at, inserted.as_ptr())) };
        serde_json::from_str(described.to_str().unwrap()).unwrap()
    }

    fn format<'a>(described: &'a Value, text: &str) -> &'a Value {
        described["ranges"].as_array().unwrap().iter().find(|range| range["text"] == text).unwrap_or_else(|| panic!("{text:?} has no format in {described}"))
    }

    #[test]
    fn the_editor_highlighter_styles_markdown_and_never_touches_the_text() {
        let note = "# Trip\n- [ ] Взять **паспорт**\n`metro` and [map](https://maps.example.com)\n---\n> water\nCity | Day";
        let described = highlighted(note, "\n--- | ---");
        assert_eq!(described["text"], format!("{note}\n--- | ---"), "only styling changes, never the text");
        assert_eq!(described["undone"], note, "one undo takes back exactly the typed line, highlighting adds no step of its own");
        assert_eq!(described["cleared"], true, "turning Markdown off removes every format");
        let marker = format(&described, "#");
        assert_eq!((marker["foreground"].as_str(), marker["weight"].as_i64()), (Some("#9bb0c9"), Some(600)), "a heading marker is muted and heavier");
        assert_eq!(format(&described, " Trip")["weight"], 600);
        assert_eq!((format(&described, "[ ]")["foreground"].as_str(), format(&described, "[ ]")["weight"].as_i64()), (Some("#3d8bfd"), Some(600)), "a task box stands out");
        assert_eq!(format(&described, "**")["foreground"], "#9bb0c9");
        assert_eq!(format(&described, "паспорт")["weight"], 700, "positions count UTF-16 units like Qt");
        let code = format(&described, "metro");
        assert_eq!((code["mono"].as_bool(), code["background"].as_str()), (Some(true), Some("#23272c")), "code is monospace on a surface");
        let link = format(&described, "map");
        assert_eq!((link["foreground"].as_str(), link["underline"].as_bool()), (Some("#3d8bfd"), Some(true)));
        assert_eq!(format(&described, "https://maps.example.com")["foreground"], "#8c919a");
        assert_eq!(format(&described, "---")["foreground"], "#666c76", "a rule has its own colour");
        assert_eq!(format(&described, " water")["foreground"], "#8c919a");
        assert_eq!(format(&described, "City ")["weight"], 600, "typing the delimiter row turns the line above into a table header");
        assert!(described["ranges"].as_array().unwrap().iter().all(|range| range["text"] != "Взять "), "plain words keep the default format");
    }
}
