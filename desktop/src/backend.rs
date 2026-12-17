use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use serde_json::Value;
use tessera_core::format;
use zeroize::Zeroizing;

use crate::client::Client;
use crate::controller::{self, Clock, Controller, Effect, Reply, Update, Window};
use crate::features;
use crate::icons::WebsiteIcons;
use crate::native::ffi as native;
use crate::platform::{self, Desktop, Event, Typer};

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(bool, window_visible, cxx_name = "windowVisible")]
        #[qproperty(QString, window_view, cxx_name = "windowView")]
        #[qproperty(QString, window_status, cxx_name = "windowStatus")]
        #[qproperty(bool, ssh_keys, cxx_name = "sshKeys", READ, CONSTANT)]
        #[qproperty(QString, generator_lengths, cxx_name = "generatorLengths", READ, CONSTANT)]
        type Backend = super::BackendRust;

        #[qsignal]
        #[cxx_name = "hideRequested"]
        fn hide_requested(self: Pin<&mut Backend>);
        #[qsignal]
        #[cxx_name = "openRequested"]
        fn open_requested(self: Pin<&mut Backend>, search: QString);
        #[qsignal]
        #[cxx_name = "targetContextChanged"]
        fn target_context_changed(self: Pin<&mut Backend>, caption: QString, resource_class: QString, desktop_file_name: QString);
        #[qsignal]
        #[cxx_name = "unlockShown"]
        fn unlock_shown(self: Pin<&mut Backend>);
        #[qsignal]
        #[cxx_name = "secretsCleared"]
        fn secrets_cleared(self: Pin<&mut Backend>);
        #[qsignal]
        #[cxx_name = "entriesReady"]
        fn entries_ready(self: Pin<&mut Backend>, entries: QString, groups: QString);
        #[qsignal]
        #[cxx_name = "errorShown"]
        fn error_shown(self: Pin<&mut Backend>, message: QString);
        #[qsignal]
        #[cxx_name = "statusShown"]
        fn status_shown(self: Pin<&mut Backend>, message: QString);
        #[qsignal]
        #[cxx_name = "smsCodesReady"]
        fn sms_codes_ready(self: Pin<&mut Backend>, codes: QString);
        #[qsignal]
        #[cxx_name = "generatedReady"]
        fn generated_ready(self: Pin<&mut Backend>, items: QString);
        #[qsignal]
        #[cxx_name = "freshPasswordReady"]
        fn fresh_password_ready(self: Pin<&mut Backend>, password: QString);
        #[qsignal]
        #[cxx_name = "totpImportStarted"]
        fn totp_import_started(self: Pin<&mut Backend>, uri: QString);
        #[qsignal]
        #[cxx_name = "detailsReady"]
        fn details_ready(self: Pin<&mut Backend>, path: QString, fields: QString, attachments: QString, totp: QString, valid_until: f64);
        #[qsignal]
        #[cxx_name = "detailsTotpReady"]
        fn details_totp_ready(self: Pin<&mut Backend>, path: QString, totp: QString, valid_until: f64);
        #[qsignal]
        #[cxx_name = "editorValuesReady"]
        fn editor_values_ready(self: Pin<&mut Backend>, path: QString, values: QString, snapshot: QString);
        #[qsignal]
        #[cxx_name = "editorTotpReady"]
        fn editor_totp_ready(self: Pin<&mut Backend>, uri: QString);
        #[qsignal]
        #[cxx_name = "entrySaved"]
        fn entry_saved(self: Pin<&mut Backend>, path: QString);
        #[qsignal]
        #[cxx_name = "mutationDone"]
        fn mutation_done(self: Pin<&mut Backend>, message: QString);
        #[qsignal]
        #[cxx_name = "passwordGenerated"]
        fn password_generated(self: Pin<&mut Backend>, password: QString);
        #[qsignal]
        #[cxx_name = "websiteIconReady"]
        fn website_icon_ready(self: Pin<&mut Backend>, site: QString, icon: QString, quality: i32);
        #[qsignal]
        #[cxx_name = "loadingAssigned"]
        fn loading_assigned(self: Pin<&mut Backend>, loading: bool);
        #[qsignal]
        #[cxx_name = "statusAssigned"]
        fn status_assigned(self: Pin<&mut Backend>, status: QString);
        #[qsignal]
        #[cxx_name = "statusErrorAssigned"]
        fn status_error_assigned(self: Pin<&mut Backend>, error: bool);
        #[qsignal]
        #[cxx_name = "unlockVisibleAssigned"]
        fn unlock_visible_assigned(self: Pin<&mut Backend>, visible: bool);
        #[qsignal]
        #[cxx_name = "importPreviewReady"]
        fn import_preview_ready(self: Pin<&mut Backend>, preview: QString);
        #[qsignal]
        #[cxx_name = "importFinished"]
        fn import_finished(self: Pin<&mut Backend>, report: QString);
        #[qsignal]
        #[cxx_name = "activityReady"]
        fn activity_ready(self: Pin<&mut Backend>, activity: QString);
        #[qsignal]
        #[cxx_name = "undoPreviewReady"]
        fn undo_preview_ready(self: Pin<&mut Backend>, preview: QString);
        #[qsignal]
        #[cxx_name = "exportLost"]
        fn export_lost(self: Pin<&mut Backend>, losses: QString);
        #[qsignal]
        #[cxx_name = "exportDone"]
        fn export_done(self: Pin<&mut Backend>, message: QString);

        #[qinvokable]
        fn unlock(self: Pin<&mut Backend>, password: &QString);
        #[qinvokable]
        fn lock(self: Pin<&mut Backend>);
        #[qinvokable]
        fn close(self: Pin<&mut Backend>);
        #[qinvokable]
        #[cxx_name = "searchEntries"]
        fn search_entries(self: &Backend, candidates: &QString, query: &QString) -> QString;
        #[qinvokable]
        #[cxx_name = "cardFace"]
        fn card_face(self: &Backend, number: &QString, url: &QString, tile: &QString) -> QString;
        #[qinvokable]
        #[cxx_name = "typedValue"]
        fn typed_value(self: &Backend, name: &QString, text: &QString) -> QString;
        #[qinvokable]
        #[cxx_name = "typedShown"]
        fn typed_shown(self: &Backend, name: &QString, value: &QString) -> QString;
        #[qinvokable]
        #[cxx_name = "rememberSearch"]
        fn remember_search(self: Pin<&mut Backend>, text: &QString);
        #[qinvokable]
        #[cxx_name = "selectValue"]
        fn select_value(self: Pin<&mut Backend>, path: &QString, field: &QString, action: &QString, totp_period: i32);
        #[qinvokable]
        #[cxx_name = "copyValue"]
        fn copy_with_message(self: Pin<&mut Backend>, value: &QString, message: &QString, valid_until: f64, sensitive: bool);
        #[qinvokable]
        #[cxx_name = "openUrl"]
        fn open_url(self: Pin<&mut Backend>, url: &QString);
        #[qinvokable]
        #[cxx_name = "loadDetails"]
        fn load_details(self: Pin<&mut Backend>, path: &QString, has_totp: bool, silent: bool, totp_period: i32);
        #[qinvokable]
        #[cxx_name = "editEntry"]
        fn edit_entry(self: Pin<&mut Backend>, path: &QString);
        #[qinvokable]
        #[cxx_name = "captureEditorTotp"]
        fn capture_editor_totp(self: Pin<&mut Backend>);
        #[qinvokable]
        #[cxx_name = "importTotpIntoEntry"]
        fn import_totp_into_entry(self: Pin<&mut Backend>, path: &QString, uri: &QString);
        #[qinvokable]
        #[cxx_name = "deleteEntry"]
        fn delete_entry(self: Pin<&mut Backend>, path: &QString);
        #[qinvokable]
        #[cxx_name = "exportPasskey"]
        fn export_passkey(self: Pin<&mut Backend>, path: &QString, password: &QString, file: &QString);
        #[qinvokable]
        #[cxx_name = "previewImport"]
        fn preview_import(self: Pin<&mut Backend>, path: &QString, password: &QString, key_file: &QString);
        #[qinvokable]
        #[cxx_name = "importFile"]
        fn import_file(self: Pin<&mut Backend>, path: &QString, password: &QString, key_file: &QString, placement: &QString, group: &QString);
        #[qinvokable]
        #[cxx_name = "loadActivity"]
        fn load_activity(self: Pin<&mut Backend>);
        #[qinvokable]
        #[cxx_name = "undoPreview"]
        fn undo_preview(self: Pin<&mut Backend>, id: &QString);
        #[qinvokable]
        #[cxx_name = "undoImport"]
        fn undo_import(self: Pin<&mut Backend>, id: &QString);
        #[qinvokable]
        #[cxx_name = "exportPreview"]
        fn export_preview(self: Pin<&mut Backend>, format: &QString, password: &QString);
        #[qinvokable]
        #[cxx_name = "exportFile"]
        fn export_file(self: Pin<&mut Backend>, format: &QString, password: &QString, path: &QString);
        #[qinvokable]
        #[cxx_name = "createGroup"]
        fn create_group(self: Pin<&mut Backend>, name: &QString);
        #[qinvokable]
        #[cxx_name = "renameGroup"]
        fn rename_group(self: Pin<&mut Backend>, old_name: &QString, new_name: &QString);
        #[qinvokable]
        #[cxx_name = "deleteGroup"]
        fn delete_group(self: Pin<&mut Backend>, name: &QString);
        #[qinvokable]
        #[cxx_name = "saveEntry"]
        fn save_entry(self: Pin<&mut Backend>, request: &QString);
        #[qinvokable]
        #[cxx_name = "selectSms"]
        fn select_sms(self: Pin<&mut Backend>, code: &QString, action: &QString);
        #[qinvokable]
        #[cxx_name = "loadGenerated"]
        fn load_generated(self: Pin<&mut Backend>);
        #[qinvokable]
        #[cxx_name = "freshPassword"]
        fn fresh_password(self: Pin<&mut Backend>, style: &QString, length: i32);
        #[qinvokable]
        #[cxx_name = "useGenerated"]
        fn use_generated(self: Pin<&mut Backend>, id: &QString, password: &QString, place: &QString, action: &QString);
        #[qinvokable]
        #[cxx_name = "forgetGenerated"]
        fn forget_generated(self: Pin<&mut Backend>, id: &QString);
        #[qinvokable]
        #[cxx_name = "generatePassword"]
        fn generate_password(self: Pin<&mut Backend>, style: &QString, length: i32);
        #[qinvokable]
        #[cxx_name = "fitPanel"]
        fn fit_panel(self: Pin<&mut Backend>, height: f64);
        #[qinvokable]
        #[cxx_name = "loadCodes"]
        fn load_codes(self: Pin<&mut Backend>);
        #[qinvokable]
        #[cxx_name = "checkInactivity"]
        fn check_inactivity(self: Pin<&mut Backend>);
        #[qinvokable]
        #[cxx_name = "handOverToNewerInstall"]
        fn hand_over_to_newer_install(self: Pin<&mut Backend>);
    }

    impl cxx_qt::Threading for Backend {}
    impl cxx_qt::Initialize for Backend {}
}

