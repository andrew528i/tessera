#![allow(clippy::too_many_arguments)]
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use serde_json::Value;
use tessera_core::format;
use zeroize::Zeroizing;

use crate::camera::Camera;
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
        include!("tessera-desktop/cpp/highlighter.h");
        type QQuickTextDocument = crate::native::ffi::QQuickTextDocument;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(bool, window_visible, cxx_name = "windowVisible")]
        #[qproperty(bool, window_active, cxx_name = "windowActive")]
        #[qproperty(QString, window_status, cxx_name = "windowStatus")]
        #[qproperty(bool, main_visible, cxx_name = "mainVisible")]
        #[qproperty(QString, main_section, cxx_name = "mainSection")]
        #[qproperty(bool, undo_available, cxx_name = "undoAvailable")]
        #[qproperty(bool, desktop_reports_focus, cxx_name = "desktopReportsFocus")]
        #[qproperty(bool, reduced_motion, cxx_name = "reducedMotion")]
        #[qproperty(QString, system_scheme, cxx_name = "systemScheme")]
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
        #[cxx_name = "draftsForgotten"]
        fn drafts_forgotten(self: Pin<&mut Backend>);
        #[qsignal]
        #[cxx_name = "entriesReady"]
        fn entries_ready(self: Pin<&mut Backend>, entries: QString, groups: QString);
        #[qsignal]
        #[cxx_name = "errorShown"]
        fn error_shown(self: Pin<&mut Backend>, message: QString);
        #[qsignal]
        #[cxx_name = "typingFailed"]
        fn typing_failed(self: Pin<&mut Backend>, message: QString, offer_copy: bool, secret: bool, permission: bool);
        #[qsignal]
        #[cxx_name = "copyWithdrawn"]
        fn copy_withdrawn(self: Pin<&mut Backend>);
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
        #[cxx_name = "detailsReady"]
        fn details_ready(self: Pin<&mut Backend>, path: QString, fields: QString, attachments: QString, totp: QString, valid_until: f64);
        #[qsignal]
        #[cxx_name = "detailsTotpReady"]
        fn details_totp_ready(self: Pin<&mut Backend>, path: QString, totp: QString, valid_until: f64);
        #[qsignal]
        #[cxx_name = "editorValuesReady"]
        fn editor_values_ready(self: Pin<&mut Backend>, path: QString, values: QString, protected_list: QString, snapshot: QString, options: QString);
        #[qsignal]
        #[cxx_name = "editorTotpReady"]
        fn editor_totp_ready(
            self: Pin<&mut Backend>,
            editor: QString,
            path: QString,
            uri: QString,
            replace: bool,
            old_account: QString,
            new_account: QString,
            site: QString,
        );
        #[qsignal]
        #[cxx_name = "totpOfferReady"]
        fn totp_offer_ready(self: Pin<&mut Backend>, offer: QString);
        #[qsignal]
        #[cxx_name = "entrySaved"]
        fn entry_saved(self: Pin<&mut Backend>, editor: QString, path: QString);
        #[qsignal]
        #[cxx_name = "entrySavedOpen"]
        fn entry_saved_open(self: Pin<&mut Backend>, editor: QString, path: QString);
        #[qsignal]
        #[cxx_name = "mutationDone"]
        fn mutation_done(self: Pin<&mut Backend>, message: QString);
        #[qsignal]
        #[cxx_name = "changePasswordDone"]
        fn change_password_done(self: Pin<&mut Backend>);
        #[qsignal]
        #[cxx_name = "changePasswordWrongCurrent"]
        fn change_password_wrong_current(self: Pin<&mut Backend>);
        #[qsignal]
        #[cxx_name = "duplicateEntry"]
        fn duplicate_entry(self: Pin<&mut Backend>, editor: QString, path: QString, message: QString);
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
        #[cxx_name = "throttledAssigned"]
        fn throttled_assigned(self: Pin<&mut Backend>, seconds: i32, message: QString);
        #[qsignal]
        #[cxx_name = "importPreviewReady"]
        fn import_preview_ready(self: Pin<&mut Backend>, preview: QString, request: i32);
        #[qsignal]
        #[cxx_name = "importRowReady"]
        fn import_row_ready(self: Pin<&mut Backend>, details: QString);
        #[qsignal]
        #[cxx_name = "passwordChecked"]
        fn password_checked(self: Pin<&mut Backend>, ok: bool, message: QString);
        #[qsignal]
        #[cxx_name = "hiddenSpaceFinished"]
        fn hidden_space_finished(self: Pin<&mut Backend>, ok: bool, message: QString);
        #[qsignal]
        #[cxx_name = "importFinished"]
        fn import_finished(self: Pin<&mut Backend>, report: QString, request: i32);
        #[qsignal]
        #[cxx_name = "importFailed"]
        fn import_failed(self: Pin<&mut Backend>, message: QString, kind: QString, request: i32);
        #[qsignal]
        #[cxx_name = "exportFailed"]
        fn export_failed(self: Pin<&mut Backend>, message: QString, kind: QString, request: i32);
        #[qsignal]
        #[cxx_name = "importOnboarding"]
        fn import_onboarding(self: Pin<&mut Backend>);
        #[qsignal]
        #[cxx_name = "activityReady"]
        fn activity_ready(self: Pin<&mut Backend>, activity: QString, device: QString);
        #[qsignal]
        #[cxx_name = "activityFailed"]
        fn activity_failed(self: Pin<&mut Backend>, id: QString, message: QString);
        #[qsignal]
        #[cxx_name = "undoPreviewReady"]
        fn undo_preview_ready(self: Pin<&mut Backend>, id: QString, preview: QString);
        #[qsignal]
        #[cxx_name = "importUndone"]
        fn import_undone(self: Pin<&mut Backend>, id: QString);
        #[qsignal]
        #[cxx_name = "exportDone"]
        fn export_done(self: Pin<&mut Backend>, message: QString, request: i32);
        #[qsignal]
        #[cxx_name = "fileChosen"]
        fn file_chosen(self: Pin<&mut Backend>, request: i32, path: QString, error: QString);
        #[qsignal]
        #[cxx_name = "openImport"]
        fn open_import_action(self: Pin<&mut Backend>, path: QString);
        #[qsignal]
        #[cxx_name = "openGenerated"]
        fn open_generated(self: Pin<&mut Backend>);
        #[qsignal]
        #[cxx_name = "mainShown"]
        fn main_shown(self: Pin<&mut Backend>);
        #[qsignal]
        #[cxx_name = "quickDeactivated"]
        fn quick_deactivated(self: Pin<&mut Backend>);
        #[qsignal]
        #[cxx_name = "openEntryRequested"]
        fn open_entry_requested(self: Pin<&mut Backend>, path: QString);
        #[qsignal]
        #[cxx_name = "settingsChanged"]
        fn settings_changed(self: Pin<&mut Backend>);
        #[qsignal]
        #[cxx_name = "statusChanged"]
        fn status_changed(self: Pin<&mut Backend>);
        #[qsignal]
        #[cxx_name = "screenReady"]
        fn screen_ready(self: Pin<&mut Backend>, screen: QString, data: QString);
        #[qsignal]
        #[cxx_name = "screenFailed"]
        fn screen_failed(self: Pin<&mut Backend>, screen: QString);
        #[qsignal]
        #[cxx_name = "searchReady"]
        fn search_ready(self: Pin<&mut Backend>);

        #[qinvokable]
        fn unlock(self: Pin<&mut Backend>, password: &QString);
        #[qinvokable]
        fn lock(self: Pin<&mut Backend>);
        #[qinvokable]
        fn close(self: Pin<&mut Backend>, reason: &QString);
        #[qinvokable]
        #[cxx_name = "searchEntries"]
        fn search_entries(self: Pin<&mut Backend>, candidates: &QString, query: &QString) -> QString;
        #[qinvokable]
        #[cxx_name = "searchBusy"]
        fn search_busy(self: &Backend) -> bool;
        #[qinvokable]
        #[cxx_name = "markdown"]
        fn markdown(self: &Backend, text: &QString, link_color: &QString, code_color: &QString) -> QString;
        #[qinvokable]
        #[cxx_name = "looksMarkdown"]
        fn looks_markdown(self: &Backend, text: &QString) -> bool;
        #[qinvokable]
        #[cxx_name = "continueList"]
        fn continue_list(self: &Backend, text: &QString, cursor: i32) -> QString;
        #[qinvokable]
        #[cxx_name = "setQuickInputRegion"]
        fn set_quick_input_region(self: &Backend, x: i32, y: i32, width: i32, height: i32);
        #[qinvokable]
        #[cxx_name = "highlightMarkdown"]
        unsafe fn highlight_markdown(self: &Backend, document: *mut QQuickTextDocument, colors: &QString);
        #[qinvokable]
        #[cxx_name = "cardFace"]
        fn card_face(self: &Backend, number: &QString, url: &QString, tile: &QString) -> QString;
        #[qinvokable]
        #[cxx_name = "totpReplacement"]
        fn totp_replacement(self: &Backend, old_value: &QString, new_value: &QString, site: &QString) -> QString;
        #[qinvokable]
        #[cxx_name = "typedValue"]
        fn typed_value(self: &Backend, name: &QString, text: &QString) -> QString;
        #[qinvokable]
        #[cxx_name = "typedShown"]
        fn typed_shown(self: &Backend, name: &QString, value: &QString) -> QString;
        #[qinvokable]
        #[cxx_name = "fieldProblem"]
        fn field_problem(self: &Backend, name: &QString, value: &QString) -> QString;
        #[qinvokable]
        #[cxx_name = "rememberSearch"]
        fn remember_search(self: Pin<&mut Backend>, text: &QString);
        #[qinvokable]
        #[cxx_name = "selectValue"]
        fn select_value(self: Pin<&mut Backend>, path: &QString, field: &QString, action: &QString, totp_period: i32);
        #[qinvokable]
        #[cxx_name = "copyLink"]
        fn copy_link(self: Pin<&mut Backend>, link: &QString, message: &QString, valid_until: f64);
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
        fn capture_editor_totp(self: Pin<&mut Backend>, editor: &QString, path: &QString, site: &QString, old_totp: &QString);
        #[qinvokable]
        #[cxx_name = "noteEditor"]
        fn note_editor(self: Pin<&mut Backend>, editor: &QString, open: bool, path: &QString);
        #[qinvokable]
        #[cxx_name = "importTotpIntoEntry"]
        fn import_totp_into_entry(self: Pin<&mut Backend>, path: &QString, uri: &QString);
        #[qinvokable]
        #[cxx_name = "acceptTotpOffer"]
        fn accept_totp_offer(self: Pin<&mut Backend>);
        #[qinvokable]
        #[cxx_name = "rejectTotpOffer"]
        fn reject_totp_offer(self: Pin<&mut Backend>);
        #[qinvokable]
        #[cxx_name = "reofferTotp"]
        fn reoffer_totp(self: Pin<&mut Backend>, uri: &QString);
        #[qinvokable]
        #[cxx_name = "deleteEntry"]
        fn delete_entry(self: Pin<&mut Backend>, path: &QString);
        #[qinvokable]
        #[cxx_name = "exportPasskey"]
        fn export_passkey(self: Pin<&mut Backend>, path: &QString, credential: &QString, password: &QString, file: &QString);
        #[qinvokable]
        #[cxx_name = "namePasskey"]
        fn name_passkey(self: Pin<&mut Backend>, path: &QString, credential: &QString, label: &QString);
        #[qinvokable]
        #[cxx_name = "removePasskey"]
        fn remove_passkey(self: Pin<&mut Backend>, path: &QString, credential: &QString, site: &QString);
        #[qinvokable]
        #[cxx_name = "previewImport"]
        fn preview_import(self: Pin<&mut Backend>, path: &QString, password: &QString, key_file: &QString, request: i32);
        #[qinvokable]
        #[cxx_name = "previewImportRow"]
        fn preview_import_row(self: Pin<&mut Backend>, path: &QString, password: &QString, key_file: &QString, key: &QString);
        #[qinvokable]
        #[cxx_name = "fileExists"]
        fn file_exists(self: Pin<&mut Backend>, path: &QString) -> bool;
        #[qinvokable]
        #[cxx_name = "verifyPassword"]
        fn verify_password(self: Pin<&mut Backend>, password: &QString);
        #[qinvokable]
        #[cxx_name = "importFile"]
        fn import_file(self: Pin<&mut Backend>, path: &QString, password: &QString, key_file: &QString, placement: &QString, group: &QString, request: i32);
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
        #[cxx_name = "exportFile"]
        fn export_file(self: Pin<&mut Backend>, password: &QString, path: &QString, request: i32);
        #[qinvokable]
        #[cxx_name = "chooseFile"]
        fn choose_file(self: Pin<&mut Backend>, kind: &QString, title: &QString, name: &QString, request: i32);
        #[qinvokable]
        #[cxx_name = "createGroup"]
        fn create_group(self: Pin<&mut Backend>, name: &QString);
        #[qinvokable]
        #[cxx_name = "renameGroup"]
        fn rename_group(self: Pin<&mut Backend>, old_name: &QString, new_name: &QString);
        #[qinvokable]
        #[cxx_name = "deleteGroup"]
        fn delete_group(self: Pin<&mut Backend>, name: &QString, target: &QString);
        #[qinvokable]
        #[cxx_name = "saveEntry"]
        fn save_entry(self: Pin<&mut Backend>, request: &QString);
        #[qinvokable]
        #[cxx_name = "saveEntryFrom"]
        fn save_entry_from(self: Pin<&mut Backend>, editor: &QString, request: &QString);
        #[qinvokable]
        #[cxx_name = "discardEditorTotp"]
        fn discard_editor_totp(self: Pin<&mut Backend>, editor: &QString, path: &QString);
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
        #[cxx_name = "loadCodes"]
        fn load_codes(self: Pin<&mut Backend>);
        #[qinvokable]
        #[cxx_name = "checkInactivity"]
        fn check_inactivity(self: Pin<&mut Backend>);

        #[qinvokable]
        #[cxx_name = "touch"]
        fn touch(self: Pin<&mut Backend>);
        #[qinvokable]
        #[cxx_name = "handOverToNewerInstall"]
        fn hand_over_to_newer_install(self: Pin<&mut Backend>);
        #[qinvokable]
        #[cxx_name = "settingsJson"]
        fn settings_json(self: &Backend) -> QString;
        #[qinvokable]
        #[cxx_name = "statusJson"]
        fn status_json(self: &Backend) -> QString;
        #[qinvokable]
        #[cxx_name = "importSources"]
        fn import_sources(self: &Backend) -> QString;
        #[qinvokable]
        #[cxx_name = "loadPhrases"]
        fn load_phrases(self: Pin<&mut Backend>, phrases: &QString);
        #[qinvokable]
        #[cxx_name = "trayAvailable"]
        fn tray_available(self: &Backend) -> bool;
        #[qinvokable]
        #[cxx_name = "passwordStrength"]
        fn password_strength(self: &Backend, password: &QString) -> i32;
        #[qinvokable]
        #[cxx_name = "openMain"]
        fn open_main(self: Pin<&mut Backend>, section: &QString);
        #[qinvokable]
        #[cxx_name = "openEntryInMain"]
        fn open_entry_in_main(self: Pin<&mut Backend>, path: &QString);
        #[qinvokable]
        #[cxx_name = "closeMain"]
        fn close_main(self: Pin<&mut Backend>);
        #[qinvokable]
        #[cxx_name = "requestStatus"]
        fn request_status(self: Pin<&mut Backend>);
        #[qinvokable]
        #[cxx_name = "syncNow"]
        fn sync_now(self: Pin<&mut Backend>);
        #[qinvokable]
        #[cxx_name = "quitApp"]
        fn quit_app(self: Pin<&mut Backend>);
        #[qinvokable]
        #[cxx_name = "generateAndCopy"]
        fn generate_and_copy(self: Pin<&mut Backend>);
        #[qinvokable]
        #[cxx_name = "notify"]
        fn notify(self: &Backend, message: &QString);
        #[qinvokable]
        #[cxx_name = "acceptCopyOffer"]
        fn accept_copy_offer(self: Pin<&mut Backend>);
        #[qinvokable]
        #[cxx_name = "markBackgroundNotified"]
        fn mark_background_notified(self: Pin<&mut Backend>);
        #[qinvokable]
        #[cxx_name = "setShortcut"]
        fn set_shortcut(self: Pin<&mut Backend>, shortcut: &QString);
        #[qinvokable]
        #[cxx_name = "grabShortcutKeys"]
        fn grab_shortcut_keys(self: Pin<&mut Backend>, grab: bool) -> bool;
        #[qinvokable]
        #[cxx_name = "configureShortcut"]
        fn configure_shortcut(self: Pin<&mut Backend>);
        #[qinvokable]
        #[cxx_name = "setAutostart"]
        fn set_autostart(self: Pin<&mut Backend>, enabled: bool);
        #[qinvokable]
        #[cxx_name = "setTrayIcon"]
        fn set_tray_icon(self: Pin<&mut Backend>, enabled: bool);
        #[qinvokable]
        #[cxx_name = "setSidebarNarrow"]
        fn set_sidebar_narrow(self: Pin<&mut Backend>, narrow: bool);
        #[qinvokable]
        #[cxx_name = "setLanguage"]
        fn set_language(self: Pin<&mut Backend>, language: &QString);
        #[qinvokable]
        #[cxx_name = "setLockAfter"]
        fn set_lock_after(self: Pin<&mut Backend>, minutes: i32);
        #[qinvokable]
        #[cxx_name = "setLockOnScreenLock"]
        fn set_lock_on_screen_lock(self: Pin<&mut Backend>, enabled: bool);
        #[qinvokable]
        #[cxx_name = "setClipboardSeconds"]
        fn set_clipboard_seconds(self: Pin<&mut Backend>, seconds: i32);
        #[qinvokable]
        #[cxx_name = "setGenerator"]
        fn set_generator(self: Pin<&mut Backend>, style: &QString, length: i32);
        #[qinvokable]
        #[cxx_name = "setWebsiteIcons"]
        fn set_website_icons(self: Pin<&mut Backend>, enabled: bool);
        #[qinvokable]
        #[cxx_name = "setTheme"]
        fn set_theme(self: Pin<&mut Backend>, theme: &QString);
        #[qinvokable]
        #[cxx_name = "applyThemeDark"]
        fn apply_theme_dark(self: &Backend, dark: bool);
        #[qinvokable]
        #[cxx_name = "dismissSetup"]
        fn dismiss_setup(self: Pin<&mut Backend>);
        #[qinvokable]
        #[cxx_name = "showSetup"]
        fn show_setup(self: Pin<&mut Backend>);
        #[qinvokable]
        #[cxx_name = "closeStep"]
        fn close_step(self: Pin<&mut Backend>, step: &QString);
        #[qinvokable]
        #[cxx_name = "lookForExtension"]
        fn look_for_extension(self: Pin<&mut Backend>);
        #[qinvokable]
        #[cxx_name = "installExtension"]
        fn install_extension(self: Pin<&mut Backend>, browser: &QString);
        #[qinvokable]
        #[cxx_name = "applySettings"]
        fn apply_settings(self: Pin<&mut Backend>);
        #[qinvokable]
        #[cxx_name = "initVault"]
        fn init_vault(
            self: Pin<&mut Backend>,
            password: &QString,
            confirm: &QString,
            name: &QString,
            import_after: bool,
            hidden: &QString,
            hidden_confirm: &QString,
        );
        #[qinvokable]
        #[cxx_name = "restoreBackup"]
        fn restore_backup(self: Pin<&mut Backend>, path: &QString, password: &QString, name: &QString);
        #[qinvokable]
        #[cxx_name = "loadDevices"]
        fn load_devices(self: Pin<&mut Backend>);
        #[qinvokable]
        #[cxx_name = "renameDevice"]
        fn rename_device(self: Pin<&mut Backend>, fingerprint: &QString, name: &QString);
        #[qinvokable]
        #[cxx_name = "removeDevice"]
        fn remove_device(self: Pin<&mut Backend>, fingerprint: &QString);
        #[qinvokable]
        #[cxx_name = "addDevice"]
        fn add_device(self: Pin<&mut Backend>, name: &QString);
        #[qinvokable]
        #[cxx_name = "joinStart"]
        fn join_start(self: Pin<&mut Backend>);
        #[qinvokable]
        #[cxx_name = "joinStatus"]
        fn join_status(self: Pin<&mut Backend>);
        #[qinvokable]
        #[cxx_name = "joinRenew"]
        fn join_renew(self: Pin<&mut Backend>);
        #[qinvokable]
        #[cxx_name = "joinStop"]
        fn join_stop(self: Pin<&mut Backend>);
        #[qinvokable]
        #[cxx_name = "joinLeave"]
        fn join_leave(self: Pin<&mut Backend>);
        #[qinvokable]
        #[cxx_name = "joinLink"]
        fn join_link(self: Pin<&mut Backend>, link: &QString);
        #[qinvokable]
        #[cxx_name = "firewallSeen"]
        fn firewall_seen(self: Pin<&mut Backend>);
        #[qinvokable]
        #[cxx_name = "guestExpect"]
        fn guest_expect(self: Pin<&mut Backend>, link: &QString);
        #[qinvokable]
        #[cxx_name = "guestAnswer"]
        fn guest_answer(self: Pin<&mut Backend>, allow: bool);
        #[qinvokable]
        #[cxx_name = "guestStatus"]
        fn guest_status(self: Pin<&mut Backend>);
        #[qinvokable]
        #[cxx_name = "guestStop"]
        fn guest_stop(self: Pin<&mut Backend>);
        #[qinvokable]
        #[cxx_name = "lookForCamera"]
        fn look_for_camera(self: Pin<&mut Backend>);
        #[qinvokable]
        #[cxx_name = "watchDevices"]
        fn watch_devices(self: Pin<&mut Backend>);
        #[qinvokable]
        #[cxx_name = "openCamera"]
        fn open_camera(self: Pin<&mut Backend>, source: &QString);
        #[qinvokable]
        #[cxx_name = "closeCamera"]
        fn close_camera(self: Pin<&mut Backend>);
        #[qinvokable]
        #[cxx_name = "scannedEditorTotp"]
        fn scanned_editor_totp(self: Pin<&mut Backend>, editor: &QString, path: &QString, site: &QString, old_totp: &QString, text: &QString);
        #[qinvokable]
        #[cxx_name = "loadBrowserRequests"]
        fn load_browser_requests(self: Pin<&mut Backend>);
        #[qinvokable]
        #[cxx_name = "answerBrowser"]
        fn answer_browser(self: Pin<&mut Backend>, code: &QString, allow: bool);
        #[qinvokable]
        #[cxx_name = "notifyBrowser"]
        fn notify_browser(self: &Backend, name: &QString);
        #[qinvokable]
        #[cxx_name = "loadBrowsers"]
        fn load_browsers(self: Pin<&mut Backend>);
        #[qinvokable]
        #[cxx_name = "removeBrowser"]
        fn remove_browser(self: Pin<&mut Backend>, id: &QString);
        #[qinvokable]
        #[cxx_name = "loadListen"]
        fn load_listen(self: Pin<&mut Backend>);
        #[qinvokable]
        #[cxx_name = "setListen"]
        fn set_listen(self: Pin<&mut Backend>, enabled: bool, temporary: bool);
        #[qinvokable]
        #[cxx_name = "loadTrash"]
        fn load_trash(self: Pin<&mut Backend>);
        #[qinvokable]
        #[cxx_name = "loadHealth"]
        fn load_health(self: Pin<&mut Backend>);
        #[qinvokable]
        #[cxx_name = "loadHistory"]
        fn load_history(self: Pin<&mut Backend>, path: &QString);
        #[qinvokable]
        #[cxx_name = "loadHistoryVersion"]
        fn load_history_version(self: Pin<&mut Backend>, path: &QString, version: &QString);
        #[qinvokable]
        #[cxx_name = "revertVersion"]
        fn revert_version(self: Pin<&mut Backend>, path: &QString, version: &QString, message: &QString);
        #[qinvokable]
        #[cxx_name = "markTask"]
        fn mark_task(self: Pin<&mut Backend>, path: &QString, revision: &QString, line: i32, done: bool, label: &QString);
        #[qinvokable]
        #[cxx_name = "deleteEntries"]
        fn delete_entries(self: Pin<&mut Backend>, paths: &QString);
        #[qinvokable]
        #[cxx_name = "restoreEntries"]
        fn restore_entries(self: Pin<&mut Backend>, paths: &QString);
        #[qinvokable]
        #[cxx_name = "purgeEntry"]
        fn purge_entry(self: Pin<&mut Backend>, path: &QString);
        #[qinvokable]
        #[cxx_name = "emptyTrash"]
        fn empty_trash(self: Pin<&mut Backend>, paths: &QString);
        #[qinvokable]
        #[cxx_name = "moveEntries"]
        fn move_entries(self: Pin<&mut Backend>, moves: &QString, previous: &QString, label: &QString);
        #[qinvokable]
        #[cxx_name = "createGroupAndMove"]
        fn create_group_and_move(self: Pin<&mut Backend>, name: &QString, moves: &QString, previous: &QString);
        #[qinvokable]
        #[cxx_name = "undo"]
        fn undo(self: Pin<&mut Backend>);
        #[qinvokable]
        #[cxx_name = "moveGroup"]
        fn move_group(self: Pin<&mut Backend>, name: &QString, index: i32);
        #[qinvokable]
        #[cxx_name = "qrMatrix"]
        fn qr_matrix(self: &Backend, text: &QString) -> QString;
        #[qinvokable]
        #[cxx_name = "wifiNetwork"]
        fn wifi_network(self: &Backend, title: &QString, username: &QString) -> QString;
        #[qinvokable]
        #[cxx_name = "wifiCode"]
        fn wifi_code(self: &Backend, network: &QString, password: &QString) -> QString;
        #[qinvokable]
        #[cxx_name = "changePassword"]
        fn change_password(self: Pin<&mut Backend>, current: &QString, fresh: &QString, confirm: &QString);
        #[qinvokable]
        #[cxx_name = "permissionsJson"]
        fn permissions_json(self: &Backend) -> QString;
        #[qinvokable]
        #[cxx_name = "openPermission"]
        fn open_permission(self: &Backend, id: &QString);
        #[qinvokable]
        #[cxx_name = "createHiddenSpace"]
        fn create_hidden_space(self: Pin<&mut Backend>, hidden: &QString, confirm: &QString);
        #[qinvokable]
        #[cxx_name = "deleteHiddenSpace"]
        fn delete_hidden_space(self: Pin<&mut Backend>, password: &QString);
        #[cxx_name = "recover"]
        fn recover(self: Pin<&mut Backend>, password: &QString);
    }

    impl cxx_qt::Threading for Backend {}
    impl cxx_qt::Initialize for Backend {}
}