use qobject::Backend;

pub static OPEN_AT_START: AtomicBool = AtomicBool::new(false);

pub struct BackendRust {
    window_visible: bool,
    window_view: QString,
    window_status: QString,
    ssh_keys: bool,
    generator_lengths: QString,
    controller: Controller,
    typer: Typer,
    desktop: Option<Desktop>,
}

struct SystemClock {
    started: Instant,
}

impl Clock for SystemClock {
    fn wall(&self) -> f64 {
        controller::epoch()
    }

    fn uptime(&self) -> Duration {
        self.started.elapsed()
    }
}

impl Default for BackendRust {
    fn default() -> Self {
        let socket = std::env::var_os("TESSERA_SOCKET").map_or_else(|| tessera_api::DEFAULT_SOCKET.into(), std::path::PathBuf::from);
        let cache = std::env::var_os("XDG_CACHE_HOME")
            .map(std::path::PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|home| std::path::PathBuf::from(home).join(".cache")))
            .unwrap_or_else(std::env::temp_dir)
            .join("tessera-desktop");
        let clock = Box::new(SystemClock { started: Instant::now() });
        Self {
            window_visible: false,
            window_view: QString::default(),
            window_status: QString::default(),
            ssh_keys: features::SSH_KEYS,
            generator_lengths: QString::from(controller::generator_lengths().as_str()),
            controller: Controller::new(Arc::new(Client::new(socket)), Arc::new(WebsiteIcons::new(&cache)), clock),
            typer: Typer::default(),
            desktop: None,
        }
    }
}