use qobject::Backend;

pub static OPEN_AT_START: AtomicBool = AtomicBool::new(false);
pub static OPEN_QUICK_AT_START: AtomicBool = AtomicBool::new(false);
pub static OPEN_FILE: Mutex<Option<String>> = Mutex::new(None);

pub struct BackendRust {
    window_visible: bool,
    window_active: bool,
    window_status: QString,
    main_visible: bool,
    main_section: QString,
    undo_available: bool,
    desktop_reports_focus: bool,
    reduced_motion: bool,
    system_scheme: QString,
    ssh_keys: bool,
    generator_lengths: QString,
    controller: Controller,
    typer: Typer,
    desktop: Option<Desktop>,
    events: Arc<dyn Fn(Event) + Send + Sync>,
    phrases: crate::tray::Table,
    shortcut: Option<crate::platform::shortcut::Binding>,
    recording_shortcut: bool,
    camera: Option<Camera>,
}

struct SystemClock;

impl Clock for SystemClock {
    fn wall(&self) -> f64 {
        controller::epoch()
    }

    fn uptime(&self) -> Duration {
        platform::uptime()
    }
}

impl Default for BackendRust {
    fn default() -> Self {
        let socket = std::env::var_os("TESSERA_SOCKET").map_or_else(tessera_api::default_socket, std::path::PathBuf::from);
        let cache = platform::cache_dir();
        let clock = Box::new(SystemClock);
        let directory = crate::settings::config_dir();
        let preferences = crate::settings::load(&directory);
        let events: Arc<dyn Fn(Event) + Send + Sync> = Arc::new(|_| {});
        Self {
            window_visible: false,
            window_active: false,
            window_status: QString::default(),
            main_visible: false,
            main_section: QString::default(),
            undo_available: false,
            desktop_reports_focus: false,
            reduced_motion: false,
            system_scheme: QString::default(),
            ssh_keys: features::SSH_KEYS,
            generator_lengths: QString::from(controller::generator_lengths().as_str()),
            controller: Controller::with_settings(Arc::new(Client::new(socket)), Arc::new(WebsiteIcons::new(&cache)), clock, preferences, directory),
            typer: Typer::default(),
            desktop: None,
            events,
            phrases: crate::tray::Table::default(),
            shortcut: None,
            recording_shortcut: false,
            camera: None,
        }
    }
}