impl Drop for BackendRust {
    fn drop(&mut self) {
        if let Some(value) = self.controller.clipboard()
            && native::clipboard_text().to_string() == **value
        {
            native::clear_clipboard();
        }
    }
}

impl cxx_qt::Initialize for Backend {
    fn initialize(mut self: Pin<&mut Self>) {
        native::watch_control_key();
        let thread = Mutex::new(self.qt_thread());
        let started = Desktop::start(move |event| {
            let queued = thread.lock().unwrap_or_else(PoisonError::into_inner).queue(move |backend| backend.event(event));
            if queued.is_err() {
                eprintln!("Tessera is closing; a desktop event was dropped");
            }
        });
        match started {
            Ok(desktop) => {
                let mut state = self.as_mut().rust_mut();
                state.controller.follows_windows = desktop.follows_windows();
                state.desktop = Some(desktop);
                if OPEN_AT_START.load(Ordering::SeqCst) {
                    deliver(&self.qt_thread(), Box::new(Controller::show));
                }
            }
            Err(error) => {
                eprintln!("{error}");
                if OPEN_AT_START.load(Ordering::SeqCst) && platform::show_running() {
                    eprintln!("Another Tessera took the name first, its window is shown instead");
                }
                native::quit();
            }
        }
    }
}

impl Backend {
    fn event(self: Pin<&mut Self>, event: Event) {
        self.drive(move |controller| match event {
            Event::Show => controller.show(),
            Event::Close => controller.close(),
            Event::Target { window, caption, class, desktop } => controller.target_changed(window, caption, class, desktop),
            Event::ImportTotp(uri) => controller.import_totp(&uri),
            Event::Locked => controller.screen_locked(),
        });
    }