impl Drop for BackendRust {
    fn drop(&mut self) {
        if let Some(value) = self.controller.clipboard() {
            native::clear_clipboard_if(&QString::from(value.as_str()));
        }
    }
}

impl cxx_qt::Initialize for Backend {
    fn initialize(mut self: Pin<&mut Self>) {
        native::watch_control_key();
        self.as_mut().rust_mut().system_scheme = system_scheme(platform::system_dark());
        let thread = Mutex::new(self.qt_thread());
        let events: Arc<dyn Fn(Event) + Send + Sync> = Arc::new(move |event| {
            let queued = thread.lock().unwrap_or_else(PoisonError::into_inner).queue(move |backend| backend.event(event));
            if queued.is_err() {
                eprintln!("Tessera is closing; a desktop event was dropped");
            }
        });
        let sink = events.clone();
        let started = Desktop::start(move |event| sink(event));
        match started {
            Ok(desktop) => {
                let events = desktop.events();
                let mut state = self.as_mut().rust_mut();
                state.controller.refuse_install(platform::tried_install());
                state.controller.follows_windows = desktop.follows_windows();
                state.controller.shortcut_backend = crate::platform::shortcut::capabilities().backend;
                state.desktop = Some(desktop);
                state.events = events.clone();
                let open = OPEN_AT_START.load(Ordering::SeqCst);
                let quick = OPEN_QUICK_AT_START.load(Ordering::SeqCst);
                let file = OPEN_FILE.lock().unwrap_or_else(PoisonError::into_inner).take();
                deliver(
                    &self.qt_thread(),
                    Box::new(move |controller| {
                        controller.apply_shortcut();
                        controller.apply_autostart(controller.settings.autostart);
                        controller.refresh_status();
                        if open && !quick {
                            match file {
                                Some(path) => controller.open_import(path),
                                None => controller.open_main(String::new()),
                            }
                        }
                    }),
                );
                if quick {
                    events(Event::Quick);
                }
            }
            Err(error) if !platform::running() => {
                eprintln!("{error}");
                if OPEN_AT_START.load(Ordering::SeqCst) || OPEN_QUICK_AT_START.load(Ordering::SeqCst) {
                    deliver(&self.qt_thread(), Box::new(|controller| {
                        controller.refresh_status();
                        controller.open_main(String::new());
                    }));
                }
            }
            Err(error) => {
                eprintln!("{error}");
                let quick = OPEN_QUICK_AT_START.load(Ordering::SeqCst);
                let file = OPEN_FILE.lock().unwrap_or_else(PoisonError::into_inner).take();
                let shown = match file {
                    Some(path) => platform::open_running(&path),
                    None if quick => platform::quick_running(),
                    None => OPEN_AT_START.load(Ordering::SeqCst) && platform::raise_running(),
                };
                if shown {
                    eprintln!("Another Tessera took the name first, its window is shown instead");
                }
                native::quit();
            }
        }
    }
}

impl Backend {
    fn event(mut self: Pin<&mut Self>, event: Event) {
        if matches!(event, Event::Show) && self.rust().recording_shortcut {
            return;
        }
        match event {
            Event::FocusPolicy { policy, reports_focus } => {
                self.as_mut().set_desktop_reports_focus(reports_focus);
                self.as_mut().rust_mut().controller.focus_policy = policy;
                return;
            }
            Event::SystemDark(dark) => {
                self.as_mut().set_system_scheme(system_scheme(dark));
                return;
            }
            Event::ReducedMotion(reduced) => {
                self.as_mut().set_reduced_motion(reduced);
                return;
            }
            Event::QuickDeactivated => {
                self.as_mut().drive(Controller::quick_deactivated);
                self.as_mut().quick_deactivated();
                return;
            }
            Event::Activation(ref token) => {
                native::use_activation_token(&QString::from(token.as_str()));
                return;
            }
            Event::Tray(ref id) if id == "quit" && !platform::confirm_quit() => return,
            Event::Open(ref token) if !token.is_empty() => native::use_activation_token(&QString::from(token.as_str())),
            _ => {}
        }
        let setup = matches!(event, Event::Show | Event::Quick) && self.rust().controller.needs_setup();
        let opened = matches!(event, Event::Open(_)) || setup;
        if matches!(event, Event::Show | Event::Quick | Event::Open(_)) {
            std::thread::spawn(platform::browser_apps::connect);
        }
        let behind = matches!(event, Event::Quick) && *self.window_visible() && !*self.window_active();
        self.as_mut().drive(move |controller| match event {
            Event::Show => controller.show(),
            Event::Quick => controller.quick(),
            Event::Close => controller.close("asked to from outside"),
            Event::Quit => controller.quit(),
            Event::Target { window, caption, class, desktop, kind } => controller.target_changed(window, caption, class, desktop, kind),
            Event::ImportTotp(uri) => controller.import_totp(&uri),
            Event::OpenFile(path) => controller.open_import(path),
            Event::Locked => controller.screen_locked(),
            Event::Tray(id) => controller.tray_action(&id),
            Event::Open(_) => controller.open_main(String::new()),
            Event::TypingAllowed => controller.typing_allowed(),
            Event::ShortcutStatus(token, status) => controller.shortcut_changed(token, status),
            Event::FocusPolicy { .. } | Event::ReducedMotion(_) | Event::SystemDark(_) | Event::QuickDeactivated | Event::Activation(_) => {}
        });
        if opened {
            native::use_activation_token(&QString::default());
            platform::raise_main();
        }
        if behind && *self.window_visible() {
            platform::raise_quick();
        }
    }