    fn drive(mut self: Pin<&mut Self>, action: impl FnOnce(&mut Controller)) {
        let window = Window { visible: *self.window_visible(), view: self.window_view().to_string(), status: self.window_status().to_string() };
        let mut state = self.as_mut().rust_mut();
        state.controller.window = window;
        action(&mut state.controller);
        let effects = state.controller.take_effects();
        for effect in effects {
            self.as_mut().perform(effect);
        }
    }

    fn perform(self: Pin<&mut Self>, effect: Effect) {
        match effect {
            Effect::Ui(update) => self.show_update(update),
            Effect::Work(work) => {
                let thread = self.qt_thread();
                thread::spawn(move || work(&|reply: Reply| deliver(&thread, reply)));
            }
            Effect::Later(delay, reply) => {
                let thread = self.qt_thread();
                thread::spawn(move || {
                    thread::sleep(delay);
                    deliver(&thread, reply);
                });
            }
            Effect::Soon(reply) => deliver(&self.qt_thread(), reply),
            Effect::MarkUsed(path) => {
                let client = self.rust().controller.client().clone();
                thread::spawn(move || {
                    if let Err(failure) = client.mark_used(&path) {
                        eprintln!("Cannot remember that the entry was used: {failure}");
                    }
                });
            }
            Effect::Copy { value, secret } => native::copy_text(&QString::from(value.as_str()), secret),
            Effect::ClearClipboard(value) => {
                if native::clipboard_text().to_string() == *value {
                    native::clear_clipboard();
                }
            }
            Effect::Type { text, expected, valid_until } => self.type_text(text, expected, valid_until),
            Effect::CancelTyping => self.rust().typer.cancel(),
            Effect::OpenUrl(url) => native::open_url(&QString::from(&url)),
            Effect::HandOver(command) => {
                platform::hand_over();
                eprintln!("A newer Tessera is installed, handing over to {command}");
                native::quit();
            }
        }
    }

    fn type_text(self: Pin<&mut Self>, text: Zeroizing<String>, expected: String, valid_until: f64) {
        let target = self.rust().controller.current_target.clone();
        let tracked = self.rust().controller.follows_windows;
        let allowed = move || {
            (!tracked || *target.lock().unwrap_or_else(PoisonError::into_inner) == expected)
                && (valid_until <= 0.0 || controller::epoch() < valid_until)
        };
        let thread = Mutex::new(self.qt_thread());
        self.rust().typer.type_text(text, allowed, move |typed| {
            let thread = thread.lock().unwrap_or_else(PoisonError::into_inner);
            deliver(&thread, Box::new(move |controller: &mut Controller| controller.typing_done(typed)));
        });
    }

    fn show_update(self: Pin<&mut Self>, update: Update) {
        let text = |value: &str| QString::from(value);
        let json = |value: &Value| QString::from(&value.to_string());
        match update {
            Update::Hide => self.hide_requested(),
            Update::Open(search) => self.open_requested(text(&search)),
            Update::TargetContext { caption, class, desktop } => self.target_context_changed(text(&caption), text(&class), text(&desktop)),
            Update::ShowUnlock => self.unlock_shown(),
            Update::ClearSecrets => self.secrets_cleared(),
            Update::Entries { entries, groups } => self.entries_ready(json(&Value::from(entries)), json(&Value::from(groups))),
            Update::Error(message) => self.error_shown(text(&message)),
            Update::Status(message) => self.status_shown(text(&message)),
            Update::SmsCodes(codes) => self.sms_codes_ready(json(&Value::from(codes))),
            Update::Generated(items) => self.generated_ready(json(&Value::from(items))),
            Update::FreshPassword(password) => self.fresh_password_ready(text(password.as_str())),
            Update::TotpImport(uri) => self.totp_import_started(text(&uri)),
            Update::Details { path, fields, attachments, totp, valid_until } => {
                self.details_ready(text(&path), json(&Value::from(fields)), json(&Value::from(attachments)), text(totp.as_str()), valid_until);
            }
            Update::DetailsTotp { path, totp, valid_until } => self.details_totp_ready(text(&path), text(totp.as_str()), valid_until),
            Update::EditorValues { path, editable } => {
                let values = serde_json::to_value(&editable.values).unwrap_or_default();
                self.editor_values_ready(text(&path), json(&values), text(&editable.snapshot));
            }
            Update::EditorTotp(uri) => self.editor_totp_ready(text(&uri)),
            Update::EntrySaved(path) => self.entry_saved(text(&path)),
            Update::MutationFinished(message) => self.mutation_done(text(&message)),
            Update::PasswordGenerated(password) => self.password_generated(text(password.as_str())),
            Update::WebsiteIcon { site, url, quality } => self.website_icon_ready(text(&site), text(&url), quality.try_into().unwrap_or(i32::MAX)),
            Update::Loading(loading) => self.loading_assigned(loading),
            Update::StatusText(status) => self.status_assigned(text(&status)),
            Update::StatusError(error) => self.status_error_assigned(error),
            Update::UnlockVisible(visible) => self.unlock_visible_assigned(visible),
            Update::ImportPreview(preview) => {
                let value = serde_json::to_value(&preview).unwrap_or_default();
                self.import_preview_ready(json(&value));
            }
            Update::ImportDone(report) => {
                let value = serde_json::to_value(&report).unwrap_or_default();
                self.import_finished(json(&value));
            }
            Update::Activity(items) => {
                let value = serde_json::to_value(&items).unwrap_or_default();
                self.activity_ready(json(&value));
            }
            Update::UndoPreview(preview) => {
                let value = serde_json::to_value(&preview).unwrap_or_default();
                self.undo_preview_ready(json(&value));
            }
            Update::ExportLost(lost) => {
                let value = serde_json::to_value(&lost).unwrap_or_default();
                self.export_lost(json(&value));
            }
            Update::ExportDone(message) => self.export_done(text(&message)),
        }
    }
}