    fn drive(mut self: Pin<&mut Self>, action: impl FnOnce(&mut Controller)) {
        let window = Window { visible: *self.window_visible(), active: *self.window_active(), status: self.window_status().to_string() };
        let mut state = self.as_mut().rust_mut();
        state.controller.window = window;
        action(&mut state.controller);
        let effects = state.controller.take_effects();
        for effect in effects {
            self.as_mut().perform(effect);
        }
        self.refresh_tray();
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
                let hidden = self.rust().controller.hidden_space();
                thread::spawn(move || {
                    if let Err(failure) = client.mark_used(&path)
                        && !hidden
                    {
                        eprintln!("Cannot remember that the entry was used: {failure}");
                    }
                });
            }
            Effect::Copy { value } => native::copy_text(&QString::from(value.as_str())),
            Effect::ClearClipboard(value) => {
                native::clear_clipboard_if(&QString::from(value.as_str()));
            }
            Effect::Type { text, expected, valid_until } => self.type_text(text, expected, valid_until),
            Effect::HoldFocus(window) => platform::hold_focus(&window),
            Effect::ReleaseFocus => platform::release_focus(),
            Effect::ReturnFocus(window) => platform::return_focus(&window),
            Effect::CancelTyping => self.rust().typer.cancel(),
            Effect::OpenUrl(url) => {
                let opened = native::open_url(&QString::from(&url));
                self.drive(move |controller| controller.url_opened(opened));
            }
            Effect::HandOver(command) => {
                eprintln!("A newer Tessera is installed, handing over to {command}");
                self.hand_over(command);
            }
            Effect::BindShortcut { shortcut, token } => self.bind_shortcut(shortcut, token),
            Effect::ApplyAutostart(enabled) => {
                let program = crate::platform::autostart::program();
                if let Err(error) = crate::platform::autostart::set(enabled, &program, crate::platform::autostart::ICON) {
                    eprintln!("Cannot change autostart: {error}");
                    self.drive(Controller::autostart_failed);
                }
            }
            Effect::Notify(message) => {
                thread::spawn(move || platform::notify(&message, ""));
            }
            Effect::Quit => {
                if let Some(desktop) = &self.rust().desktop {
                    desktop.stop();
                }
                native::quit();
            }
        }
    }

    fn type_text(self: Pin<&mut Self>, text: Zeroizing<String>, expected: String, valid_until: f64) {
        let target = self.rust().controller.current_target.clone();
        let tracked = self.rust().controller.follows_windows;
        let allowed = move || {
            (!tracked || (*target.lock().unwrap_or_else(PoisonError::into_inner) == expected && platform::still_active(&expected)))
                && (valid_until <= 0.0 || controller::epoch() < valid_until)
                && !native::any_window_active()
        };
        let thread = Mutex::new(self.qt_thread());
        self.rust().typer.type_text(text, allowed, move |typed| {
            let thread = thread.lock().unwrap_or_else(PoisonError::into_inner);
            deliver(&thread, Box::new(move |controller: &mut Controller| controller.typing_done(typed)));
        });
    }

    fn show_update(mut self: Pin<&mut Self>, update: Update) {
        let text = |value: &str| QString::from(value);
        let json = |value: &Value| QString::from(&value.to_string());
        match update {
            Update::Hide => self.hide_requested(),
            Update::Open(search) => self.open_requested(text(&search)),
            Update::TargetContext { caption, class, desktop } => self.target_context_changed(text(&caption), text(&class), text(&desktop)),
            Update::ShowUnlock => self.unlock_shown(),
            Update::ClearSecrets => self.secrets_cleared(),
            Update::ForgetDrafts => self.drafts_forgotten(),
            Update::Entries { entries, groups } => self.entries_ready(json(&Value::from(entries)), json(&Value::from(groups))),
            Update::Error(message) => self.error_shown(text(&crate::native::tr(&message))),
            Update::Status(message) => self.status_shown(text(&crate::native::tr(&message))),
            Update::SmsCodes(codes) => self.sms_codes_ready(json(&Value::from(codes))),
            Update::Generated(items) => self.generated_ready(json(&Value::from(items))),
            Update::FreshPassword(password) => self.fresh_password_ready(text(password.as_str())),
            Update::Details { path, fields, attachments, totp, valid_until } => {
                self.details_ready(text(&path), json(&Value::from(fields)), json(&Value::from(attachments)), text(totp.as_str()), valid_until);
            }
            Update::DetailsTotp { path, totp, valid_until } => self.details_totp_ready(text(&path), text(totp.as_str()), valid_until),
            Update::EditorValues { path, editable } => {
                let values = serde_json::to_value(&editable.values).unwrap_or_default();
                let guarded = serde_json::to_value(&editable.protected).unwrap_or_default();
                let options = serde_json::json!({ "markdown": editable.markdown, "formatted": editable.formatted });
                self.editor_values_ready(text(&path), json(&values), json(&guarded), text(&editable.snapshot), json(&options));
            }
            Update::EditorTotp { editor, path, uri, replace, old_account, new_account, site } => {
                self.editor_totp_ready(text(&editor), text(&path), text(&uri), replace, text(&old_account), text(&new_account), text(&site));
            }
            Update::TotpOffer(offer) => self.totp_offer_ready(text(&offer)),
            Update::EntrySaved { editor, path } => self.entry_saved(text(&editor), text(&path)),
            Update::EntrySavedOpen { editor, path } => self.entry_saved_open(text(&editor), text(&path)),
            Update::Duplicate { editor, path, message } => self.duplicate_entry(text(&editor), text(&path), text(&message)),
            Update::MutationFinished(message) => self.mutation_done(text(&crate::native::tr(&message))),
            Update::ChangePasswordFinished => self.change_password_done(),
            Update::ChangePasswordWrongCurrent => self.change_password_wrong_current(),
            Update::PasswordGenerated(password) => self.password_generated(text(password.as_str())),
            Update::WebsiteIcon { site, url, quality } => self.website_icon_ready(text(&site), text(&url), quality.try_into().unwrap_or(i32::MAX)),
            Update::Loading(loading) => self.loading_assigned(loading),
            Update::StatusText(status) => self.status_assigned(text(&crate::native::tr(&status))),
            Update::StatusError(error) => self.status_error_assigned(error),
            Update::UnlockVisible(visible) => self.unlock_visible_assigned(visible),
            Update::ImportPreview(preview, request) => {
                let value = serde_json::to_value(preview).unwrap_or_default();
                self.import_preview_ready(json(&value), request);
            }
            Update::ImportRow(details) => self.import_row_ready(text(&details)),
            Update::PasswordChecked { ok, message } => self.password_checked(ok, text(&message)),
            Update::HiddenSpaceFinished { ok, message } => self.hidden_space_finished(ok, text(&message)),
            Update::ImportDone(report, request) => {
                let value = serde_json::to_value(&report).unwrap_or_default();
                self.import_finished(json(&value), request);
            }
            Update::ImportFailed { message, kind, request } => self.import_failed(text(&message), text(&kind), request),
            Update::ExportFailed { message, kind, request } => self.export_failed(text(&message), text(&kind), request),
            Update::ImportOnboarding => self.as_mut().import_onboarding(),
            Update::Activity { items, device } => {
                let value = serde_json::to_value(&items).unwrap_or_default();
                self.activity_ready(json(&value), text(&device));
            }
            Update::ActivityFailed { id, message } => self.activity_failed(text(&id), text(&message)),
            Update::UndoPreview { id, preview } => {
                let value = serde_json::to_value(preview).unwrap_or_default();
                self.undo_preview_ready(text(&id), json(&value));
            }
            Update::ImportUndone(id) => self.import_undone(text(&id)),
            Update::ExportDone { message, request } => self.export_done(text(&crate::native::tr(&message)), request),
            Update::FileChosen { request, path, error } => self.file_chosen(request, text(&path), text(&error)),
            Update::OpenImport(path) => self.open_import_action(text(&path)),
            Update::OpenGenerated => self.open_generated(),
            Update::OpenEntryMain(path) => self.open_entry_requested(text(&path)),
            Update::MainShow(section) => {
                self.as_mut().set_main_section(text(&section));
                self.as_mut().set_main_visible(true);
                self.as_mut().main_shown();
            }
            Update::MainHide => self.as_mut().set_main_visible(false),
            Update::SettingsChanged => {
                if crate::native::apply_language(&self.rust().controller.settings.language) {
                    crate::native::retranslate();
                }
                self.as_mut().settings_changed();
                self.as_mut().refresh_tray();
            }
            Update::StatusChanged => self.as_mut().status_changed(),
            Update::Screen { screen, data } => self.screen_ready(text(screen), text(&data)),
            Update::ScreenFailed { screen } => self.screen_failed(text(screen)),
            Update::UndoAvailable(available) => self.as_mut().set_undo_available(available),
            Update::TypingFailed { message, offer_copy, secret, permission } => self.typing_failed(text(&crate::native::tr(&message)), offer_copy, secret, permission),
            Update::WithdrawCopy => self.copy_withdrawn(),
            Update::Throttled(seconds) => {
                let message = if seconds > 0 { crate::native::trn("Too many wrong passwords. Try again in %1 s", &[&seconds.to_string()]) } else { String::new() };
                self.as_mut().throttled_assigned(seconds.try_into().unwrap_or(i32::MAX), text(&message));
            }
            Update::SearchReady => self.search_ready(),
        }
    }

    fn hand_over(mut self: Pin<&mut Self>, command: String) {
        if let Some(shortcut) = self.as_mut().rust_mut().shortcut.take() {
            shortcut.stop();
        }
        let Some(hand_over) = self.rust().desktop.as_ref().map(Desktop::hand_over) else {
            return;
        };
        let thread = self.qt_thread();
        thread::spawn(move || {
            let handed = hand_over(&command);
            let queued = thread.queue(move |backend| match handed {
                Ok(()) => native::quit(),
                Err(error) => {
                    eprintln!("The newer Tessera did not start, this one stays: {error}");
                    backend.drive(|controller| controller.keep_running(command));
                }
            });
            if queued.is_err() {
                eprintln!("Tessera is closing; the hand-over ended");
            }
        });
    }

    fn bind_shortcut(mut self: Pin<&mut Self>, shortcut: Option<String>, token: u64) {
        if let Some(portal) = self.as_mut().rust_mut().shortcut.take() {
            portal.stop();
        }
        let Some(shortcut) = shortcut else {
            return;
        };
        let events = self.as_ref().rust().events.clone();
        let activate = {
            let events = events.clone();
            move || events(Event::Show)
        };
        let status = {
            let events = events.clone();
            move |status| events(Event::ShortcutStatus(token, status))
        };
        match crate::platform::shortcut::Binding::bind(&shortcut, activate, status.clone()) {
            Ok(binding) => self.as_mut().rust_mut().shortcut = Some(binding),
            Err(error) => {
                eprintln!("Cannot bind the global shortcut: {}", error.detail);
                status(crate::platform::shortcut::Status::Unbound(error.reason));
            }
        }
    }

    fn refresh_tray(self: Pin<&mut Self>) {
        let available = platform::tray_available();
        let state = self.rust().controller.tray_state(controller::epoch() as u64);
        if !available || self.rust().desktop.is_none() || !self.rust().controller.settings.tray_icon || self.rust().controller.handing_over() {
            platform::tray_hide();
            return;
        }
        let phrases = &self.rust().phrases;
        let labels = state
            .entries
            .iter()
            .map(|entry| format!("{}\t{}", i32::from(entry.enabled), entry.label.render(phrases)))
            .collect::<Vec<_>>()
            .join("\n");
        let tooltip = state.tooltip.render(phrases);
        let icon = match state.icon {
            crate::tray::ICON_LOCKED => 0,
            crate::tray::ICON_ATTENTION => 2,
            _ => 1,
        };
        platform::tray_show(&labels, &tooltip, icon);
    }
}