fn deliver(thread: &cxx_qt::CxxQtThread<Backend>, reply: Reply) {
    if thread.queue(move |backend| backend.drive(reply)).is_err() {
        eprintln!("Tessera is closing; a background answer was dropped");
    }
}

impl qobject::Backend {
    pub fn unlock(self: Pin<&mut Self>, password: &QString) {
        let password = Zeroizing::new(password.to_string());
        self.drive(move |controller| controller.unlock(password));
    }

    pub fn lock(self: Pin<&mut Self>) {
        self.drive(Controller::lock);
    }

    pub fn close(self: Pin<&mut Self>) {
        self.drive(Controller::close);
    }

    pub fn search_entries(&self, candidates: &QString, query: &QString) -> QString {
        QString::from(controller::search_entries(&candidates.to_string(), &query.to_string()).as_str())
    }

    pub fn card_face(&self, number: &QString, url: &QString, tile: &QString) -> QString {
        QString::from(self.rust().controller.card_face(&number.to_string(), &url.to_string(), &tile.to_string()).as_str())
    }

    pub fn typed_value(&self, name: &QString, text: &QString) -> QString {
        let text = text.to_string();
        QString::from(format::typed_value(&name.to_string(), &text).unwrap_or(text).as_str())
    }

    pub fn typed_shown(&self, name: &QString, value: &QString) -> QString {
        QString::from(format::typed_shown(&name.to_string(), &value.to_string()).as_str())
    }

    pub fn remember_search(self: Pin<&mut Self>, text: &QString) {
        let text = text.to_string();
        self.drive(move |controller| controller.remember_search(text));
    }

    pub fn select_value(self: Pin<&mut Self>, path: &QString, field: &QString, action: &QString, totp_period: i32) {
        let (path, field, action) = (path.to_string(), field.to_string(), action.to_string());
        self.drive(move |controller| controller.select_value(path, field, action, totp_period));
    }

    pub fn copy_with_message(self: Pin<&mut Self>, value: &QString, message: &QString, valid_until: f64, sensitive: bool) {
        let (value, message) = (Zeroizing::new(value.to_string()), message.to_string());
        self.drive(move |controller| controller.copy_with_message(value, message, valid_until, sensitive));
    }

    pub fn open_url(self: Pin<&mut Self>, url: &QString) {
        let url = url.to_string();
        self.drive(move |controller| controller.open_url(url));
    }

    pub fn load_details(self: Pin<&mut Self>, path: &QString, has_totp: bool, silent: bool, totp_period: i32) {
        let path = path.to_string();
        self.drive(move |controller| controller.load_details(path, has_totp, silent, totp_period));
    }

    pub fn edit_entry(self: Pin<&mut Self>, path: &QString) {
        let path = path.to_string();
        self.drive(move |controller| controller.edit_entry(path));
    }

    pub fn capture_editor_totp(self: Pin<&mut Self>) {
        self.drive(Controller::capture_editor_totp);
    }

    pub fn import_totp_into_entry(self: Pin<&mut Self>, path: &QString, uri: &QString) {
        let (path, uri) = (path.to_string(), uri.to_string());
        self.drive(move |controller| controller.import_totp_into_entry(path, uri));
    }

    pub fn export_passkey(self: Pin<&mut Self>, path: &QString, password: &QString, file: &QString) {
        let (path, password, file) = (path.to_string(), Zeroizing::new(password.to_string()), file.to_string());
        self.drive(move |controller| controller.export_passkey(path, password, file));
    }

    pub fn preview_import(self: Pin<&mut Self>, path: &QString, password: &QString, key_file: &QString) {
        let (path, password, key_file) = (path.to_string(), Zeroizing::new(password.to_string()), key_file.to_string());
        self.drive(move |controller| controller.preview_import(path, password, key_file));
    }

    pub fn import_file(self: Pin<&mut Self>, path: &QString, password: &QString, key_file: &QString, placement: &QString, group: &QString) {
        let (path, password, key_file, placement, group) = (
            path.to_string(),
            Zeroizing::new(password.to_string()),
            key_file.to_string(),
            placement.to_string(),
            group.to_string(),
        );
        self.drive(move |controller| controller.import_file(path, password, key_file, placement, group));
    }

    pub fn load_activity(self: Pin<&mut Self>) {
        self.drive(Controller::load_activity);
    }

    pub fn undo_preview(self: Pin<&mut Self>, id: &QString) {
        let id = id.to_string();
        self.drive(move |controller| controller.undo_preview(id));
    }

    pub fn undo_import(self: Pin<&mut Self>, id: &QString) {
        let id = id.to_string();
        self.drive(move |controller| controller.undo_import(id));
    }

    pub fn export_preview(self: Pin<&mut Self>, format: &QString, password: &QString) {
        let (format, password) = (format.to_string(), Zeroizing::new(password.to_string()));
        self.drive(move |controller| controller.export_preview(format, password));
    }

    pub fn export_file(self: Pin<&mut Self>, format: &QString, password: &QString, path: &QString) {
        let (format, password, path) = (format.to_string(), Zeroizing::new(password.to_string()), path.to_string());
        self.drive(move |controller| controller.export_file(format, password, path));
    }

    pub fn delete_entry(self: Pin<&mut Self>, path: &QString) {
        let path = path.to_string();
        self.drive(move |controller| controller.delete_entry(path));
    }

    pub fn create_group(self: Pin<&mut Self>, name: &QString) {
        let name = name.to_string();
        self.drive(move |controller| controller.create_group(name));
    }

    pub fn rename_group(self: Pin<&mut Self>, old_name: &QString, new_name: &QString) {
        let (old_name, new_name) = (old_name.to_string(), new_name.to_string());
        self.drive(move |controller| controller.rename_group(old_name, new_name));
    }

    pub fn delete_group(self: Pin<&mut Self>, name: &QString) {
        let name = name.to_string();
        self.drive(move |controller| controller.delete_group(name));
    }

    pub fn save_entry(self: Pin<&mut Self>, request: &QString) {
        let request: Value = serde_json::from_str(&request.to_string()).unwrap_or_default();
        self.drive(move |controller| controller.save_entry(request));
    }

    pub fn select_sms(self: Pin<&mut Self>, code: &QString, action: &QString) {
        let (code, action) = (Zeroizing::new(code.to_string()), action.to_string());
        self.drive(move |controller| controller.select_sms(code, action));
    }

    pub fn load_generated(self: Pin<&mut Self>) {
        self.drive(Controller::load_generated);
    }

    pub fn fresh_password(self: Pin<&mut Self>, style: &QString, length: i32) {
        let style = controller::generator_style(&style.to_string(), length);
        self.drive(move |controller| controller.fresh_password(style));
    }

    pub fn use_generated(self: Pin<&mut Self>, id: &QString, password: &QString, place: &QString, action: &QString) {
        let (id, password, place, action) = (id.to_string(), Zeroizing::new(password.to_string()), place.to_string(), action.to_string());
        self.drive(move |controller| controller.use_generated(id, password, place, action));
    }

    pub fn forget_generated(self: Pin<&mut Self>, id: &QString) {
        let id = id.to_string();
        self.drive(move |controller| controller.forget_generated(id));
    }

    pub fn generate_password(self: Pin<&mut Self>, style: &QString, length: i32) {
        let style = controller::generator_style(&style.to_string(), length);
        self.drive(move |controller| controller.generate_password(style));
    }

    pub fn fit_panel(self: Pin<&mut Self>, height: f64) {
        native::fit_windows(height.ceil() as i32);
    }

    pub fn load_codes(self: Pin<&mut Self>) {
        self.drive(Controller::load_codes);
    }

    pub fn check_inactivity(self: Pin<&mut Self>) {
        self.drive(Controller::check_inactivity);
    }

    pub fn hand_over_to_newer_install(self: Pin<&mut Self>) {
        self.drive(|controller| controller.hand_over_if_idle(platform::newer_install()));
    }
}