fn system_scheme(dark: Option<bool>) -> QString {
    QString::from(match dark {
        Some(true) => "dark",
        Some(false) => "light",
        None => "",
    })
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

    pub fn close(self: Pin<&mut Self>, reason: &QString) {
        let reason = reason.to_string();
        self.drive(|controller| controller.close(&reason));
    }

    pub fn search_entries(mut self: Pin<&mut Self>, candidates: &QString, query: &QString) -> QString {
        let mut state = self.as_mut().rust_mut();
        let ranked = state.controller.search_entries(candidates.to_string(), query.to_string());
        let effects = state.controller.take_effects();
        for effect in effects {
            self.as_mut().perform(effect);
        }
        QString::from(ranked.as_str())
    }

    pub fn search_busy(&self) -> bool {
        self.rust().controller.search_busy()
    }

    pub fn markdown(&self, text: &QString, link_color: &QString, code_color: &QString) -> QString {
        QString::from(&crate::markdown::render(&text.to_string(), &link_color.to_string(), &code_color.to_string()).to_string())
    }

    pub fn looks_markdown(&self, text: &QString) -> bool {
        tessera_core::markdown::looks(&text.to_string())
    }

    pub fn continue_list(&self, text: &QString, cursor: i32) -> QString {
        let edit = usize::try_from(cursor).ok().and_then(|cursor| tessera_core::markdown::continue_list_utf16(&text.to_string(), cursor));
        let value = edit.map_or_else(|| serde_json::json!({}), |edit| serde_json::json!({ "text": edit.text, "cursor": edit.cursor }));
        QString::from(&value.to_string())
    }

    pub fn set_quick_input_region(&self, x: i32, y: i32, width: i32, height: i32) {
        native::set_quick_input_region(x, y, width, height);
    }

    pub unsafe fn highlight_markdown(&self, document: *mut qobject::QQuickTextDocument, colors: &QString) {
        unsafe { native::highlight_markdown(document, colors) }
    }

    pub fn card_face(&self, number: &QString, url: &QString, tile: &QString) -> QString {
        QString::from(self.rust().controller.card_face(&number.to_string(), &url.to_string(), &tile.to_string()).as_str())
    }

    pub fn totp_replacement(&self, old_value: &QString, new_value: &QString, site: &QString) -> QString {
        let replacement = tessera_core::totp::replacement(&old_value.to_string(), &new_value.to_string(), &site.to_string());
        match replacement {
            Some(replacement) => {
                let value = serde_json::json!({ "oldAccount": replacement.old_account, "newAccount": replacement.new_account });
                QString::from(value.to_string().as_str())
            }
            None => QString::from(""),
        }
    }

    pub fn field_problem(&self, name: &QString, value: &QString) -> QString {
        let message = match format::field_problem(&name.to_string(), &value.to_string()) {
            Some(format::Problem::CardNumber) => crate::native::tr("Card numbers have 12 to 19 digits."),
            Some(format::Problem::CardNumberCharacters) => crate::native::tr("Card numbers contain only digits."),
            Some(format::Problem::Expiry) => crate::native::tr("Enter the month and year, for example 08/29."),
            Some(format::Problem::WebsiteSpaces) => crate::native::tr("A website cannot contain spaces."),
            Some(format::Problem::WebsiteAddress) => crate::native::tr("A website address needs a name, for example github.com."),
            Some(format::Problem::WebsiteDomain) => crate::native::tr("Enter a full website address, for example github.com."),
            None => String::new(),
        };
        QString::from(message.as_str())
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

    pub fn copy_link(self: Pin<&mut Self>, link: &QString, message: &QString, valid_until: f64) {
        let (link, message) = (Zeroizing::new(link.to_string()), message.to_string());
        self.drive(move |controller| controller.copy_link(link, message, valid_until));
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

    pub fn capture_editor_totp(self: Pin<&mut Self>, editor: &QString, path: &QString, site: &QString, old_totp: &QString) {
        let (editor, path, site, old_totp) = (editor.to_string(), path.to_string(), site.to_string(), old_totp.to_string());
        self.drive(move |controller| controller.capture_editor_totp(editor, path, site, old_totp));
    }

    pub fn note_editor(self: Pin<&mut Self>, editor: &QString, open: bool, path: &QString) {
        let (editor, path) = (editor.to_string(), path.to_string());
        self.drive(move |controller| controller.note_editor(editor, open, path));
    }

    pub fn import_totp_into_entry(self: Pin<&mut Self>, path: &QString, uri: &QString) {
        let (path, uri) = (path.to_string(), uri.to_string());
        self.drive(move |controller| controller.import_totp_into_entry(path, uri));
    }

    pub fn accept_totp_offer(self: Pin<&mut Self>) {
        self.drive(Controller::accept_totp_offer);
    }

    pub fn reject_totp_offer(self: Pin<&mut Self>) {
        self.drive(Controller::reject_totp_offer);
    }

    pub fn reoffer_totp(self: Pin<&mut Self>, uri: &QString) {
        let uri = uri.to_string();
        self.drive(move |controller| controller.reoffer_totp(uri));
    }

    pub fn export_passkey(self: Pin<&mut Self>, path: &QString, credential: &QString, password: &QString, file: &QString) {
        let (path, credential, password, file) = (path.to_string(), credential.to_string(), Zeroizing::new(password.to_string()), file.to_string());
        self.drive(move |controller| controller.export_passkey(path, credential, password, file));
    }

    pub fn name_passkey(self: Pin<&mut Self>, path: &QString, credential: &QString, label: &QString) {
        let (path, credential, label) = (path.to_string(), credential.to_string(), label.to_string());
        self.drive(move |controller| controller.name_passkey(path, credential, label));
    }

    pub fn remove_passkey(self: Pin<&mut Self>, path: &QString, credential: &QString, site: &QString) {
        let (path, credential, site) = (path.to_string(), credential.to_string(), site.to_string());
        self.drive(move |controller| controller.remove_passkey(path, credential, site));
    }

    pub fn preview_import(self: Pin<&mut Self>, path: &QString, password: &QString, key_file: &QString, request: i32) {
        let (path, password, key_file) = (path.to_string(), Zeroizing::new(password.to_string()), key_file.to_string());
        self.drive(move |controller| controller.preview_import(path, password, key_file, request));
    }

    pub fn preview_import_row(self: Pin<&mut Self>, path: &QString, password: &QString, key_file: &QString, key: &QString) {
        let (path, password, key_file, key) = (path.to_string(), Zeroizing::new(password.to_string()), key_file.to_string(), key.to_string());
        self.drive(move |controller| controller.preview_import_row(path, password, key_file, key));
    }

    pub fn file_exists(self: Pin<&mut Self>, path: &QString) -> bool {
        std::path::Path::new(&path.to_string()).exists()
    }

    pub fn verify_password(self: Pin<&mut Self>, password: &QString) {
        let password = Zeroizing::new(password.to_string());
        self.drive(move |controller| controller.verify_password(password));
    }

    pub fn import_file(self: Pin<&mut Self>, path: &QString, password: &QString, key_file: &QString, placement: &QString, group: &QString, request: i32) {
        let (path, password, key_file, placement, group) = (
            path.to_string(),
            Zeroizing::new(password.to_string()),
            key_file.to_string(),
            placement.to_string(),
            group.to_string(),
        );
        self.drive(move |controller| controller.import_file(path, password, key_file, placement, group, request));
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

    pub fn export_file(self: Pin<&mut Self>, password: &QString, path: &QString, request: i32) {
        let (password, path) = (Zeroizing::new(password.to_string()), path.to_string());
        self.drive(move |controller| controller.export_file(password, path, request));
    }

    pub fn choose_file(self: Pin<&mut Self>, kind: &QString, title: &QString, name: &QString, request: i32) {
        let (kind, title, name) = (kind.to_string(), title.to_string(), name.to_string());
        let parent = crate::native::ffi::focus_window_xid();
        self.drive(move |controller| controller.choose_file(kind, title, name, parent, request));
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

    pub fn delete_group(self: Pin<&mut Self>, name: &QString, target: &QString) {
        let name = name.to_string();
        let target: Value = serde_json::from_str(&target.to_string()).unwrap_or_default();
        self.drive(move |controller| controller.delete_group(name, target));
    }

    pub fn save_entry(self: Pin<&mut Self>, request: &QString) {
        let request: Value = serde_json::from_str(&request.to_string()).unwrap_or_default();
        self.drive(move |controller| controller.save_entry(request));
    }

    pub fn save_entry_from(self: Pin<&mut Self>, editor: &QString, request: &QString) {
        let editor = editor.to_string();
        let request: Value = serde_json::from_str(&request.to_string()).unwrap_or_default();
        self.drive(move |controller| controller.save_entry_from(editor, request));
    }

    pub fn discard_editor_totp(self: Pin<&mut Self>, editor: &QString, path: &QString) {
        let editor = editor.to_string();
        let path = path.to_string();
        self.drive(move |controller| controller.discard_editor_totp(editor, path));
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

    pub fn load_codes(self: Pin<&mut Self>) {
        self.drive(Controller::load_codes);
    }

    pub fn check_inactivity(self: Pin<&mut Self>) {
        self.drive(Controller::check_inactivity);
    }

    pub fn touch(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().controller.touch();
    }

    pub fn hand_over_to_newer_install(self: Pin<&mut Self>) {
        self.drive(|controller| controller.hand_over_if_idle(platform::newer_install()));
    }

    pub fn settings_json(&self) -> QString {
        let settings = &self.rust().controller.settings;
        let status = self.rust().controller.status.as_ref();
        let capabilities = crate::platform::shortcut::capabilities();
        let value = serde_json::json!({
            "shortcut": settings.shortcut,
            "shortcutDefault": platform::default_shortcut(),
            "shortcutLosesSuper": platform::super_is_held() && settings.shortcut.starts_with("Super+"),
            "shortcutManaged": settings.shortcut_managed,
            "shortcutBackend": match capabilities.backend {
                crate::platform::shortcut::Backend::Portal => "portal",
                crate::platform::shortcut::Backend::System => "system",
                crate::platform::shortcut::Backend::Manual => "manual",
            },
            "shortcutState": self.rust().controller.shortcut_state,
            "shortcutActive": self.rust().controller.shortcut_active,
            "shortcutReason": self.rust().controller.shortcut_reason,
            "shortcutConfigurable": capabilities.configure,
            "autostart": settings.autostart,
            "autostartManaged": settings.autostart_managed,
            "trayIcon": settings.tray_icon,
            "sidebarNarrow": settings.sidebar_narrow,
            "language": settings.language,
            "setupDone": settings.setup_done,
            "closedSteps": settings.closed_steps,
            "backgroundNotified": settings.background_notified,
            "lockAfter": settings.lock_after,
            "lockOnScreenLock": settings.lock_on_screen_lock,
            "clipboardSeconds": settings.clipboard_seconds,
            "generatorStyle": settings.generator_style,
            "generatorLength": settings.generator_length,
            "websiteIcons": settings.website_icons,
            "theme": settings.theme,
            "vault": status.is_some_and(|status| status.vault),
            "listening": status.and_then(|status| status.listening.clone()),
            "recovery": status.is_some_and(|status| status.recovery),
        });
        QString::from(&value.to_string())
    }

    pub fn status_json(&self) -> QString {
        let controller = &self.rust().controller;
        let status = controller.status.as_ref();
        let value = serde_json::json!({
            "known": status.is_some(),
            "unreachable": controller.unreachable,
            "vaultTrouble": controller.vault_trouble,
            "vault": status.is_some_and(|status| status.vault),
            "unlocked": controller.unlocked(),
            "devices": status.map_or(0, |status| status.devices),
            "listening": status.and_then(|status| status.listening.clone()),
            "lastSync": status.and_then(|status| status.last_sync).unwrap_or(0),
            "syncError": status.and_then(|status| status.sync_error.clone()).unwrap_or_default(),
            "offline": status.map(|status| status.offline.clone()).unwrap_or_default(),
            "waiting": status.map(|status| status.waiting.clone()).unwrap_or_default(),
            "recovery": status.is_some_and(|status| status.recovery),
            "newerFormat": status.is_some_and(|status| status.newer_format),
            "joinedThrough": status.and_then(|status| status.joined_through.clone()).unwrap_or_default(),
            "hidden": status.is_some_and(|status| status.hidden),
            "hiddenStatus": status.and_then(|status| status.hidden_status.as_ref().map(|hidden| serde_json::json!({
                "waitingForDevices": hidden.waiting_for_devices,
                "waitingFor": hidden.waiting_for,
                "weakerDeniability": hidden.weaker_deniability,
                "entries": hidden.entries,
                "opaqueRows": hidden.opaque_rows,
            }))),
            "syncing": controller.syncing,
        });
        QString::from(&value.to_string())
    }

    pub fn import_sources(&self) -> QString {
        let detected = tessera_core::import::local_browsers();
        let entries = tessera_core::import::available_sources(tessera_core::import::Platform::Desktop, &detected);
        let sources: Vec<Value> = entries
            .into_iter()
            .map(|entry| {
                serde_json::json!({
                    "id": entry.id,
                    "logo": entry.logo,
                    "origin": match entry.origin {
                        tessera_core::import::SourceOrigin::File => "file",
                        tessera_core::import::SourceOrigin::FoundOnDevice => "device",
                    },
                    "path": entry.path,
                    "installed": entry.installed,
                    "titleKey": entry.title_key,
                    "helpKey": entry.help_key,
                    "icon": entry.icon,
                    "profiles": entry.profiles.iter().map(|profile| serde_json::json!({
                        "name": profile.name,
                        "path": profile.path,
                    })).collect::<Vec<_>>(),
                })
            })
            .collect();
        QString::from(&Value::Array(sources).to_string())
    }

    pub fn load_phrases(mut self: Pin<&mut Self>, phrases: &QString) {
        let parsed: std::collections::BTreeMap<String, String> = serde_json::from_str(&phrases.to_string()).unwrap_or_default();
        let mut table = crate::tray::Table::default();
        for (code, text) in parsed {
            table.insert(&code, &text);
        }
        self.as_mut().rust_mut().phrases = table;
        self.as_mut().refresh_tray();
    }

    pub fn tray_available(&self) -> bool {
        platform::tray_available()
    }

    pub fn password_strength(&self, password: &QString) -> i32 {
        i32::from(tessera_core::health::password_strength(&Zeroizing::new(password.to_string())))
    }

    pub fn open_main(self: Pin<&mut Self>, section: &QString) {
        let section = section.to_string();
        self.drive(move |controller| controller.open_main(section));
    }

    pub fn open_entry_in_main(self: Pin<&mut Self>, path: &QString) {
        let path = path.to_string();
        self.drive(move |controller| controller.open_in_main(path));
    }

    pub fn close_main(self: Pin<&mut Self>) {
        self.drive(Controller::close_main);
    }

    pub fn request_status(self: Pin<&mut Self>) {
        self.drive(Controller::refresh_status);
    }

    pub fn sync_now(self: Pin<&mut Self>) {
        self.drive(Controller::sync_now);
    }

    pub fn quit_app(self: Pin<&mut Self>) {
        if platform::confirm_quit() {
            self.drive(Controller::quit);
        }
    }

    pub fn permissions_json(&self) -> QString {
        QString::from(&Value::from(platform::permissions()).to_string())
    }

    pub fn open_permission(&self, id: &QString) {
        platform::open_permission(&id.to_string());
    }

    pub fn generate_and_copy(self: Pin<&mut Self>) {
        self.drive(Controller::generate_and_copy);
    }

    pub fn notify(&self, message: &QString) {
        platform::notify(&message.to_string(), "");
    }

    pub fn accept_copy_offer(self: Pin<&mut Self>) {
        self.drive(Controller::accept_copy_offer);
    }

    pub fn mark_background_notified(self: Pin<&mut Self>) {
        self.drive(Controller::mark_background_notified);
    }

    pub fn set_shortcut(self: Pin<&mut Self>, shortcut: &QString) {
        let shortcut = shortcut.to_string();
        self.drive(move |controller| controller.set_shortcut(shortcut));
    }

    pub fn configure_shortcut(self: Pin<&mut Self>) {
        let thread = self.qt_thread();
        thread::spawn(move || {
            if let Err(error) = crate::platform::shortcut::configure() {
                eprintln!("Cannot open the shortcut settings: {error}");
                deliver(&thread, Box::new(Controller::shortcut_settings_failed));
            }
        });
    }

    pub fn grab_shortcut_keys(mut self: Pin<&mut Self>, grab: bool) -> bool {
        self.as_mut().rust_mut().recording_shortcut = grab;
        native::grab_keyboard(grab)
    }

    pub fn set_autostart(self: Pin<&mut Self>, enabled: bool) {
        self.drive(move |controller| controller.set_autostart(enabled));
    }

    pub fn set_sidebar_narrow(self: Pin<&mut Self>, narrow: bool) {
        self.drive(move |controller| controller.set_sidebar_narrow(narrow));
    }

    pub fn set_tray_icon(self: Pin<&mut Self>, enabled: bool) {
        self.drive(move |controller| controller.set_tray_icon(enabled));
    }

    pub fn set_language(self: Pin<&mut Self>, language: &QString) {
        let language = language.to_string();
        self.drive(move |controller| controller.set_language(language));
    }

    pub fn set_lock_after(self: Pin<&mut Self>, minutes: i32) {
        let minutes = u32::try_from(minutes).unwrap_or_default();
        self.drive(move |controller| controller.set_lock_after(minutes));
    }

    pub fn set_lock_on_screen_lock(self: Pin<&mut Self>, enabled: bool) {
        self.drive(move |controller| controller.set_lock_on_screen_lock(enabled));
    }

    pub fn set_clipboard_seconds(self: Pin<&mut Self>, seconds: i32) {
        let seconds = u32::try_from(seconds).unwrap_or_default();
        self.drive(move |controller| controller.set_clipboard_seconds(seconds));
    }

    pub fn set_generator(self: Pin<&mut Self>, style: &QString, length: i32) {
        let style = style.to_string();
        self.drive(move |controller| controller.set_generator(style, length));
    }

    pub fn set_website_icons(self: Pin<&mut Self>, enabled: bool) {
        self.drive(move |controller| controller.set_website_icons(enabled));
    }

    pub fn set_theme(self: Pin<&mut Self>, theme: &QString) {
        let theme = theme.to_string();
        self.drive(move |controller| controller.set_theme(theme));
    }

    pub fn apply_theme_dark(&self, dark: bool) {
        crate::native::apply_theme(dark);
    }

    pub fn dismiss_setup(self: Pin<&mut Self>) {
        self.drive(Controller::dismiss_setup);
    }

    pub fn show_setup(self: Pin<&mut Self>) {
        self.drive(Controller::show_setup);
    }

    pub fn close_step(self: Pin<&mut Self>, step: &QString) {
        let step = step.to_string();
        self.drive(move |controller| controller.close_step(step));
    }

    pub fn look_for_extension(self: Pin<&mut Self>) {
        self.drive(Controller::look_for_extension);
    }

    pub fn install_extension(self: Pin<&mut Self>, browser: &QString) {
        let browser = browser.to_string();
        self.drive(move |controller| controller.install_extension(browser));
    }

    pub fn apply_settings(self: Pin<&mut Self>) {
        self.drive(|controller| {
            controller.apply_shortcut();
            controller.apply_autostart(controller.settings.autostart);
            if controller.main.visible {
                controller.refresh_status();
            }
        });
    }

    pub fn init_vault(
        self: Pin<&mut Self>,
        password: &QString,
        confirm: &QString,
        name: &QString,
        import_after: bool,
        hidden: &QString,
        hidden_confirm: &QString,
    ) {
        let (password, confirm, name, hidden, hidden_confirm) = (
            Zeroizing::new(password.to_string()),
            Zeroizing::new(confirm.to_string()),
            name.to_string(),
            Zeroizing::new(hidden.to_string()),
            Zeroizing::new(hidden_confirm.to_string()),
        );
        self.drive(move |controller| controller.init_vault(password, confirm, name, import_after, hidden, hidden_confirm));
    }

    pub fn restore_backup(self: Pin<&mut Self>, path: &QString, password: &QString, name: &QString) {
        let (path, password, name) = (path.to_string(), Zeroizing::new(password.to_string()), name.to_string());
        self.drive(move |controller| controller.restore_backup(path, password, name));
    }

    pub fn load_devices(self: Pin<&mut Self>) {
        self.drive(Controller::load_devices);
    }

    pub fn rename_device(self: Pin<&mut Self>, fingerprint: &QString, name: &QString) {
        let (fingerprint, name) = (fingerprint.to_string(), name.to_string());
        self.drive(move |controller| controller.rename_device(fingerprint, name));
    }

    pub fn remove_device(self: Pin<&mut Self>, fingerprint: &QString) {
        let fingerprint = fingerprint.to_string();
        self.drive(move |controller| controller.remove_device(fingerprint));
    }

    pub fn add_device(self: Pin<&mut Self>, name: &QString) {
        let name = name.to_string();
        self.drive(move |controller| controller.invite(name));
    }

    pub fn join_start(self: Pin<&mut Self>) {
        self.drive(Controller::join_start);
    }

    pub fn join_status(self: Pin<&mut Self>) {
        self.drive(Controller::join_status);
    }

    pub fn join_renew(self: Pin<&mut Self>) {
        self.drive(Controller::join_renew);
    }

    pub fn join_stop(self: Pin<&mut Self>) {
        self.drive(Controller::join_stop);
    }

    pub fn join_leave(self: Pin<&mut Self>) {
        self.drive(Controller::join_leave);
    }

    pub fn join_link(self: Pin<&mut Self>, link: &QString) {
        let link = Zeroizing::new(link.to_string());
        self.drive(move |controller| controller.join_link(link));
    }

    pub fn firewall_seen(self: Pin<&mut Self>) {
        self.drive(Controller::firewall_seen);
    }

    pub fn guest_expect(self: Pin<&mut Self>, link: &QString) {
        let link = Zeroizing::new(link.to_string());
        self.drive(move |controller| controller.guest_expect(link));
    }

    pub fn guest_answer(self: Pin<&mut Self>, allow: bool) {
        self.drive(move |controller| controller.guest_answer(allow));
    }

    pub fn guest_status(self: Pin<&mut Self>) {
        self.drive(Controller::guest_status);
    }

    pub fn guest_stop(self: Pin<&mut Self>) {
        self.drive(Controller::guest_stop);
    }

    pub fn look_for_camera(self: Pin<&mut Self>) {
        self.drive(Controller::look_for_camera);
    }

    pub fn watch_devices(self: Pin<&mut Self>) {
        self.drive(Controller::watch_devices);
    }

    pub fn open_camera(mut self: Pin<&mut Self>, source: &QString) {
        let thread = Mutex::new(self.qt_thread());
        let camera = Camera::open(source.to_string(), move |report| {
            let thread = thread.lock().unwrap_or_else(PoisonError::into_inner);
            deliver(&thread, Box::new(move |controller: &mut Controller| controller.camera_reported(report)));
        });
        self.as_mut().rust_mut().camera = Some(camera);
    }

    pub fn close_camera(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().camera = None;
    }

    pub fn scanned_editor_totp(self: Pin<&mut Self>, editor: &QString, path: &QString, site: &QString, old_totp: &QString, text: &QString) {
        let (editor, path, site, old_totp, text) = (editor.to_string(), path.to_string(), site.to_string(), old_totp.to_string(), text.to_string());
        self.drive(move |controller| controller.scanned_editor_totp(editor, path, site, old_totp, text));
    }

    pub fn load_browser_requests(self: Pin<&mut Self>) {
        self.drive(Controller::load_browser_requests);
    }

    pub fn notify_browser(&self, name: &QString) {
        let summary = crate::native::trn("%1 wants to connect to Tessera", &[&name.to_string()]);
        let body = crate::native::tr("Open Tessera to allow or refuse it.");
        let action = crate::native::tr("Open Tessera");
        thread::spawn(move || platform::notify_open(&summary, &body, &action));
    }

    pub fn answer_browser(self: Pin<&mut Self>, code: &QString, allow: bool) {
        let code = code.to_string();
        self.drive(move |controller| controller.answer_browser(code, allow));
    }

    pub fn load_browsers(self: Pin<&mut Self>) {
        self.drive(Controller::load_browsers);
    }

    pub fn remove_browser(self: Pin<&mut Self>, id: &QString) {
        let id = id.to_string();
        self.drive(move |controller| controller.remove_browser(id));
    }

    pub fn load_listen(self: Pin<&mut Self>) {
        self.drive(Controller::load_listen);
    }

    pub fn set_listen(self: Pin<&mut Self>, enabled: bool, temporary: bool) {
        self.drive(move |controller| controller.set_listen(enabled, temporary));
    }

    pub fn load_trash(self: Pin<&mut Self>) {
        self.drive(Controller::load_trash);
    }

    pub fn load_health(self: Pin<&mut Self>) {
        self.drive(Controller::load_health);
    }

    pub fn load_history(self: Pin<&mut Self>, path: &QString) {
        let path = path.to_string();
        self.drive(move |controller| controller.load_history(path));
    }

    pub fn load_history_version(self: Pin<&mut Self>, path: &QString, version: &QString) {
        let (path, version) = (path.to_string(), version.to_string());
        self.drive(move |controller| controller.load_history_version(path, version));
    }

    pub fn revert_version(self: Pin<&mut Self>, path: &QString, version: &QString, message: &QString) {
        let (path, version, message) = (path.to_string(), version.to_string(), message.to_string());
        self.drive(move |controller| controller.revert_version(path, version, message));
    }

    pub fn mark_task(self: Pin<&mut Self>, path: &QString, revision: &QString, line: i32, done: bool, label: &QString) {
        let Ok(line) = u32::try_from(line) else {
            return;
        };
        let (path, revision, label) = (path.to_string(), revision.to_string(), label.to_string());
        self.drive(move |controller| controller.mark_task(path, revision, line, done, label));
    }

    pub fn delete_entries(self: Pin<&mut Self>, paths: &QString) {
        let paths: Vec<String> = serde_json::from_str(&paths.to_string()).unwrap_or_default();
        self.drive(move |controller| controller.delete_entries(paths));
    }

    pub fn restore_entries(self: Pin<&mut Self>, paths: &QString) {
        let paths: Vec<String> = serde_json::from_str(&paths.to_string()).unwrap_or_default();
        self.drive(move |controller| controller.restore_entries(paths));
    }

    pub fn purge_entry(self: Pin<&mut Self>, path: &QString) {
        let path = path.to_string();
        self.drive(move |controller| controller.purge_entry(path));
    }

    pub fn empty_trash(self: Pin<&mut Self>, paths: &QString) {
        let paths: Vec<String> = serde_json::from_str(&paths.to_string()).unwrap_or_default();
        self.drive(move |controller| controller.empty_trash(paths));
    }

    pub fn move_entries(self: Pin<&mut Self>, moves: &QString, previous: &QString, label: &QString) {
        let (moves, previous, label) = (
            serde_json::from_str(&moves.to_string()).unwrap_or(Value::Array(Vec::new())),
            serde_json::from_str(&previous.to_string()).unwrap_or(Value::Array(Vec::new())),
            label.to_string(),
        );
        self.drive(move |controller| controller.move_entries(moves, previous, label));
    }

    pub fn create_group_and_move(self: Pin<&mut Self>, name: &QString, moves: &QString, previous: &QString) {
        let (name, moves, previous) = (
            name.to_string(),
            serde_json::from_str(&moves.to_string()).unwrap_or(Value::Array(Vec::new())),
            serde_json::from_str(&previous.to_string()).unwrap_or(Value::Array(Vec::new())),
        );
        self.drive(move |controller| controller.create_group_and_move(name, moves, previous));
    }

    pub fn undo(self: Pin<&mut Self>) {
        self.drive(Controller::undo);
    }

    pub fn move_group(self: Pin<&mut Self>, name: &QString, index: i32) {
        let name = name.to_string();
        self.drive(move |controller| controller.move_group(name, index));
    }

    pub fn qr_matrix(&self, text: &QString) -> QString {
        QString::from(&crate::qr::rows(&text.to_string()))
    }

    pub fn wifi_network(&self, title: &QString, username: &QString) -> QString {
        QString::from(&Controller::wifi_network(&title.to_string(), &username.to_string()))
    }

    pub fn wifi_code(&self, network: &QString, password: &QString) -> QString {
        let password = Zeroizing::new(password.to_string());
        QString::from(&Controller::wifi_code(&network.to_string(), &password))
    }

    pub fn recover(self: Pin<&mut Self>, password: &QString) {
        let password = Zeroizing::new(password.to_string());
        self.drive(move |controller| controller.recover(password));
    }

    pub fn change_password(self: Pin<&mut Self>, current: &QString, fresh: &QString, confirm: &QString) {
        let (current, fresh, confirm) = (Zeroizing::new(current.to_string()), Zeroizing::new(fresh.to_string()), Zeroizing::new(confirm.to_string()));
        self.drive(move |controller| controller.change_password(current, fresh, confirm));
    }

    pub fn create_hidden_space(self: Pin<&mut Self>, hidden: &QString, confirm: &QString) {
        let (hidden, confirm) = (Zeroizing::new(hidden.to_string()), Zeroizing::new(confirm.to_string()));
        self.drive(move |controller| controller.create_hidden_space(hidden, confirm));
    }

    pub fn delete_hidden_space(self: Pin<&mut Self>, password: &QString) {
        let password = Zeroizing::new(password.to_string());
        self.drive(move |controller| controller.delete_hidden_space(password));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn touch_is_invokable_from_qml() {
        let header = include_str!(concat!(env!("OUT_DIR"), "/cxxqtbuild/include/tessera-desktop/src/backend.cxxqt.h"));
        assert!(header.contains("Q_INVOKABLE void touch() noexcept;"), "backend.touch() from QML needs Q_INVOKABLE");
    }
}
