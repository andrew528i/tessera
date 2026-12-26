use std::collections::{BTreeSet, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Deserialize;
use serde_json::Value;
use tessera_api::{
    ActivityView, FileImportReport, ImportPreviewView, Placement, Request, Status, Style, UndoPreviewView,
};
use tessera_core::{Id, Tag};
use tessera_core::format::{self, CardNetwork};
use tessera_core::generator::{Kind, Style as CoreStyle};
use tessera_core::search::{self, Candidate};
use tessera_core::totp::{Destination, Totp};
use zeroize::Zeroizing;

use crate::camera::{Report, Trouble};
use crate::client::{Client, Editable, Failure, Outcome, SECRET_FIELDS};
use crate::extension;
use crate::icons::{self, WebsiteIcons};
use crate::platform::shortcut as shortcuts;
use crate::settings::{self, Settings};
use crate::tray::{TrayModel, TrayState};
use crate::{qr, totp};

const GONE: &str = "no such item";
const TASK_LABEL_CHARS: usize = 40;
const CODES_SOON: &[Duration] = &[Duration::from_millis(300), Duration::from_millis(700)];
const SEARCH_MEMORY: Duration = Duration::from_secs(300);
const QUICK_FOCUS_SETTLE: Duration = Duration::from_millis(400);
const SEARCHES_KEPT: usize = 8;
const TOTP_MARGIN: f64 = 4.0;
const TYPING_DELAY: Duration = Duration::from_millis(200);
const CAPTURE_DELAY: Duration = Duration::from_millis(200);
const LINK_LIFETIME: Duration = Duration::from_secs(300);
const TYPING_STATUS: &str = "Typing in progress…";

pub type Reply = Box<dyn FnOnce(&mut Controller) + Send>;
pub type Work = Box<dyn FnOnce(&dyn Fn(Reply)) + Send>;
type Details = (Vec<Value>, Vec<Value>, Zeroizing<String>, f64);

pub enum Update {
    Hide,
    Open(String),
    TargetContext { caption: String, class: String, desktop: String },
    ShowUnlock,
    ClearSecrets,
    ForgetDrafts,
    Entries { entries: Vec<Value>, groups: Vec<String> },
    Error(String),
    Status(String),
    SmsCodes(Vec<Value>),
    Generated(Vec<Value>),
    FreshPassword(Zeroizing<String>),
    Details { path: String, fields: Vec<Value>, attachments: Vec<Value>, totp: Zeroizing<String>, valid_until: f64 },
    DetailsTotp { path: String, totp: Zeroizing<String>, valid_until: f64 },
    EditorValues { path: String, editable: Editable },
    EditorTotp { editor: String, path: String, uri: String, replace: bool, old_account: String, new_account: String, site: String },
    TotpOffer(String),
    EntrySaved { editor: String, path: String },
    EntrySavedOpen { editor: String, path: String },
    Duplicate { editor: String, path: String, message: String },
    MutationFinished(String),
    ChangePasswordFinished,
    ChangePasswordWrongCurrent,
    PasswordGenerated(Zeroizing<String>),
    WebsiteIcon { site: String, url: String, quality: u32 },
    Loading(bool),
    StatusText(String),
    StatusError(bool),
    UnlockVisible(bool),
    ImportPreview(ImportPreviewView, i32),
    ImportRow(String),
    ImportDone(FileImportReport, i32),
    PasswordChecked { ok: bool, message: String },
    HiddenSpaceFinished { ok: bool, message: String },
    ImportFailed { message: String, kind: String, request: i32 },
    ExportFailed { message: String, kind: String, request: i32 },
    ImportOnboarding,
    Activity { items: Vec<ActivityView>, device: String },
    ActivityFailed { id: String, message: String },
    UndoPreview { id: String, preview: UndoPreviewView },
    ImportUndone(String),
    ExportDone { message: String, request: i32 },
    FileChosen { request: i32, path: String, error: String },
    OpenImport(String),
    OpenGenerated,
    OpenEntryMain(String),
    MainShow(String),
    MainHide,
    SettingsChanged,
    StatusChanged,
    Screen { screen: &'static str, data: String },
    ScreenFailed { screen: &'static str },
    UndoAvailable(bool),
    TypingFailed { message: String, offer_copy: bool, secret: bool, permission: bool },
    WithdrawCopy,
    Throttled(u32),
    SearchReady,
}

pub enum Effect {
    Ui(Update),
    Work(Work),
    Later(Duration, Reply),
    Soon(Reply),
    MarkUsed(String),
    Copy { value: Zeroizing<String> },
    ClearClipboard(Zeroizing<String>),
    Type { text: Zeroizing<String>, expected: String, valid_until: f64 },
    CancelTyping,
    HoldFocus(String),
    ReleaseFocus,
    ReturnFocus(String),
    OpenUrl(String),
    HandOver(String),
    BindShortcut { shortcut: Option<String>, token: u64 },
    ApplyAutostart(bool),
    Notify(String),
    Quit,
}

pub trait Clock: Send {
    fn wall(&self) -> f64;
    fn uptime(&self) -> Duration;
}

#[derive(Default)]
pub struct Window {
    pub visible: bool,
    pub active: bool,
    pub status: String,
}

#[derive(Default)]
pub struct Main {
    pub visible: bool,
    pub section: String,
}

enum Undo {
    Restore(Vec<String>),
    Move(Vec<(String, Option<Id>)>),
    Group { name: String, paths: Vec<String> },
    Task { path: String, revision: String, line: u32, done: bool, label: String },
}

#[derive(PartialEq, Eq)]
enum PendingScreen {
    Trash,
    Health,
    Browsers,
    Devices,
    Listen,
    Activity,
    History(String),
}

struct PendingCapture {
    editor: String,
    path: String,
    uri: Zeroizing<String>,
}

impl PendingCapture {
    fn loose(uri: Zeroizing<String>) -> Self {
        Self { editor: String::new(), path: String::new(), uri }
    }
}

struct PendingTotp {
    uri: Zeroizing<String>,
    destination: Destination,
    old_account: Option<String>,
}

struct SavedOutcome {
    path: String,
    title: String,
    username: String,
    created: bool,
    password_changed: bool,
    is_login: bool,
    captured_totp: bool,
    other_changes: bool,
}

fn saved_outcome_message(outcome: &SavedOutcome) -> String {
    let mut detail = outcome.title.trim().to_owned();
    let username = outcome.username.trim();
    if !username.is_empty() {
        if !detail.is_empty() {
            detail.push_str(" · ");
        }
        detail.push_str(username);
    }
    let head = if outcome.captured_totp && outcome.created {
        crate::native::tr("Saved to Tessera with the 2FA code")
    } else if outcome.captured_totp && outcome.other_changes {
        crate::native::tr("Saved with the 2FA code and your other changes")
    } else if outcome.captured_totp {
        crate::native::tr("Saved with the 2FA code")
    } else if outcome.created {
        crate::native::tr("Saved to Tessera")
    } else if outcome.password_changed {
        crate::native::tr("Password updated in Tessera")
    } else if outcome.is_login {
        crate::native::tr("Login updated in Tessera")
    } else {
        crate::native::tr("Entry updated in Tessera")
    };
    let mut message = if detail.is_empty() {
        head
    } else {
        format!("{head} · {detail}")
    };
    if !outcome.created && outcome.password_changed {
        message.push_str(" · ");
        message.push_str(&crate::native::tr("The old password is in History"));
    }
    message
}

pub struct Controller {
    pub window: Window,
    pub main: Main,
    pub settings: Settings,
    pub status: Option<Status>,
    pub unreachable: bool,
    pub vault_trouble: String,
    pub syncing: bool,
    pub follows_windows: bool,
    pub current_target: Arc<Mutex<String>>,
    pub shortcut_backend: shortcuts::Backend,
    target: String,
    active_kind: String,
    pub focus_policy: String,
    target_caption: String,
    typing_caption: String,
    quick_left: Option<Duration>,
    pub shortcut_state: String,
    pub shortcut_active: String,
    pub shortcut_reason: String,
    shortcut_requested: String,
    shortcut_generation: u64,
    client: Arc<Client>,
    icons: Arc<WebsiteIcons>,
    clock: Box<dyn Clock>,
    effects: Vec<Effect>,
    last_search: String,
    last_search_time: Option<Duration>,
    last_activity: Duration,
    fetching_icons: bool,
    fetching_codes: bool,
    loading_entries: bool,
    refreshing: bool,
    refresh_again: bool,
    entries_shown: bool,
    changes_shown: Option<u64>,
    reading_value: bool,
    pending_value: bool,
    value_generation: u64,
    typing_active: bool,
    session_generation: u64,
    details_generation: u64,
    editor_qr_generation: u64,
    editor_qr_active: bool,
    qr_editor: String,
    qr_path: String,
    qr_site: String,
    qr_old: Zeroizing<String>,
    editor_main: Option<String>,
    editor_quick: Option<String>,
    pending_edit: Option<String>,
    captures: Vec<PendingCapture>,
    hidden_opened: bool,
    forgotten_before: u64,
    forgotten_scan: Option<u64>,
    pending_totp: Option<PendingTotp>,
    offering_totp: bool,
    handing_over: bool,
    refused_install: Option<String>,
    details_path: String,
    details_has_totp: bool,
    details_period: i32,
    details_refresh_pending: bool,
    details_retry: bool,
    pending_details: Option<(String, bool, i32)>,
    locking: bool,
    reload_error: String,
    clipboard_value: Option<Zeroizing<String>>,
    clipboard_generation: u64,
    typing_value: Option<(Zeroizing<String>, bool)>,
    offered: Option<(Zeroizing<String>, bool)>,
    settings_dir: PathBuf,
    pending_undo: Option<Undo>,
    pending_screens: VecDeque<PendingScreen>,
    changing: bool,
    autostart_asked: bool,
    waiting_turns: VecDeque<Reply>,
    change_waiting: bool,
    status_generation: u64,
    throttle_until: Option<Duration>,
    throttle_generation: u64,
    preview_generation: u64,
    preview_running: bool,
    listen_running: bool,
    browser_requests_running: bool,
    listen_next: Option<(bool, bool)>,
    searches: Vec<SearchAnswer>,
    search_next: Option<(String, String, String)>,
    search_running: bool,
    search_generation: u64,
    search_failed: bool,
}

fn focus_policy_name(policy: &str) -> &'static str {
    match policy {
        "0" => "click",
        "1" => "follows mouse",
        "2" => "under mouse",
        "3" => "strictly under mouse",
        _ => "unknown",
    }
}

impl Controller {
    #[cfg(test)]
    pub fn new(client: Arc<Client>, icons: Arc<WebsiteIcons>, clock: Box<dyn Clock>) -> Self {
        Self::with_settings(client, icons, clock, Settings::default(), settings::config_dir())
    }

    pub fn with_settings(
        client: Arc<Client>,
        icons: Arc<WebsiteIcons>,
        clock: Box<dyn Clock>,
        settings: Settings,
        settings_dir: PathBuf,
    ) -> Self {
        let last_activity = clock.uptime();
        Self {
            window: Window::default(),
            main: Main::default(),
            settings,
            status: None,
            unreachable: false,
            vault_trouble: String::new(),
            syncing: false,
            settings_dir,
            pending_undo: None,
            pending_screens: VecDeque::new(),
            changing: false,
            autostart_asked: false,
            waiting_turns: VecDeque::new(),
            change_waiting: false,
            status_generation: 0,
            follows_windows: false,
            current_target: Arc::default(),
            shortcut_backend: shortcuts::Backend::Manual,
            target: String::new(),
            active_kind: String::new(),
            focus_policy: String::new(),
            target_caption: String::new(),
            typing_caption: String::new(),
            quick_left: None,
            shortcut_state: String::new(),
            shortcut_active: String::new(),
            shortcut_reason: String::new(),
            shortcut_requested: String::new(),
            shortcut_generation: 0,
            client,
            icons,
            clock,
            effects: Vec::new(),
            last_search: String::new(),
            last_search_time: None,
            last_activity,
            fetching_icons: false,
            fetching_codes: false,
            loading_entries: false,
            refreshing: false,
            refresh_again: false,
            entries_shown: false,
            changes_shown: None,
            reading_value: false,
            pending_value: false,
            value_generation: 0,
            typing_active: false,
            session_generation: 0,
            details_generation: 0,
            editor_qr_generation: 0,
            editor_qr_active: false,
            qr_editor: String::new(),
            qr_path: String::new(),
            qr_site: String::new(),
            qr_old: Zeroizing::new(String::new()),
            editor_main: None,
            editor_quick: None,
            pending_edit: None,
            captures: Vec::new(),
            hidden_opened: false,
            forgotten_before: 0,
            forgotten_scan: None,
            pending_totp: None,
            offering_totp: false,
            handing_over: false,
            refused_install: None,
            details_path: String::new(),
            details_has_totp: false,
            details_period: 30,
            details_refresh_pending: false,
            details_retry: false,
            pending_details: None,
            locking: false,
            reload_error: String::new(),
            clipboard_value: None,
            clipboard_generation: 0,
            typing_value: None,
            offered: None,
            throttle_until: None,
            throttle_generation: 0,
            preview_generation: 0,
            preview_running: false,
            listen_running: false,
            browser_requests_running: false,
            listen_next: None,
            searches: Vec::new(),
            search_next: None,
            search_running: false,
            search_generation: 0,
            search_failed: false,
        }
    }

    pub fn take_effects(&mut self) -> Vec<Effect> {
        std::mem::take(&mut self.effects)
    }

    pub fn clipboard(&self) -> Option<&Zeroizing<String>> {
        self.clipboard_value.as_ref()
    }

    pub fn client(&self) -> &Arc<Client> {
        &self.client
    }

    pub fn unlocked(&self) -> bool {
        !self.locking && self.client.unlocked()
    }

    pub fn show(&mut self) {
        if self.window.visible {
            self.close("asked to show it again");
            return;
        }
        self.reveal();
    }

    pub fn show_unlock(&mut self) {
        self.reveal();
    }

    pub fn quick(&mut self) {
        let just_left = self.quick_left.take().is_some_and(|at| self.clock.uptime().saturating_sub(at) < QUICK_FOCUS_SETTLE);
        if just_left || (self.window.visible && self.window.active) {
            self.close("its shortcut again");
        } else {
            self.reveal();
        }
    }

    pub fn quick_deactivated(&mut self) {
        self.quick_left = self.window.visible.then(|| self.clock.uptime());
    }

    pub fn needs_setup(&self) -> bool {
        self.status.as_ref().is_some_and(|status| !status.vault)
    }

    fn reveal(&mut self) {
        if self.needs_setup() {
            self.open_main("welcome".to_owned());
            return;
        }
        self.check_inactivity();
        self.last_activity = self.clock.uptime();
        self.cancel_pending_value();
        if self.follows_windows && self.active_kind == "own" && !self.window.visible && !self.target.is_empty() {
            self.target.clear();
            self.last_search.clear();
            self.ui(Update::TargetContext { caption: String::new(), class: String::new(), desktop: String::new() });
        }
        if self.last_search_time.is_none_or(|time| self.clock.uptime().saturating_sub(time) > SEARCH_MEMORY) {
            self.last_search.clear();
        }
        self.ui(Update::Open(self.last_search.clone()));
        if self.typing_active {
            self.ui(Update::Loading(true));
            self.ui(Update::StatusText(TYPING_STATUS.into()));
            return;
        }
        if self.locking || !self.client.unlocked() {
            self.unlock_required();
        } else if !self.reading_value {
            self.load_entries(self.entries_shown);
        }
        self.load_codes_within(CODES_SOON);
    }

    fn hide(&mut self, reason: &str) {
        if self.window.visible {
            self.log(&format!("The quick window closes: {reason}"));
        }
        self.ui(Update::Hide);
    }

    pub fn close(&mut self, reason: &str) {
        self.cancel_pending_value();
        let active = self.window.active;
        self.hide(reason);
        if active {
            self.return_focus();
        }
    }

    fn return_focus(&mut self) {
        if self.follows_windows && !self.target.is_empty() {
            self.effects.push(Effect::ReturnFocus(self.target.clone()));
        }
    }

    pub fn lock(&mut self) {
        self.lock_session(true);
    }

    pub fn screen_locked(&mut self) {
        if self.settings.lock_on_screen_lock {
            self.lock_session(false);
        }
    }

    pub fn target_changed(&mut self, window: String, caption: String, class: String, desktop: String, kind: String) {
        window.clone_into(&mut self.current_target.lock().unwrap_or_else(PoisonError::into_inner));
        self.active_kind = kind;
        if self.active_kind != "window" {
            return;
        }
        if self.target != window {
            self.last_search.clear();
            self.target = window;
        }
        caption.clone_into(&mut self.target_caption);
        self.ui(Update::TargetContext { caption, class, desktop });
    }

    pub fn wifi_network(title: &str, username: &str) -> String {
        let unnamed = |name: &str| name == "network" || name.strip_prefix("network ").is_some_and(|number| !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit()));
        let network = if username.is_empty() { title.strip_prefix("Wi-Fi ").filter(|name| !unnamed(name)).unwrap_or_default() } else { username };
        network.to_owned()
    }

    pub fn wifi_code(network: &str, password: &str) -> String {
        if network.is_empty() { String::new() } else { qr::rows(&format::wifi_payload(network, password)) }
    }

    pub fn card_face(&self, number: &str, url: &str, tile: &str) -> String {
        let network = CardNetwork::of(number);
        let tile = u32::from_str_radix(tile.trim_start_matches('#'), 16).unwrap_or_default();
        let [start, end] = format::card_colors(network, self.icons.pixels(&icons::site(url)).as_deref(), tile);
        serde_json::json!({ "label": network.map(CardNetwork::label).unwrap_or_default(), "start": format!("#{start:06x}"), "end": format!("#{end:06x}") }).to_string()
    }

    pub fn search_entries(&mut self, candidates: String, query: String) -> String {
        let key = format!("{query}\n{candidates}");
        if let Some(answer) = self.searches.iter().find(|answer| answer.key == key) {
            let ranked = Value::from(answer.ranked.clone()).to_string();
            if answer.generation != self.search_generation {
                self.ask_search(key, candidates, query);
            }
            return ranked;
        }
        let ranked = match self.searches.iter().rev().find(|answer| answer.query == query) {
            Some(answer) => {
                let paths: Vec<String> = serde_json::from_str::<Vec<SearchCandidate>>(&candidates).unwrap_or_default().into_iter().map(|candidate| candidate.path).collect();
                let mut order: Vec<usize> = answer.paths.iter().filter_map(|path| paths.iter().position(|known| known == path)).collect();
                let local: Vec<usize> = serde_json::from_str(&search_entries(&candidates, &query)).unwrap_or_default();
                order.extend(local.into_iter().filter(|index| !order.contains(index)).collect::<Vec<_>>());
                Value::from(order).to_string()
            }
            None => search_entries(&candidates, &query),
        };
        self.ask_search(key, candidates, query);
        ranked
    }

    fn ask_search(&mut self, key: String, candidates: String, query: String) {
        if !query.trim().is_empty() && self.client.unlocked() {
            self.search_next = Some((key, candidates, query));
            self.run_search();
        }
    }

    fn run_search(&mut self) {
        if self.search_running {
            return;
        }
        let Some((key, candidates, query)) = self.search_next.take() else {
            return;
        };
        let local: Vec<usize> = serde_json::from_str(&search_entries(&candidates, &query)).unwrap_or_default();
        let parsed: Vec<SearchCandidate> = serde_json::from_str(&candidates).unwrap_or_default();
        let paths: Vec<String> = parsed.iter().map(|candidate| candidate.path.clone()).collect();
        let candidates: Vec<tessera_api::SearchCandidate> = parsed
            .into_iter()
            .map(|candidate| tessera_api::SearchCandidate {
                id: candidate.path.parse().ok(),
                tags: candidate.tags.split(',').filter_map(|tag| serde_json::from_value(Value::String(tag.to_owned())).ok()).collect(),
                title: candidate.title,
                username: candidate.username,
                urls: candidate.urls,
                group: candidate.group,
                touched: candidate.touched,
                boost: candidate.boost,
            })
            .collect();
        self.search_running = true;
        let (client, session, generation, asked) = (self.client.clone(), self.session_generation, self.search_generation, query.clone());
        self.work(
            move || client.search(&asked, candidates),
            move |controller, ranked| {
                controller.search_running = false;
                if session == controller.session_generation {
                    controller.search_answered(SearchAnswer { key, query, paths, ranked: local, generation }, ranked);
                }
                controller.run_search();
            },
        );
    }

    pub fn search_busy(&self) -> bool {
        self.search_running || self.search_next.is_some()
    }

    fn search_answered(&mut self, mut answer: SearchAnswer, ranked: Outcome<Vec<usize>>) {
        match ranked {
            Ok(ranked) => {
                self.search_failed = false;
                answer.ranked = ranked;
            }
            Err(failure) if failure.locked() => {
                self.unlock_required();
                return;
            }
            Err(failure) => {
                self.log(&format!("Cannot search the notes: {failure}"));
                if !self.search_failed {
                    self.search_failed = true;
                    self.ui(Update::Error("Notes could not be searched. Titles, usernames and websites are still searched.".to_owned()));
                }
            }
        }
        answer.paths = answer.ranked.iter().filter_map(|index| answer.paths.get(*index).cloned()).collect();
        self.searches.retain(|known| known.key != answer.key);
        if self.searches.len() >= SEARCHES_KEPT {
            self.searches.remove(0);
        }
        self.searches.push(answer);
        self.ui(Update::SearchReady);
    }

    fn forget_searches(&mut self) {
        self.search_generation += 1;
        self.search_failed = false;
        self.searches.clear();
        self.search_next = None;
    }

    pub fn remember_search(&mut self, text: String) {
        self.last_search = text;
        self.last_search_time = Some(self.clock.uptime());
    }

    pub fn unlock(&mut self, password: Zeroizing<String>) {
        if self.locking || self.loading_entries || password.is_empty() {
            return;
        }
        let token = self.session_generation;
        self.loading_entries = true;
        self.ui(Update::Loading(true));
        self.ui(Update::StatusError(false));
        self.ui(Update::StatusText("Unlocking the vault…".into()));
        let client = self.client.clone();
        self.work(
            move || {
                client.unlock(&password)?;
                client.status()
            },
            move |controller, unlocked| {
                if token != controller.session_generation {
                    let client = controller.client.clone();
                    thread::spawn(move || client.lock_session());
                    return;
                }
                match unlocked {
                    Ok(status) => {
                        controller.clear_throttle();
                        controller.last_activity = controller.clock.uptime();
                        controller.ui(Update::StatusText("Vault unlocked. Loading entries…".into()));
                        controller.status_generation += 1;
                        if status.hidden {
                            controller.ui(Update::ForgetDrafts);
                        }
                        controller.status_loaded(status);
                        controller.request_entries(token);
                    }
                    Err(Failure::Throttled { seconds, .. }) => {
                        controller.client.lock_session();
                        controller.fail_reset();
                        controller.throttle(seconds);
                    }
                    Err(failure) => {
                        controller.client.lock_session();
                        controller.failed(failure.message());
                    }
                }
            },
        );
    }

    pub fn load_entries(&mut self, quiet: bool) {
        if self.locking {
            return;
        }
        if self.loading_entries || self.refreshing {
            self.refresh_again = true;
            return;
        }
        if quiet {
            self.refreshing = true;
        } else {
            self.loading_entries = true;
            self.ui(Update::Loading(true));
            if self.reload_error.is_empty() {
                self.ui(Update::StatusError(false));
                self.ui(Update::StatusText("Loading entries…".into()));
            }
        }
        self.request_entries(self.session_generation);
    }

    pub fn select_value(&mut self, path: String, field: String, action: String, totp_period: i32) {
        self.withdraw_copy_offer();
        if self.value_busy(&action) {
            return;
        }
        self.value_generation += 1;
        self.pending_value = true;
        self.reading_value = true;
        let token = self.value_generation;
        self.ui(Update::Loading(true));
        self.ui(Update::StatusError(false));
        self.ui(Update::StatusText("Reading the selected value…".into()));
        let period = f64::from(totp_period.clamp(1, 300));
        let client = self.client.clone();
        let (asked, read, typed) = (path.clone(), field.clone(), field == "totp" && action == "type");
        self.work(
            move || {
                if typed {
                    let left = period - epoch() % period;
                    if left < TOTP_MARGIN {
                        thread::sleep(Duration::from_secs_f64(left + 0.25));
                    }
                }
                let started = epoch();
                let value = client.value(&asked, &read)?;
                Ok((value, if read == "totp" { next_period(started, period) } else { 0.0 }))
            },
            move |controller, read: Outcome<(Zeroizing<String>, f64)>| match read {
                Ok((value, valid_until)) => controller.value_fetched(token, &path, &field, value, &action, valid_until),
                Err(failure) => controller.value_failed(token, failure),
            },
        );
    }

    pub fn select_sms(&mut self, code: Zeroizing<String>, action: String) {
        self.withdraw_copy_offer();
        if self.value_busy(&action) {
            return;
        }
        self.value_generation += 1;
        self.pending_value = true;
        self.value_fetched(self.value_generation, "", "sms", code, &action, 0.0);
    }

    pub fn use_generated(&mut self, id: String, password: Zeroizing<String>, place: String, action: String) {
        self.withdraw_copy_offer();
        if self.value_busy(&action) {
            return;
        }
        self.value_generation += 1;
        self.pending_value = true;
        self.reading_value = true;
        let token = self.value_generation;
        self.ui(Update::Loading(true));
        if !id.is_empty() {
            self.value_fetched(token, "", "password", password, &action, 0.0);
            return;
        }
        let client = self.client.clone();
        self.work(
            move || client.keep_generated(&password, &place).map(|_| password),
            move |controller, kept| match kept {
                Ok(password) => controller.value_fetched(token, "", "password", password, &action, 0.0),
                Err(failure) => controller.value_failed(token, failure),
            },
        );
    }

    pub fn copy_with_message(&mut self, value: Zeroizing<String>, message: String, valid_until: f64, sensitive: bool) {
        if value.is_empty() {
            self.ui(Update::Status("There is no value to copy.".into()));
            return;
        }
        if valid_until > 0.0 && self.clock.wall() >= valid_until {
            self.ui(Update::Status("The TOTP expired. Request a new code; nothing was copied.".into()));
            return;
        }
        self.copy_value(value, sensitive);
        if !message.is_empty() {
            self.ui(Update::Status(message));
        }
    }

    pub fn copy_link(&mut self, link: Zeroizing<String>, message: String, valid_until: f64) {
        if link.is_empty() {
            return;
        }
        let left = (valid_until - self.clock.wall()).clamp(1.0, LINK_LIFETIME.as_secs_f64());
        self.copy_for(link, Duration::from_secs_f64(left));
        self.ui(Update::Status(message));
    }

    pub fn clear_clipboard(&mut self) {
        self.clipboard_generation += 1;
        if let Some(value) = self.clipboard_value.take() {
            self.effects.push(Effect::ClearClipboard(value));
        }
    }

    pub fn open_url(&mut self, url: String) {
        if !url.is_empty() {
            self.effects.push(Effect::OpenUrl(url));
        }
    }

    pub fn url_opened(&mut self, opened: bool) {
        if opened {
            self.hide("a website opens");
        } else {
            self.ui(Update::Error("The website could not be opened. Check that a browser is installed.".into()));
        }
    }

    pub fn open_import(&mut self, path: String) {
        if path.is_empty() {
            return;
        }
        self.last_activity = self.clock.uptime();
        self.cancel_pending_value();
        if self.window.visible {
            self.close("a file is imported in the main window");
        }
        self.ui(Update::OpenImport(path));
    }

    pub fn import_totp(&mut self, value: &str) {
        let normalized = match self.normalize_capture(value) {
            Ok(normalized) => normalized,
            Err(message) => {
                self.ui(Update::Error(crate::native::trn("Cannot import TOTP from QR: %1", &[&message])));
                return;
            }
        };
        self.last_activity = self.clock.uptime();
        self.cancel_pending_value();
        if self.locking || !self.client.unlocked() {
            self.keep_capture(PendingCapture::loose(Zeroizing::new(normalized)));
            self.unlock_required();
        } else {
            self.offer_totp(Zeroizing::new(normalized));
        }
    }

    fn normalize_capture(&self, value: &str) -> Result<String, String> {
        let settings = totp::settings(value);
        let parsed = Totp::parse(value).map_err(|error| error.to_string())?;
        let fallback = parsed.issuer.clone().or_else(|| parsed.account.clone()).unwrap_or_else(|| "TOTP".into());
        totp::normalize(value, &fallback, settings.period.into(), settings.digits.into(), &settings.algorithm).map_err(|failure| failure.message().to_owned())
    }

    pub fn note_editor(&mut self, editor: String, open: bool, path: String) {
        let target = open.then_some(path.clone());
        let slot = match editor.as_str() {
            "main" => &mut self.editor_main,
            "quick" => &mut self.editor_quick,
            _ => return,
        };
        if *slot == target {
            return;
        }
        *slot = target.clone();
        let moved = self.captures.iter().position(|pending| {
            pending.editor == editor && !(open && pending.path == path)
        });
        if let Some(at) = moved {
            let pending = self.captures.remove(at);
            self.keep_capture(PendingCapture::loose(pending.uri));
            self.offer_kept();
        }
    }

    fn keep_capture(&mut self, capture: PendingCapture) {
        self.captures.retain(|known| if capture.editor.is_empty() { known.uri != capture.uri } else { known.editor != capture.editor });
        self.captures.push(capture);
    }

    fn keep_unsaved(&mut self, token: u64, uri: Zeroizing<String>) {
        if token >= self.forgotten_before {
            self.keep_capture(PendingCapture::loose(uri));
        }
    }

    fn capture_open(&self, capture: &PendingCapture) -> bool {
        match capture.editor.as_str() {
            "main" => self.editor_main.as_deref() == Some(capture.path.as_str()),
            "quick" => self.editor_quick.as_deref() == Some(capture.path.as_str()),
            _ => false,
        }
    }

    fn offer_kept(&mut self) {
        if self.locking || !self.client.unlocked() || self.offering_totp || self.pending_totp.is_some() {
            return;
        }
        if let Some(at) = self.captures.iter().position(|capture| !self.capture_open(capture)) {
            let capture = self.captures.remove(at);
            self.offer_totp(capture.uri);
        }
    }

    pub fn reoffer_totp(&mut self, uri: String) {
        if uri.is_empty() {
            return;
        }
        self.keep_capture(PendingCapture::loose(Zeroizing::new(uri)));
        self.offer_kept();
    }

    pub fn discard_editor_totp(&mut self, editor: String, path: String) {
        self.captures.retain(|pending| pending.editor != editor || pending.path != path);
    }

    fn offer_totp(&mut self, uri: Zeroizing<String>) {
        if self.offering_totp || self.pending_totp.is_some() {
            self.keep_capture(PendingCapture::loose(uri));
            return;
        }
        if self.locking || !self.client.unlocked() {
            self.keep_capture(PendingCapture::loose(uri));
            self.unlock_required();
            return;
        }
        self.offering_totp = true;
        let token = self.session_generation;
        let client = self.client.clone();
        let asked = uri.clone();
        self.work(
            move || client.totp_destination(&asked),
            move |controller, result| {
                if token != controller.session_generation {
                    controller.offering_totp = false;
                    controller.keep_unsaved(token, uri);
                    return;
                }
                controller.offering_totp = false;
                match result {
                    Ok((destination, old_account)) => {
                        let totp = Totp::parse(&uri).ok();
                        let payload = offer_payload(&uri, &destination, old_account.as_deref(), totp.as_ref());
                        controller.pending_totp = Some(PendingTotp { uri, destination, old_account });
                        controller.main.visible = true;
                        controller.main.section = "passwords".into();
                        controller.ui(Update::MainShow("passwords".into()));
                        controller.ui(Update::SettingsChanged);
                        controller.ui(Update::TotpOffer(payload));
                        controller.refresh_status();
                        if controller.client.unlocked() && !controller.loading_entries && !controller.reading_value {
                            controller.load_entries(controller.entries_shown);
                        }
                    }
                    Err(failure) if failure.locked() => {
                        controller.keep_capture(PendingCapture::loose(uri));
                        controller.unlock_required();
                    }
                    Err(failure) => {
                        controller.keep_capture(PendingCapture::loose(uri));
                        controller.ui(Update::Error(failure.message().to_owned()));
                    }
                }
            },
        );
    }

    pub fn accept_totp_offer(&mut self) {
        if self.locking || self.reading_value || self.loading_entries || self.typing_active {
            return;
        }
        let Some(pending) = self.pending_totp.take() else {
            return;
        };
        if !self.client.unlocked() {
            self.pending_totp = Some(pending);
            self.unlock_required();
            return;
        }
        let token = self.session_generation;
        self.reading_value = true;
        self.ui(Update::Loading(true));
        self.ui(Update::StatusError(false));
        self.ui(Update::StatusText("Saving the code…".into()));
        let client = self.client.clone();
        let keep = PendingTotp { uri: pending.uri.clone(), destination: pending.destination.clone(), old_account: pending.old_account.clone() };
        let (uri, destination) = (pending.uri.clone(), pending.destination.clone());
        self.work(
            move || -> Outcome<(String, String)> {
                match destination {
                    Destination::Existing { id, title, .. } => {
                        client.set_totp(&id.to_string(), &uri)?;
                        client.mark_used(&id.to_string())?;
                        Ok((id.to_string(), title))
                    }
                    Destination::New { title, username } => {
                        let settings = crate::totp::settings(uri.as_str());
                        let request = serde_json::json!({
                            "originalPath": "",
                            "kind": "login",
                            "group": "",
                            "title": title,
                            "values": {
                                "username": username.unwrap_or_default(),
                                "password": "",
                                "urls": "",
                                "totp": uri.as_str(),
                                "notes": ""
                            },
                            "period": settings.period,
                            "digits": settings.digits,
                            "algorithm": settings.algorithm
                        });
                        let path = client.save_entry(&request)?;
                        client.mark_used(&path)?;
                        Ok((path, title))
                    }
                }
            },
            move |controller, saved| {
                if token != controller.session_generation {
                    if saved.is_err() {
                        controller.keep_unsaved(token, keep.uri);
                    }
                    return;
                }
                controller.reading_value = false;
                controller.ui(Update::Loading(false));
                match saved {
                    Ok((path, title)) if controller.client.unlocked() => {
                        let message = crate::native::trn("Code saved to %1", &[&title]);
                        controller.ui(Update::MutationFinished(message));
                        controller.ui(Update::EntrySavedOpen { editor: "main".into(), path });
                        controller.ui(Update::MainShow("passwords".into()));
                        controller.load_entries(true);
                        controller.offer_kept();
                    }
                    Ok(_) => {}
                    Err(failure) if failure.locked() => {
                        controller.pending_totp = Some(keep);
                        controller.unlock_required();
                    }
                    Err(Failure::Duplicate { path, message }) => {
                        controller.pending_totp = Some(keep);
                        controller.ui(Update::Duplicate { editor: "main".into(), path, message: crate::native::tr(&message) });
                        controller.load_entries(false);
                    }
                    Err(failure) => {
                        controller.pending_totp = Some(keep);
                        controller.mutation_failed(token, &failure);
                    }
                }
            },
        );
    }

    pub fn reject_totp_offer(&mut self) {
        if self.pending_totp.take().is_some() {
            self.ui(Update::MutationFinished(crate::native::tr("The scanned code was not saved.")));
            self.offer_kept();
        }
    }

    pub fn load_details(&mut self, path: String, has_totp: bool, silent: bool, totp_period: i32) {
        if !silent {
            self.pending_screens.retain(|queued| !matches!(queued, PendingScreen::History(queued_path) if queued_path != &path));
            self.details_retry = false;
        }
        if self.locking || (silent && (self.loading_entries || path != self.details_path)) {
            return;
        }
        if self.reading_value || self.loading_entries {
            if silent && path == self.details_path {
                self.details_refresh_pending = true;
            } else if !silent {
                self.pending_details = Some((path, has_totp, totp_period));
            }
            return;
        }
        if !silent {
            self.details_path = path.clone();
        }
        self.details_has_totp = has_totp;
        self.details_period = totp_period.clamp(1, 300);
        self.details_refresh_pending = false;
        self.details_generation += 1;
        self.reading_value = true;
        let (token, period) = (self.details_generation, f64::from(self.details_period));
        if !silent {
            self.ui(Update::Loading(true));
        }
        let (client, asked) = (self.client.clone(), path.clone());
        self.work(
            move || -> Outcome<Details> {
                let (fields, attachments) = if silent { (Vec::new(), Vec::new()) } else { client.details(&asked)? };
                let started = epoch();
                let totp = match has_totp.then(|| client.value(&asked, "totp")) {
                    Some(Err(failure)) if failure.raw() == GONE => Zeroizing::new(String::new()),
                    Some(code) => code?,
                    None => Zeroizing::new(String::new()),
                };
                let valid_until = if totp.is_empty() { 0.0 } else { next_period(started, period) };
                Ok((fields, attachments, totp, valid_until))
            },
            move |controller, loaded| controller.details_answered(token, path, silent, loaded),
        );
    }

    pub fn edit_entry(&mut self, path: String) {
        if self.locking {
            return;
        }
        if self.reading_value || self.loading_entries {
            self.pending_edit = Some(path);
            return;
        }
        self.pending_edit = None;
        let token = self.session_generation;
        self.reading_value = true;
        self.ui(Update::Loading(true));
        let (client, asked) = (self.client.clone(), path.clone());
        self.work(
            move || client.editable(&asked),
            move |controller, editable| {
                if token != controller.session_generation {
                    return;
                }
                match editable {
                    Ok(editable) if controller.client.unlocked() => {
                        controller.reading_value = false;
                        controller.ui(Update::EditorValues { path, editable });
                    }
                    Ok(_) => {
                        controller.reading_value = false;
                    }
                    Err(failure) if failure.locked() => {
                        controller.reading_value = false;
                        controller.unlock_required();
                    }
                    Err(failure) => {
                        controller.reading_value = false;
                        let data = serde_json::json!({ "path": path, "error": crate::native::tr(failure.message()) }).to_string();
                        controller.ui(Update::Screen { screen: "editorError", data });
                        controller.failed(failure.message());
                    }
                }
            },
        );
    }

    fn begin_editor_capture(&mut self, editor: String, path: String, site: String, old_totp: String) -> Option<u64> {
        let open = match editor.as_str() {
            "main" => self.editor_main.as_deref() == Some(path.as_str()),
            "quick" => self.editor_quick.as_deref() == Some(path.as_str()),
            _ => false,
        };
        if self.editor_qr_active || self.locking || self.reading_value || self.loading_entries || !open {
            return None;
        }
        self.editor_qr_generation += 1;
        self.editor_qr_active = true;
        self.reading_value = true;
        self.last_activity = self.clock.uptime();
        self.qr_editor = editor;
        self.qr_path = path;
        self.qr_site = site;
        self.qr_old = Zeroizing::new(old_totp);
        Some(self.editor_qr_generation)
    }

    #[cfg(test)]
    pub(crate) fn start_editor_capture_for_test(&mut self, editor: String, path: String, site: String, old_totp: String) {
        self.begin_editor_capture(editor, path, site, old_totp);
    }

    #[cfg(test)]
    pub(crate) fn complete_editor_capture_for_test(&mut self, raw: String) {
        if !self.editor_qr_active {
            return;
        }
        let token = self.editor_qr_generation;
        self.editor_totp_captured(token, Ok(raw));
    }

    pub fn scanned_editor_totp(&mut self, editor: String, path: String, site: String, old_totp: String, text: String) {
        if let Some(token) = self.begin_editor_capture(editor, path, site, old_totp) {
            self.editor_totp_captured(token, qr::totp(&text));
        }
    }

    pub fn capture_editor_totp(&mut self, editor: String, path: String, site: String, old_totp: String) {
        let Some(token) = self.begin_editor_capture(editor, path, site, old_totp) else {
            return;
        };
        self.ui(Update::Loading(true));
        self.hide("a QR code is read from the screen");
        if self.qr_editor == "main" {
            self.ui(Update::MainHide);
        }
        self.work(
            || {
                thread::sleep(CAPTURE_DELAY);
                qr::scan(false).and_then(|uri| uri.ok_or_else(|| "Could not capture the QR code.".to_owned()))
            },
            move |controller, captured| controller.editor_totp_captured(token, captured),
        );
    }

    pub fn import_totp_into_entry(&mut self, path: String, uri: String) {
        self.mutate(move |client| client.import_totp(&path, &uri).map(drop), "TOTP imported from QR");
    }

    fn import_failed(&mut self, failure: crate::client::Failure, request: i32) {
        if failure.locked() {
            self.unlock_required();
        } else {
            if let Failure::Throttled { seconds, .. } = &failure {
                self.throttle(*seconds);
            }
            self.ui(Update::ImportFailed { message: failure.message().to_owned(), kind: failure.import_kind().to_owned(), request });
        }
    }

    pub fn preview_import(&mut self, path: String, password: Zeroizing<String>, key_file: String, request: i32) {
        if self.locking || self.loading_entries || self.typing_active || (self.reading_value && !self.preview_running) {
            self.ui(Update::ImportFailed { message: busy(), kind: "busy".into(), request });
            return;
        }
        let token = self.session_generation;
        self.preview_generation += 1;
        let generation = self.preview_generation;
        self.preview_running = true;
        self.reading_value = true;
        self.ui(Update::Loading(true));
        self.ui(Update::StatusError(false));
        self.ui(Update::StatusText("Reading the file…".into()));
        let client = self.client.clone();
        self.work(
            move || client.preview_import(&path, &password, &key_file),
            move |controller, preview| {
                if token != controller.session_generation || generation != controller.preview_generation {
                    return;
                }
                controller.preview_running = false;
                controller.reading_value = false;
                controller.ui(Update::Loading(false));
                match preview {
                    Ok(preview) => {
                        controller.ui(Update::StatusText(String::new()));
                        controller.ui(Update::ImportPreview(preview, request));
                    }
                    Err(failure) => controller.import_failed(failure, request),
                }
            },
        );
    }

    pub fn preview_import_row(&mut self, path: String, password: Zeroizing<String>, key_file: String, key: String) {
        if self.locking || self.reading_value || self.loading_entries {
            self.wait_turn(move |controller| controller.preview_import_row(path, password, key_file, key));
            return;
        }
        let token = self.session_generation;
        self.reading_value = true;
        let client = self.client.clone();
        let asked = key.clone();
        self.work(
            move || client.preview_import_row(&path, &password, &key_file, &asked),
            move |controller, details| {
                if token != controller.session_generation {
                    return;
                }
                controller.reading_value = false;
                match details {
                    Ok(details) => {
                        let json = serde_json::json!({ "key": key, "details": details }).to_string();
                        controller.ui(Update::ImportRow(json));
                    }
                    Err(failure) => controller.import_failed(failure, -1),
                }
            },
        );
    }

    pub fn verify_password(&mut self, password: Zeroizing<String>) {
        if self.locking || self.reading_value || self.loading_entries {
            self.wait_turn(move |controller| controller.verify_password(password));
            return;
        }
        let token = self.session_generation;
        self.reading_value = true;
        let client = self.client.clone();
        self.work(
            move || client.verify_password(&password),
            move |controller, checked| {
                if token != controller.session_generation {
                    return;
                }
                controller.reading_value = false;
                match checked {
                    Ok(()) => controller.ui(Update::PasswordChecked { ok: true, message: String::new() }),
                    Err(failure) if failure.locked() => {
                        controller.unlock_required();
                    }
                    Err(failure) => {
                        if let Failure::Throttled { seconds, .. } = &failure {
                            controller.throttle(*seconds);
                        }
                        controller.ui(Update::PasswordChecked { ok: false, message: failure.message().to_owned() });
                    }
                }
            },
        );
    }

    pub fn import_file(&mut self, path: String, password: Zeroizing<String>, key_file: String, placement: String, group: String, request: i32) {
        if self.locking || self.reading_value || self.loading_entries {
            self.change_waits(move |controller| controller.import_file(path, password, key_file, placement, group, request));
            return;
        }
        let placement = match placement.as_str() {
            "folders" => Placement::KeepFolders,
            "group" => Placement::Group { name: group },
            _ => Placement::General,
        };
        let token = self.session_generation;
        self.changing = true;
        self.reading_value = true;
        self.ui(Update::Loading(true));
        self.ui(Update::StatusError(false));
        self.ui(Update::StatusText("Importing the entries…".into()));
        let client = self.client.clone();
        self.work(
            move || client.import_file(&path, &password, &key_file, placement),
            move |controller, report| {
                if token != controller.session_generation {
                    return;
                }
                controller.changing = false;
                controller.reading_value = false;
                controller.ui(Update::Loading(false));
                match report {
                    Ok(report) => {
                        controller.ui(Update::StatusText(String::new()));
                        controller.ui(Update::ImportDone(report, request));
                        controller.load_entries(true);
                    }
                    Err(failure) => controller.import_failed(failure, request),
                }
            },
        );
    }

    fn activity_failed(&mut self, failure: crate::client::Failure, id: String) {
        if failure.locked() {
            self.unlock_required();
        } else {
            if let Failure::Throttled { seconds, .. } = &failure {
                self.throttle(*seconds);
            }
            self.ui(Update::ActivityFailed { id, message: failure.message().to_owned() });
        }
    }

    fn activity_busy(&mut self, id: String) -> bool {
        if self.locking || self.reading_value || self.loading_entries {
            self.ui(Update::ActivityFailed { id, message: busy() });
            return true;
        }
        false
    }

    fn journal(client: &Client) -> Outcome<(Vec<ActivityView>, String)> {
        let items = client.activity()?;
        let device = client.devices().ok().and_then(|devices| devices.into_iter().find(|device| device.this)).map(|device| device.name).unwrap_or_default();
        Ok((items, device))
    }

    pub fn load_activity(&mut self) {
        if self.locking || self.reading_value || self.loading_entries {
            self.queue_screen(PendingScreen::Activity);
            return;
        }
        let token = self.session_generation;
        self.reading_value = true;
        self.ui(Update::Loading(true));
        self.ui(Update::StatusError(false));
        self.ui(Update::StatusText("Loading the journal…".into()));
        let client = self.client.clone();
        self.work(
            move || Self::journal(&client),
            move |controller, activity| {
                if token != controller.session_generation {
                    return;
                }
                controller.reading_value = false;
                controller.ui(Update::Loading(false));
                match activity {
                    Ok((items, device)) => {
                        controller.ui(Update::StatusText(String::new()));
                        controller.ui(Update::Activity { items, device });
                    }
                    Err(failure) => {
                        controller.ui(Update::StatusText(String::new()));
                        controller.activity_failed(failure, String::new());
                    }
                }
            },
        );
    }

    pub fn undo_preview(&mut self, id: String) {
        if self.activity_busy(id.clone()) {
            return;
        }
        let token = self.session_generation;
        self.reading_value = true;
        self.ui(Update::Loading(true));
        self.ui(Update::StatusError(false));
        self.ui(Update::StatusText("Checking what will move to the trash…".into()));
        let client = self.client.clone();
        let asked = id.clone();
        self.work(
            move || client.undo_preview(&asked),
            move |controller, preview| {
                if token != controller.session_generation {
                    return;
                }
                controller.reading_value = false;
                controller.ui(Update::Loading(false));
                controller.ui(Update::StatusText(String::new()));
                match preview {
                    Ok(preview) => controller.ui(Update::UndoPreview { id, preview }),
                    Err(failure) => controller.activity_failed(failure, id),
                }
            },
        );
    }

    pub fn undo_import(&mut self, id: String) {
        if self.activity_busy(id.clone()) {
            return;
        }
        let token = self.session_generation;
        self.reading_value = true;
        self.ui(Update::Loading(true));
        self.ui(Update::StatusError(false));
        self.ui(Update::StatusText("Undoing the import…".into()));
        let client = self.client.clone();
        let asked = id.clone();
        self.work(
            move || {
                let undone = client.undo_import(&asked)?;
                Ok((undone, Self::journal(&client).ok()))
            },
            move |controller, done: Outcome<(tessera_api::Undone, Option<(Vec<ActivityView>, String)>)>| {
                if token != controller.session_generation {
                    return;
                }
                controller.reading_value = false;
                controller.ui(Update::Loading(false));
                controller.ui(Update::StatusText(String::new()));
                match done {
                    Ok((undone, journal)) => {
                        controller.ui(Update::ImportUndone(id));
                        if let Some((items, device)) = journal {
                            controller.ui(Update::Activity { items, device });
                        }
                        if undone.trashed > 0 {
                            let moved = if undone.trashed == 1 { crate::native::tr("1 entry") } else { crate::native::trn("%1 entries", &[&undone.trashed.to_string()]) };
                            controller.ui(Update::Status(crate::native::trn("Moved %1 to the trash; they can be restored for 30 days", &[&moved])));
                        } else {
                            controller.ui(Update::Status("Undone".into()));
                        }
                        controller.load_entries(true);
                    }
                    Err(failure) => controller.activity_failed(failure, id),
                }
            },
        );
    }

    pub fn export_file(&mut self, password: Zeroizing<String>, path: String, request: i32) {
        if self.locking || self.reading_value || self.loading_entries || self.typing_active {
            self.ui(Update::ExportFailed { message: busy(), kind: "busy".into(), request });
            return;
        }
        let token = self.session_generation;
        self.reading_value = true;
        self.ui(Update::Loading(true));
        self.ui(Update::StatusError(false));
        self.ui(Update::StatusText("Exporting…".into()));
        let client = self.client.clone();
        let target = path.clone();
        self.work(
            move || client.export_file(&password, &path, true),
            move |controller, done| {
                if token != controller.session_generation {
                    return;
                }
                controller.reading_value = false;
                controller.ui(Update::Loading(false));
                match done {
                    Ok(_) => {
                        controller.ui(Update::StatusText(String::new()));
                        controller.ui(Update::ExportDone { message: crate::native::trn("Exported to %1", &[&target]), request });
                    }
                    Err(failure) if failure.locked() => controller.unlock_required(),
                    Err(failure) => {
                        if let Failure::Throttled { seconds, .. } = &failure {
                            controller.throttle(*seconds);
                        }
                        controller.ui(Update::ExportFailed {
                            message: failure.message().to_owned(),
                            kind: failure.import_kind().to_owned(),
                            request,
                        });
                    }
                }
            },
        );
    }

    pub fn choose_file(&mut self, kind: String, title: String, name: String, parent: u64, request: i32) {
        self.work(
            move || crate::platform::file_dialog::choose(&kind, &title, &name, parent),
            move |controller, result| match result {
                Ok(Some(path)) => controller.ui(Update::FileChosen { request, path, error: String::new() }),
                Ok(None) => controller.ui(Update::FileChosen { request, path: String::new(), error: String::new() }),
                Err(error) => {
                    eprintln!("The file chooser portal failed, the Qt dialog opens instead: {error}");
                    controller.ui(Update::FileChosen { request, path: String::new(), error });
                }
            },
        );
    }

    pub fn name_passkey(&mut self, path: String, credential: String, label: String) {
        let label = label.trim().to_owned();
        self.mutate_outcome(
            "Saving the entry",
            move |client| {
                client.name_passkey(&path, &credential, &label)?;
                Ok(((), if label.is_empty() { crate::native::tr("Passkey name removed") } else { crate::native::trn("Passkey named %1", &[&label]) }))
            },
            |_, ()| {},
        );
    }

    pub fn remove_passkey(&mut self, path: String, credential: String, site: String) {
        self.mutate_outcome(
            "Saving the entry",
            move |client| {
                client.remove_passkey(&path, &credential)?;
                Ok(((), crate::native::trn("Passkey for %1 removed", &[&site])))
            },
            |_, ()| {},
        );
    }

    pub fn export_passkey(&mut self, path: String, credential: String, password: Zeroizing<String>, file: String) {
        if self.locking || self.reading_value || self.loading_entries {
            self.wait_turn(move |controller| controller.export_passkey(path, credential, password, file));
            return;
        }
        let token = self.session_generation;
        self.reading_value = true;
        self.ui(Update::Loading(true));
        self.ui(Update::StatusError(false));
        self.ui(Update::StatusText("Exporting the passkey…".into()));
        let client = self.client.clone();
        self.work(
            move || client.export_passkey(&path, &credential, &password, &file),
            move |controller, done| {
                if token != controller.session_generation {
                    return;
                }
                controller.reading_value = false;
                controller.ui(Update::Loading(false));
                match done {
                    Ok(()) => controller.ui(Update::StatusText("Passkey saved to the file".into())),
                    Err(failure) if failure.locked() => controller.unlock_required(),
                    Err(failure) => {
                        if let Failure::Throttled { seconds, .. } = &failure {
                            controller.throttle(*seconds);
                        }
                        controller.ui(Update::Error(failure.message().to_owned()));
                    }
                }
            },
        );
    }

    pub fn delete_entry(&mut self, path: String) {
        self.delete_entries(vec![path]);
    }

    pub fn create_group(&mut self, name: String) {
        self.mutate(move |client| client.create_group(&name), "Group created");
    }

    pub fn rename_group(&mut self, old_name: String, new_name: String) {
        self.mutate(move |client| client.rename_group(&old_name, &new_name), "Group renamed");
    }

    pub fn delete_group(&mut self, name: String, target: Value) {
        let trash = target.get("kind").and_then(Value::as_str) == Some("trash");
        let destination = if trash {
            None
        } else {
            target.get("name").and_then(Value::as_str).filter(|name| !name.is_empty()).map(str::to_owned)
        };
        let asked = name.clone();
        self.mutate_outcome(
            "Deleting the group",
            move |client| {
                let (entries, _) = client.entries()?;
                let paths: Vec<String> = entries
                    .iter()
                    .filter(|entry| entry["group"].as_str() == Some(asked.as_str()))
                    .filter_map(|entry| entry["path"].as_str().map(str::to_owned))
                    .collect();
                let moved = client.delete_group(&asked, trash, destination.as_deref())?;
                let entries = entry_count(moved);
                let message = if trash {
                    crate::native::trn("Group “%1” deleted · %2 moved to the trash", &[&asked, &entries])
                } else {
                    let label = destination.as_deref().map(crate::native::tr).unwrap_or_else(|| crate::native::tr("General"));
                    crate::native::trn("Group “%1” deleted · %2 moved to %3", &[&asked, &entries, &label])
                };
                Ok((paths, message))
            },
            move |controller, paths| {
                controller.pending_undo = Some(Undo::Group { name, paths });
                controller.ui(Update::UndoAvailable(true));
            },
        );
    }

    pub fn save_entry(&mut self, request: Value) {
        self.save_entry_from(String::new(), request);
    }

    pub fn save_entry_from(&mut self, editor: String, request: Value) {
        if self.locking || self.reading_value || self.loading_entries {
            self.change_waits(move |controller| controller.save_entry_from(editor, request));
            return;
        }
        let editor = if editor.is_empty() { "main".to_owned() } else { editor };
        let edited = request.get("originalPath").and_then(Value::as_str).unwrap_or_default().to_owned();
        let created = edited.is_empty();
        let is_login = request.get("kind").and_then(Value::as_str).unwrap_or("login") == "login";
        let title = request.get("title").and_then(Value::as_str).unwrap_or_default().trim().to_owned();
        let captured_totp = request.get("capturedTotp").and_then(Value::as_bool).unwrap_or(false);
        let other_changes = request.get("otherChanges").and_then(Value::as_bool).unwrap_or(false);
        let values = request.get("values");
        let username_given = values
            .and_then(|values| values.get("username"))
            .map(|value| value.as_str().unwrap_or_default().trim().to_owned());
        let password_changed = values
            .and_then(|values| values.get("password"))
            .and_then(Value::as_str)
            .is_some_and(|password| !password.is_empty());
        let token = self.session_generation;
        self.changing = true;
        self.reading_value = true;
        self.ui(Update::Loading(true));
        self.ui(Update::StatusError(false));
        self.ui(Update::StatusText("Saving the entry…".into()));
        let client = self.client.clone();
        self.work(
            move || -> Outcome<SavedOutcome> {
                let path = client.save_entry(&request)?;
                let username = match username_given {
                    Some(username) => username,
                    None if created => String::new(),
                    None => client
                        .editable(&path)
                        .map(|editable| editable.values.get("username").cloned().unwrap_or_default())
                        .unwrap_or_default(),
                };
                Ok(SavedOutcome { path, title, username, created, password_changed, is_login, captured_totp, other_changes })
            },
            move |controller, saved| {
                if token != controller.session_generation {
                    return;
                }
                controller.changing = false;
                match saved {
                    Ok(outcome) if controller.client.unlocked() => {
                        controller.reading_value = false;
                        let kept = controller.captures.len();
                        controller.captures.retain(|pending| pending.editor != editor || !pending.path.is_empty() && pending.path != outcome.path);
                        let captured = controller.captures.len() < kept;
                        let message = saved_outcome_message(&outcome);
                        let path = outcome.path;
                        if captured {
                            controller.ui(Update::EntrySavedOpen { editor, path });
                        } else {
                            controller.ui(Update::EntrySaved { editor, path });
                        }
                        controller.ui(Update::MutationFinished(message));
                        controller.load_entries(true);
                    }
                    Ok(_) => {}
                    Err(failure) if failure.locked() => {
                        controller.reading_value = false;
                        controller.unlock_required();
                    }
                    Err(Failure::Duplicate { path, message }) => {
                        controller.reading_value = false;
                        controller.ui(Update::Duplicate { editor, path, message: crate::native::tr(&message) });
                        controller.load_entries(false);
                    }
                    Err(Failure::Conflict(_)) => {
                        controller.reading_value = false;
                        controller.ui(Update::Loading(false));
                        controller.ui(Update::Error("This entry was changed elsewhere while you edited it. Both changes are in the form now, check them and save again.".into()));
                        let data = serde_json::json!({ "editor": editor, "path": edited }).to_string();
                        controller.ui(Update::Screen { screen: "editorConflict", data });
                        controller.load_entries(true);
                    }
                    Err(failure) => controller.mutation_failed(token, &failure),
                }
            },
        );
    }

    pub fn load_generated(&mut self) {
        let client = self.client.clone();
        self.generated_work(move || client.generated(), |controller, items| controller.ui(Update::Generated(items)));
    }

    pub fn fresh_password(&mut self, style: Style) {
        let client = self.client.clone();
        self.generated_work(move || client.generate(style), |controller, password| controller.ui(Update::FreshPassword(password)));
    }

    pub fn forget_generated(&mut self, id: String) {
        let client = self.client.clone();
        self.generated_work(
            move || {
                client.forget_generated(&id)?;
                client.generated()
            },
            |controller, items| controller.ui(Update::Generated(items)),
        );
    }

    pub fn generate_password(&mut self, style: Style) {
        let client = self.client.clone();
        self.generated_work(move || client.generate(style), |controller, password| controller.ui(Update::PasswordGenerated(password)));
    }

    pub fn open_generated(&mut self) {
        self.last_activity = self.clock.uptime();
        self.cancel_pending_value();
        if self.last_search_time.is_none_or(|time| self.clock.uptime().saturating_sub(time) > SEARCH_MEMORY) {
            self.last_search.clear();
        }
        self.ui(Update::Open(self.last_search.clone()));
        if self.typing_active {
            self.ui(Update::Loading(true));
            self.ui(Update::StatusText(TYPING_STATUS.into()));
            return;
        }
        if self.locking || !self.client.unlocked() {
            self.unlock_required();
            return;
        }
        if !self.reading_value {
            self.load_generated();
        }
        self.ui(Update::OpenGenerated);
        self.load_codes_within(CODES_SOON);
    }

    pub fn load_codes(&mut self) {
        self.load_codes_within(&[]);
    }

    fn load_codes_within(&mut self, pauses: &'static [Duration]) {
        if !self.window.visible || self.fetching_codes || self.locking || !self.client.unlocked() {
            return;
        }
        self.fetching_codes = true;
        let (token, client) = (self.session_generation, self.client.clone());
        self.work(
            move || {
                let mut codes = client.codes();
                for pause in pauses {
                    if !matches!(&codes, Ok(known) if known.is_empty()) {
                        break;
                    }
                    thread::sleep(*pause);
                    codes = client.codes();
                }
                codes
            },
            move |controller, codes| {
                controller.fetching_codes = false;
                match codes {
                    Ok(codes) if controller.current_session(token) => controller.ui(Update::SmsCodes(codes)),
                    Ok(_) => {}
                    Err(failure) => controller.log(&format!("SMS codes are not available: {failure}")),
                }
            },
        );
    }

    pub fn touch(&mut self) {
        self.check_inactivity();
        self.last_activity = self.clock.uptime();
    }

    pub fn check_inactivity(&mut self) {
        if self.locking || (!self.client.unlocked() && !self.loading_entries) {
            return;
        }
        if self.settings.lock_after > 0 && self.clock.uptime().saturating_sub(self.last_activity) >= Duration::from_secs(u64::from(self.settings.lock_after) * 60) {
            self.lock_session(false);
        }
    }

    pub fn hand_over_if_idle(&mut self, newer: Option<String>) {
        if let Some(command) = newer
            && self.refused_install.as_ref() != Some(&command)
            && !self.busy()
        {
            self.handing_over = true;
            self.effects.push(Effect::HandOver(command));
        }
    }

    pub fn refuse_install(&mut self, tried: Option<String>) {
        self.refused_install = tried;
    }

    pub fn handing_over(&self) -> bool {
        self.handing_over
    }

    pub fn keep_running(&mut self, refused: String) {
        self.handing_over = false;
        self.refused_install = Some(refused);
        self.shortcut_state.clear();
        self.apply_shortcut();
    }

    pub fn typing_done(&mut self, typed: Result<(), crate::platform::TypeFailure>) {
        self.typing_finished();
        let value = self.typing_value.take();
        let Err(failure) = typed else {
            return;
        };
        if failure.message.is_empty() {
            return;
        }
        let named = failure.focus_lost.then(|| self.named_window("%1 lost the focus during Auto-Type. Typing stopped.")).flatten();
        let reason = failure.message.clone();
        self.typing_failed(&reason, named.unwrap_or(failure.message), failure.offer_copy, failure.permission, value);
    }

    fn typing_failed(&mut self, reason: &str, message: String, offer_copy: bool, permission: bool, value: Option<(Zeroizing<String>, bool)>) {
        if self.follows_windows {
            self.log(&format!("Auto-Type stopped: {reason} (active: {}, focus policy: {})", self.active_kind, focus_policy_name(&self.focus_policy)));
        } else {
            self.log(&format!("Auto-Type stopped: {reason}"));
        }
        self.offered = value.filter(|_| offer_copy);
        let secret = self.offered.as_ref().is_some_and(|(_, secret)| *secret);
        self.ui(Update::TypingFailed { message, offer_copy: self.offered.is_some(), secret, permission });
    }

    pub fn typing_allowed(&mut self) {
        self.withdraw_copy_offer();
        if self.window.visible {
            self.ui(Update::Status("Auto-Type is allowed now. Choose the value again.".into()));
        }
    }

    pub fn accept_copy_offer(&mut self) {
        let Some((value, secret)) = self.offered.take() else {
            return;
        };
        self.ui(Update::WithdrawCopy);
        self.copy_value(value, secret);
    }

    fn withdraw_copy_offer(&mut self) {
        if self.offered.take().is_some() {
            self.ui(Update::WithdrawCopy);
        }
    }

    pub fn icon_ready(&mut self, site: String, url: String, quality: u32) {
        self.ui(Update::WebsiteIcon { site, url, quality });
    }

    pub fn tray_model(&self, now: u64) -> TrayModel {
        let status = self.status.as_ref();
        TrayModel {
            vault: status.is_none_or(|status| status.vault),
            unlocked: self.unlocked(),
            alone: status.is_some_and(|status| status.devices <= 1),
            syncing: self.syncing,
            last_sync: status.and_then(|status| status.last_sync).unwrap_or(0),
            sync_error: status.and_then(|status| status.sync_error.clone()),
            offline: status.map(|status| status.offline.clone()).unwrap_or_default(),
            recovery: status.is_some_and(|status| status.recovery),
            now,
        }
    }

    pub fn tray_state(&self, now: u64) -> TrayState {
        self.tray_model(now).state()
    }

    pub fn tray_action(&mut self, id: &str) {
        match id {
            "toggle" => self.show(),
            "open" => self.open_main(String::new()),
            "generate" => self.open_generated(),
            "sync" => self.sync_now(),
            "lock" if self.client.unlocked() => self.lock(),
            "lock" => self.show_unlock(),
            "devices" => self.open_main("devices".into()),
            "settings" => self.open_main("settings".into()),
            "quit" => self.quit(),
            _ => {}
        }
    }

    pub fn open_in_main(&mut self, path: String) {
        if path.is_empty() {
            return;
        }
        self.last_activity = self.clock.uptime();
        self.cancel_pending_value();
        if self.window.visible {
            self.hide("the entry opens in the main window");
            self.window.visible = false;
        }
        self.main.visible = true;
        self.main.section = "passwords".to_owned();
        self.ui(Update::MainShow("passwords".into()));
        self.ui(Update::OpenEntryMain(path));
        self.ui(Update::SettingsChanged);
        self.refresh_status();
        if self.client.unlocked() && !self.loading_entries && !self.reading_value {
            self.load_entries(self.entries_shown);
        }
    }

    pub fn open_main(&mut self, section: String) {
        let section = if section.is_empty() { "passwords".to_owned() } else { section };
        if self.window.visible {
            self.close("the main window opens");
        }
        self.main.visible = true;
        self.main.section.clone_from(&section);
        self.ui(Update::MainShow(section));
        self.ui(Update::SettingsChanged);
        self.refresh_status();
        if self.client.unlocked() && !self.loading_entries && !self.reading_value {
            self.load_entries(self.entries_shown);
        }
    }

    pub fn close_main(&mut self) {
        self.main.visible = false;
        self.ui(Update::MainHide);
    }

    pub fn quit(&mut self) {
        if !self.captures.is_empty() || self.pending_totp.is_some() {
            self.effects.push(Effect::Notify(crate::native::tr("The scanned code was not saved.")));
        }
        self.lock_session(false);
        self.main.visible = false;
        self.effects.push(Effect::Quit);
    }

    pub fn mark_background_notified(&mut self) {
        if !self.settings.background_notified {
            self.settings.background_notified = true;
            self.save_settings();
        }
    }

    pub fn refresh_status(&mut self) {
        self.status_generation += 1;
        let (token, asked) = (self.session_generation, self.status_generation);
        let client = self.client.clone();
        self.work(
            move || client.status(),
            move |controller, status| {
                if token != controller.session_generation || asked != controller.status_generation {
                    return;
                }
                controller.unreachable = status.is_err();
                controller.vault_trouble = match &status {
                    Err(failure) if failure.import_kind() == "storage" => failure.message().to_owned(),
                    _ => String::new(),
                };
                match status {
                    Ok(status) if controller.session_ended() => {
                        controller.status = Some(status);
                        controller.lock_session(true);
                    }
                    Ok(status) => controller.status_loaded(status),
                    Err(_) => {
                        controller.status = None;
                        if controller.session_ended() {
                            controller.lock_session(true);
                        } else {
                            controller.ui(Update::StatusChanged);
                        }
                    }
                }
            },
        );
    }

    fn status_loaded(&mut self, status: Status) {
        let changed = self.status.as_ref() != Some(&status);
        let changes = status.changes;
        if status.unlocked {
            self.hidden_opened = status.hidden;
        }
        self.status = Some(status);
        if changed {
            self.ui(Update::StatusChanged);
        }
        if changes != self.changes_shown && self.entries_shown && (self.window.visible || self.main.visible) && !self.loading_entries && !self.reading_value && !self.typing_active {
            self.changes_shown = changes;
            self.load_entries(true);
            if self.main.visible && self.main.section == "trash" {
                self.load_trash();
            }
        }
    }

    pub fn sync_now(&mut self) {
        if self.syncing || self.locking || !self.client.unlocked() {
            return;
        }
        self.syncing = true;
        self.ui(Update::StatusChanged);
        let token = self.session_generation;
        let client = self.client.clone();
        self.work(
            move || {
                let report = client.sync_now()?;
                Ok((report, client.status()?))
            },
            move |controller, synced: Outcome<(tessera_api::SyncReport, Status)>| {
                controller.syncing = false;
                if token != controller.session_generation {
                    controller.ui(Update::StatusChanged);
                    return;
                }
                match synced {
                    Ok((report, status)) => {
                        controller.status = Some(status);
                        controller.ui(Update::StatusChanged);
                        let message = if report.peers > 0 {
                            crate::native::trn("Synced: %1 received, %2 sent", &[&report.received.to_string(), &report.sent.to_string()])
                        } else {
                            crate::native::tr("No other device is ready to sync right now")
                        };
                        controller.ui(Update::Status(message.clone()));
                        controller.effects.push(Effect::Notify(message));
                        if controller.window.visible || controller.main.visible {
                            controller.load_entries(true);
                        }
                    }
                    Err(failure) if failure.locked() => controller.unlock_required(),
                    Err(failure) => {
                        controller.ui(Update::StatusChanged);
                        controller.failed(failure.message());
                        controller.refresh_status();
                    }
                }
            },
        );
    }

    pub fn generate_and_copy(&mut self) {
        if self.locking || self.reading_value || !self.client.unlocked() {
            return;
        }
        let style = generator_style(&self.settings.generator_style, self.settings.generator_length as i32);
        let token = self.session_generation;
        let client = self.client.clone();
        self.work(
            move || {
                let password = client.generate(style)?;
                client.keep_generated(&password, "")?;
                Ok(password)
            },
            move |controller, generated: Outcome<Zeroizing<String>>| {
                if token != controller.session_generation {
                    return;
                }
                match generated {
                    Ok(password) => {
                        controller.copy_value(password, true);
                        let message = "Password copied";
                        controller.ui(Update::Status(message.into()));
                        controller.effects.push(Effect::Notify(message.into()));
                    }
                    Err(failure) if failure.locked() => controller.unlock_required(),
                    Err(failure) => controller.failed(failure.message()),
                }
            },
        );
    }

    fn save_settings(&mut self) {
        if let Err(error) = settings::save(&self.settings_dir, &self.settings) {
            eprintln!("Cannot save the settings: {error}");
            self.ui(Update::Error("The settings could not be saved. Check the free space on the disk.".into()));
        }
        self.ui(Update::SettingsChanged);
    }

    fn shortcut_view(&mut self, state: &str, active: &str, reason: &str) {
        if self.shortcut_state != state || self.shortcut_active != active || self.shortcut_reason != reason {
            self.shortcut_state = state.to_owned();
            self.shortcut_active = active.to_owned();
            self.shortcut_reason = reason.to_owned();
            self.ui(Update::SettingsChanged);
        }
    }

    pub fn apply_shortcut(&mut self) {
        let shortcut = self.settings.shortcut.clone();
        if ["pending", "bound"].contains(&self.shortcut_state.as_str()) && self.shortcut_requested == shortcut {
            return;
        }
        self.shortcut_requested.clone_from(&shortcut);
        self.shortcut_generation += 1;
        let token = self.shortcut_generation;
        let (state, reason, bind) = if shortcut.is_empty() {
            ("none", "", false)
        } else {
            match (self.shortcut_backend, self.settings.shortcut_consent.as_str()) {
                (shortcuts::Backend::Manual, _) => ("manual", "", false),
                (shortcuts::Backend::System, _) | (shortcuts::Backend::Portal, "granted" | "requested") => ("pending", "", true),
                (shortcuts::Backend::Portal, "unasked") if self.settings.shortcut_managed => ("pending", "", true),
                (shortcuts::Backend::Portal, "unasked") => ("off", "unasked", false),
                (shortcuts::Backend::Portal, "declined") => ("off", shortcuts::Reason::Declined.code(), false),
                (shortcuts::Backend::Portal, _) => ("off", shortcuts::Reason::NotAnswered.code(), false),
            }
        };
        if bind && self.shortcut_backend == shortcuts::Backend::Portal && ["unasked", "requested"].contains(&self.settings.shortcut_consent.as_str()) {
            self.settings.shortcut_consent = "asked".to_owned();
            self.save_settings();
        }
        self.effects.push(Effect::BindShortcut { shortcut: bind.then(|| shortcut.clone()), token });
        self.shortcut_view(state, "", reason);
    }

    pub fn shortcut_settings_failed(&mut self) {
        self.ui(Update::Error("The desktop shortcut settings could not be opened.".into()));
    }

    pub fn shortcut_changed(&mut self, token: u64, status: shortcuts::Status) {
        if token != self.shortcut_generation {
            return;
        }
        let consent = match status {
            shortcuts::Status::Pending => {
                self.shortcut_view("pending", "", "");
                None
            }
            shortcuts::Status::Bound(trigger) => {
                let shown = shortcuts::display_trigger(&trigger).unwrap_or_else(|| self.settings.shortcut.clone());
                self.shortcut_view("bound", &shown, "");
                Some("granted")
            }
            shortcuts::Status::Unbound(reason) => {
                self.shortcut_view("off", "", reason.code());
                match reason {
                    shortcuts::Reason::Declined => Some("declined"),
                    shortcuts::Reason::Conflict | shortcuts::Reason::NoKeys => Some("granted"),
                    shortcuts::Reason::Failed => Some("requested"),
                    _ => None,
                }
            }
        };
        if let Some(consent) = consent
            && self.shortcut_backend == shortcuts::Backend::Portal
            && self.settings.shortcut_consent != consent
        {
            self.settings.shortcut_consent = consent.to_owned();
            self.save_settings();
        }
    }

    pub fn set_shortcut(&mut self, text: String) {
        if self.settings.shortcut_managed {
            if text == self.settings.shortcut {
                self.rebind_shortcut();
            }
            return;
        }
        let shortcut = if text.trim().is_empty() {
            String::new()
        } else {
            match shortcuts::normalize(&text) {
                Some(normalized) => normalized,
                None => {
                    self.ui(Update::Error("The shortcut needs Ctrl, Alt or Super and a key".into()));
                    return;
                }
            }
        };
        self.settings.shortcut = shortcut;
        self.settings.shortcut_chosen = true;
        self.rebind_shortcut();
    }

    fn rebind_shortcut(&mut self) {
        self.settings.shortcut_consent = if self.shortcut_backend == shortcuts::Backend::Portal { "requested" } else { "unasked" }.to_owned();
        self.shortcut_requested.clear();
        self.shortcut_state.clear();
        self.save_settings();
        self.apply_shortcut();
    }

    pub fn set_autostart(&mut self, enabled: bool) {
        if self.settings.autostart_managed || self.settings.autostart == enabled {
            self.ui(Update::SettingsChanged);
            return;
        }
        self.settings.autostart = enabled;
        self.autostart_asked = true;
        self.effects.push(Effect::ApplyAutostart(enabled));
        self.save_settings();
    }

    pub fn apply_autostart(&mut self, enabled: bool) {
        if !(self.settings.autostart_managed && enabled) {
            self.effects.push(Effect::ApplyAutostart(enabled));
        }
    }

    pub fn autostart_failed(&mut self) {
        if !std::mem::take(&mut self.autostart_asked) {
            return;
        }
        self.settings.autostart = !self.settings.autostart;
        self.save_settings();
        self.ui(Update::Error("The start at login could not be changed. Check that your settings folder can be written to.".into()));
    }

    pub fn set_tray_icon(&mut self, enabled: bool) {
        if self.settings.tray_icon != enabled {
            self.settings.tray_icon = enabled;
            self.save_settings();
        }
    }

    pub fn set_sidebar_narrow(&mut self, narrow: bool) {
        if self.settings.sidebar_narrow != narrow {
            self.settings.sidebar_narrow = narrow;
            self.save_settings();
        }
    }

    pub fn set_language(&mut self, language: String) {
        if settings::LANGUAGES.contains(&language.as_str()) && self.settings.language != language {
            self.settings.language = language;
            self.save_settings();
        }
    }

    pub fn set_theme(&mut self, theme: String) {
        if settings::THEMES.contains(&theme.as_str()) && self.settings.theme != theme {
            self.settings.theme = theme;
            self.save_settings();
        }
    }

    pub fn set_lock_after(&mut self, minutes: u32) {
        if settings::LOCK_CHOICES.contains(&minutes) && self.settings.lock_after != minutes {
            self.settings.lock_after = minutes;
            self.save_settings();
        }
    }

    pub fn set_lock_on_screen_lock(&mut self, enabled: bool) {
        if self.settings.lock_on_screen_lock != enabled {
            self.settings.lock_on_screen_lock = enabled;
            self.save_settings();
        }
    }

    pub fn set_clipboard_seconds(&mut self, seconds: u32) {
        if settings::CLIPBOARD_CHOICES.contains(&seconds) && self.settings.clipboard_seconds != seconds {
            self.settings.clipboard_seconds = seconds;
            self.save_settings();
        }
    }

    pub fn set_generator(&mut self, style: String, length: i32) {
        let length = length.max(0) as u32;
        if self.settings.generator_style != style || self.settings.generator_length != length {
            self.settings.generator_style = style;
            self.settings.generator_length = length;
            self.save_settings();
        }
    }

    pub fn set_website_icons(&mut self, enabled: bool) {
        if self.settings.website_icons != enabled {
            self.settings.website_icons = enabled;
            self.save_settings();
            if self.client.unlocked() && !self.loading_entries && !self.reading_value {
                self.load_entries(true);
            }
        }
    }

    pub fn dismiss_setup(&mut self) {
        if !self.settings.setup_done {
            self.settings.setup_done = true;
            self.save_settings();
        }
    }

    pub fn show_setup(&mut self) {
        if self.settings.setup_done || !self.settings.closed_steps.is_empty() {
            self.settings.setup_done = false;
            self.settings.closed_steps.clear();
            self.save_settings();
        }
    }

    pub fn close_step(&mut self, step: String) {
        if crate::settings::STEPS.contains(&step.as_str()) && !self.settings.closed_steps.contains(&step) {
            self.settings.closed_steps.push(step);
            self.save_settings();
        }
    }

    pub fn look_for_extension(&mut self) {
        self.work(
            extension::here,
            |controller, found| controller.show_screen("extension", &found),
        );
    }

    pub fn install_extension(&mut self, browser: String) {
        self.work(
            move || extension::install(&browser),
            |controller, opened| {
                if !opened {
                    controller.ui(Update::Error("The browser could not be opened".into()));
                }
            },
        );
    }

    pub fn init_vault(&mut self, password: Zeroizing<String>, confirm: Zeroizing<String>, name: String, import_after: bool, hidden: Zeroizing<String>, hidden_confirm: Zeroizing<String>) {
        if self.locking || self.reading_value || self.loading_entries || self.typing_active {
            return;
        }
        if password.chars().count() < 8 {
            self.failed("The master password needs at least 8 characters");
            return;
        }
        if password.as_str() != confirm.as_str() {
            self.failed("The passwords do not match");
            return;
        }
        if !hidden.is_empty() {
            if hidden.chars().count() < 8 {
                self.failed("The hidden password needs at least 8 characters");
                return;
            }
            if hidden.as_str() != hidden_confirm.as_str() {
                self.failed("The passwords do not match");
                return;
            }
            if hidden.as_str() == password.as_str() {
                self.failed("The hidden password must be different from the ordinary one");
                return;
            }
        }
        self.onboarding(
            move |client| {
                if hidden.is_empty() {
                    client.init(&password, &name)?;
                } else {
                    client.init_with_hidden(&password, &hidden, &name)?;
                }
                client.unlock(&password)
            },
            import_after,
        );
    }

    pub fn restore_backup(&mut self, path: String, password: Zeroizing<String>, name: String) {
        if self.locking || self.reading_value || self.loading_entries || self.typing_active {
            return;
        }
        if path.trim().is_empty() {
            self.failed("Choose the backup file");
            return;
        }
        if password.is_empty() {
            self.failed("Enter the master password of the backup");
            return;
        }
        self.onboarding(
            move |client| {
                client.restore_backup(&path, &password, &name)?;
                client.unlock(&password)
            },
            false,
        );
    }

    fn onboarding_failed(&mut self, failure: &Failure) {
        self.failed(failure.message());
        self.refresh_status();
        let field = failure.restore_field();
        if !field.is_empty() {
            self.ui(Update::Screen { screen: "wizardField", data: Value::from(field).to_string() });
        }
    }

    fn onboarding(&mut self, operation: impl FnOnce(&Client) -> Outcome<()> + Send + 'static, import_after: bool) {
        let token = self.session_generation;
        self.reading_value = true;
        self.ui(Update::Loading(true));
        self.ui(Update::StatusError(false));
        self.ui(Update::StatusText("Setting up the vault…".into()));
        let client = self.client.clone();
        self.work(
            move || operation(&client),
            move |controller, done| {
                if token != controller.session_generation {
                    return;
                }
                controller.reading_value = false;
                controller.ui(Update::Loading(false));
                match done {
                    Ok(()) if controller.client.unlocked() => {
                        controller.last_activity = controller.clock.uptime();
                        controller.ui(Update::StatusText(String::new()));
                        controller.status = None;
                        controller.refresh_status();
                        controller.main.visible = true;
                        if import_after {
                            controller.main.section = "importExport".into();
                            controller.ui(Update::MainShow("importExport".into()));
                            controller.ui(Update::ImportOnboarding);
                        } else {
                            controller.main.section = "passwords".into();
                        }
                        controller.load_entries(true);
                    }
                    Ok(()) => {
                        controller.client.lock_session();
                        controller.failed("The vault is not open yet");
                    }
                    Err(failure) => controller.onboarding_failed(&failure),
                }
            },
        );
    }

    fn screen<T: serde::Serialize + Send + 'static>(
        &mut self,
        screen: &'static str,
        job: impl FnOnce(&Client) -> Outcome<T> + Send + 'static,
    ) {
        if self.locking || self.reading_value || self.loading_entries {
            return;
        }
        let token = self.session_generation;
        self.reading_value = true;
        self.ui(Update::Loading(true));
        self.ui(Update::StatusError(false));
        self.show_screen_loading(screen, true);
        let client = self.client.clone();
        self.work(
            move || job(&client),
            move |controller, loaded| {
                if token != controller.session_generation {
                    return;
                }
                controller.reading_value = false;
                controller.ui(Update::Loading(false));
                controller.show_screen_loading(screen, false);
                match loaded {
                    Ok(value) => {
                        let data = serde_json::to_string(&value).unwrap_or_default();
                        controller.ui(Update::Screen { screen, data });
                    }
                    Err(failure) if failure.locked() => controller.unlock_required(),
                    Err(failure) => {
                        let message = failure.message().to_owned();
                        let data = serde_json::json!({ "screen": screen, "message": message }).to_string();
                        controller.ui(Update::Screen { screen: "error", data });
                        controller.ui(Update::ScreenFailed { screen });
                        if screen != "trash" && screen != "health" && screen != "browsers" {
                            controller.failed(&message);
                        }
                    }
                }
                controller.effects.push(Effect::Soon(Box::new(Controller::refresh_queued_details)));
            },
        );
    }

    fn show_screen_loading(&mut self, screen: &str, loading: bool) {
        let data = serde_json::json!({ "screen": screen, "loading": loading }).to_string();
        self.ui(Update::Screen { screen: "loading", data });
    }

    fn show_screen<T: serde::Serialize>(&mut self, screen: &'static str, value: &T) {
        let data = serde_json::to_string(value).unwrap_or_default();
        self.ui(Update::Screen { screen, data });
    }

    pub fn load_devices(&mut self) {
        if self.locking || self.reading_value || self.loading_entries {
            self.queue_screen(PendingScreen::Devices);
            return;
        }
        self.screen("devices", |client| serialize_all(client.devices()?));
    }

    pub fn rename_device(&mut self, fingerprint: String, name: String) {
        self.mutate_then(move |client| client.rename_device(&fingerprint, &name), "Device renamed", |controller| controller.load_devices());
    }

    pub fn remove_device(&mut self, fingerprint: String) {
        self.mutate_then(move |client| client.remove_device(&fingerprint), "Device removed", |controller| controller.load_devices());
    }

    pub fn load_browser_requests(&mut self) {
        if self.locking || self.browser_requests_running || !self.client.unlocked() {
            return;
        }
        let token = self.session_generation;
        self.browser_requests_running = true;
        let client = self.client.clone();
        self.work(
            move || client.browser_requests(),
            move |controller, pending| {
                controller.browser_requests_running = false;
                if token != controller.session_generation {
                    return;
                }
                if let Ok(pending) = pending {
                    controller.show_screen("browserRequests", &pending);
                }
            },
        );
    }

    pub fn answer_browser(&mut self, code: String, allow: bool) {
        if self.locking {
            return;
        }
        let token = self.session_generation;
        let client = self.client.clone();
        self.work(
            move || {
                let answered = client.answer_browser(&code, allow);
                (code, answered)
            },
            move |controller, (code, answered)| {
                if token != controller.session_generation {
                    return;
                }
                match answered {
                    Ok(()) => controller.show_screen("browserAnswer", &serde_json::json!({ "code": code, "allow": allow })),
                    Err(failure) if failure.locked() => controller.unlock_required(),
                    Err(failure) => controller.show_screen("browserAnswer", &serde_json::json!({ "code": code, "allow": allow, "error": failure.message() })),
                }
            },
        );
    }

    pub fn load_browsers(&mut self) {
        if self.locking || self.reading_value || self.loading_entries {
            self.queue_screen(PendingScreen::Browsers);
            return;
        }
        self.screen("browsers", |client| client.browsers());
    }

    pub fn remove_browser(&mut self, id: String) {
        if self.locking {
            return;
        }
        let token = self.session_generation;
        let client = self.client.clone();
        self.work(
            move || {
                let removed = client.remove_browser(&id);
                (id, removed)
            },
            move |controller, (id, removed)| {
                if token != controller.session_generation {
                    return;
                }
                match removed {
                    Ok(()) => {
                        controller.show_screen("browserRemoved", &serde_json::json!({ "id": id }));
                        controller.load_browsers();
                    }
                    Err(failure) if failure.locked() => controller.unlock_required(),
                    Err(failure) => {
                        controller.show_screen("browserRemoved", &serde_json::json!({ "id": id, "error": failure.message() }));
                        controller.load_browsers();
                    }
                }
            },
        );
    }

    pub fn invite(&mut self, name: String) {
        self.pairing("invite", move |client| client.invite((!name.trim().is_empty()).then_some(name.trim())));
    }

    fn pairing<T: serde::Serialize + Send + 'static>(&mut self, screen: &'static str, job: impl FnOnce(&Client) -> Outcome<T> + Send + 'static) {
        let token = self.session_generation;
        let client = self.client.clone();
        self.work(
            move || job(&client),
            move |controller, answered| {
                if token != controller.session_generation && !screen.starts_with("join") {
                    return;
                }
                match answered {
                    Ok(value) => controller.show_screen(screen, &value),
                    Err(failure) if failure.locked() && screen == "guest" => controller.unlock_required(),
                    Err(failure) => controller.show_screen(screen, &serde_json::json!({ "failed": failure.message() })),
                }
            },
        );
    }

    pub fn join_start(&mut self) {
        self.pairing("join", |client| client.join(Request::JoinStart));
    }

    pub fn join_status(&mut self) {
        self.pairing("join", |client| client.join(Request::JoinStatus));
    }

    pub fn join_renew(&mut self) {
        self.pairing("join", |client| client.join(Request::JoinRenew));
    }

    pub fn join_stop(&mut self) {
        self.pairing("joinEnded", |client| client.join_end(Request::JoinStop));
    }

    pub fn join_link(&mut self, link: Zeroizing<String>) {
        self.pairing("joinLink", move |client| client.pair(&link, ""));
    }

    pub fn join_leave(&mut self) {
        let client = self.client.clone();
        self.work(
            move || client.join_end(Request::JoinLeave),
            |controller, left| {
                if let Err(failure) = left {
                    controller.failed(failure.message());
                }
                controller.refresh_status();
            },
        );
    }

    pub fn firewall_seen(&mut self) {
        self.pairing("listen", |client| {
            client.join_end(Request::FirewallSeen)?;
            client.listen()
        });
    }

    pub fn guest_expect(&mut self, link: Zeroizing<String>) {
        self.pairing("guest", move |client| client.guest(Request::GuestExpect { link }));
    }

    pub fn guest_answer(&mut self, allow: bool) {
        self.pairing("guest", move |client| client.guest(Request::GuestAnswer { allow }));
    }

    pub fn guest_status(&mut self) {
        self.pairing("guest", |client| client.guest(Request::GuestStatus));
    }

    pub fn guest_stop(&mut self) {
        self.pairing("guest", |client| client.guest(Request::GuestStop));
    }

    pub fn look_for_camera(&mut self) {
        self.work(
            || Ok(crate::platform::camera::present()),
            |controller, present: Outcome<bool>| controller.show_screen("camera", &serde_json::json!({ "present": present.unwrap_or(false) })),
        );
    }

    pub fn camera_reported(&mut self, report: Report) {
        let data = match report {
            Report::Sources { sources, current } => serde_json::json!({ "sources": sources, "current": current }),
            Report::Live => serde_json::json!({ "live": true }),
            Report::Code(text) => serde_json::json!({ "code": text }),
            Report::Trouble(trouble) => {
                let trouble = match trouble {
                    Trouble::Missing => "missing",
                    Trouble::Refused => "refused",
                    Trouble::Busy => "busy",
                    Trouble::Failed(reason) => {
                        eprintln!("The camera stopped: {reason}");
                        "failed"
                    }
                };
                serde_json::json!({ "trouble": trouble })
            }
        };
        self.last_activity = self.clock.uptime();
        self.show_screen("camera", &data);
    }

    pub fn watch_devices(&mut self) {
        self.pairing("devices", |client| client.devices());
    }

    pub fn load_listen(&mut self) {
        if self.locking || self.reading_value || self.loading_entries {
            self.queue_screen(PendingScreen::Listen);
            return;
        }
        self.screen("listen", |client| client.listen());
    }

    pub fn set_listen(&mut self, enabled: bool, temporary: bool) {
        if self.locking {
            return;
        }
        if self.listen_running {
            self.listen_next = Some((enabled, temporary));
            return;
        }
        let token = self.session_generation;
        self.listen_running = true;
        self.ui(Update::StatusError(false));
        let client = self.client.clone();
        self.work(
            move || client.set_listen(enabled, None, temporary),
            move |controller, updated| {
                controller.listen_running = false;
                let next = controller.listen_next.take();
                if token != controller.session_generation {
                    return;
                }
                match updated {
                    Ok(view) => {
                        controller.show_screen("listen", &view);
                        controller.refresh_status();
                    }
                    Err(failure) if failure.locked() => controller.unlock_required(),
                    Err(failure) => controller.failed(failure.message()),
                }
                if let Some((enabled, temporary)) = next {
                    controller.set_listen(enabled, temporary);
                }
            },
        );
    }

    pub fn load_trash(&mut self) {
        if self.locking || self.reading_value || self.loading_entries {
            self.queue_screen(PendingScreen::Trash);
            return;
        }
        self.screen("trash", |client| client.trashed());
    }

    pub fn load_health(&mut self) {
        if self.locking || self.reading_value || self.loading_entries {
            self.queue_screen(PendingScreen::Health);
            return;
        }
        self.screen("health", |client| client.health());
    }

    pub fn load_history(&mut self, path: String) {
        if self.locking {
            return;
        }
        if self.reading_value || self.loading_entries {
            self.queue_screen(PendingScreen::History(path));
            return;
        }
        self.screen("history", move |client| match client.history_view(&path) {
            Err(failure) if !failure.locked() => Ok(serde_json::json!({ "path": path, "error": failure.message() })),
            loaded => loaded,
        });
    }

    pub fn load_history_version(&mut self, path: String, version: String) {
        if self.locking {
            return;
        }
        let token = self.session_generation;
        let client = self.client.clone();
        let (asked_path, asked_version) = (path.clone(), version.clone());
        self.work(
            move || client.history_version(&asked_path, &asked_version),
            move |controller, loaded| {
                if token != controller.session_generation {
                    return;
                }
                let data = match loaded {
                    Ok(fields) => serde_json::json!({ "path": path, "version": version, "fields": fields }).to_string(),
                    Err(failure) if failure.locked() => {
                        controller.unlock_required();
                        return;
                    }
                    Err(failure) => serde_json::json!({ "path": path, "version": version, "error": crate::native::tr(failure.message()) }).to_string(),
                };
                controller.ui(Update::Screen { screen: "historyVersion", data });
            },
        );
    }

    pub fn revert_version(&mut self, path: String, version: String, message: String) {
        self.mutate_outcome("Restoring", move |client| client.revert(&path, &version).map(|()| ((), message)), |_, ()| {});
    }

    pub fn mark_task(&mut self, path: String, revision: String, line: u32, done: bool, label: String) {
        self.ui(Update::UndoAvailable(false));
        self.pending_undo = None;
        let target = path.clone();
        let message = task_message(&label, done);
        self.mutate_outcome(
            "Saving the entry",
            move |client| client.mark_task(&target, &revision, line, done).map(|revision| (revision, message)),
            move |controller, revision| {
                controller.pending_undo = Some(Undo::Task { path, revision, line, done: !done, label });
                controller.ui(Update::UndoAvailable(true));
            },
        );
    }

    pub fn restore_entries(&mut self, paths: Vec<String>) {
        self.ui(Update::UndoAvailable(false));
        self.pending_undo = None;
        self.mutate_outcome(
            "Restoring",
            move |client| {
                let restored = client.restore_entries(&paths)?;
                Ok(((), crate::native::trn("%1 restored from the trash", &[&entry_count(restored)])))
            },
            |controller, ()| controller.load_trash(),
        );
    }

    pub fn purge_entry(&mut self, path: String) {
        self.mutate_then(move |client| client.purge_entry(&path), "Deleted forever", Controller::load_trash);
    }

    pub fn empty_trash(&mut self, paths: Vec<String>) {
        self.mutate_then(
            move |client| {
                for path in &paths {
                    match client.purge_entry(path) {
                        Err(failure) if failure.raw() == GONE => {}
                        purged => purged?,
                    }
                }
                Ok(())
            },
            "Trash emptied",
            |controller| controller.load_trash(),
        );
    }

    pub fn delete_entries(&mut self, paths: Vec<String>) {
        if paths.is_empty() {
            return;
        }
        let restorable = paths.clone();
        self.mutate_outcome(
            "Moving to the trash",
            move |client| {
                let moved = client.trash_entries(&paths)?;
                Ok(((), crate::native::trn("%1 moved to the trash", &[&entry_count(moved)])))
            },
            move |controller, ()| {
                controller.pending_undo = Some(Undo::Restore(restorable.clone()));
                controller.ui(Update::UndoAvailable(true));
            },
        );
    }

    pub fn move_entries(&mut self, moves: Value, previous: Value, label: String) {
        self.move_into(moves, previous, label, false);
    }

    pub fn create_group_and_move(&mut self, name: String, moves: Value, previous: Value) {
        self.move_into(moves, previous, name, true);
    }

    fn move_into(&mut self, moves: Value, previous: Value, label: String, create: bool) {
        #[derive(Deserialize)]
        struct MovedFrom {
            id: String,
            #[serde(default)]
            group: Option<String>,
        }
        let previous: Vec<(String, Option<String>)> = serde_json::from_value::<Vec<MovedFrom>>(previous)
            .unwrap_or_default()
            .into_iter()
            .map(|entry| (entry.id, entry.group))
            .collect();
        let names: Vec<Option<String>> = previous.iter().map(|(_, group)| group.clone()).collect();
        let ids: Vec<String> = previous.iter().map(|(id, _)| id.clone()).collect();
        let general = moves
            .as_array()
            .is_some_and(|items| !items.is_empty() && items.iter().all(|item| item.get("group").and_then(Value::as_str).is_none()));
        self.mutate_outcome(
            "Moving",
            move |client| {
                if create {
                    client.create_group(&label)?;
                }
                let moved = client.move_entries(&moves)?;
                let undo_groups = client.group_ids(&names);
                let entries = entry_count(moved);
                let message = if create {
                    crate::native::trn("Group “%1” created · %2 moved there", &[&label, &entries])
                } else if !label.is_empty() {
                    crate::native::trn("%1 moved to %2", &[&entries, &crate::native::tr(&label)])
                } else if general {
                    crate::native::trn("%1 moved to General", &[&entries])
                } else {
                    crate::native::tr("Moved").to_owned()
                };
                Ok((undo_groups, message))
            },
            move |controller, undo_groups| {
                if !ids.is_empty() {
                    let undo: Vec<(String, Option<Id>)> = ids.into_iter().zip(undo_groups).collect();
                    controller.pending_undo = Some(Undo::Move(undo));
                    controller.ui(Update::UndoAvailable(true));
                }
            },
        );
    }

    pub fn undo(&mut self) {
        if self.changing || self.change_waiting {
            return;
        }
        let Some(undo) = self.pending_undo.take() else {
            return;
        };
        self.ui(Update::UndoAvailable(false));
        match undo {
            Undo::Restore(paths) => self.mutate_outcome(
                "Restoring from the trash",
                move |client| {
                    let restored = client.restore_entries(&paths)?;
                    Ok(((), crate::native::trn("%1 restored from the trash", &[&entry_count(restored)])))
                },
                |_, ()| {},
            ),
            Undo::Move(previous) => {
                let moves: Vec<Value> = previous
                    .iter()
                    .map(|(id, group)| serde_json::json!({ "id": id, "groupId": group.map(|group| group.to_string()) }))
                    .collect();
                let moves = Value::Array(moves);
                self.mutate_outcome(
                    "Moving back",
                    move |client| {
                        let moved = client.move_entries(&moves)?;
                        Ok(((), crate::native::trn("%1 moved back", &[&entry_count(moved)])))
                    },
                    |_, ()| {},
                );
            }
            Undo::Task { path, revision, line, done, label } => {
                let message = task_message(&label, done);
                self.mutate_outcome("Saving the entry", move |client| client.mark_task(&path, &revision, line, done).map(|_| ((), message)), |_, ()| {});
            }
            Undo::Group { name, paths } => self.mutate_outcome(
                "Restoring the group",
                move |client| {
                    client.restore_group(&name, &paths)?;
                    Ok(((), crate::native::trn("Group “%1” restored", &[&name])))
                },
                |_, ()| {},
            ),
        }
    }

    pub fn change_password(&mut self, current: Zeroizing<String>, new: Zeroizing<String>, confirm: Zeroizing<String>) {
        if new.chars().count() < 8 {
            self.failed("The master password needs at least 8 characters");
            return;
        }
        if new.as_str() != confirm.as_str() {
            self.failed("The passwords do not match");
            return;
        }
        self.mutate_then(move |client| client.change_password(&current, &new), "Master password changed", |controller| controller.ui(Update::ChangePasswordFinished));
    }

    pub fn create_hidden_space(&mut self, hidden: Zeroizing<String>, confirm: Zeroizing<String>) {
        if hidden.chars().count() < 8 {
            self.ui(Update::HiddenSpaceFinished { ok: false, message: crate::native::tr("The hidden password needs at least 8 characters") });
            return;
        }
        if hidden.as_str() != confirm.as_str() {
            self.ui(Update::HiddenSpaceFinished { ok: false, message: crate::native::tr("The passwords do not match") });
            return;
        }
        self.hidden_space_work(move |client| client.create_hidden_space_open(&hidden).map(|()| false), "Hidden space created. Unlock with the hidden password to open it.");
    }

    pub fn delete_hidden_space(&mut self, password: Zeroizing<String>) {
        if password.is_empty() {
            self.ui(Update::HiddenSpaceFinished { ok: false, message: crate::native::tr("Enter the hidden space password") });
            return;
        }
        self.hidden_space_work(move |client| client.delete_hidden_space(&password), "Hidden space deleted");
    }

    fn hidden_space_work(&mut self, operation: impl FnOnce(&Client) -> Outcome<bool> + Send + 'static, message: &'static str) {
        if self.locking || self.reading_value || self.loading_entries || self.typing_active {
            self.ui(Update::HiddenSpaceFinished { ok: false, message: busy() });
            return;
        }
        let token = self.session_generation;
        self.reading_value = true;
        let client = self.client.clone();
        self.work(
            move || operation(&client),
            move |controller, done| {
                if token != controller.session_generation {
                    return;
                }
                controller.reading_value = false;
                match done {
                    Ok(true) => controller.lock_session(true),
                    Ok(false) => {
                        controller.clear_throttle();
                        controller.ui(Update::HiddenSpaceFinished { ok: true, message: String::new() });
                        controller.ui(Update::MutationFinished(message.to_owned()));
                        controller.refresh_status();
                    }
                    Err(failure) if failure.locked() => {
                        controller.reading_value = false;
                        controller.unlock_required();
                    }
                    Err(failure) => {
                        if let Failure::Throttled { seconds, .. } = &failure {
                            controller.throttle(*seconds);
                        }
                        controller.ui(Update::HiddenSpaceFinished { ok: false, message: failure.message().to_owned() });
                    }
                }
            },
        );
    }

    pub fn recover(&mut self, password: Zeroizing<String>) {
        if password.is_empty() {
            self.failed("Enter the other master password");
            return;
        }
        if self.locking || self.reading_value || self.loading_entries {
            self.change_waits(move |controller| controller.recover(password));
            return;
        }
        let token = self.session_generation;
        self.changing = true;
        self.reading_value = true;
        self.ui(Update::Loading(true));
        self.ui(Update::StatusError(false));
        self.ui(Update::StatusText(crate::native::tr("Recovering the changes…")));
        let client = self.client.clone();
        self.work(
            move || client.recover(&password),
            move |controller, done| {
                if token != controller.session_generation {
                    return;
                }
                match done {
                    Ok(count) if controller.client.unlocked() => {
                        let template = if count == 1 { "Recovered %1 entry" } else { "Recovered %1 entries" };
                        let message = crate::native::trn(template, &[&count.to_string()]);
                        controller.mutation_finished(token, &message);
                        controller.refresh_status();
                    }
                    Ok(_) => {
                        controller.mutation_stopped();
                        controller.unlock_required();
                    }
                    Err(failure) if failure.locked() => {
                        controller.mutation_stopped();
                        controller.unlock_required();
                    }
                    Err(failure) => {
                        if let Failure::Throttled { seconds, .. } = &failure {
                            controller.throttle(*seconds);
                        }
                        controller.mutation_failed(token, &failure);
                    }
                }
            },
        );
    }

    pub fn move_group(&mut self, name: String, index: i32) {
        let index = usize::try_from(index).unwrap_or_default();
        self.mutate(move |client| client.move_group(&name, index), "Group moved");
    }

    fn busy(&self) -> bool {
        self.window.visible
            || self.main.visible
            || self.editor_main.is_some()
            || self.editor_quick.is_some()
            || !self.captures.is_empty()
            || self.pending_totp.is_some()
            || self.typing_active
            || self.pending_value
            || self.reading_value
            || self.clipboard_value.is_some()
            || self.handing_over
    }

    fn ui(&mut self, update: Update) {
        if matches!(update, Update::MutationFinished(_) | Update::Status(_) | Update::Error(_)) && self.pending_undo.take().is_some() {
            self.effects.push(Effect::Ui(Update::UndoAvailable(false)));
        }
        match &update {
            Update::Hide => self.window.visible = false,
            Update::Open(_) => self.window.visible = true,
            Update::StatusText(status) | Update::Status(status) | Update::Error(status) => self.window.status.clone_from(status),
            _ => {}
        }
        self.effects.push(Effect::Ui(update));
    }

    fn work<T: Send + 'static>(&mut self, job: impl FnOnce() -> T + Send + 'static, then: impl FnOnce(&mut Controller, T) + Send + 'static) {
        self.effects.push(Effect::Work(Box::new(move |deliver: &dyn Fn(Reply)| {
            let result = job();
            deliver(Box::new(move |controller: &mut Controller| {
                then(controller, result);
                controller.run_pending_screen();
            }));
        })));
    }

    fn change_waits(&mut self, change: impl FnOnce(&mut Controller) + Send + 'static) {
        if !self.locking && !self.changing && !self.change_waiting {
            self.change_waiting = true;
            self.wait_turn(move |controller| {
                controller.change_waiting = false;
                change(controller);
            });
        }
    }

    fn wait_turn(&mut self, turn: impl FnOnce(&mut Controller) + Send + 'static) {
        if !self.locking {
            self.waiting_turns.push_back(Box::new(turn));
        }
    }

    fn queue_screen(&mut self, screen: PendingScreen) {
        self.pending_screens.retain(|queued| queued != &screen);
        self.pending_screens.push_back(screen);
    }

    fn run_pending_screen(&mut self) {
        if self.locking || self.reading_value || self.loading_entries || !self.client.unlocked() {
            return;
        }
        if let Some(turn) = self.waiting_turns.pop_front() {
            turn(self);
            return;
        }
        match self.pending_screens.pop_front() {
            Some(PendingScreen::Trash) => self.load_trash(),
            Some(PendingScreen::Health) => self.load_health(),
            Some(PendingScreen::Browsers) => self.load_browsers(),
            Some(PendingScreen::Devices) => self.load_devices(),
            Some(PendingScreen::Listen) => self.load_listen(),
            Some(PendingScreen::Activity) => self.load_activity(),
            Some(PendingScreen::History(path)) => self.load_history(path),
            None => {}
        }
    }

    fn later(&mut self, delay: Duration, then: impl FnOnce(&mut Controller) + Send + 'static) {
        self.effects.push(Effect::Later(delay, Box::new(then)));
    }

    fn cancel_pending_value(&mut self) {
        self.value_generation += 1;
        if self.typing_active {
            self.effects.push(Effect::CancelTyping);
            self.typing_finished();
        }
        self.typing_value = None;
        self.withdraw_copy_offer();
        if self.pending_value {
            self.pending_value = false;
            self.reading_value = false;
            self.ui(Update::Loading(false));
        }
    }

    fn session_ended(&self) -> bool {
        !self.locking && self.client.ended()
    }

    fn unlock_required(&mut self) {
        if self.session_ended() {
            self.lock_session(true);
            return;
        }
        self.clear_clipboard();
        self.ui(Update::ShowUnlock);
    }

    fn lock_session(&mut self, show_unlock: bool) {
        self.session_generation += 1;
        self.details_generation += 1;
        self.editor_main = None;
        self.editor_quick = None;
        self.pending_edit = None;
        self.changing = false;
        self.change_waiting = false;
        self.waiting_turns.clear();
        if self.pending_undo.take().is_some() {
            self.ui(Update::UndoAvailable(false));
        }
        self.last_search.clear();
        self.last_search_time = None;
        self.forget_searches();
        if let Some(pending) = self.pending_totp.take() {
            self.keep_capture(PendingCapture::loose(pending.uri));
        }
        let hidden = std::mem::take(&mut self.hidden_opened);
        if hidden {
            self.captures.clear();
            self.forgotten_before = self.session_generation;
            self.forgotten_scan = Some(self.editor_qr_generation);
        }
        self.details_path.clear();
        self.details_refresh_pending = false;
        self.details_retry = false;
        self.pending_details = None;
        let token = self.session_generation;
        self.cancel_pending_value();
        self.loading_entries = false;
        self.refreshing = false;
        self.refresh_again = false;
        self.entries_shown = false;
        self.changes_shown = None;
        self.reading_value = false;
        self.locking = true;
        self.ui(Update::Loading(false));
        self.pending_screens.clear();
        self.preview_generation += 1;
        self.preview_running = false;
        self.reload_error.clear();
        self.client.cancel();
        self.clear_clipboard();
        self.ui(Update::ClearSecrets);
        if hidden {
            self.ui(Update::ForgetDrafts);
        }
        if show_unlock {
            self.ui(Update::ShowUnlock);
        } else {
            self.hide("the vault is locked");
        }
        self.ui(Update::StatusChanged);
        let client = self.client.clone();
        self.work(
            move || client.lock_session(),
            move |controller, ()| {
                if token == controller.session_generation {
                    controller.locking = false;
                    controller.refresh_status();
                }
            },
        );
    }

    fn request_entries(&mut self, token: u64) {
        let client = self.client.clone();
        self.work(move || client.entries(), move |controller, entries| controller.entries_answered(token, entries));
    }

    fn entries_answered(&mut self, token: u64, entries: Outcome<(Vec<Value>, Vec<String>)>) {
        if token != self.session_generation {
            return;
        }
        match entries {
            Ok((entries, groups)) if self.client.unlocked() => self.entries_loaded(entries, groups),
            Ok(_) => {
                self.entries_stopped();
                self.unlock_required();
            }
            Err(failure) if failure.locked() => {
                self.entries_stopped();
                self.unlock_required();
            }
            Err(failure) if self.entries_shown => {
                self.entries_stopped();
                self.refresh_again = false;
                self.ui(Update::Error(failure.message().to_owned()));
            }
            Err(failure) => {
                self.client.lock_session();
                self.failed(failure.message());
            }
        }
    }

    fn entries_stopped(&mut self) {
        if std::mem::take(&mut self.loading_entries) {
            self.ui(Update::Loading(false));
        }
        self.refreshing = false;
    }

    fn entries_loaded(&mut self, mut entries: Vec<Value>, groups: Vec<String>) {
        self.entries_stopped();
        self.entries_shown = true;
        self.search_generation += 1;
        self.ui(Update::UnlockVisible(false));
        let mut wanted = BTreeSet::new();
        let hidden = self.hidden_space();
        let icons_shown = self.settings.website_icons;
        for entry in &mut entries {
            let site = entry["urls"].as_str().unwrap_or_default().lines().map(icons::site).find(|site| !site.is_empty()).unwrap_or_default();
            let mut icon = if icons_shown { self.icons.shown(&site) } else { String::new() };
            if let Some(app) = entry["app"].as_str().map(str::to_owned) {
                if let Some(data) = entry["appIcon"].as_str().filter(|data| !data.is_empty())
                    && !hidden
                {
                    self.icons.remember_app(&app, data);
                }
                let app_icon = self.icons.app_shown(&app);
                if !app_icon.is_empty() {
                    icon = app_icon;
                }
                if let Some(object) = entry.as_object_mut() {
                    object.remove("appIcon");
                }
            }
            entry["icon"] = Value::from(icon);
            entry["iconQuality"] = Value::from(0);
            entry["sites"] = Value::from(site.clone());
            entry["site"] = Value::from(site.clone());
            if !site.is_empty() && icons_shown && tessera_core::websites::fetch_allowed(hidden, &site) {
                wanted.insert(site);
            }
        }
        self.ui(Update::Entries { entries, groups });
        self.fetch_icons(wanted);
        self.offer_kept();
        if !self.reload_error.is_empty() {
            let message = std::mem::take(&mut self.reload_error);
            self.ui(Update::Error(message));
        }
        if self.refresh_again {
            self.refresh_again = false;
            self.load_entries(true);
        }
        if let Some(path) = self.pending_edit.take()
            && !self.reading_value
            && !self.loading_entries
            && !self.locking
        {
            self.edit_entry(path);
        }
        self.refresh_queued_details();
    }

    fn log(&self, line: &str) {
        if !self.hidden_space() {
            eprintln!("{line}");
        }
    }

    pub fn hidden_space(&self) -> bool {
        self.status.as_ref().is_some_and(|status| status.hidden)
    }

    fn fetch_icons(&mut self, sites: BTreeSet<String>) {
        let hidden = self.hidden_space();
        let sites: BTreeSet<String> = sites.into_iter().filter(|site| tessera_core::websites::fetch_allowed(hidden, site)).collect();
        if self.fetching_icons || sites.is_empty() {
            return;
        }
        self.fetching_icons = true;
        let icons = self.icons.clone();
        let client = self.client.clone();
        self.effects.push(Effect::Work(Box::new(move |deliver: &dyn Fn(Reply)| {
            let vpn = crate::platform::on_vpn();
            if let Ok(shared) = client.website_icons() {
                for view in shared.into_iter().filter(|view| view.good && tessera_core::websites::fetch_allowed(hidden, &view.host)) {
                    if let Some(tile) = icons.adopt_shared(&view.host, &view.icon, &view.quality) {
                        deliver(Box::new(move |controller: &mut Controller| controller.icon_ready(tile.site, tile.url, tile.quality)));
                    }
                }
            }
            for site in sites {
                if let Some(tile) = icons.update(&site, vpn) {
                    if let Some((png, quality)) = icons.shared(&site) {
                        let _ = client.remember_website_icon(&site, &png, &quality);
                    }
                    deliver(Box::new(move |controller: &mut Controller| controller.icon_ready(tile.site, tile.url, tile.quality)));
                }
            }
            deliver(Box::new(|controller: &mut Controller| controller.fetching_icons = false));
        })));
    }

    fn retry_icons(&mut self, sites: BTreeSet<String>) {
        let hidden = self.hidden_space();
        let sites: BTreeSet<String> = sites.into_iter().filter(|site| tessera_core::websites::fetch_allowed(hidden, site)).collect();
        if !self.settings.website_icons || sites.is_empty() {
            return;
        }
        let icons = self.icons.clone();
        let client = self.client.clone();
        self.effects.push(Effect::Work(Box::new(move |deliver: &dyn Fn(Reply)| {
            let vpn = crate::platform::on_vpn();
            for site in sites {
                if let Some(tile) = icons.retry(&site, vpn) {
                    if let Some((png, quality)) = icons.shared(&site) {
                        let _ = client.remember_website_icon(&site, &png, &quality);
                    }
                    deliver(Box::new(move |controller: &mut Controller| controller.icon_ready(tile.site, tile.url, tile.quality)));
                }
            }
        })));
    }

    fn generated_work<T: Send + 'static>(
        &mut self,
        job: impl FnOnce() -> Outcome<T> + Send + 'static,
        then: impl FnOnce(&mut Controller, T) + Send + 'static,
    ) {
        let token = self.session_generation;
        self.work(job, move |controller, outcome| match outcome {
            _ if token != controller.session_generation => {}
            Ok(value) if controller.current_session(token) => then(controller, value),
            Ok(_) => {}
            Err(failure) if failure.locked() => controller.unlock_required(),
            Err(failure) => controller.failed(failure.message()),
        });
    }

    fn current_session(&self, token: u64) -> bool {
        token == self.session_generation && self.client.unlocked() && !self.locking
    }

    fn value_busy(&self, action: &str) -> bool {
        self.locking || self.reading_value || self.loading_entries || self.typing_active || !["type", "copy"].contains(&action)
    }

    fn value_fetched(&mut self, token: u64, path: &str, field: &str, value: Zeroizing<String>, action: &str, valid_until: f64) {
        if token != self.value_generation || !self.pending_value {
            return;
        }
        self.pending_value = false;
        self.reading_value = false;
        self.ui(Update::Loading(false));
        self.effects.push(Effect::Soon(Box::new(Controller::refresh_queued_details)));
        if action == "type" && ["password", "totp"].contains(&field) && value.contains(['\t', '\n', '\r']) {
            self.failed("Auto-Type is disabled for password or TOTP values containing Tab or line breaks. Copy the value explicitly.");
            return;
        }
        if field == "totp" && self.clock.wall() >= valid_until {
            self.failed("The TOTP expired before it could be used. Request a new code.");
            return;
        }
        if action != "copy" && self.follows_windows {
            self.effects.push(Effect::HoldFocus(self.target.clone()));
        }
        self.hide(if action == "copy" { "a value was copied" } else { "a value is typed" });
        if action == "copy" {
            self.return_focus();
        }
        if !path.is_empty() {
            self.mark_used(path.to_owned());
        }
        let secret = SECRET_FIELDS.contains(&field) || field == "sms" || field == "totp";
        if action == "copy" {
            self.copy_value(value, secret);
            return;
        }
        self.typing_active = true;
        self.typing_value = Some((value.clone(), secret));
        let expected = self.target.clone();
        self.target_caption.clone_into(&mut self.typing_caption);
        self.later(TYPING_DELAY, move |controller| controller.type_value(token, expected, value, valid_until));
    }

    fn value_failed(&mut self, token: u64, failure: Failure) {
        if token != self.value_generation || !self.pending_value {
            return;
        }
        self.pending_value = false;
        self.reading_value = false;
        if failure.locked() {
            self.unlock_required();
        } else {
            self.failed(failure.message());
        }
        self.effects.push(Effect::Soon(Box::new(Controller::refresh_queued_details)));
    }

    fn mark_used(&mut self, path: String) {
        self.effects.push(Effect::MarkUsed(path));
    }

    fn type_value(&mut self, token: u64, expected: String, value: Zeroizing<String>, valid_until: f64) {
        if token != self.value_generation {
            if self.typing_active {
                self.typing_finished();
            }
            self.typing_value = None;
            return;
        }
        let refusal = if valid_until > 0.0 && self.clock.wall() >= valid_until {
            Some(("The TOTP expired. Auto-Type stopped; nothing was copied.", false))
        } else if self.follows_windows && expected.is_empty() {
            Some(("Target window is unknown. Auto-Type stopped; nothing was copied.", true))
        } else {
            None
        };
        if let Some((message, offer_copy)) = refusal {
            self.typing_finished();
            let value = self.typing_value.take();
            self.typing_failed(message, crate::native::tr(message), offer_copy, false, value);
            return;
        }
        self.effects.push(Effect::Type { text: value, expected, valid_until });
    }

    fn named_window(&self, template: &str) -> Option<String> {
        let caption = self.typing_caption.trim();
        (self.follows_windows && !caption.is_empty()).then(|| crate::native::tr(template).replace("%1", &format!("“{caption}”")))
    }

    fn typing_finished(&mut self) {
        self.typing_active = false;
        if self.follows_windows {
            self.effects.push(Effect::ReleaseFocus);
        }
        if !self.reading_value && !self.loading_entries {
            self.ui(Update::Loading(false));
        }
        if self.window.status == TYPING_STATUS {
            self.ui(Update::StatusText(String::new()));
        }
    }

    fn copy_value(&mut self, value: Zeroizing<String>, secret: bool) {
        if value.is_empty() {
            return;
        }
        if secret {
            self.copy_for(value, Duration::from_secs(u64::from(self.settings.clipboard_seconds.max(1))));
            return;
        }
        self.effects.push(Effect::Copy { value });
        self.clipboard_generation += 1;
        self.clipboard_value = None;
    }

    fn copy_for(&mut self, value: Zeroizing<String>, lifetime: Duration) {
        self.effects.push(Effect::Copy { value: value.clone() });
        self.clipboard_generation += 1;
        self.clipboard_value = Some(value);
        let generation = self.clipboard_generation;
        self.later(lifetime, move |controller| {
            if generation == controller.clipboard_generation {
                controller.clear_clipboard();
            }
        });
    }

    fn details_answered(&mut self, token: u64, path: String, silent: bool, loaded: Outcome<Details>) {
        if token != self.details_generation || path != self.details_path || self.locking {
            return;
        }
        match loaded {
            Ok(_) if !self.client.unlocked() => {}
            Ok((mut fields, attachments, totp, valid_until)) => {
                self.reading_value = false;
                self.details_retry = false;
                if silent {
                    self.ui(Update::DetailsTotp { path, totp, valid_until });
                } else {
                    self.annotate_apps(&mut fields);
                    let sites: BTreeSet<String> = fields
                        .iter()
                        .filter_map(|field| {
                            let object = field.as_object()?;
                            if object.get("app").is_some() || !object.get("name")?.as_str()?.starts_with("website:") {
                                return None;
                            }
                            let site = icons::site(object.get("value")?.as_str()?);
                            (!site.is_empty()).then_some(site)
                        })
                        .collect();
                    self.ui(Update::Loading(false));
                    self.ui(Update::Details { path: path.clone(), fields, attachments, totp, valid_until });
                    self.mark_used(path);
                    self.retry_icons(sites);
                }
                self.effects.push(Effect::Soon(Box::new(Controller::refresh_queued_details)));
            }
            Err(failure) if failure.locked() => {
                self.reading_value = false;
                self.details_refresh_pending = false;
                self.details_retry = false;
                self.unlock_required();
            }
            Err(failure) => {
                self.reading_value = false;
                self.details_refresh_pending = false;
                if silent {
                    if !self.details_retry {
                        self.details_retry = true;
                        self.details_refresh_pending = true;
                        self.later(Duration::from_secs(1), |controller| controller.refresh_queued_details());
                        self.effects.push(Effect::Soon(Box::new(Controller::run_pending_screen)));
                    } else {
                        self.details_retry = false;
                        self.failed(failure.message());
                        self.effects.push(Effect::Soon(Box::new(Controller::refresh_queued_details)));
                    }
                } else {
                    self.details_retry = false;
                    self.ui(Update::Loading(false));
                    let data = serde_json::json!({ "path": path, "error": crate::native::tr(failure.message()) }).to_string();
                    self.ui(Update::Screen { screen: "detailsError", data });
                    self.effects.push(Effect::Soon(Box::new(Controller::refresh_queued_details)));
                }
            }
        }
    }

    fn annotate_apps(&self, fields: &mut [Value]) {
        for field in fields {
            let Some(object) = field.as_object_mut() else {
                continue;
            };
            let package = object.get("app").and_then(Value::as_str).unwrap_or_default().to_owned();
            if package.is_empty() {
                continue;
            }
            if let Some(data) = object.get("appIcon").and_then(Value::as_str).filter(|data| !data.is_empty()) {
                self.icons.remember_app(&package, data);
            }
            let icon = self.icons.app_shown(&package);
            if !icon.is_empty() {
                object.insert("icon".to_owned(), Value::from(icon));
            }
            object.remove("appIcon");
        }
    }

    fn refresh_queued_details(&mut self) {
        if !self.reading_value && !self.loading_entries && !self.locking && self.client.unlocked() {
            if let Some((path, has_totp, period)) = self.pending_details.take() {
                self.load_details(path, has_totp, false, period);
                return;
            }
        }
        if !self.details_refresh_pending
            || self.reading_value
            || self.loading_entries
            || self.locking
            || !self.client.unlocked()
            || self.details_path.is_empty()
        {
            self.run_pending_screen();
            return;
        }
        self.details_refresh_pending = false;
        self.load_details(self.details_path.clone(), self.details_has_totp, true, self.details_period);
    }

    fn editor_totp_captured(&mut self, token: u64, captured: Result<String, String>) {
        if token != self.editor_qr_generation {
            return;
        }
        self.editor_qr_active = false;
        self.reading_value = false;
        self.last_activity = self.clock.uptime();
        let editor = std::mem::take(&mut self.qr_editor);
        let path = std::mem::take(&mut self.qr_path);
        let site = std::mem::take(&mut self.qr_site);
        let old = std::mem::take(&mut self.qr_old);
        if editor == "main" && self.main.visible {
            self.ui(Update::MainShow(self.main.section.clone()));
        }
        let still_open = match editor.as_str() {
            "main" => self.editor_main.as_deref() == Some(path.as_str()),
            "quick" => self.editor_quick.as_deref() == Some(path.as_str()),
            _ => false,
        };
        if self.forgotten_scan == Some(token) {
            return;
        }
        match captured {
            Ok(raw) => {
                let normalized = match self.normalize_capture(&raw) {
                    Ok(normalized) => normalized,
                    Err(message) => {
                        self.ui(Update::Error(message));
                        return;
                    }
                };
                if !still_open {
                    self.offer_totp(Zeroizing::new(normalized));
                    return;
                }
                let totp = Totp::parse(&normalized).ok();
                let replace = !old.trim().is_empty();
                let old_account = if replace {
                    Totp::parse(&old).ok().map_or_else(|| site.clone(), |parsed| parsed.account_name(&site))
                } else {
                    String::new()
                };
                let new_account = totp.as_ref().map_or_else(|| site.clone(), |parsed| parsed.account_name(&site));
                self.keep_capture(PendingCapture { editor: editor.clone(), path: path.clone(), uri: Zeroizing::new(normalized.clone()) });
                self.ui(Update::EditorTotp { editor, path, uri: normalized, replace, old_account, new_account, site });
            }
            Err(error) => self.ui(Update::Error(error)),
        }
    }

    fn mutate(&mut self, operation: impl FnOnce(&Client) -> Outcome<()> + Send + 'static, message: &'static str) {
        self.mutate_then(operation, message, |_| {});
    }

    fn mutate_then(
        &mut self,
        operation: impl FnOnce(&Client) -> Outcome<()> + Send + 'static,
        message: &'static str,
        after: impl FnOnce(&mut Controller) + Send + 'static,
    ) {
        if self.typing_active {
            self.failed("The vault is busy. Try again in a moment.");
            return;
        }
        if self.locking || self.reading_value || self.loading_entries {
            self.change_waits(move |controller| controller.mutate_then(operation, message, after));
            return;
        }
        let token = self.session_generation;
        self.changing = true;
        self.reading_value = true;
        self.ui(Update::Loading(true));
        self.ui(Update::StatusError(false));
        self.ui(Update::StatusText(crate::native::trn("%1…", &[&crate::native::tr(message)])));
        let client = self.client.clone();
        self.work(
            move || operation(&client),
            move |controller, done| {
                if token != controller.session_generation {
                    return;
                }
                match done {
                    Ok(()) => {
                        controller.mutation_finished(token, message);
                        after(controller);
                    }
                    Err(failure) if failure.locked() => {
                        controller.mutation_stopped();
                        controller.unlock_required();
                    }
                    Err(failure) => {
                        if let Failure::Throttled { seconds, .. } = &failure {
                            controller.throttle(*seconds);
                        }
                        controller.mutation_failed(token, &failure);
                    }
                }
            },
        );
    }

    fn mutate_outcome<T: Send + 'static>(
        &mut self,
        progress: &'static str,
        operation: impl FnOnce(&Client) -> Outcome<(T, String)> + Send + 'static,
        after: impl FnOnce(&mut Controller, T) + Send + 'static,
    ) {
        if self.typing_active {
            return;
        }
        if self.locking || self.reading_value || self.loading_entries {
            self.change_waits(move |controller| controller.mutate_outcome(progress, operation, after));
            return;
        }
        let token = self.session_generation;
        self.changing = true;
        self.reading_value = true;
        self.ui(Update::Loading(true));
        self.ui(Update::StatusError(false));
        self.ui(Update::StatusText(crate::native::trn("%1…", &[&crate::native::tr(progress)])));
        let client = self.client.clone();
        self.work(
            move || operation(&client),
            move |controller, done| {
                if token != controller.session_generation {
                    return;
                }
                match done {
                    Ok((value, message)) => {
                        controller.mutation_finished(token, &message);
                        after(controller, value);
                    }
                    Err(failure) if failure.locked() => {
                        controller.mutation_stopped();
                        controller.unlock_required();
                    }
                    Err(failure) => {
                        if let Failure::Throttled { seconds, .. } = &failure {
                            controller.throttle(*seconds);
                        }
                        controller.mutation_failed(token, &failure);
                    }
                }
            },
        );
    }

    fn mutation_stopped(&mut self) {
        self.changing = false;
        self.reading_value = false;
        self.ui(Update::Loading(false));
    }

    fn mutation_finished(&mut self, token: u64, message: &str) {
        if token != self.session_generation {
            return;
        }
        self.mutation_stopped();
        if !self.client.unlocked() {
            self.unlock_required();
            return;
        }
        self.ui(Update::MutationFinished(message.to_owned()));
        self.load_entries(true);
    }

    fn mutation_failed(&mut self, token: u64, failure: &Failure) {
        if token != self.session_generation || self.locking {
            return;
        }
        self.mutation_stopped();
        let message = failure.message().to_owned();
        self.reload_error = message.clone();
        self.ui(Update::Error(message));
        if matches!(failure, Failure::WrongCurrent { .. }) {
            self.ui(Update::ChangePasswordWrongCurrent);
        }
        if !self.client.unlocked() {
            self.unlock_required();
            return;
        }
        self.load_entries(false);
        if self.main.section == "trash" {
            self.load_trash();
        }
    }

    fn failed(&mut self, message: &str) {
        self.fail_reset();
        let message = if message.is_empty() { "Tessera request failed" } else { message };
        self.log(&format!("Desktop error: {message}"));
        self.ui(Update::Error(message.to_owned()));
    }

    fn fail_reset(&mut self) {
        self.withdraw_copy_offer();
        self.value_generation += 1;
        self.reload_error.clear();
        self.pending_value = false;
        self.loading_entries = false;
        self.refreshing = false;
        self.reading_value = false;
        self.ui(Update::Loading(false));
        if !self.client.unlocked() {
            self.unlock_required();
        }
    }

    fn throttle(&mut self, seconds: u32) {
        self.throttle_generation += 1;
        let generation = self.throttle_generation;
        self.throttle_until = Some(self.clock.uptime() + Duration::from_secs(u64::from(seconds)));
        self.ui(Update::Throttled(seconds));
        self.later(Duration::from_secs(1), move |controller| controller.throttle_tick(generation));
    }

    fn throttle_tick(&mut self, generation: u64) {
        if generation != self.throttle_generation {
            return;
        }
        let Some(until) = self.throttle_until else {
            return;
        };
        let now = self.clock.uptime();
        if now >= until {
            self.throttle_until = None;
            self.ui(Update::Throttled(0));
            return;
        }
        let remaining = u32::try_from((until - now).as_millis().div_ceil(1000)).unwrap_or(1).max(1);
        self.ui(Update::Throttled(remaining));
        self.later(Duration::from_secs(1), move |controller| controller.throttle_tick(generation));
    }

    fn clear_throttle(&mut self) {
        if self.throttle_until.take().is_some() {
            self.throttle_generation += 1;
            self.ui(Update::Throttled(0));
        }
    }
}

fn offer_payload(uri: &str, destination: &Destination, old_account: Option<&str>, totp: Option<&Totp>) -> String {
    let (existing, replace, title, username) = match destination {
        Destination::Existing { title, username, replace, .. } => (true, *replace, title.clone(), username.clone().unwrap_or_default()),
        Destination::New { title, username } => (false, false, title.clone(), username.clone().unwrap_or_default()),
    };
    let new_account = totp
        .and_then(|parsed| parsed.account.clone().or_else(|| parsed.issuer.clone()))
        .unwrap_or_else(|| title.clone());
    serde_json::json!({
        "uri": uri,
        "existing": existing,
        "replace": replace,
        "title": title,
        "username": username,
        "oldAccount": old_account.unwrap_or(""),
        "newAccount": new_account
    })
    .to_string()
}

fn serialize_all<T: serde::Serialize>(items: Vec<T>) -> Outcome<Vec<Value>> {
    Ok(items.into_iter().filter_map(|item| serde_json::to_value(item).ok()).collect())
}

pub const GENERATOR_KINDS: [(&str, Kind); 5] =
    [("strong", Kind::Strong), ("words", Kind::Words), ("pin", Kind::Pin), ("letters", Kind::Letters), ("symbols", Kind::Symbols)];

pub fn generator_style(name: &str, length: i32) -> Style {
    let kind = GENERATOR_KINDS.iter().find(|(known, _)| *known == name).map_or(Kind::Strong, |(_, kind)| *kind);
    match kind.style(usize::try_from(length).unwrap_or_default()) {
        CoreStyle::Strong => Style::Strong,
        CoreStyle::Letters { length } => Style::Letters { length },
        CoreStyle::Symbols { length } => Style::Symbols { length },
        CoreStyle::Pin { length } => Style::Pin { length },
        CoreStyle::Words { count } => Style::Words { count },
    }
}

pub fn generator_lengths() -> String {
    let lengths: serde_json::Map<String, Value> = GENERATOR_KINDS
        .iter()
        .filter_map(|(name, kind)| kind.lengths().map(|lengths| ((*name).to_owned(), serde_json::json!({ "from": lengths.min, "to": lengths.max, "initial": lengths.default }))))
        .collect();
    Value::Object(lengths).to_string()
}

struct SearchAnswer {
    key: String,
    query: String,
    paths: Vec<String>,
    ranked: Vec<usize>,
    generation: u64,
}

#[derive(Deserialize)]
struct SearchCandidate {
    #[serde(default)]
    path: String,
    title: String,
    username: String,
    urls: Vec<String>,
    group: String,
    tags: String,
    touched: u64,
    boost: u32,
}

fn search_entries(candidates: &str, query: &str) -> String {
    let candidates: Vec<SearchCandidate> = serde_json::from_str(candidates).unwrap_or_default();
    let tags: Vec<Vec<Tag>> = candidates
        .iter()
        .map(|candidate| candidate.tags.split(',').filter_map(|tag| serde_json::from_value(Value::String(tag.to_owned())).ok()).collect())
        .collect();
    let candidates: Vec<Candidate> = candidates
        .iter()
        .zip(&tags)
        .map(|(candidate, tags)| Candidate {
            title: &candidate.title,
            username: &candidate.username,
            urls: &candidate.urls,
            group: &candidate.group,
            notes: "",
            tags,
            touched: candidate.touched,
            boost: candidate.boost,
        })
        .collect();
    let now = (epoch() * 1000.0) as u64;
    Value::from(search::rank(&candidates, query, &[], now)).to_string()
}

pub fn epoch() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs_f64()
}

fn next_period(started: f64, period: f64) -> f64 {
    ((started / period).floor() + 1.0) * period
}

fn busy() -> String {
    crate::native::tr("Tessera is busy. Try again in a moment.")
}

fn task_message(label: &str, done: bool) -> String {
    let label = label.trim();
    let shown = if label.chars().count() > TASK_LABEL_CHARS {
        format!("{}\u{2026}", label.chars().take(TASK_LABEL_CHARS - 1).collect::<String>().trim_end())
    } else {
        label.to_owned()
    };
    match (shown.is_empty(), done) {
        (true, true) => crate::native::tr("Marked an item as done"),
        (true, false) => crate::native::tr("Marked an item as not done"),
        (false, true) => crate::native::trn("Marked “%1” as done", &[&shown]),
        (false, false) => crate::native::trn("Marked “%1” as not done", &[&shown]),
    }
}

fn entry_count(count: usize) -> String {
    if count == 1 {
        crate::native::tr("1 entry")
    } else {
        crate::native::trn("%1 entries", &[&count.to_string()])
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use serde_json::json;
    use tempfile::TempDir;

    use super::*;
    use crate::testing::{Daemon, FakeClock};

    const NOW: f64 = 2_000_000_000.0;

    struct Fixture {
        controller: Controller,
        clock: FakeClock,
        cache: TempDir,
        _daemon: Option<Daemon>,
    }

    impl Fixture {
        fn new(daemon: Option<Daemon>) -> Self {
            let cache = tempfile::tempdir().unwrap();
            let client = daemon.as_ref().map_or_else(|| Client::new(cache.path().join("missing.sock")), Daemon::client);
            let clock = FakeClock::at(NOW);
            let controller = Controller::new(Arc::new(client), Arc::new(WebsiteIcons::new(cache.path())), Box::new(clock.clone()));
            Self { controller, clock, cache, _daemon: daemon }
        }

        fn offline() -> Self {
            Self::new(None)
        }

        fn unlocked() -> Self {
            Self::new(Some(Daemon::start()))
        }

        fn empty_daemon() -> Self {
            let daemon = Daemon::empty();
            let cache = tempfile::tempdir().unwrap();
            let client = Client::new(&daemon.socket);
            let clock = FakeClock::at(NOW);
            let controller = Controller::new(Arc::new(client), Arc::new(WebsiteIcons::new(cache.path())), Box::new(clock.clone()));
            Self { controller, clock, cache, _daemon: Some(daemon) }
        }

        fn settle(&mut self) -> Vec<Effect> {
            let mut seen = Vec::new();
            loop {
                let effects = self.controller.take_effects();
                if effects.is_empty() {
                    return seen;
                }
                for effect in effects {
                    match effect {
                        Effect::Work(work) => {
                            let replies = Mutex::new(Vec::new());
                            work(&|reply| replies.lock().unwrap().push(reply));
                            for reply in replies.into_inner().unwrap() {
                                reply(&mut self.controller);
                            }
                        }
                        Effect::Soon(reply) => reply(&mut self.controller),
                        other => seen.push(other),
                    }
                }
            }
        }
    }

    fn updates(effects: &[Effect]) -> Vec<String> {
        effects
            .iter()
            .filter_map(|effect| match effect {
                Effect::Ui(update) => Some(match update {
                    Update::Hide => "hide".to_owned(),
                    Update::Open(search) => format!("open {search}"),
                    Update::TargetContext { caption, class, desktop } => format!("context {caption} {class} {desktop}"),
                    Update::ShowUnlock => "unlock".to_owned(),
                    Update::ClearSecrets => "clear secrets".to_owned(),
                    Update::ForgetDrafts => "forget drafts".to_owned(),
                    Update::Entries { entries, .. } => format!("entries {}", entries.len()),
                    Update::Error(message) => format!("error {message}"),
                    Update::TypingFailed { message, offer_copy, secret, .. } => format!("typing failed {offer_copy} {secret} {message}"),
                    Update::WithdrawCopy => "withdraw copy".to_owned(),
                    Update::Status(message) => format!("status {message}"),
                    Update::Duplicate { editor, path, .. } => format!("duplicate {editor} {path}"),
                    Update::SmsCodes(_) => "sms".to_owned(),
                    Update::Generated(_) => "generated".to_owned(),
                    Update::FreshPassword(_) => "fresh".to_owned(),
                    Update::Details { path, .. } => format!("details {path}"),
                    Update::DetailsTotp { path, totp, .. } => format!("details totp {path} {}", totp.as_str()),
                    Update::EditorValues { path, .. } => format!("editor {path}"),
                    Update::EditorTotp { editor, path, uri, replace, .. } => format!("editor totp {editor} {path} {uri} {replace}"),
                    Update::TotpOffer(offer) => format!("totp offer {offer}"),
                    Update::EntrySaved { editor, path } => format!("saved {editor} {path}"),
                    Update::EntrySavedOpen { editor, path } => format!("saved open {editor} {path}"),
                    Update::MutationFinished(message) => format!("done {message}"),
                    Update::ChangePasswordFinished => "change password finished".to_owned(),
                    Update::ChangePasswordWrongCurrent => "change password wrong current".to_owned(),
                    Update::PasswordGenerated(_) => "password".to_owned(),
                    Update::WebsiteIcon { site, .. } => format!("icon {site}"),
                    Update::Loading(loading) => format!("loading {loading}"),
                    Update::StatusText(status) => format!("text {status}"),
                    Update::StatusError(error) => format!("status error {error}"),
                    Update::UnlockVisible(visible) => format!("unlock visible {visible}"),
                    Update::ImportPreview(preview, request) => format!("import preview {} {request}", preview.total),
                    Update::ImportDone(report, request) => format!("import done {} {request}", report.added),
                    Update::ImportFailed { message, kind, request } => format!("import failed {kind} {message} {request}"),
                    Update::ExportFailed { message, kind, request } => format!("export failed {kind} {message} {request}"),
                    Update::ImportOnboarding => "import onboarding".to_owned(),
                    Update::Activity { items, device } => format!("activity {} {device}", items.len()),
                    Update::ActivityFailed { id, message } => format!("activity failed {id} {message}"),
                    Update::UndoPreview { id, preview } => format!("undo preview {id} {} {} {}", preview.entries, preview.restored, preview.undone),
                    Update::ImportUndone(id) => format!("import undone {id}"),
                    Update::ExportDone { message, request } => format!("export {message} {request}"),
                    Update::FileChosen { request, path, error } => format!("file chosen {request} {path} {error}"),
                    Update::OpenImport(path) => format!("open import {path}"),
                    Update::OpenGenerated => "open generated".to_owned(),
                    Update::OpenEntryMain(path) => format!("open entry main {path}"),
                    Update::MainShow(section) => format!("main {section}"),
                    Update::MainHide => "main hide".to_owned(),
                    Update::SettingsChanged => "settings".to_owned(),
                    Update::StatusChanged => "status changed".to_owned(),
                    Update::Screen { screen, .. } => format!("screen {screen}"),
                    Update::ScreenFailed { screen } => format!("screen failed {screen}"),
                    Update::ImportRow(details) => format!("import row {details}"),
                    Update::PasswordChecked { ok, message } => format!("password {ok} {message}"),
                    Update::HiddenSpaceFinished { ok, message } => format!("hidden space {ok} {message}"),
                    Update::UndoAvailable(available) => format!("undo {available}"),
                    Update::Throttled(seconds) => format!("throttled {seconds}"),
                    Update::SearchReady => "search ready".to_owned(),
                }),
                _ => None,
            })
            .collect()
    }

    fn screens(effects: &[Effect], name: &str) -> Vec<Value> {
        effects
            .iter()
            .filter_map(|effect| match effect {
                Effect::Ui(Update::Screen { screen, data }) if *screen == name => serde_json::from_str(data).ok(),
                _ => None,
            })
            .collect()
    }

    fn copies(effects: &[Effect]) -> Vec<String> {
        effects
            .iter()
            .filter_map(|effect| if let Effect::Copy { value } = effect { Some(value.to_string()) } else { None })
            .collect()
    }

    fn typed(effects: &[Effect]) -> Vec<String> {
        effects.iter().filter_map(|effect| if let Effect::Type { text, .. } = effect { Some(text.to_string()) } else { None }).collect()
    }

    fn marked(effects: &[Effect]) -> Vec<String> {
        effects.iter().filter_map(|effect| if let Effect::MarkUsed(path) = effect { Some(path.clone()) } else { None }).collect()
    }

    fn cleared(effects: &[Effect]) -> Vec<String> {
        effects.iter().filter_map(|effect| if let Effect::ClearClipboard(value) = effect { Some(value.to_string()) } else { None }).collect()
    }

    fn secret(value: &str) -> Zeroizing<String> {
        Zeroizing::new(value.to_owned())
    }

    fn pending(controller: &mut Controller) -> u64 {
        controller.value_generation += 1;
        controller.pending_value = true;
        controller.reading_value = true;
        controller.value_generation
    }

    fn bound(effects: &[Effect]) -> Vec<Option<String>> {
        effects.iter().filter_map(|effect| if let Effect::BindShortcut { shortcut, .. } = effect { Some(shortcut.clone()) } else { None }).collect()
    }

    fn later(effects: Vec<Effect>) -> Vec<Reply> {
        effects.into_iter().filter_map(|effect| if let Effect::Later(_, reply) = effect { Some(reply) } else { None }).collect()
    }

    fn target(controller: &mut Controller, window: &str) {
        controller.target_changed(window.to_owned(), String::new(), String::new(), String::new(), if window.is_empty() { "none" } else { "window" }.into());
        controller.take_effects();
    }

    #[test]
    fn the_idle_timeout_is_a_day_by_default() {
        assert_eq!(settings::DEFAULT_LOCK_AFTER, 24 * 60);
        assert_eq!(Settings::default().lock_after, 24 * 60);
    }

    #[test]
    fn the_idle_timeout_follows_the_setting_and_never_means_never() {
        let mut fixture = Fixture::unlocked();
        {
            let controller = &mut fixture.controller;
            controller.unlock(secret(crate::testing::MASTER));
        }
        fixture.settle();
        let controller = &mut fixture.controller;
        assert!(controller.client.unlocked());
        controller.take_effects();
        for (minutes, expected) in [(15u32, 15 * 60u64), (60, 3600), (240, 14_400), (1440, 86_400)] {
            controller.settings.lock_after = minutes;
            controller.last_activity = fixture.clock.uptime();
            fixture.clock.pass(Duration::from_secs(expected - 1));
            controller.check_inactivity();
            assert!(!controller.locking, "{minutes} min");
            fixture.clock.pass(Duration::from_secs(1));
            controller.check_inactivity();
            assert!(controller.locking, "{minutes} min");
            controller.locking = false;
            controller.take_effects();
        }
        controller.settings.lock_after = 0;
        controller.last_activity = fixture.clock.uptime();
        fixture.clock.pass(Duration::from_secs(10 * 24 * 60 * 60));
        controller.check_inactivity();
        assert!(!controller.locking, "never locks on idle");
    }

    #[test]
    fn locking_on_screen_lock_can_be_turned_off() {
        let mut fixture = Fixture::offline();
        fixture.controller.settings.lock_on_screen_lock = false;
        fixture.controller.screen_locked();
        assert!(!fixture.controller.locking);
        fixture.controller.settings.lock_on_screen_lock = true;
        fixture.controller.screen_locked();
        assert!(fixture.controller.locking);
    }

    #[test]
    fn the_clipboard_lifetime_follows_the_setting() {
        let mut fixture = Fixture::offline();
        fixture.controller.settings.clipboard_seconds = 60;
        fixture.controller.copy_with_message(secret("value"), String::new(), 0.0, true);
        let effects = fixture.controller.take_effects();
        let delay = effects.iter().find_map(|effect| if let Effect::Later(delay, _) = effect { Some(*delay) } else { None }).unwrap();
        assert_eq!(delay, Duration::from_secs(60));
    }

    #[test]
    fn quitting_locks_clears_our_clipboard_and_exits() {
        let mut fixture = Fixture::offline();
        let controller = &mut fixture.controller;
        controller.copy_with_message(secret("secret"), String::new(), 0.0, true);
        controller.take_effects();
        controller.quit();
        let effects = controller.take_effects();
        assert_eq!(cleared(&effects), ["secret"]);
        assert!(effects.iter().any(|effect| matches!(effect, Effect::Quit)));
        assert!(!controller.main.visible);
    }

    #[test]
    fn a_start_at_login_that_could_not_be_changed_is_said_and_the_switch_goes_back() {
        let mut fixture = Fixture::offline();
        fixture.controller.settings_dir = fixture.cache.path().to_owned();
        fixture.controller.set_autostart(true);
        fixture.controller.autostart_failed();
        assert!(!fixture.controller.settings.autostart);
        assert!(!settings::load(fixture.cache.path()).autostart);
        assert!(updates(&fixture.controller.take_effects()).iter().any(|update| update.starts_with("error The start at login")));
    }

    #[test]
    fn a_managed_autostart_is_left_to_the_system_configuration() {
        let directory = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        let managed = Settings { autostart: true, autostart_managed: true, ..Settings::default() };
        let client = Client::new(cache.path().join("missing.sock"));
        let mut controller = Controller::with_settings(Arc::new(client), Arc::new(WebsiteIcons::new(cache.path())), Box::new(FakeClock::at(NOW)), managed, directory.path().to_path_buf());
        controller.apply_autostart(true);
        controller.set_autostart(false);
        assert!(!controller.take_effects().iter().any(|effect| matches!(effect, Effect::ApplyAutostart(_))), "the app never writes or removes a managed entry it is told to keep");
        controller.settings.autostart = false;
        controller.apply_autostart(false);
        assert!(controller.take_effects().iter().any(|effect| matches!(effect, Effect::ApplyAutostart(false))), "a managed off removes an old entry the app wrote itself");
    }

    #[test]
    fn settings_changes_are_saved_and_side_effects_requested() {
        let directory = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        let clock = FakeClock::at(NOW);
        let client = Client::new(cache.path().join("missing.sock"));
        let mut controller = Controller::with_settings(Arc::new(client), Arc::new(WebsiteIcons::new(cache.path())), Box::new(clock), Settings::default(), directory.path().to_path_buf());
        controller.shortcut_backend = shortcuts::Backend::System;
        controller.set_shortcut("meta+shift+p".into());
        assert_eq!(bound(&controller.take_effects()), [Some("Super+Shift+P".to_owned())]);
        controller.set_shortcut("P".into());
        let effects = controller.take_effects();
        assert!(updates(&effects).iter().any(|update| update.starts_with("error ")));
        assert_eq!(controller.settings.shortcut, "Super+Shift+P", "a refused shortcut is not kept");
        controller.set_autostart(true);
        assert!(controller.take_effects().iter().any(|effect| matches!(effect, Effect::ApplyAutostart(true))));
        controller.set_lock_after(30);
        assert_eq!(controller.settings.lock_after, 1440, "only the offered choices are accepted");
        controller.set_lock_after(240);
        controller.set_clipboard_seconds(60);
        controller.set_language("ru".into());
        controller.set_tray_icon(false);
        controller.set_sidebar_narrow(true);
        controller.set_website_icons(false);
        controller.set_theme("neon".into());
        assert_eq!(controller.settings.theme, "system", "only the offered themes are accepted");
        controller.set_theme("light".into());
        controller.set_generator("pin".into(), 8);
        let saved = settings::load(directory.path());
        assert_eq!((saved.shortcut.as_str(), saved.autostart, saved.lock_after, saved.clipboard_seconds), ("Super+Shift+P", true, 240, 60));
        assert_eq!((saved.language.as_str(), saved.tray_icon, saved.website_icons), ("ru", false, false));
        assert!(saved.sidebar_narrow, "the narrow sidebar is remembered");
        assert_eq!((saved.generator_style.as_str(), saved.generator_length), ("pin", 8));
        assert_eq!(saved.theme, "light");
        controller.set_shortcut(String::new());
        assert_eq!(controller.settings.shortcut, "");
        assert_eq!(bound(&controller.take_effects()), [None]);
        assert_eq!(controller.shortcut_state, "none");
    }

    #[test]
    fn the_tray_unlock_item_reveals_the_quick_unlock_instead_of_hiding_it() {
        let mut fixture = Fixture::offline();
        fixture.controller.window.visible = true;
        fixture.controller.show_unlock();
        let events = updates(&fixture.controller.take_effects());
        assert!(events.iter().any(|event| event == "open "), "{events:?}");
        assert!(events.iter().any(|event| event == "unlock"), "{events:?}");
        assert!(fixture.controller.window.visible);
    }

    #[test]
    fn the_quick_shortcut_toggles_the_active_quick_window_and_raises_an_inactive_one() {
        let mut fixture = Fixture::offline();
        fixture.controller.quick();
        assert!(updates(&fixture.controller.take_effects()).iter().any(|event| event == "open "), "a hidden quick window opens");
        assert!(fixture.controller.window.visible);
        fixture.controller.window.active = true;
        fixture.controller.quick();
        assert_eq!(updates(&fixture.controller.take_effects()), ["hide"], "pressed again while active it hides the same way as Escape");
        assert!(!fixture.controller.window.visible);
        fixture.controller.window = Window { visible: true, active: false, status: String::new() };
        fixture.controller.quick();
        let events = updates(&fixture.controller.take_effects());
        assert!(events.iter().any(|event| event == "open "), "a quick window behind another window is raised, not hidden: {events:?}");
        assert!(!events.iter().any(|event| event == "hide"));
    }

    #[test]
    fn the_quick_shortcut_does_not_reopen_a_window_its_own_key_press_just_deactivated() {
        let mut fixture = Fixture::offline();
        fixture.controller.window = Window { visible: true, active: true, status: String::new() };
        fixture.controller.quick_deactivated();
        fixture.controller.window = Window::default();
        fixture.clock.pass(Duration::from_millis(100));
        fixture.controller.quick();
        assert_eq!(updates(&fixture.controller.take_effects()), ["hide"], "the press that took the focus away stays a close");
        fixture.controller.quick();
        assert!(updates(&fixture.controller.take_effects()).iter().any(|event| event == "open "), "the next press opens it again");
        fixture.controller.window = Window { visible: true, active: false, status: String::new() };
        fixture.controller.quick_deactivated();
        fixture.controller.window = Window::default();
        fixture.clock.pass(QUICK_FOCUS_SETTLE);
        fixture.controller.quick();
        assert!(updates(&fixture.controller.take_effects()).iter().any(|event| event == "open "), "an old focus change does not swallow the shortcut");
    }

    #[test]
    fn open_in_window_closes_the_quick_panel_and_opens_the_entry_in_the_main_window() {
        let mut fixture = Fixture::unlocked();
        let path = fixture.controller.client.save_entry(&json!({ "kind": "login", "title": "Mail", "values": { "password": "secret" } })).unwrap();
        fixture.controller.window.visible = true;
        fixture.controller.open_in_main(path.clone());
        let events = updates(&fixture.controller.take_effects());
        assert!(events.iter().any(|event| event == "hide"), "{events:?}");
        assert!(events.iter().any(|event| event == "main passwords"), "{events:?}");
        assert!(events.iter().any(|event| event == &format!("open entry main {path}")), "{events:?}");
        assert!(!fixture.controller.window.visible && fixture.controller.main.visible);
    }

    #[test]
    fn a_file_open_goes_to_the_main_window_without_the_quick_panel() {
        let mut fixture = Fixture::unlocked();
        fixture.controller.window.visible = true;
        fixture.controller.open_import("/tmp/vault.1pux".into());
        let events = updates(&fixture.controller.take_effects());
        assert!(events.iter().any(|event| event == "open import /tmp/vault.1pux"), "{events:?}");
        assert!(!events.iter().any(|event| event == "open "), "{events:?}");
        assert!(!fixture.controller.window.visible);
    }

    #[test]
    fn the_tray_generate_item_opens_the_quick_window_on_the_generator() {
        let mut fixture = Fixture::unlocked();
        assert!(fixture.controller.client().unlocked());
        fixture.controller.window.visible = false;
        fixture.controller.open_generated();
        let events = updates(&fixture.controller.take_effects());
        assert!(events.iter().any(|event| event == "open "), "{events:?}");
        assert!(events.iter().any(|event| event == "open generated"), "{events:?}");
        assert!(fixture.controller.window.visible);
    }

    #[test]
    fn the_tray_model_follows_the_session_and_the_sync_status() {
        let mut fixture = Fixture::offline();
        let controller = &mut fixture.controller;
        let locked = controller.tray_state(1_000);
        assert_eq!(locked.icon, crate::tray::ICON_LOCKED);
        controller.status = Some(tessera_api::Status {
            vault: true,
            unlocked: false,
            devices: 1,
            listening: None,
            last_sync: Some(999_000),
            sync_error: Some("Phone did not answer".into()),
            offline: Vec::new(),
            waiting: Vec::new(),
            recovery: false,
            newer_format: false,
            hidden: false,
            hidden_status: None,
            joined_through: None,
            changes: None,
        });
        let state = controller.tray_state(1_000_000);
        assert_eq!(state.icon, crate::tray::ICON_LOCKED, "a locked client stays locked even when the daemon reports a sync problem");
        assert_eq!(controller.tray_model(1_000_000).status().code, "tray.locked");
    }

    #[test]
    fn the_tray_opens_the_main_window_and_offers_set_up_without_a_vault() {
        let mut fixture = Fixture::offline();
        let controller = &mut fixture.controller;
        controller.tray_action("toggle");
        assert!(controller.window.visible, "a left click opens the quick overlay");
        controller.take_effects();
        controller.tray_action("open");
        let events = updates(&controller.take_effects());
        assert_eq!(events[..2], ["hide".to_owned(), "main passwords".to_owned()], "{events:?}");
        assert!(!controller.window.visible && controller.main.visible);
        controller.status = Some(tessera_api::Status {
            vault: false,
            unlocked: false,
            devices: 0,
            listening: None,
            last_sync: None,
            sync_error: None,
            offline: Vec::new(),
            waiting: Vec::new(),
            recovery: false,
            newer_format: false,
            hidden: false,
            hidden_status: None,
            joined_through: None,
            changes: None,
        });
        controller.tray_action("open");
        let events = updates(&controller.take_effects());
        assert_eq!(events[0], "main passwords", "{events:?}");
        assert!(!events.iter().any(|event| event == "unlock" || event == "open "), "{events:?}");
        let entries = controller.tray_state(1_000).entries;
        assert!(!entries.iter().find(|entry| entry.id == "lock").unwrap().enabled, "no second way to the same place");
        assert_eq!(controller.tray_model(1_000).status().code, "tray.no-vault");
    }

    #[test]
    fn target_changed_forgets_the_last_search_only_for_another_window() {
        let mut fixture = Fixture::offline();
        let controller = &mut fixture.controller;
        target(controller, "window-id");
        controller.remember_search("github".into());
        controller.target_changed("window-id".into(), "New caption".into(), "browser".into(), "browser.desktop".into(), "window".into());
        assert_eq!(controller.last_search, "github");
        assert_eq!(updates(&controller.take_effects()), ["context New caption browser browser.desktop"]);
        controller.target_changed("overlay".into(), "Tessera".into(), "Tessera".into(), "dev.panzer.tessera.Desktop".into(), "quick".into());
        assert_eq!((controller.current_target.lock().unwrap().as_str(), controller.target.as_str(), controller.last_search.as_str()), ("overlay", "window-id", "github"));
        assert!(updates(&controller.take_effects()).is_empty(), "our own window or a dialog is never the context");
        controller.target_changed("other-window".into(), "Other".into(), "editor".into(), "editor.desktop".into(), "window".into());
        assert_eq!((controller.current_target.lock().unwrap().as_str(), controller.last_search.as_str()), ("other-window", ""));
        assert_eq!(updates(&controller.take_effects()), ["context Other editor editor.desktop"]);
    }

    #[test]
    fn a_quiet_refresh_leaves_the_list_usable_and_queues_a_second_one() {
        let mut fixture = Fixture::offline();
        let controller = &mut fixture.controller;
        controller.load_entries(true);
        assert!(controller.refreshing && !controller.loading_entries);
        let effects = controller.take_effects();
        assert!(updates(&effects).is_empty());
        assert_eq!(effects.iter().filter(|effect| matches!(effect, Effect::Work(_))).count(), 1);
        controller.load_entries(true);
        assert!(controller.refresh_again);
        assert!(controller.take_effects().is_empty());
    }

    #[test]
    fn an_entry_added_elsewhere_appears_in_an_open_window() {
        let mut fixture = Fixture::unlocked();
        fixture.controller.load_entries(false);
        fixture.settle();
        let known = fixture.controller.client.entries().unwrap().0.len();
        for (added, main) in [(1, true), (2, false)] {
            fixture.controller.main.visible = main;
            fixture.controller.window.visible = !main;
            let saved = fixture._daemon.as_ref().unwrap().unlocked(&[json!({ "op": "create", "kind": "login", "fields": [{ "name": "title", "value": format!("Elsewhere {added}") }] })]);
            assert!(saved.get("ok").is_some(), "{saved}");
            fixture.controller.refresh_status();
            let events = updates(&fixture.settle());
            assert!(events.contains(&format!("entries {}", known + added)), "{events:?}");
        }
        fixture.controller.refresh_status();
        let events = updates(&fixture.settle());
        assert!(!events.iter().any(|update| update.starts_with("entries")), "nothing changed, so nothing is read again: {events:?}");
    }

    #[test]
    fn the_app_hands_over_to_a_newer_install_only_when_idle() {
        let newer = || Some("/nix/store/new/bin/tessera-desktop".to_owned());
        let handed = |controller: &mut Controller| {
            controller.hand_over_if_idle(newer());
            controller.take_effects().iter().any(|effect| matches!(effect, Effect::HandOver(_)))
        };
        let mut fixture = Fixture::offline();
        assert!(handed(&mut fixture.controller));
        assert!(fixture.controller.handing_over());
        assert!(!handed(&mut fixture.controller), "one hand-over runs at a time");
        fixture.controller.keep_running(newer().unwrap());
        assert!(!fixture.controller.handing_over());
        assert!(!handed(&mut fixture.controller), "a version that did not start is not tried again");
        fixture.controller.hand_over_if_idle(Some("/nix/store/newest/bin/tessera-desktop".to_owned()));
        assert!(fixture.controller.take_effects().iter().any(|effect| matches!(effect, Effect::HandOver(_))), "the next version is");
        let mut fixture = Fixture::offline();
        fixture.controller.hand_over_if_idle(None);
        assert!(fixture.controller.take_effects().is_empty());
        let busy: [fn(&mut Controller); 7] = [
            |controller| controller.window.visible = true,
            |controller| controller.main.visible = true,
            |controller| controller.note_editor("main".into(), true, String::new()),
            |controller| controller.typing_active = true,
            |controller| controller.pending_value = true,
            |controller| controller.reading_value = true,
            |controller| controller.clipboard_value = Some(secret("secret")),
        ];
        for (index, make_busy) in busy.into_iter().enumerate() {
            let mut fixture = Fixture::offline();
            make_busy(&mut fixture.controller);
            assert!(!handed(&mut fixture.controller), "busy state {index}");
        }
    }

    #[test]
    fn keys_are_bound_to_the_window_the_overlay_was_opened_from_and_never_go_without_one() {
        let mut fixture = Fixture::offline();
        let controller = &mut fixture.controller;
        controller.follows_windows = true;
        controller.value_generation = 1;
        controller.type_value(1, String::new(), secret("secret"), 0.0);
        let effects = controller.take_effects();
        assert!(copies(&effects).is_empty() && typed(&effects).is_empty());
        assert!(updates(&effects).last().unwrap().starts_with("typing failed false false Target window is unknown."));
        target(controller, "new-window");
        controller.type_value(1, "old-window".into(), secret("secret"), 0.0);
        let effects = controller.take_effects();
        assert!(copies(&effects).is_empty());
        assert!(effects.iter().any(|effect| matches!(effect, Effect::Type { expected, .. } if expected == "old-window")), "the keys wait for their own window");
    }

    #[test]
    fn without_window_tracking_auto_type_goes_to_the_window_that_gets_focus() {
        let mut fixture = Fixture::offline();
        let controller = &mut fixture.controller;
        controller.value_generation = 1;
        controller.type_value(1, String::new(), secret("secret"), 0.0);
        assert_eq!(typed(&controller.take_effects()), ["secret"]);
    }

    #[test]
    fn a_cancelled_action_never_reaches_the_typer() {
        let mut fixture = Fixture::offline();
        let controller = &mut fixture.controller;
        controller.value_generation = 2;
        target(controller, "window");
        controller.type_value(1, "window".into(), secret("secret"), 0.0);
        assert!(typed(&controller.take_effects()).is_empty());
    }

    #[test]
    fn a_copy_marks_the_entry_used_and_hides_the_window() {
        let mut fixture = Fixture::offline();
        let controller = &mut fixture.controller;
        let token = pending(controller);
        controller.value_fetched(token, "/Work/GitHub", "password", secret("secret"), "copy", 0.0);
        let effects = controller.take_effects();
        assert_eq!(marked(&effects), ["/Work/GitHub"]);
        assert_eq!(copies(&effects), ["secret"]);
        assert!(updates(&effects).contains(&"hide".to_owned()));
    }

    #[test]
    fn auto_type_refuses_control_characters_in_passwords_and_codes() {
        for field in ["password", "totp"] {
            let mut fixture = Fixture::offline();
            let controller = &mut fixture.controller;
            let token = pending(controller);
            controller.value_fetched(token, "/Work/GitHub", field, secret("one\ttwo\n"), "type", NOW + 30.0);
            let effects = controller.take_effects();
            assert!(updates(&effects).iter().any(|update| update.starts_with("error Auto-Type is disabled")), "{field}");
            assert!(marked(&effects).is_empty() && !updates(&effects).contains(&"hide".to_owned()), "{field}");
        }
    }

    #[test]
    fn an_expired_code_is_not_copied() {
        let mut fixture = Fixture::offline();
        let controller = &mut fixture.controller;
        let token = pending(controller);
        controller.value_fetched(token, "/Work/GitHub", "totp", secret("123456"), "copy", NOW - 1.0);
        let effects = controller.take_effects();
        assert!(copies(&effects).is_empty() && marked(&effects).is_empty());
        assert!(updates(&effects).iter().any(|update| update.starts_with("error The TOTP expired")));
        controller.copy_with_message(secret("123456"), "TOTP copied".into(), NOW - 1.0, true);
        let effects = controller.take_effects();
        assert!(copies(&effects).is_empty());
        assert!(updates(&effects)[0].contains("expired"));
    }

    #[test]
    fn showing_counts_as_activity_and_only_a_day_of_idleness_locks() {
        let mut fixture = Fixture::offline();
        fixture.clock.pass(Duration::from_secs(100));
        fixture.controller.show();
        assert_eq!(fixture.controller.last_activity, Duration::from_secs(100));
        fixture.controller.unlock(secret("password"));
        fixture.controller.take_effects();
        fixture.clock.pass(Duration::from_secs(24 * 60 * 60 - 1));
        fixture.controller.check_inactivity();
        assert!(!fixture.controller.locking);
        fixture.clock.pass(Duration::from_secs(1));
        fixture.controller.check_inactivity();
        assert!(fixture.controller.locking);
        assert_eq!(updates(&fixture.controller.take_effects()), ["loading false", "clear secrets", "hide", "status changed"], "the unlock still in flight stops its spinner");
    }

    #[test]
    fn a_wrong_password_shows_a_ticking_wait_and_clears_it_when_the_wait_ends() {
        let mut fixture = Fixture::unlocked();
        fixture.controller.take_effects();
        fixture.controller.lock();
        fixture.settle();
        fixture.controller.take_effects();
        for _ in 0..2 {
            fixture.controller.unlock(secret("wrong password"));
            fixture.settle();
            fixture.controller.take_effects();
        }
        fixture.controller.unlock(secret("wrong password"));
        let mut effects = fixture.settle();
        let shown = updates(&effects);
        assert!(shown.contains(&"throttled 5".to_owned()), "{shown:?}");
        assert!(fixture.controller.throttle_until.is_some());
        let mut seen = vec![5u32];
        loop {
            let replies: Vec<_> = effects.iter().filter_map(|effect| if let Effect::Later(delay, _) = effect { Some(*delay) } else { None }).collect();
            if replies.is_empty() {
                break;
            }
            assert_eq!(replies, [Duration::from_secs(1)]);
            fixture.clock.pass(Duration::from_secs(1));
            for reply in later(std::mem::take(&mut effects)) {
                reply(&mut fixture.controller);
            }
            effects = fixture.controller.take_effects();
            let values: Vec<u32> = effects
                .iter()
                .filter_map(|effect| if let Effect::Ui(Update::Throttled(seconds)) = effect { Some(*seconds) } else { None })
                .collect();
            for value in values {
                assert!(value < *seen.last().unwrap(), "the countdown ticks down: {:?}", seen);
                seen.push(value);
            }
        }
        assert_eq!(seen, [5, 4, 3, 2, 1, 0]);
        assert!(fixture.controller.throttle_until.is_none());
    }

    #[test]
    fn a_late_preview_answer_for_an_earlier_request_is_dropped() {
        let mut fixture = Fixture::unlocked();
        let controller = &mut fixture.controller;
        controller.take_effects();
        let xml = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures/keepassxc.xml");
        controller.preview_import("/nonexistent/first.kdbx".into(), secret(""), "".into(), 1);
        controller.preview_import(xml.to_str().unwrap().into(), secret(""), "".into(), 2);
        let effects = fixture.settle();
        let shown = updates(&effects);
        let previews: Vec<&String> = shown.iter().filter(|line| line.starts_with("import preview")).collect();
        assert_eq!(previews.len(), 1, "{shown:?}");
        assert!(previews[0].ends_with(" 2"), "{previews:?}");
        assert!(!shown.iter().any(|line| line.starts_with("import failed")), "{shown:?}");
    }

    #[test]
    fn an_import_answer_names_the_request_that_started_it() {
        let mut fixture = Fixture::unlocked();
        fixture.controller.take_effects();
        let xml = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures/keepassxc.xml");
        fixture.controller.import_file(xml.to_str().unwrap().into(), secret(""), String::new(), "folders".into(), String::new(), 5);
        let shown = updates(&fixture.settle());
        assert!(shown.iter().any(|line| line.starts_with("import done ") && line.ends_with(" 5")), "{shown:?}");
        fixture.controller.import_file("/nonexistent/in.xml".into(), secret(""), String::new(), "folders".into(), String::new(), 6);
        let shown = updates(&fixture.settle());
        assert!(shown.iter().any(|line| line.starts_with("import failed unreadable ") && line.ends_with(" 6")), "{shown:?}");
    }

    #[test]
    fn an_export_that_hits_a_locked_vault_asks_to_unlock() {
        let mut fixture = Fixture::unlocked();
        fixture.controller.take_effects();
        fixture.controller.client.lock_session();
        fixture.controller.export_file(secret(crate::testing::MASTER), "/tmp/out.tessera".into(), 1);
        let effects = fixture.settle();
        let shown = updates(&effects);
        assert!(shown.contains(&"unlock".to_owned()), "{shown:?}");
        assert!(!shown.iter().any(|line| line.starts_with("export failed")), "{shown:?}");
    }

    #[test]
    fn a_wrong_export_password_starts_the_shared_throttle() {
        let mut fixture = Fixture::unlocked();
        fixture.controller.take_effects();
        for _ in 0..2 {
            fixture.controller.export_file(secret("wrong password"), "/tmp/out.tessera".into(), 1);
            fixture.settle();
            fixture.controller.take_effects();
        }
        fixture.controller.export_file(secret("wrong password"), "/tmp/out.tessera".into(), 1);
        let effects = fixture.settle();
        let shown = updates(&effects);
        assert!(shown.contains(&"throttled 5".to_owned()), "{shown:?}");
        assert!(shown.iter().any(|line| line.starts_with("export failed throttled") && line.ends_with(" 1")), "{shown:?}");
        assert!(fixture.controller.throttle_until.is_some());
    }

    #[test]
    fn a_preview_or_export_that_cannot_start_now_is_answered() {
        let mut fixture = Fixture::offline();
        fixture.controller.take_effects();
        fixture.controller.reading_value = true;
        fixture.controller.export_file(secret(crate::testing::MASTER), "/tmp/out.tessera".into(), 7);
        fixture.controller.preview_import("/tmp/in.csv".into(), secret(""), String::new(), 8);
        let shown = updates(&fixture.settle());
        assert!(shown.contains(&"export failed busy Tessera is busy. Try again in a moment. 7".to_owned()), "{shown:?}");
        assert!(shown.contains(&"import failed busy Tessera is busy. Try again in a moment. 8".to_owned()), "{shown:?}");
    }

    #[test]
    fn an_import_undo_names_its_import_and_every_refusal_is_answered() {
        let mut fixture = Fixture::unlocked();
        fixture.controller.take_effects();
        let xml = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures/keepassxc.xml");
        fixture.controller.import_file(xml.to_str().unwrap().into(), secret(""), String::new(), "folders".into(), String::new(), 1);
        let id = fixture
            .settle()
            .into_iter()
            .find_map(|effect| if let Effect::Ui(Update::ImportDone(report, _)) = effect { Some(report.activity.to_string()) } else { None })
            .expect("the import finishes");
        let busy_line = |id: &str| format!("activity failed {id} {}", busy());

        fixture.controller.reading_value = true;
        fixture.controller.undo_preview(id.clone());
        fixture.controller.undo_import(id.clone());
        let shown = updates(&fixture.settle());
        assert_eq!(shown, [busy_line(&id), busy_line(&id)]);
        fixture.controller.reading_value = false;

        fixture.controller.undo_preview(id.clone());
        let shown = updates(&fixture.settle());
        assert!(shown.iter().any(|line| line.starts_with(&format!("undo preview {id} ")) && line.ends_with(" 0 false")), "{shown:?}");

        fixture.controller.undo_import(id.clone());
        let shown = updates(&fixture.settle());
        let undone = shown.iter().position(|line| *line == format!("import undone {id}")).expect("the undo names its import");
        let journal = shown.iter().position(|line| line.starts_with("activity ") && !line.starts_with("activity failed")).expect("the journal is reloaded");
        assert!(undone < journal, "{shown:?}");
        assert!(shown.iter().any(|line| line.starts_with("status Moved ")), "{shown:?}");

        fixture.controller.undo_preview(id.clone());
        let shown = updates(&fixture.settle());
        assert!(shown.contains(&format!("undo preview {id} 0 0 true")), "{shown:?}");

        fixture.controller.undo_preview("not-an-import".into());
        let shown = updates(&fixture.settle());
        assert!(shown.iter().any(|line| line.starts_with("activity failed not-an-import ")), "{shown:?}");
        assert!(!shown.iter().any(|line| line.starts_with("import failed")), "{shown:?}");
    }

    #[test]
    fn closing_add_a_device_while_its_listener_starts_still_turns_it_off() {
        let mut fixture = Fixture::new(Some(Daemon::start_unmanaged()));
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        fixture.controller.client.set_listen(false, Some(port), false).unwrap();
        fixture.controller.take_effects();
        fixture.controller.set_listen(true, true);
        fixture.settle();
        assert!(fixture.controller.client.listen().unwrap().enabled);
        fixture.controller.set_listen(false, true);
        fixture.settle();
        assert!(!fixture.controller.client.listen().unwrap().enabled);
        fixture.controller.set_listen(true, true);
        fixture.controller.set_listen(false, true);
        let shown = updates(&fixture.settle());
        assert!(!shown.iter().any(|line| line.starts_with("error")), "{shown:?}");
        assert!(!fixture.controller.client.listen().unwrap().enabled, "the stop sent while the start was running is not dropped");
    }

    #[test]
    fn a_vault_left_open_too_long_is_not_kept_open_by_the_first_touch() {
        for touch in [Controller::touch as fn(&mut Controller), Controller::show_unlock] {
            let mut fixture = Fixture::unlocked();
            fixture.controller.settings.lock_after = 15;
            fixture.controller.touch();
            fixture.clock.pass(Duration::from_secs(8 * 60 * 60));
            touch(&mut fixture.controller);
            let events = updates(&fixture.settle());
            assert!(events.contains(&"clear secrets".to_owned()), "{events:?}");
            assert!(!fixture.controller.client.unlocked());
        }
    }

    #[test]
    fn unlocking_and_typing_reset_the_idle_clock() {
        let mut fixture = Fixture::unlocked();
        fixture.controller.lock();
        fixture.settle();
        fixture.controller.take_effects();
        fixture.clock.pass(Duration::from_secs(5000));
        fixture.controller.unlock(secret(crate::testing::MASTER));
        fixture.settle();
        assert_eq!(fixture.controller.last_activity, fixture.clock.uptime());
        fixture.clock.pass(Duration::from_secs(30));
        fixture.controller.touch();
        assert_eq!(fixture.controller.last_activity, fixture.clock.uptime());
    }

    #[test]
    fn secrets_and_codes_are_cleared_later_and_public_values_are_not() {
        let mut fixture = Fixture::offline();
        let controller = &mut fixture.controller;
        let token = pending(controller);
        controller.value_fetched(token, "", "password", secret("secret"), "copy", 0.0);
        controller.select_sms(secret("482913"), "copy".into());
        let effects = controller.take_effects();
        assert_eq!(copies(&effects), ["secret", "482913"]);
        assert_eq!(later(effects).len(), 2, "a secret and a code each get a clearing timer");
        controller.copy_with_message(secret("public"), String::new(), 0.0, false);
        let effects = controller.take_effects();
        assert_eq!(copies(&effects), ["public"]);
        assert!(later(effects).is_empty(), "a public value stays on the clipboard");
    }

    #[test]
    fn sms_codes_are_typed_like_other_values_but_not_while_typing() {
        let mut fixture = Fixture::offline();
        let controller = &mut fixture.controller;
        controller.select_sms(secret("482913"), "copy".into());
        let effects = controller.take_effects();
        assert_eq!(copies(&effects), ["482913"]);
        assert!(updates(&effects).contains(&"hide".to_owned()) && marked(&effects).is_empty());
        controller.typing_active = true;
        controller.select_sms(secret("482913"), "type".into());
        assert!(controller.take_effects().is_empty());
    }

    #[test]
    fn a_join_link_stays_in_the_clipboard_as_long_as_it_works() {
        for (left, expected) in [(120.0, 120), (4000.0, 300), (-5.0, 1)] {
            let mut fixture = Fixture::offline();
            fixture.controller.settings.clipboard_seconds = 15;
            fixture.controller.copy_link(secret("tessera://pair"), "Link copied.".into(), NOW + left);
            let effects = fixture.controller.take_effects();
            let delays: Vec<u64> = effects.iter().filter_map(|effect| if let Effect::Later(delay, _) = effect { Some(delay.as_secs()) } else { None }).collect();
            assert_eq!((copies(&effects), delays), (vec!["tessera://pair".to_owned()], vec![expected]));
        }
    }

    #[test]
    fn the_clipboard_is_cleared_once_and_never_by_an_older_timer() {
        let mut fixture = Fixture::offline();
        let controller = &mut fixture.controller;
        controller.copy_with_message(secret("first"), String::new(), 0.0, true);
        let first = later(controller.take_effects());
        controller.copy_with_message(secret("second"), String::new(), 0.0, true);
        let second = later(controller.take_effects());
        for reply in first {
            reply(controller);
        }
        assert!(cleared(&controller.take_effects()).is_empty(), "the timer of the first copy leaves the second alone");
        for reply in second {
            reply(controller);
        }
        assert_eq!(cleared(&controller.take_effects()), ["second"]);
        controller.clear_clipboard();
        assert!(cleared(&controller.take_effects()).is_empty());
    }

    #[test]
    fn only_secrets_are_cleared_from_the_clipboard() {
        let mut fixture = Fixture::offline();
        let controller = &mut fixture.controller;
        controller.copy_with_message(secret("octocat"), String::new(), 0.0, false);
        let effects = controller.take_effects();
        assert_eq!(copies(&effects), ["octocat"]);
        assert!(later(effects).is_empty(), "a username is not cleared after a timeout");
        assert!(controller.clipboard().is_none());
        controller.copy_with_message(secret("secret"), String::new(), 0.0, true);
        let effects = controller.take_effects();
        assert_eq!(later(effects).len(), 1);
        assert_eq!(controller.clipboard().map(|value| value.to_string()), Some("secret".to_owned()));
    }

    #[test]
    fn a_refused_auto_type_offers_copy_and_copies_only_when_the_user_asks() {
        let mut fixture = Fixture::offline();
        let controller = &mut fixture.controller;
        controller.typing_active = true;
        controller.typing_value = Some((secret("secret"), true));
        controller.typing_done(Err(crate::platform::TypeFailure::offer("Auto-Type was not allowed. Copy the value instead.".into())));
        let effects = controller.take_effects();
        assert!(copies(&effects).is_empty(), "nothing reaches the clipboard on its own");
        assert!(!effects.iter().any(|effect| matches!(effect, Effect::Notify(_))));
        assert_eq!(updates(&effects).last().unwrap(), "typing failed true true Auto-Type was not allowed. Copy the value instead.");
        controller.accept_copy_offer();
        let effects = controller.take_effects();
        assert_eq!(copies(&effects), ["secret"]);
        assert_eq!(updates(&effects), ["withdraw copy"], "the overlay stays to confirm the copy");
        assert_eq!(later(effects).len(), 1, "the copied secret is cleared like any other");
        controller.accept_copy_offer();
        assert!(copies(&controller.take_effects()).is_empty(), "an offer is used once");

        controller.typing_active = true;
        controller.typing_value = Some((secret("secret"), true));
        controller.typing_done(Err(crate::platform::TypeFailure::offer("Auto-Type was not allowed. Copy the value instead.".into())));
        controller.take_effects();
        controller.lock();
        assert!(updates(&controller.take_effects()).contains(&"withdraw copy".to_owned()));
        controller.accept_copy_offer();
        assert!(copies(&controller.take_effects()).is_empty(), "locking takes the offer back");

        controller.typing_active = true;
        controller.typing_value = Some((secret("secret"), true));
        controller.typing_done(Err(crate::platform::TypeFailure::stop("Window changed during Auto-Type. Typing stopped.".into())));
        let effects = controller.take_effects();
        assert_eq!(updates(&effects).last().unwrap(), "typing failed false false Window changed during Auto-Type. Typing stopped.");
        controller.accept_copy_offer();
        assert!(copies(&controller.take_effects()).is_empty(), "a failure without an offer keeps no secret");

        let offered = |controller: &mut Controller| {
            controller.typing_active = true;
            controller.typing_value = Some((secret("old secret"), true));
            controller.typing_done(Err(crate::platform::TypeFailure::offer("Auto-Type was not allowed. Copy the value instead.".into())));
            controller.take_effects();
        };
        offered(controller);
        controller.select_sms(secret("123456"), "copy".into());
        assert!(updates(&controller.take_effects()).contains(&"withdraw copy".to_owned()), "the next value action takes the offer back");
        controller.accept_copy_offer();
        assert!(copies(&controller.take_effects()).is_empty());
        offered(controller);
        controller.failed("The entry could not be saved.");
        assert!(updates(&controller.take_effects()).contains(&"withdraw copy".to_owned()), "an unrelated error takes the offer back");
        controller.accept_copy_offer();
        assert!(copies(&controller.take_effects()).is_empty(), "the old secret is never copied next to another error");
        controller.typing_active = true;
        controller.typing_done(Err(crate::platform::TypeFailure::stop(String::new())));
        assert!(!updates(&controller.take_effects()).iter().any(|update| update.starts_with("typing failed")), "a cancelled typing says nothing");
    }

    #[test]
    fn opening_tessera_over_its_own_window_forgets_the_old_target() {
        let mut fixture = Fixture::offline();
        let controller = &mut fixture.controller;
        controller.follows_windows = true;
        controller.target_changed("browser".into(), "GitHub".into(), "firefox".into(), "firefox".into(), "window".into());
        controller.target_changed("main".into(), "Tessera".into(), "tessera".into(), "dev.panzer.tessera.Desktop".into(), "own".into());
        controller.take_effects();
        controller.show();
        let effects = controller.take_effects();
        assert!(updates(&effects).contains(&"context   ".to_owned()), "{:?}", updates(&effects));
        controller.value_generation = 1;
        controller.typing_value = Some((secret("secret"), true));
        controller.type_value(1, controller.target.clone(), secret("secret"), 0.0);
        let effects = controller.take_effects();
        assert!(typed(&effects).is_empty() && copies(&effects).is_empty());
        assert_eq!(updates(&effects).last().unwrap(), "typing failed true true Target window is unknown. Auto-Type stopped; nothing was copied.");

        controller.window.visible = true;
        controller.target_changed("browser".into(), "GitHub".into(), "firefox".into(), "firefox".into(), "window".into());
        controller.target_changed("overlay".into(), "Tessera".into(), "tessera".into(), "dev.panzer.tessera.Desktop".into(), "quick".into());
        controller.show_unlock();
        assert_eq!(controller.target, "browser", "a shortcut pressed while the overlay is open keeps the target");
    }

    #[test]
    fn a_pointer_on_the_desktop_a_panel_or_between_windows_never_makes_the_overlay_forget_the_window() {
        for kind in ["none", "desktop", "panel", "other", "permission", "quick"] {
            let mut fixture = Fixture::offline();
            let controller = &mut fixture.controller;
            controller.follows_windows = true;
            target(controller, "browser");
            controller.target_changed(String::new(), String::new(), String::new(), String::new(), kind.into());
            controller.show();
            assert_eq!(controller.target, "browser", "{kind}");
        }
    }

    #[test]
    fn the_window_is_held_for_typing_only_and_from_before_the_overlay_closes() {
        let mut fixture = Fixture::offline();
        let controller = &mut fixture.controller;
        controller.follows_windows = true;
        target(controller, "browser");
        for (action, held) in [("type", vec!["browser"]), ("copy", vec![])] {
            controller.window = Window { visible: true, active: true, status: String::new() };
            let token = pending(controller);
            controller.value_fetched(token, "/Work/GitHub", "password", secret("secret"), action, 0.0);
            let effects = controller.take_effects();
            let holds: Vec<&str> = effects.iter().filter_map(|effect| if let Effect::HoldFocus(window) = effect { Some(window.as_str()) } else { None }).collect();
            assert_eq!(holds, held, "{action}");
            let hold = effects.iter().position(|effect| matches!(effect, Effect::HoldFocus(_)));
            let hide = effects.iter().position(|effect| matches!(effect, Effect::Ui(Update::Hide)));
            assert!(hold.is_none_or(|hold| hide.is_some_and(|hide| hold < hide)), "the desktop asks as soon as the overlay is gone");
        }
        controller.typing_done(Ok(()));
        assert!(controller.take_effects().iter().any(|effect| matches!(effect, Effect::ReleaseFocus)), "the hold ends with the typing");
    }

    #[test]
    fn a_stopped_auto_type_names_the_window_it_expected() {
        let mut fixture = Fixture::offline();
        let controller = &mut fixture.controller;
        controller.window.visible = true;
        controller.follows_windows = true;
        controller.target_changed("login".into(), " Sign in - Acme ".into(), "browser".into(), "browser.desktop".into(), "window".into());
        let token = pending(controller);
        controller.value_fetched(token, "/Work/Acme", "password", secret("secret"), "type", 0.0);
        let effects = controller.take_effects();
        controller.target_changed("editor".into(), "Notes".into(), "editor".into(), "editor.desktop".into(), "window".into());
        controller.take_effects();
        for reply in later(effects) {
            reply(controller);
        }
        assert_eq!(typed(&controller.take_effects()), ["secret"]);
        controller.typing_done(Err(crate::platform::TypeFailure::window_changed()));
        assert_eq!(updates(&controller.take_effects()).last().unwrap(), "typing failed true true “Sign in - Acme” lost the focus during Auto-Type. Typing stopped.");
    }

    #[test]
    fn auto_type_hides_the_overlay_and_never_leaves_it_busy() {
        let mut fixture = Fixture::offline();
        let controller = &mut fixture.controller;
        controller.window.visible = true;
        controller.follows_windows = true;
        target(controller, "browser");
        let token = pending(controller);
        controller.value_fetched(token, "/Work/GitHub", "password", secret("secret"), "type", 0.0);
        let effects = controller.take_effects();
        assert_eq!(updates(&effects), ["loading false", "hide"]);
        target(controller, "editor");
        for reply in later(effects) {
            reply(controller);
        }
        let effects = controller.take_effects();
        assert!(effects.iter().any(|effect| matches!(effect, Effect::Type { expected, .. } if expected == "browser")), "a window that comes forward meanwhile does not become the target");
        controller.typing_done(Err(crate::platform::TypeFailure::window_changed()));
        assert!(!controller.typing_active, "a refusal frees the overlay");
        assert!(updates(&controller.take_effects()).iter().any(|update| update.starts_with("typing failed true true")));

        let token = pending(controller);
        controller.value_fetched(token, "/Work/GitHub", "totp", secret("123456"), "type", fixture.clock.wall() + 30.0);
        let effects = controller.take_effects();
        fixture.clock.pass(Duration::from_secs(31));
        let controller = &mut fixture.controller;
        for reply in later(effects) {
            reply(controller);
        }
        assert!(!controller.typing_active);
        assert!(updates(&controller.take_effects()).iter().any(|update| update.starts_with("typing failed false false The TOTP expired.")));
    }

    #[test]
    fn a_shortcut_set_by_the_system_configuration_is_bound_but_never_changed() {
        let directory = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        let client = Client::new(cache.path().join("missing.sock"));
        let settings = Settings { shortcut: "Meta+Alt+K".into(), shortcut_managed: true, ..Settings::default() };
        let mut controller =
            Controller::with_settings(Arc::new(client), Arc::new(WebsiteIcons::new(cache.path())), Box::new(FakeClock::at(NOW)), settings, directory.path().to_path_buf());
        controller.shortcut_backend = shortcuts::Backend::Portal;
        controller.apply_shortcut();
        assert_eq!(bound(&controller.take_effects()), [Some("Meta+Alt+K".to_owned())]);
        controller.shortcut_changed(controller.shortcut_generation, shortcuts::Status::Unbound(shortcuts::Reason::Conflict));
        assert_eq!((controller.shortcut_state.as_str(), controller.shortcut_reason.as_str()), ("off", "conflict"));
        controller.set_shortcut("Super+Shift+P".into());
        assert!(bound(&controller.take_effects()).is_empty(), "the configuration keeps its shortcut");
        assert_eq!(controller.settings.shortcut, "Meta+Alt+K");
        controller.set_shortcut("Meta+Alt+K".into());
        assert_eq!(bound(&controller.take_effects()), [Some("Meta+Alt+K".to_owned())], "Try again binds the configured shortcut once more");
    }

    #[test]
    fn a_portal_shortcut_is_asked_once_and_the_answer_is_remembered() {
        let directory = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        let started = |consent: &str| {
            let client = Client::new(cache.path().join("missing.sock"));
            let settings = Settings { shortcut_consent: consent.to_owned(), ..Settings::default() };
            let mut controller =
                Controller::with_settings(Arc::new(client), Arc::new(WebsiteIcons::new(cache.path())), Box::new(FakeClock::at(NOW)), settings, directory.path().to_path_buf());
            controller.shortcut_backend = shortcuts::Backend::Portal;
            controller.apply_shortcut();
            controller
        };
        let status = |controller: &mut Controller, status| controller.shortcut_changed(controller.shortcut_generation, status);
        let mut controller = started("unasked");
        assert_eq!(bound(&controller.take_effects()), [None], "a first start never opens the desktop's shortcut dialog by itself");
        assert_eq!((controller.shortcut_state.as_str(), controller.shortcut_reason.as_str()), ("off", "unasked"), "nothing has failed before anybody asked");
        controller.set_shortcut(settings::DEFAULT_SHORTCUT.into());
        assert_eq!(bound(&controller.take_effects()), [Some(settings::DEFAULT_SHORTCUT.to_owned())], "the dialog opens once the person chooses the shortcut");
        assert!(controller.settings.shortcut_chosen);
        assert_eq!((controller.shortcut_state.as_str(), controller.settings.shortcut_consent.as_str()), ("pending", "asked"));
        controller.apply_shortcut();
        assert!(bound(&controller.take_effects()).is_empty(), "no second dialog while the first waits");
        status(&mut controller, shortcuts::Status::Unbound(shortcuts::Reason::Declined));
        assert_eq!((controller.shortcut_state.as_str(), controller.shortcut_reason.as_str()), ("off", "declined"));
        assert_eq!(started(&controller.settings.shortcut_consent).take_effects().iter().filter_map(|effect| if let Effect::BindShortcut { shortcut, .. } = effect { Some(shortcut.clone()) } else { None }).collect::<Vec<_>>(), [None], "a declined shortcut is not asked again on start");

        controller.set_shortcut(settings::DEFAULT_SHORTCUT.into());
        assert_eq!(bound(&controller.take_effects()), [Some(settings::DEFAULT_SHORTCUT.to_owned())], "asking again is the user's choice");
        let stale = controller.shortcut_generation - 1;
        controller.shortcut_changed(stale, shortcuts::Status::Unbound(shortcuts::Reason::Failed));
        assert_eq!(controller.shortcut_state, "pending", "an answer to an older request is ignored");
        status(&mut controller, shortcuts::Status::Bound("Press <Shift><Super>p".into()));
        assert_eq!((controller.shortcut_state.as_str(), controller.shortcut_active.as_str()), ("bound", "Super+Shift+P"), "the desktop's text is shown in our spelling");
        assert_eq!(controller.settings.shortcut_consent, "granted");
        assert_eq!(bound(&started("granted").take_effects()), [Some(settings::DEFAULT_SHORTCUT.to_owned())], "a granted shortcut binds quietly on start");

        let mut interrupted = started("asked");
        assert_eq!(bound(&interrupted.take_effects()), [None], "a dialog left unanswered is not shown again on its own");
        assert_eq!((interrupted.shortcut_state.as_str(), interrupted.shortcut_reason.as_str()), ("off", "unanswered"));
        status(&mut controller, shortcuts::Status::Unbound(shortcuts::Reason::NoKeys));
        assert_eq!((controller.shortcut_state.as_str(), controller.shortcut_reason.as_str(), controller.settings.shortcut_consent.as_str()), ("off", "nokeys", "granted"));
        status(&mut controller, shortcuts::Status::Unbound(shortcuts::Reason::Failed));
        assert_eq!(controller.settings.shortcut_consent, "requested", "a desktop error is not taken for an unanswered dialog");
        assert_eq!(bound(&started(&controller.settings.shortcut_consent).take_effects()), [Some(settings::DEFAULT_SHORTCUT.to_owned())], "the next start tries again");
    }

    #[test]
    fn a_shortcut_without_a_desktop_service_is_shown_as_manual() {
        let mut fixture = Fixture::offline();
        let controller = &mut fixture.controller;
        controller.shortcut_backend = shortcuts::Backend::Manual;
        controller.apply_shortcut();
        assert_eq!(bound(&controller.take_effects()), [None]);
        assert_eq!(controller.shortcut_state, "manual");
        controller.shortcut_backend = shortcuts::Backend::System;
        controller.set_shortcut("Ctrl+Alt+K".into());
        assert_eq!(bound(&controller.take_effects()), [Some("Ctrl+Alt+K".to_owned())]);
        controller.shortcut_changed(controller.shortcut_generation, shortcuts::Status::Unbound(shortcuts::Reason::Conflict));
        assert_eq!((controller.shortcut_state.as_str(), controller.shortcut_reason.as_str()), ("off", "conflict"));
        assert_eq!(controller.settings.shortcut_consent, "unasked", "X11 grabs need no consent");
    }

    #[test]
    fn locking_clears_secrets_and_the_clipboard_and_ignores_late_answers() {
        let mut fixture = Fixture::offline();
        let controller = &mut fixture.controller;
        controller.copy_with_message(secret("secret"), String::new(), 0.0, true);
        controller.take_effects();
        controller.edit_entry("/Mail".into());
        let edit = controller.take_effects();
        controller.lock();
        let effects = controller.take_effects();
        assert_eq!(cleared(&effects), ["secret"]);
        assert_eq!(updates(&effects), ["loading false", "clear secrets", "unlock", "status changed"], "the edit still loading stops its spinner");
        assert!(controller.locking);
        for effect in edit {
            if let Effect::Work(work) = effect {
                let replies = Mutex::new(Vec::new());
                work(&|reply| replies.lock().unwrap().push(reply));
                for reply in replies.into_inner().unwrap() {
                    reply(controller);
                }
            }
        }
        assert!(updates(&controller.take_effects()).is_empty(), "the edit answer of the old session is dropped");
    }

    #[test]
    fn a_queued_code_refresh_waits_for_the_current_read() {
        let mut fixture = Fixture::offline();
        let controller = &mut fixture.controller;
        controller.reading_value = true;
        controller.details_path = "/Work/GitHub".into();
        controller.load_details("/Work/GitHub".into(), true, true, 30);
        assert!(controller.details_refresh_pending);
        assert!(controller.take_effects().is_empty());
        controller.details_generation = 2;
        controller.details_path = "/Work/New".into();
        controller.details_answered(1, "/Work/Old".into(), true, Ok((Vec::new(), Vec::new(), secret("123456"), NOW + 30.0)));
        assert!(controller.reading_value);
        assert!(controller.take_effects().is_empty());
    }

    #[test]
    fn devices_asked_for_while_another_page_loads_are_answered_after_it() {
        let mut fixture = Fixture::unlocked();
        fixture.controller.load_browsers();
        fixture.controller.load_devices();
        let effects = fixture.settle();
        assert_eq!(screens(&effects, "browsers"), [json!([])]);
        assert_eq!(screens(&effects, "devices").len(), 1);
        assert_eq!(screens(&effects, "devices")[0][0]["this"], true);
    }

    #[test]
    fn a_closed_step_is_remembered_until_the_steps_are_shown_again() {
        let mut fixture = Fixture::unlocked();
        fixture.controller.close_step("phone".into());
        fixture.controller.close_step("phone".into());
        fixture.controller.close_step("dance".into());
        assert_eq!(fixture.controller.settings.closed_steps, ["phone"]);
        fixture.controller.show_setup();
        assert!(fixture.controller.settings.closed_steps.is_empty());
    }

    #[test]
    fn browser_requests_are_polled_quietly_and_answered_by_their_code() {
        let mut fixture = Fixture::unlocked();
        let asked = fixture._daemon.as_ref().unwrap().request(&[json!({ "op": "browser-pair", "name": "Firefox", "token": "abcdefghijklmnopqrstuvwxyz0123456789ABCDEFG" })]);
        let code = asked["ok"]["code"].as_str().unwrap().to_owned();
        fixture.controller.load_browser_requests();
        fixture.controller.load_browser_requests();
        let effects = fixture.settle();
        assert_eq!(updates(&effects), ["screen browserRequests"], "one poll at a time, without a spinner or status text");
        assert_eq!(screens(&effects, "browserRequests"), [json!([{ "code": code, "name": "Firefox" }])]);

        fixture.controller.answer_browser(code.clone(), true);
        let effects = fixture.settle();
        assert_eq!(screens(&effects, "browserAnswer"), [json!({ "code": code, "allow": true })]);
        fixture.controller.answer_browser(code.clone(), false);
        let effects = fixture.settle();
        assert_eq!(
            screens(&effects, "browserAnswer"),
            [json!({ "code": code, "allow": false, "error": "This pairing request has expired. Ask again from the browser." })]
        );

        fixture.controller.load_browsers();
        let listed = screens(&fixture.settle(), "browsers");
        assert_eq!(listed[0][0]["name"], "Firefox");
        let id = listed[0][0]["id"].as_str().unwrap().to_owned();
        fixture.controller.remove_browser(id.clone());
        let effects = fixture.settle();
        assert_eq!(screens(&effects, "browserRemoved"), [json!({ "id": id })]);
        assert_eq!(screens(&effects, "browsers"), [json!([])], "the list reloads after a removal");
    }

    #[test]
    fn a_queued_history_load_runs_when_a_value_read_ends() {
        let mut fixture = Fixture::unlocked();
        let client = fixture.controller.client.clone();
        let path = client
            .save_entry(&json!({ "kind": "login", "title": "Mail", "values": { "username": "me", "password": "secret" } }))
            .unwrap();
        fixture.controller.value_generation = 4;
        fixture.controller.pending_value = true;
        fixture.controller.reading_value = true;
        fixture.controller.load_history(path.clone());
        assert!(fixture.controller.pending_screens.contains(&PendingScreen::History(path.clone())));
        fixture.controller.value_failed(4, Failure::from("No value"));
        let effects = fixture.settle();
        let shown = updates(&effects);
        assert!(shown.iter().any(|update| update == "screen history"), "{shown:?}");
        assert!(fixture.controller.pending_screens.is_empty(), "the queued history request ran");
    }

    #[test]
    fn a_details_request_made_during_a_value_read_runs_after_it() {
        let mut fixture = Fixture::unlocked();
        let client = fixture.controller.client.clone();
        let path = client
            .save_entry(&json!({ "kind": "login", "title": "Mail", "values": { "username": "me", "password": "secret" } }))
            .unwrap();
        fixture.controller.value_generation = 7;
        fixture.controller.pending_value = true;
        fixture.controller.reading_value = true;
        fixture.controller.load_details(path.clone(), false, false, 30);
        assert!(fixture.controller.pending_details.is_some());
        fixture.controller.value_failed(7, Failure::from("No value"));
        let effects = fixture.settle();
        let shown = updates(&effects);
        assert!(shown.iter().any(|update| update == &format!("details {path}")), "{shown:?}");
        assert!(fixture.controller.pending_details.is_none());
    }

    #[test]
    fn a_details_request_made_while_the_entries_load_runs_after_them() {
        let mut fixture = Fixture::unlocked();
        let client = fixture.controller.client.clone();
        let path = client
            .save_entry(&json!({ "kind": "login", "title": "Mail", "values": { "username": "me", "password": "secret" } }))
            .unwrap();
        fixture.controller.load_entries(false);
        assert!(fixture.controller.loading_entries);
        fixture.controller.load_details(path.clone(), false, false, 30);
        let effects = fixture.settle();
        let shown = updates(&effects);
        let entries = shown.iter().position(|update| update.starts_with("entries ")).expect("the entries load");
        let details = shown.iter().position(|update| update == &format!("details {path}")).expect("the queued details load");
        assert!(entries < details, "{shown:?}");
        assert!(fixture.controller.pending_details.is_none());
    }

    #[test]
    fn selecting_another_entry_drops_the_queued_history_of_the_previous_one() {
        let mut fixture = Fixture::offline();
        let controller = &mut fixture.controller;
        controller.reading_value = true;
        controller.load_history("/Work/Old".into());
        controller.load_history("/Work/New".into());
        controller.load_details("/Work/New".into(), false, false, 30);
        assert!(!controller.pending_screens.contains(&PendingScreen::History("/Work/Old".into())), "the old entry's history is not loaded");
        assert!(controller.pending_screens.contains(&PendingScreen::History("/Work/New".into())), "the shown entry's history still loads");
    }

    #[test]
    fn a_failed_history_load_reports_an_error_screen() {
        let mut fixture = Fixture::unlocked();
        fixture.controller.load_history("not a path".into());
        let effects = fixture.settle();
        let shown = updates(&effects);
        assert!(shown.iter().any(|update| update == "screen history"), "{shown:?}");
        let data = effects
            .iter()
            .find_map(|effect| match effect {
                Effect::Ui(Update::Screen { screen, data }) if *screen == "history" => Some(serde_json::from_str::<Value>(data).unwrap()),
                _ => None,
            })
            .unwrap();
        assert_eq!(data["path"], "not a path", "the error names the entry it belongs to: {data}");
        assert!(data["error"].as_str().is_some_and(|error| !error.is_empty()), "{data}");
        assert!(shown.iter().all(|update| !update.starts_with("error ")), "the history screen shows the error itself: {shown:?}");
    }

    #[test]
    fn a_failed_editor_load_reports_an_error_screen() {
        let mut fixture = Fixture::offline();
        fixture.controller.edit_entry("/Work/Missing".into());
        let effects = fixture.settle();
        let shown = updates(&effects);
        assert!(shown.iter().any(|update| update == "screen editorError"), "{shown:?}");
        assert!(!fixture.controller.reading_value, "the editor read is no longer in flight");
    }

    #[test]
    fn a_failed_details_load_reports_an_error_screen() {
        let mut fixture = Fixture::unlocked();
        let client = fixture.controller.client.clone();
        let path = client
            .save_entry(&json!({ "kind": "note", "title": "Note", "values": { "notes": "text" } }))
            .unwrap();
        fixture.controller.load_details(path.clone(), false, false, 30);
        fixture.settle();
        let token = fixture.controller.details_generation;
        fixture.controller.details_answered(token, path.clone(), false, Err(Failure::from("The Tessera daemon is not running")));
        let effects = fixture.controller.take_effects();
        let shown = updates(&effects);
        assert!(shown.iter().any(|update| update == "screen detailsError"), "{shown:?}");
        assert!(shown.contains(&"loading false".to_owned()), "the failed load stops the busy state: {shown:?}");
        let data = effects
            .iter()
            .find_map(|effect| match effect {
                Effect::Ui(Update::Screen { screen, data }) if *screen == "detailsError" => Some(data.clone()),
                _ => None,
            })
            .unwrap();
        assert!(data.contains("The Tessera daemon is not running") && data.contains(&path), "{data}");
        assert!(!fixture.controller.reading_value);
    }

    #[test]
    fn a_failed_code_refresh_retries_once() {
        let mut fixture = Fixture::unlocked();
        let client = fixture.controller.client.clone();
        let path = client
            .save_entry(&json!({ "kind": "note", "title": "Note", "values": { "notes": "text" } }))
            .unwrap();
        fixture.controller.load_details(path.clone(), false, false, 30);
        fixture.settle();
        let token = fixture.controller.details_generation;
        fixture.controller.details_answered(token, path.clone(), true, Err(Failure::from("The Tessera daemon is not running")));
        let effects = fixture.controller.take_effects();
        assert!(updates(&effects).iter().all(|update| !update.starts_with("error ")), "{:?}", updates(&effects));
        assert!(fixture.controller.details_retry && fixture.controller.details_refresh_pending);
        let replies = later(effects);
        assert_eq!(replies.len(), 1, "one delayed retry is scheduled");
        for reply in replies {
            reply(&mut fixture.controller);
        }
        let retried = fixture.settle();
        assert!(updates(&retried).iter().any(|update| update.starts_with("details totp ")), "{:?}", updates(&retried));
        assert!(!fixture.controller.details_retry, "the retry happens once");
    }

    #[test]
    fn the_editor_qr_answer_goes_only_to_the_editor_that_asked() {
        let mut fixture = Fixture::offline();
        let controller = &mut fixture.controller;
        controller.note_editor("main".into(), true, "/Work/GitHub".into());
        controller.note_editor("quick".into(), true, "/Personal/Mail".into());
        controller.capture_editor_totp("quick".into(), "/Work/GitHub".into(), "Mail".into(), String::new());
        assert!(controller.take_effects().is_empty(), "only an open editor scans the screen");
        controller.capture_editor_totp("main".into(), "/Work/GitHub".into(), "GitHub".into(), String::new());
        let effects = controller.take_effects();
        assert_eq!(updates(&effects), ["loading true", "hide", "main hide"], "the window does not cover the code");
        assert!(controller.editor_qr_active);
        controller.capture_editor_totp("main".into(), "/Work/GitHub".into(), "GitHub".into(), String::new());
        assert!(controller.take_effects().is_empty(), "one capture at a time");
        let uri = "otpauth://totp/GitHub%3Aoctocat?secret=JBSWY3DPEHPK3PXP&issuer=GitHub".to_owned();
        controller.editor_totp_captured(controller.editor_qr_generation, Ok(uri.clone()));
        assert!(!controller.editor_qr_active && !controller.reading_value);
        let shown = updates(&controller.take_effects());
        assert_eq!(shown, [format!("editor totp main /Work/GitHub {uri} false")], "the editor saves or explains, no review prompt from here");
        assert!(shown.iter().all(|update| !update.contains("quick")));
        controller.note_editor("quick".into(), false, String::new());
        controller.note_editor("main".into(), false, String::new());
    }

    #[test]
    fn the_main_window_comes_back_after_reading_the_screen() {
        let mut fixture = Fixture::offline();
        let controller = &mut fixture.controller;
        controller.main.visible = true;
        controller.main.section = "passwords".into();
        controller.note_editor("main".into(), true, "/Work/GitHub".into());
        controller.capture_editor_totp("main".into(), "/Work/GitHub".into(), "GitHub".into(), String::new());
        controller.take_effects();
        controller.editor_totp_captured(controller.editor_qr_generation, Err("No QR code was found.".into()));
        assert_eq!(updates(&controller.take_effects()), ["main passwords", "error No QR code was found."]);
        controller.note_editor("quick".into(), true, "/Work/GitHub".into());
        controller.capture_editor_totp("quick".into(), "/Work/GitHub".into(), "GitHub".into(), String::new());
        assert_eq!(updates(&controller.take_effects()), ["loading true", "hide"], "the quick window leaves the main one alone");
        controller.note_editor("quick".into(), false, String::new());
        controller.note_editor("main".into(), false, String::new());
    }

    #[test]
    fn replacing_a_saved_code_reports_both_account_names_first() {
        let mut fixture = Fixture::offline();
        let controller = &mut fixture.controller;
        controller.note_editor("main".into(), true, "/Work/Google".into());
        let old = "otpauth://totp/Google:old@example.com?secret=JBSWY3DPEHPK3PXP&issuer=Google";
        controller.capture_editor_totp("main".into(), "/Work/Google".into(), "Google".into(), old.into());
        controller.take_effects();
        let uri = "otpauth://totp/Google%3Anew%40example.com?secret=KRSXG5DSMRVXIZLT&issuer=Google".to_owned();
        controller.editor_totp_captured(controller.editor_qr_generation, Ok(uri.clone()));
        let shown = updates(&controller.take_effects());
        assert_eq!(shown, [format!("editor totp main /Work/Google {uri} true")]);
        controller.note_editor("main".into(), false, String::new());
    }

    #[test]
    fn keeping_the_old_code_discards_the_pending_capture() {
        let mut fixture = Fixture::unlocked();
        fixture.controller.note_editor("main".into(), true, String::new());
        fixture.controller.capture_editor_totp("main".into(), String::new(), "Mail".into(), "otpauth://totp/Mail:old?secret=JBSWY3DPEHPK3PXP&issuer=Mail".into());
        fixture.controller.take_effects();
        let fresh = "otpauth://totp/Mail:new?secret=KRSXG5DSMRVXIZLT&issuer=Mail".to_owned();
        fixture.controller.editor_totp_captured(fixture.controller.editor_qr_generation, Ok(fresh));
        fixture.controller.take_effects();
        fixture.controller.discard_editor_totp("main".into(), String::new());
        fixture.controller.note_editor("main".into(), false, String::new());
        let shown = updates(&fixture.controller.take_effects());
        assert!(shown.iter().all(|update| !update.starts_with("totp offer")), "{shown:?}");
    }

    #[test]
    fn codes_scanned_in_both_windows_are_kept_apart_and_both_survive_a_lock() {
        let mut fixture = Fixture::unlocked();
        let uri = |name: &str, secret: &str| format!("otpauth://totp/{name}:user?secret={secret}&issuer={name}");
        fixture.controller.note_editor("main".into(), true, String::new());
        fixture.controller.scanned_editor_totp("main".into(), String::new(), "Mail".into(), String::new(), uri("Mail", "JBSWY3DPEHPK3PXP"));
        fixture.settle();
        fixture.controller.note_editor("quick".into(), true, "/bank".into());
        fixture.controller.scanned_editor_totp("quick".into(), "/bank".into(), "Bank".into(), uri("Bank", "KRSXG5DSMRVXIZLT"), uri("Bank", "GEZDGNBVGY3TQOJQ"));
        fixture.settle();
        fixture.controller.discard_editor_totp("quick".into(), "/bank".into());
        fixture.controller.lock();
        fixture.settle();
        fixture.controller.unlock(secret(crate::testing::MASTER));
        let shown = updates(&fixture.settle());
        let offers: Vec<&String> = shown.iter().filter(|update| update.starts_with("totp offer ")).collect();
        assert_eq!(offers.len(), 1, "{shown:?}");
        assert!(offers[0].contains("JBSWY3DPEHPK3PXP"), "the code of the main editor is still there: {offers:?}");
    }

    #[test]
    fn several_scanned_codes_are_offered_one_after_the_other() {
        let mut fixture = Fixture::unlocked();
        for (name, secret) in [("Mail", "JBSWY3DPEHPK3PXP"), ("Bank", "KRSXG5DSMRVXIZLT")] {
            fixture.controller.import_totp(&format!("otpauth://totp/{name}:user?secret={secret}&issuer={name}"));
        }
        let first = updates(&fixture.settle());
        assert_eq!(first.iter().filter(|update| update.starts_with("totp offer ")).count(), 1, "{first:?}");
        fixture.controller.reject_totp_offer();
        let second = updates(&fixture.settle());
        assert!(second.iter().any(|update| update.starts_with("totp offer ") && update.contains("KRSXG5DSMRVXIZLT")), "{second:?}");
    }

    #[test]
    fn a_capture_whose_editor_switched_entries_is_offered_again_not_applied_elsewhere() {
        let mut fixture = Fixture::unlocked();
        let client = fixture.controller.client.clone();
        let google = client
            .save_entry(&json!({ "kind": "login", "title": "Google", "values": { "username": "work@example.com", "password": "secret", "urls": "https://accounts.google.com" } }))
            .unwrap();
        fixture.controller.note_editor("main".into(), true, "/Work/Old".into());
        fixture.controller.note_editor("quick".into(), true, "/Personal/Mail".into());
        fixture.controller.capture_editor_totp("main".into(), "/Work/Old".into(), "Google".into(), String::new());
        fixture.controller.take_effects();
        fixture.controller.note_editor("main".into(), true, "/Work/Other".into());
        let uri = "otpauth://totp/Google:work%40example.com?secret=JBSWY3DPEHPK3PXP&issuer=Google".to_owned();
        fixture.controller.editor_totp_captured(fixture.controller.editor_qr_generation, Ok(uri.clone()));
        let effects = fixture.settle();
        let shown = updates(&effects);
        assert!(shown.iter().all(|update| !update.starts_with("editor totp")), "{shown:?}");
        assert!(shown.contains(&"main passwords".to_owned()), "{shown:?}");
        let offer = shown.iter().find(|update| update.starts_with("totp offer ")).expect("an offer is shown");
        let payload: Value = serde_json::from_str(offer.trim_start_matches("totp offer ")).unwrap();
        assert_eq!(payload["existing"], true);
        assert_eq!(payload["title"], "Google");
        assert_eq!(payload["replace"], false);
        assert_eq!(payload["newAccount"], "work@example.com");
        fixture.controller.accept_totp_offer();
        let saved = fixture.settle();
        assert!(updates(&saved).contains(&format!("saved open main {google}")));
        assert!(fixture.controller.client.value(&google, "totpUri").unwrap().contains("JBSWY3DPEHPK3PXP"));
        fixture.controller.note_editor("quick".into(), false, String::new());
    }

    #[test]
    fn a_capture_without_a_matching_entry_creates_an_entry_named_after_the_code() {
        let mut fixture = Fixture::unlocked();
        fixture.controller.import_totp("otpauth://totp/Google:new%40example.com?secret=JBSWY3DPEHPK3PXP&issuer=Google");
        let effects = fixture.settle();
        let shown = updates(&effects);
        let offer = shown.iter().find(|update| update.starts_with("totp offer ")).expect("an offer is shown");
        let payload: Value = serde_json::from_str(offer.trim_start_matches("totp offer ")).unwrap();
        assert_eq!(payload["existing"], false);
        assert_eq!(payload["title"], "Google");
        assert_eq!(payload["username"], "new@example.com");
        fixture.controller.accept_totp_offer();
        let saved = fixture.settle();
        let path = updates(&saved)
            .into_iter()
            .find_map(|update| update.strip_prefix("saved open main ").map(str::to_owned))
            .expect("the saved entry is opened");
        let entries = fixture.controller.client.entries().unwrap().0;
        let entry = entries.iter().find(|entry| entry["path"] == path.as_str()).unwrap();
        assert_eq!((entry["title"].clone(), entry["username"].clone()), (json!("Google"), json!("new@example.com")));
        assert_eq!(entry["hasTotp"], true);
        assert!(entry["recent"].as_f64().unwrap() > 0.0);
        assert!(entries.iter().all(|entry| entry["title"] != "Imported TOTP"));
    }

    #[test]
    fn an_offered_new_code_keeps_its_uri_parameters() {
        let mut fixture = Fixture::unlocked();
        let uri = "otpauth://totp/Other:bob?secret=KRSXG5CTMVRXEZLU&algorithm=SHA256&digits=8&period=60&issuer=Other";
        fixture.controller.import_totp(uri);
        fixture.settle();
        fixture.controller.accept_totp_offer();
        let saved = fixture.settle();
        let path = updates(&saved)
            .into_iter()
            .find_map(|update| update.strip_prefix("saved open main ").map(str::to_owned))
            .expect("the saved entry is opened");
        let stored = fixture.controller.client.value(&path, "totpUri").unwrap();
        let stored = stored.to_string();
        assert!(stored.contains("algorithm=SHA256"), "{stored}");
        assert!(stored.contains("digits=8"), "{stored}");
        assert!(stored.contains("period=60"), "{stored}");
    }

    #[test]
    fn the_old_code_is_still_restorable_from_history() {
        let fixture = Fixture::unlocked();
        let client = fixture.controller.client.clone();
        let path = client
            .save_entry(&json!({ "kind": "login", "title": "Google", "values": { "username": "me@example.com", "password": "secret", "urls": "https://accounts.google.com", "totp": "otpauth://totp/Google:me%40example.com?secret=JBSWY3DPEHPK3PXP&issuer=Google" } }))
            .unwrap();
        let old = client.value(&path, "totpUri").unwrap();
        client.set_totp(&path, "otpauth://totp/Google:other%40example.com?secret=KRSXG5DSMRVXIZLT&issuer=Google").unwrap();
        assert_ne!(client.value(&path, "totpUri").unwrap().as_str(), old.as_str());
        let versions = client.history(&path).unwrap();
        let version = versions.iter().find(|version| version.fields.iter().any(|field| field.name == "totp" || field.name == "totpUri")).or(versions.first()).expect("the old code is in history");
        client.revert(&path, &serde_json::to_string(&version.version).unwrap()).unwrap();
        assert_eq!(client.value(&path, "totpUri").unwrap().as_str(), old.as_str());
    }

    #[test]
    fn a_captured_code_survives_a_lock_and_is_offered_when_unlocked_again() {
        let mut fixture = Fixture::unlocked();
        fixture.controller.note_editor("quick".into(), true, "/Work/Old".into());
        fixture.controller.capture_editor_totp("quick".into(), "/Work/Old".into(), "Example".into(), String::new());
        fixture.controller.take_effects();
        let uri = "otpauth://totp/Example%3Ame%40example.com?secret=JBSWY3DPEHPK3PXP&issuer=Example".to_owned();
        fixture.controller.editor_totp_captured(fixture.controller.editor_qr_generation, Ok(uri.clone()));
        fixture.controller.take_effects();
        fixture.controller.lock();
        fixture.settle();
        fixture.controller.take_effects();
        fixture.controller.unlock(secret(crate::testing::MASTER));
        let effects = fixture.settle();
        let shown = updates(&effects);
        assert!(shown.iter().any(|update| update.starts_with("totp offer ")), "{shown:?}");
        let offer = shown.iter().find(|update| update.starts_with("totp offer ")).unwrap();
        let payload: Value = serde_json::from_str(offer.trim_start_matches("totp offer ")).unwrap();
        assert_eq!(payload["uri"], uri.as_str());
        fixture.controller.reject_totp_offer();
        assert!(updates(&fixture.controller.take_effects()).iter().any(|update| update.contains("not saved")));
    }

    fn reopen(fixture: &mut Fixture, password: &str) -> Vec<String> {
        fixture.controller.lock_session(true);
        fixture.settle();
        fixture.controller.unlock(secret(password));
        updates(&fixture.settle())
    }

    #[test]
    fn a_code_scanned_in_a_hidden_space_is_never_offered_outside_it() {
        let uri = "otpauth://totp/Secret%20Bank%3Ame?secret=JBSWY3DPEHPK3PXP&issuer=Secret%20Bank".to_owned();
        for finished_after_the_lock in [false, true] {
            let mut fixture = hidden_fixture();
            fixture.controller.note_editor("quick".into(), true, String::new());
            fixture.controller.capture_editor_totp("quick".into(), String::new(), "Secret Bank".into(), String::new());
            fixture.controller.take_effects();
            let token = fixture.controller.editor_qr_generation;
            if !finished_after_the_lock {
                fixture.controller.editor_totp_captured(token, Ok(uri.clone()));
                fixture.settle();
            }
            fixture.controller.lock_session(true);
            fixture.settle();
            if finished_after_the_lock {
                fixture.controller.editor_totp_captured(token, Ok(uri.clone()));
                assert!(updates(&fixture.settle()).is_empty());
            }
            fixture.controller.unlock(secret(crate::testing::MASTER));
            let shown = updates(&fixture.settle());
            assert!(!fixture.controller.hidden_space());
            assert!(!shown.iter().any(|update| update.contains("Bank") || update.contains("code")), "{shown:?}");
        }
        let mut fixture = hidden_fixture();
        fixture.controller.offer_totp(Zeroizing::new(uri));
        fixture.settle();
        assert!(fixture.controller.pending_totp.is_some());
        let shown = reopen(&mut fixture, crate::testing::MASTER);
        assert!(!shown.iter().any(|update| update.contains("Bank")), "{shown:?}");
    }

    #[test]
    fn drafts_are_forgotten_on_both_sides_of_a_hidden_space_and_kept_in_the_ordinary_one() {
        let mut fixture = hidden_fixture();
        fixture.controller.lock_session(true);
        let locked = updates(&fixture.settle());
        let at = |events: &[String], name: &str| events.iter().position(|event| event == name);
        assert!(at(&locked, "clear secrets") < at(&locked, "forget drafts") && at(&locked, "forget drafts") < at(&locked, "unlock"), "{locked:?}");
        fixture.controller.unlock(secret(crate::testing::MASTER));
        assert!(at(&updates(&fixture.settle()), "forget drafts").is_none());
        fixture.controller.lock_session(true);
        assert!(at(&updates(&fixture.settle()), "forget drafts").is_none(), "a draft of the ordinary space outlives its lock");
        fixture.controller.unlock(secret(HIDDEN));
        let opened = updates(&fixture.settle());
        let entries = opened.iter().position(|event| event.starts_with("entries "));
        assert!(at(&opened, "forget drafts").is_some_and(|at| Some(at) < entries), "{opened:?}");
    }

    #[test]
    fn a_hidden_space_locked_by_the_service_forgets_its_drafts_too() {
        let mut fixture = hidden_fixture();
        let deleted = fixture._daemon.as_ref().unwrap().unlocked(&[json!({ "op": "delete-hidden-space", "password": HIDDEN })]);
        assert!(deleted.get("ok").is_some(), "{deleted}");
        fixture.controller.refresh_status();
        let events = updates(&fixture.settle());
        assert!(events.iter().any(|event| event == "forget drafts"), "{events:?}");
    }

    #[test]
    fn a_capture_that_finishes_after_a_lock_is_offered_when_unlocked() {
        let mut fixture = Fixture::unlocked();
        fixture.controller.note_editor("quick".into(), true, "/Work/Old".into());
        fixture.controller.capture_editor_totp("quick".into(), "/Work/Old".into(), "Example".into(), String::new());
        fixture.controller.take_effects();
        let token = fixture.controller.editor_qr_generation;
        fixture.controller.lock();
        fixture.settle();
        fixture.controller.take_effects();
        let uri = "otpauth://totp/Example%3Ame%40example.com?secret=JBSWY3DPEHPK3PXP&issuer=Example".to_owned();
        fixture.controller.editor_totp_captured(token, Ok(uri.clone()));
        let effects = fixture.controller.take_effects();
        assert!(updates(&effects).iter().any(|update| update == "unlock"), "{:?}", updates(&effects));
        fixture.controller.unlock(secret(crate::testing::MASTER));
        let effects = fixture.settle();
        let shown = updates(&effects);
        assert!(shown.iter().any(|update| update.starts_with("totp offer ")), "{shown:?}");
        let offer = shown.iter().find(|update| update.starts_with("totp offer ")).unwrap();
        let payload: Value = serde_json::from_str(offer.trim_start_matches("totp offer ")).unwrap();
        assert_eq!(payload["uri"], uri.as_str());
    }

    #[test]
    fn a_window_changed_typing_is_reported_once_typing_ends() {
        let mut fixture = Fixture::offline();
        let controller = &mut fixture.controller;
        controller.typing_active = true;
        controller.window.status = TYPING_STATUS.into();
        controller.typing_done(Err(crate::platform::TypeFailure::stop("Window changed during Auto-Type. Typing stopped.".into())));
        assert!(!controller.typing_active);
        assert_eq!(updates(&controller.take_effects()), ["loading false", "text ", "typing failed false false Window changed during Auto-Type. Typing stopped."]);
    }

    #[test]
    fn details_load_fields_once_and_refresh_only_the_code() {
        let mut fixture = Fixture::unlocked();
        let client = fixture.controller.client.clone();
        let path = client
            .save_entry(
                &json!({ "kind": "note", "title": "Note", "values": { "notes": "text", "totp": "otpauth://totp/Note?secret=JBSWY3DPEHPK3PXP" } }),
            )
            .unwrap();
        fixture.controller.load_details(path.clone(), true, false, 30);
        let effects = fixture.settle();
        assert_eq!(updates(&effects), ["loading true".to_owned(), "loading false".to_owned(), format!("details {path}")]);
        assert_eq!(marked(&effects), std::slice::from_ref(&path));
        fixture.controller.load_details(path.clone(), true, true, 30);
        let effects = fixture.settle();
        let refreshed = updates(&effects);
        assert_eq!(refreshed.len(), 1);
        assert!(refreshed[0].starts_with(&format!("details totp {path} ")));
        assert!(marked(&effects).is_empty(), "a code refresh is not a use");
        fixture.controller.reading_value = true;
        fixture.controller.load_details(path.clone(), true, true, 30);
        fixture.controller.reading_value = false;
        fixture.controller.refresh_queued_details();
        assert!(updates(&fixture.settle())[0].starts_with("details totp"));
    }

    #[test]
    fn ticking_a_checklist_item_says_what_happened_and_undo_unticks_it() {
        let mut fixture = Fixture::unlocked();
        let client = fixture.controller.client.clone();
        let path = client.save_entry(&json!({ "kind": "note", "title": "Trip", "values": { "notes": "# Rome\n- [ ] Passport" } })).unwrap();
        let revision = client.details(&path).unwrap().0.into_iter().find(|field| field["name"] == "notes").unwrap()["revision"].as_str().unwrap().to_owned();
        fixture.controller.mark_task(path.clone(), revision, 1, true, "Passport".into());
        let effects = fixture.settle();
        assert!(updates(&effects).contains(&"done Marked “Passport” as done".to_owned()), "{:?}", updates(&effects));
        assert_eq!(client.editable(&path).unwrap().values["notes"], "# Rome\n- [x] Passport");
        fixture.controller.undo();
        let effects = fixture.settle();
        assert!(updates(&effects).contains(&"done Marked “Passport” as not done".to_owned()), "{:?}", updates(&effects));
        assert_eq!(client.editable(&path).unwrap().values["notes"], "# Rome\n- [ ] Passport");
        assert_eq!(task_message(&"a".repeat(60), true), format!("Marked “{}…” as done", "a".repeat(39)));
        assert_eq!(task_message("  ", false), "Marked an item as not done");
    }

    #[test]
    fn undoing_a_group_delete_restores_the_group_and_its_entries() {
        let mut fixture = Fixture::unlocked();
        let client = fixture.controller.client.clone();
        client.create_group("Work").unwrap();
        let path = client
            .save_entry(&json!({ "kind": "login", "title": "Mail", "group": "Work", "values": { "username": "me", "password": "secret" } }))
            .unwrap();
        fixture.controller.delete_group("Work".into(), serde_json::json!({ "kind": "group" }));
        fixture.settle();
        let (entries, groups) = client.entries().unwrap();
        assert!(groups.is_empty());
        assert_eq!((&entries[0]["path"], &entries[0]["group"]), (&json!(path), &json!("")));
        fixture.controller.undo();
        fixture.settle();
        let (entries, groups) = client.entries().unwrap();
        assert_eq!(groups, ["Work"]);
        assert_eq!((&entries[0]["path"], &entries[0]["group"]), (&json!(path), &json!("Work")));
    }

    #[test]
    fn moving_entries_by_group_name_keeps_them_and_undo_returns_them() {
        let mut fixture = Fixture::unlocked();
        let client = fixture.controller.client.clone();
        client.create_group("Personal").unwrap();
        let path = client
            .save_entry(&json!({ "kind": "login", "title": "Mail", "values": { "username": "me", "password": "secret" } }))
            .unwrap();
        fixture.controller.move_entries(
            json!([{ "id": path, "group": "Personal" }]),
            json!([{ "id": path, "group": null }]),
            "Personal".into(),
        );
        let effects = fixture.settle();
        assert!(updates(&effects).contains(&"done 1 entry moved to Personal".to_owned()), "{:?}", updates(&effects));
        assert_eq!(client.entries().unwrap().0[0]["group"], "Personal");
        fixture.controller.undo();
        fixture.settle();
        assert_eq!(client.entries().unwrap().0[0]["group"], "");
    }

    #[test]
    fn undo_of_a_move_returns_to_the_renamed_group() {
        let mut fixture = Fixture::unlocked();
        let client = fixture.controller.client.clone();
        client.create_group("Personal").unwrap();
        client.create_group("Work").unwrap();
        let path = client
            .save_entry(&json!({ "kind": "login", "title": "Mail", "group": "Personal", "values": { "username": "me", "password": "secret" } }))
            .unwrap();
        fixture.controller.move_entries(
            json!([{ "id": path, "group": "Work" }]),
            json!([{ "id": path, "group": "Personal" }]),
            "Work".into(),
        );
        fixture.settle();
        client.rename_group("Personal", "Home").unwrap();
        fixture.controller.undo();
        fixture.settle();
        assert_eq!(client.entries().unwrap().0[0]["group"], "Home");
    }

    #[test]
    fn queued_trash_and_health_loads_run_after_the_running_read() {
        let mut fixture = Fixture::unlocked();
        fixture.controller.load_entries(false);
        fixture.controller.load_trash();
        fixture.controller.load_health();
        let effects = fixture.settle();
        let screens: Vec<String> = effects
            .iter()
            .filter_map(|effect| match effect {
                Effect::Ui(Update::Screen { screen, data }) => Some(format!("{screen} {data}")),
                _ => None,
            })
            .collect();
        assert!(screens.iter().any(|screen| screen.starts_with("trash ")), "{screens:?}");
        assert!(screens.iter().any(|screen| screen.starts_with("health ")), "{screens:?}");
    }

    #[test]
    fn a_failed_trash_load_shows_its_error_in_the_page_once() {
        let mut fixture = Fixture::offline();
        fixture.controller.screen("trash", |_| Err::<Vec<Value>, Failure>(Failure::from("The Tessera daemon is not running")));
        let effects = fixture.settle();
        let screens: Vec<String> = effects
            .iter()
            .filter_map(|effect| match effect {
                Effect::Ui(Update::Screen { screen, data }) => Some(format!("{screen} {data}")),
                _ => None,
            })
            .collect();
        assert!(screens.iter().any(|screen| screen.starts_with("error ") && screen.contains("daemon is not running")), "{screens:?}");
        let shown = updates(&effects);
        assert!(!shown.iter().any(|update| update.starts_with("error ")), "{shown:?}");
    }

    #[test]
    fn a_failed_change_reloads_the_entries_and_keeps_its_error() {
        let mut fixture = Fixture::unlocked();
        fixture.controller.delete_group("Missing".into(), serde_json::json!({}));
        let effects = fixture.settle();
        let shown = updates(&effects);
        assert!(shown.contains(&"error The group no longer exists".to_owned()));
        assert_eq!(shown.last().unwrap(), "error The group no longer exists", "the error is shown again over the reloaded list");
        assert!(shown.contains(&"entries 0".to_owned()));
        assert!(!fixture.controller.reading_value);
    }

    #[test]
    fn a_fresh_password_is_kept_before_it_is_typed_or_copied() {
        let mut fixture = Fixture::unlocked();
        fixture.controller.use_generated(String::new(), secret("fresh-secret"), "Shop".into(), "copy".into());
        let effects = fixture.settle();
        assert_eq!(copies(&effects), ["fresh-secret"]);
        let kept = fixture.controller.client.generated().unwrap();
        assert_eq!((&kept[0]["password"], &kept[0]["place"]), (&json!("fresh-secret"), &json!("Shop")));
        fixture.controller.use_generated(kept[0]["id"].as_str().unwrap().into(), secret("fresh-secret"), "Shop".into(), "copy".into());
        assert_eq!(copies(&fixture.settle()), ["fresh-secret"]);
        assert_eq!(fixture.controller.client.generated().unwrap().len(), 1, "a kept password is not kept twice");
        fixture.controller.client.lock_session();
        fixture.controller.use_generated(String::new(), secret("lost-secret"), "Shop".into(), "type".into());
        let effects = fixture.settle();
        assert!(typed(&effects).is_empty() && copies(&effects).is_empty());
        assert!(updates(&effects).contains(&"unlock".to_owned()));
    }

    #[test]
    fn passwords_are_generated_by_the_core_in_the_chosen_style() {
        let mut fixture = Fixture::unlocked();
        let generated = |fixture: &mut Fixture, name: &str, length: i32| {
            fixture.controller.generate_password(generator_style(name, length));
            fixture
                .settle()
                .into_iter()
                .find_map(|effect| match effect {
                    Effect::Ui(Update::PasswordGenerated(password)) => Some(password.to_string()),
                    _ => None,
                })
                .unwrap()
        };
        let pin = generated(&mut fixture, "pin", 6);
        assert!(pin.len() == 6 && pin.bytes().all(|byte| byte.is_ascii_digit()), "{pin}");
        assert_eq!(generated(&mut fixture, "words", 5).split('-').count(), 6);
        assert_eq!(generated(&mut fixture, "letters", 12).len(), 12);
        assert_eq!(generated(&mut fixture, "symbols", 30).len(), 30);
        assert_eq!(generated(&mut fixture, "anything else", 0).len(), 20);
        assert_eq!(generated(&mut fixture, "pin", 2).len(), 6, "a length out of range falls back to the style's default");
        let lengths: Value = serde_json::from_str(&generator_lengths()).unwrap();
        assert_eq!(lengths["words"], serde_json::json!({ "from": 4, "to": 8, "initial": 4 }));
        assert!(lengths.get("strong").is_none());
    }

    #[test]
    fn a_wifi_network_is_shared_as_a_code_phones_join_with() {
        let decoded = |code: String| {
            let rows: Vec<Vec<bool>> = code.lines().map(|row| row.chars().map(|cell| cell == '1').collect()).collect();
            let scale = 6;
            let picture = image::GrayImage::from_fn((rows.len() * scale) as u32, (rows.len() * scale) as u32, |x, y| {
                image::Luma([if rows[y as usize / scale][x as usize / scale] { 0 } else { 255 }])
            });
            let mut prepared = rqrr::PreparedImage::prepare(picture);
            prepared.detect_grids()[0].decode().unwrap().1
        };
        assert_eq!(Controller::wifi_network("Wi-Fi Home", "Home; 5 GHz"), "Home; 5 GHz");
        assert_eq!(decoded(Controller::wifi_code("Home; 5 GHz", "correct horse")), "WIFI:T:WPA;S:Home\\; 5 GHz;P:correct horse;;");
        assert_eq!(Controller::wifi_network("Wi-Fi Guest", ""), "Guest", "a network saved without a name keeps it in the title, as on the phone");
        assert_eq!(decoded(Controller::wifi_code("Guest", "")), "WIFI:T:nopass;S:Guest;;");
        for title in ["Wi-Fi network", "Wi-Fi network 2", "Router"] {
            assert_eq!(Controller::wifi_network(title, ""), "", "{title} names no network to share");
        }
        assert_eq!(Controller::wifi_network("Wi-Fi network 2", "Studio"), "Studio");
        assert_eq!(Controller::wifi_code("", "secret"), "", "no code without a network");
    }

    #[test]
    fn a_card_face_names_its_network_and_falls_back_to_its_colors() {
        let fixture = Fixture::unlocked();
        let face: Value = serde_json::from_str(&fixture.controller.card_face("4111 1111 1111 1111", "", "#445566")).unwrap();
        assert_eq!(face, serde_json::json!({ "label": "VISA", "start": "#1a2a6c", "end": "#2f55c4" }));
        let plain: Value = serde_json::from_str(&fixture.controller.card_face("9999", "https://unknown.example", "#7a5c45")).unwrap();
        assert_eq!(plain["label"], "");
        assert_ne!(plain["start"], face["start"]);
    }

    #[test]
    fn the_overlay_search_ranks_with_tags_window_boost_and_recent_use() {
        let now = (epoch() * 1000.0) as u64;
        let candidates = json!([
            { "title": "Gmail", "username": "xoreodor@gmail.com", "urls": ["https://mail.google.com"], "group": "", "tags": "", "touched": 0, "boost": 0 },
            { "title": "Office", "username": "", "urls": [], "group": "Work", "tags": "wifi,totp", "touched": 0, "boost": 0 },
            { "title": "GitHub", "username": "octocat", "urls": [], "group": "Work", "tags": "", "touched": 0, "boost": 4 },
            { "title": "Bank", "username": "", "urls": [], "group": "", "tags": "", "touched": now - 1_000, "boost": 0 },
        ])
        .to_string();
        let ranked = |query: &str| -> Vec<usize> { serde_json::from_str(&search_entries(&candidates, query)).unwrap() };
        assert_eq!(ranked("gm xore"), [0]);
        assert_eq!(ranked("2fa"), [1]);
        assert_eq!(ranked("work"), [2, 1]);
        assert_eq!(ranked(""), [2, 3, 0, 1]);
        assert_eq!(search_entries("not json", "gm"), "[]");
    }

    #[test]
    fn a_new_entry_opens_empty_values_without_an_error() {
        let mut fixture = Fixture::unlocked();
        fixture.controller.edit_entry(String::new());
        let events = updates(&fixture.settle());
        assert!(events.iter().any(|event| event == "editor "), "{events:?}");
        assert!(!events.iter().any(|event| event.starts_with("error")), "{events:?}");
    }

    #[test]
    fn details_open_when_the_code_was_removed_a_moment_ago() {
        let mut fixture = Fixture::unlocked();
        let path = fixture.controller.client.save_entry(&json!({ "kind": "login", "title": "Mail", "values": { "username": "me" } })).unwrap();
        for silent in [false, true] {
            fixture.controller.load_details(path.clone(), true, silent, 30);
            let events = updates(&fixture.settle());
            assert!(!events.iter().any(|event| event.contains(GONE)), "{events:?}");
            assert!(events.iter().any(|event| event.starts_with("details")), "{events:?}");
        }
    }

    #[test]
    fn a_note_keeps_its_formatting_choice_and_its_protection_through_the_editor() {
        let fixture = Fixture::unlocked();
        let client = fixture.controller.client.clone();
        let path = client.save_entry(&json!({ "kind": "note", "title": "Trip", "values": { "notes": "# Rome\n- Colosseum" } })).unwrap();
        let editable = client.editable(&path).unwrap();
        assert_eq!((editable.markdown.as_str(), editable.formatted), ("auto", true), "the core turns Markdown on when the note is saved");
        let (fields, _) = client.details(&path).unwrap();
        assert_eq!(fields.iter().find(|field| field["name"] == "notes").unwrap()["markdown"], true);

        let off = json!({ "originalPath": path, "kind": "note", "title": "Trip", "values": {}, "markdown": "off", "snapshot": editable.snapshot });
        client.save_entry(&off).unwrap();
        let editable = client.editable(&path).unwrap();
        assert_eq!((editable.markdown.as_str(), editable.formatted), ("off", false), "plain text chosen in the editor is stored");
        let more = json!({ "originalPath": path, "kind": "note", "title": "Trip", "values": { "notes": "# Rome\n- **Vatican**" }, "markdown": "maybe", "snapshot": editable.snapshot });
        client.save_entry(&more).unwrap();
        let editable = client.editable(&path).unwrap();
        assert_eq!((editable.markdown.as_str(), editable.formatted), ("off", false), "later Markdown never overrides the choice");
        let (fields, _) = client.details(&path).unwrap();
        assert_eq!(fields.iter().find(|field| field["name"] == "notes").unwrap()["markdown"], false);

        let login = client.save_entry(&json!({ "kind": "login", "title": "Mail", "values": { "username": "me", "password": "secret" }, "markdown": "on" })).unwrap();
        assert_eq!(client.editable(&login).unwrap().markdown, "", "only notes take the option");

        let diary = client.save_entry(&json!({ "kind": "note", "title": "Diary", "values": { "notes": "first" }, "protected": ["notes"] })).unwrap();
        let snapshot = client.editable(&diary).unwrap().snapshot;
        client.save_entry(&json!({ "originalPath": diary, "kind": "note", "title": "Diary", "values": { "notes": "# second" }, "snapshot": snapshot })).unwrap();
        let editable = client.editable(&diary).unwrap();
        assert_eq!(editable.values["notes"], "# second");
        assert_eq!(editable.protected, ["notes"], "editing a protected note keeps it protected");
    }

    #[test]
    fn note_text_is_searched_in_the_background_and_the_answer_is_kept_until_the_list_changes() {
        let mut fixture = Fixture::unlocked();
        let client = fixture.controller.client.clone();
        let trip = client.save_entry(&json!({ "kind": "note", "title": "Trip", "values": { "notes": "# Rome\nBook the Colosseum tour" } })).unwrap();
        let diary = client.save_entry(&json!({ "kind": "note", "title": "Diary", "values": { "notes": "Colosseum at night" }, "protected": ["notes"] })).unwrap();
        let mail = client.save_entry(&json!({ "kind": "login", "title": "Mail", "values": { "username": "me", "password": "secret" } })).unwrap();
        let candidate = |path: &str, title: &str| json!({ "path": path, "title": title, "username": "", "urls": [], "group": "", "tags": "", "touched": 0, "boost": 0 });
        let candidates = json!([candidate(&mail, "Mail"), candidate(&diary, "Diary"), candidate(&trip, "Trip")]).to_string();
        let search = |fixture: &mut Fixture, query: &str| fixture.controller.search_entries(candidates.clone(), query.to_owned());

        assert_eq!(search(&mut fixture, "colosseum"), "[]", "the titles answer at once");
        assert_eq!(search(&mut fixture, "rome"), "[]");
        let effects = fixture.settle();
        assert_eq!(updates(&effects), ["search ready", "search ready"], "both searches are answered, one after the other");
        assert_eq!(search(&mut fixture, "colosseum"), "[2]", "the note text is found, the protected note is not");
        assert_eq!(search(&mut fixture, "rome"), "[2]");
        assert!(fixture.controller.take_effects().is_empty(), "a known answer asks the daemon nothing");
        assert_eq!(search(&mut fixture, "mail"), "[0]");
        assert_eq!(updates(&fixture.settle()), ["search ready"], "a new query asks the daemon");
        assert_eq!(search(&mut fixture, "  "), search_entries(&candidates, "  "));
        assert!(fixture.controller.take_effects().is_empty(), "an empty search reads no notes");

        fixture.controller.load_entries(true);
        fixture.settle();
        assert_eq!(search(&mut fixture, "colosseum"), "[2]", "the last answer stays while the new list is searched");
        assert_eq!(updates(&fixture.settle()), ["search ready"], "new entries are searched again");
        assert_eq!(search(&mut fixture, "colosseum"), "[2]");
        assert!(fixture.controller.take_effects().is_empty(), "the new answer is kept");
        let edited = json!([candidate(&mail, "Mail"), candidate(&diary, "Diary"), candidate(&trip, "Trip in May")]).to_string();
        assert_eq!(fixture.controller.search_entries(edited.clone(), "colosseum".into()), "[2]", "an edited entry keeps its place while it is searched again");
        assert_eq!(updates(&fixture.settle()), ["search ready"]);
        fixture.controller.lock();
        fixture.settle();
        assert_eq!(search(&mut fixture, "colosseum"), "[]", "locking forgets the answers");
        assert!(fixture.controller.take_effects().is_empty(), "a locked window asks nothing");
    }

    #[test]
    fn a_failed_note_search_is_said_once_in_plain_words_and_not_asked_again() {
        let mut fixture = Fixture::unlocked();
        let candidates = json!([{ "path": "", "title": "Mail", "username": "", "urls": [], "group": "", "tags": "", "touched": 0, "boost": 0 }]).to_string();
        let failed = |fixture: &mut Fixture, query: &str| {
            let generation = fixture.controller.search_generation;
            let answer = SearchAnswer { key: format!("{query}\n{candidates}"), query: query.to_owned(), paths: vec![String::new()], ranked: vec![0], generation };
            fixture.controller.search_answered(answer, Err(Failure::from("unknown variant `search`, expected one of `status`, `init`")));
            updates(&fixture.settle())
        };
        let first = failed(&mut fixture, "mail");
        assert!(first.iter().any(|update| update.contains("Notes could not be searched")), "{first:?}");
        assert!(!first.iter().any(|update| update.contains("unknown variant")), "no raw daemon text: {first:?}");
        assert!(first.contains(&"search ready".to_owned()), "the window shows the title matches it already has");
        assert_eq!(failed(&mut fixture, "mai"), ["search ready"], "the next query does not repeat the message");
        assert_eq!(fixture.controller.search_entries(candidates.clone(), "mail".into()), "[0]");
        assert!(fixture.controller.take_effects().is_empty(), "a failed query is not asked again");
        assert!(!fixture.controller.search_busy());
    }

    #[test]
    fn a_save_from_the_quick_window_names_that_editor() {
        let mut fixture = Fixture::unlocked();
        let had = fixture.controller.client.save_entry(&json!({ "kind": "login", "title": "Mail", "values": { "password": "old" } })).unwrap();
        let snapshot = fixture.controller.client.editable(&had).unwrap().snapshot;
        fixture
            .controller
            .save_entry_from("quick".to_owned(), json!({ "originalPath": had, "kind": "login", "title": "Mail", "values": { "password": "new" }, "snapshot": snapshot }));
        let events = updates(&fixture.settle());
        assert!(events.iter().any(|event| event == &format!("saved quick {had}")), "{events:?}");
    }

    #[test]
    fn a_save_says_new_entry_or_updated_entry_with_the_name_and_username() {
        let mut fixture = Fixture::unlocked();
        fixture.controller.save_entry_from(
            "main".into(),
            json!({ "originalPath": "", "kind": "login", "title": "Mail", "values": { "username": "me@example.com", "password": "old" } }),
        );
        let saved = updates(&fixture.settle());
        assert!(saved.contains(&"done Saved to Tessera · Mail · me@example.com".to_owned()), "{saved:?}");
        let path = fixture
            .controller
            .client
            .entries()
            .unwrap()
            .0
            .iter()
            .find(|entry| entry["title"] == "Mail")
            .and_then(|entry| entry["path"].as_str().map(str::to_owned))
            .unwrap();
        let snapshot = fixture.controller.client.editable(&path).unwrap().snapshot;
        fixture.controller.save_entry_from(
            "main".into(),
            json!({ "originalPath": path, "kind": "login", "title": "Mail", "values": { "password": "new" }, "snapshot": snapshot }),
        );
        let updated = updates(&fixture.settle());
        assert!(
            updated.contains(&"done Password updated in Tessera · Mail · me@example.com · The old password is in History".to_owned()),
            "{updated:?}"
        );
    }

    #[test]
    fn an_edit_releases_the_read_so_the_entry_can_be_saved() {
        let mut fixture = Fixture::unlocked();
        let path = fixture.controller.client.save_entry(&json!({ "kind": "login", "title": "Mail", "values": { "password": "old" } })).unwrap();
        fixture.controller.edit_entry(path.clone());
        assert_eq!(updates(&fixture.settle()), ["loading true".to_owned(), format!("editor {path}")]);
        assert!(!fixture.controller.reading_value);
        let snapshot = fixture.controller.client.editable(&path).unwrap().snapshot;
        fixture
            .controller
            .save_entry(json!({ "originalPath": path, "kind": "login", "title": "Mail", "values": { "password": "new" }, "snapshot": snapshot }));
        assert!(updates(&fixture.settle()).contains(&format!("saved main {path}")));
        assert_eq!(fixture.controller.client.value(&path, "password").unwrap().as_str(), "new");
    }

    #[test]
    fn hidden_entries_show_an_already_cached_icon_but_never_fetch_or_cache_one() {
        let mut fixture = Fixture::unlocked();
        let tiles = fixture.cache.path().join("tiles");
        std::fs::create_dir_all(&tiles).unwrap();
        image::RgbaImage::from_pixel(64, 64, image::Rgba([88, 204, 2, 255])).save(tiles.join("known.example.png")).unwrap();
        let files = |root: &std::path::Path| -> BTreeSet<PathBuf> {
            let mut found = BTreeSet::new();
            let mut pending = vec![root.to_path_buf()];
            while let Some(directory) = pending.pop() {
                for entry in std::fs::read_dir(&directory).into_iter().flatten().flatten() {
                    if entry.path().is_dir() {
                        pending.push(entry.path());
                    }
                    found.insert(entry.path());
                }
            }
            found
        };
        let before = files(fixture.cache.path());
        fixture.controller.status = Some(Status {
            vault: true,
            unlocked: true,
            devices: 1,
            listening: None,
            last_sync: None,
            sync_error: None,
            offline: Vec::new(),
            waiting: Vec::new(),
            recovery: false,
            newer_format: false,
            hidden: true,
            hidden_status: None,
            joined_through: None,
            changes: None,
        });
        let client = fixture.controller.client.clone();
        client
            .save_entry(&json!({ "kind": "login", "title": "Hidden", "values": { "urls": "https://hidden.example.com" } }))
            .unwrap();
        client
            .save_entry(&json!({ "kind": "login", "title": "Known", "values": { "urls": "https://known.example" } }))
            .unwrap();
        fixture.controller.load_entries(false);
        let mut entries = Vec::new();
        for effect in fixture.settle() {
            if let Effect::Ui(Update::Entries { entries: shown, .. }) = effect {
                entries = shown;
            }
        }
        let icon = |title: &str| entries.iter().find(|entry| entry["title"] == title).unwrap()["icon"].as_str().unwrap().to_owned();
        assert!(icon("Known").ends_with("tiles/known.example.png?q=0"), "an icon cached from ordinary use is shown: {}", icon("Known"));
        assert_eq!(icon("Hidden"), "", "an unknown site gets the letter tile");
        assert_eq!(files(fixture.cache.path()), before, "nothing is fetched or written to the icon cache");
        assert!(!fixture.controller.fetching_icons);
    }

    #[test]
    fn hidden_entries_never_share_or_retry_website_icons() {
        let mut fixture = Fixture::unlocked();
        let client = fixture.controller.client.clone();
        client
            .save_entry(&json!({ "kind": "login", "title": "Hidden", "values": { "urls": "https://hidden.example.com" } }))
            .unwrap();
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(192, 192, image::Rgba([88, 204, 2, 255])).write_to(&mut png, image::ImageFormat::Png).unwrap();
        let quality = tessera_core::websites::Quality { source: tessera_icons::SourceKind::Manifest, pixels: 192, opaque: true, vector: false, unverified: false, flat: false };
        let replica = fixture._daemon.as_ref().unwrap().state().join("replica.db");
        let mut core = tessera_core::Vault::unlock(&replica, crate::testing::MASTER.as_bytes()).unwrap();
        core.remember_website_icon("hidden.example.com", &png.into_inner(), &quality).unwrap();
        drop(core);
        fixture.controller.status = Some(Status {
            vault: true,
            unlocked: true,
            devices: 1,
            listening: None,
            last_sync: None,
            sync_error: None,
            offline: Vec::new(),
            waiting: Vec::new(),
            recovery: false,
            newer_format: false,
            hidden: true,
            hidden_status: None,
            joined_through: None,
            changes: None,
        });
        assert!(fixture.controller.hidden_space(), "the hook follows the open space");
        fixture.controller.load_entries(false);
        let effects = fixture.settle();
        assert!(
            effects.iter().all(|effect| !matches!(effect, Effect::Ui(Update::WebsiteIcon { .. }))),
            "a shared icon is never adopted for a hidden entry"
        );
        let tiles = fixture.cache.path().join("tiles");
        assert!(!tiles.join("hidden.example.com.png").exists());
        assert!(!fixture.controller.fetching_icons);
        fixture.controller.retry_icons(BTreeSet::from(["hidden.example.com".to_owned()]));
        let effects = fixture.settle();
        assert!(effects.iter().all(|effect| !matches!(effect, Effect::Ui(Update::WebsiteIcon { .. }))));
        assert!(!fixture.controller.icons.retry_requested("hidden.example.com"), "a hidden entry never asks for a better icon");
        assert!(!fixture.controller.fetching_icons);
    }

    #[test]
    fn the_list_shows_the_icon_of_the_first_website_and_fetches_only_new_ones() {
        let mut fixture = Fixture::unlocked();
        let client = fixture.controller.client.clone();
        for (title, urls) in
            [("A", "androidapp://com.example.a\nhttps://a.example.com\nhttps://b.example.com"), ("B", ""), ("C", "https://a.example.com/login")]
        {
            client.save_entry(&json!({ "kind": "login", "title": title, "values": { "urls": urls } })).unwrap();
        }
        let tiles = fixture.cache.path().join("tiles");
        std::fs::create_dir_all(&tiles).unwrap();
        image::RgbaImage::from_pixel(8, 8, image::Rgba([1, 2, 3, 255])).save(tiles.join("a.example.com.png")).unwrap();
        fixture.controller.load_entries(false);
        let mut shown = Vec::new();
        for effect in fixture.settle() {
            if let Effect::Ui(Update::Entries { entries, .. }) = effect {
                shown = entries
                    .iter()
                    .map(|entry| {
                        (
                            entry["title"].clone(),
                            entry["site"].clone(),
                            entry["sites"].clone(),
                            entry["icon"].as_str().unwrap_or_default().ends_with("a.example.com.png?q=0"),
                        )
                    })
                    .collect();
            }
        }
        assert_eq!(
            shown,
            [
                (json!("A"), json!("a.example.com"), json!("a.example.com"), true),
                (json!("B"), json!(""), json!(""), false),
                (json!("C"), json!("a.example.com"), json!("a.example.com"), true),
            ]
        );
        assert!(!fixture.controller.fetching_icons);
    }

    #[test]
    fn the_list_and_details_show_the_synced_app_icon_and_name() {
        let mut fixture = Fixture::unlocked();
        let client = fixture.controller.client.clone();
        let path = client
            .save_entry(&json!({ "kind": "login", "title": "Slack", "values": { "urls": "androidapp://com.slack" } }))
            .unwrap();
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(64, 64, image::Rgba([200, 30, 30, 255]))
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let replica = fixture._daemon.as_ref().unwrap().state().join("replica.db");
        let mut core = tessera_core::Vault::unlock(&replica, crate::testing::MASTER.as_bytes()).unwrap();
        core.remember_app("com.slack", "Slack Workspace", Some(&png.into_inner())).unwrap();
        drop(core);

        fixture.controller.load_entries(false);
        let mut entries = Vec::new();
        for effect in fixture.settle() {
            if let Effect::Ui(Update::Entries { entries: shown, .. }) = effect {
                entries = shown;
            }
        }
        let slack = entries.iter().find(|entry| entry["title"] == "Slack").unwrap();
        assert_eq!(slack["appName"], "Slack Workspace");
        assert!(slack["icon"].as_str().unwrap().ends_with("tiles/app-com.slack.png?q=0"), "{}", slack["icon"]);
        assert!(slack.get("appIcon").is_none(), "the icon bytes are not sent to QML");

        fixture.controller.load_details(path.clone(), false, false, 30);
        let mut fields = Vec::new();
        for effect in fixture.settle() {
            if let Effect::Ui(Update::Details { fields: shown, .. }) = effect {
                fields = shown;
            }
        }
        let app = fields.iter().find(|field| field["name"] == "website:1").unwrap();
        assert_eq!((&app["value"], &app["secondary"], &app["app"]), (&json!("Slack Workspace"), &json!("com.slack"), &json!("com.slack")));
        assert!(app["icon"].as_str().unwrap().ends_with("tiles/app-com.slack.png?q=0"));
        assert!(app.get("appIcon").is_none());
    }

    #[test]
    fn opening_details_retries_a_poor_icon_once_a_day_and_respects_the_setting() {
        let mut fixture = Fixture::unlocked();
        let client = fixture.controller.client.clone();
        let path = client
            .save_entry(&json!({ "kind": "login", "title": "Tiny", "values": { "urls": "https://tiny.example/login" } }))
            .unwrap();
        let directory = fixture.cache.path().join("website-icons");
        std::fs::create_dir_all(&directory).unwrap();
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(192, 192, image::Rgba([30, 60, 90, 255]))
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        std::fs::write(directory.join("tiny.example.png"), png.into_inner()).unwrap();
        std::fs::write(directory.join("tiny.example.quality"), r#"{"source":"well-known","pixels":16,"opaque":false,"vector":false}"#).unwrap();
        std::fs::write(directory.join("tiny.example.retry"), "now").unwrap();

        fixture.controller.load_details(path.clone(), false, false, 30);
        fixture.settle();
        assert!(fixture.controller.icons.retry_requested("tiny.example"), "opening details asks for a better icon");

        let mut quiet = Fixture::unlocked();
        let client = quiet.controller.client.clone();
        let other = client
            .save_entry(&json!({ "kind": "login", "title": "Other", "values": { "urls": "https://other.example" } }))
            .unwrap();
        quiet.controller.set_website_icons(false);
        quiet.controller.load_details(other, false, false, 30);
        quiet.settle();
        assert!(!quiet.controller.icons.retry_requested("other.example"), "the website icons setting turns retries off");
    }

    #[test]
    fn the_list_shows_a_website_icon_shared_from_another_device() {
        let mut fixture = Fixture::unlocked();
        let client = fixture.controller.client.clone();
        client.save_entry(&json!({ "kind": "login", "title": "Shared", "values": { "urls": "https://shared.example" } })).unwrap();
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(192, 192, image::Rgba([88, 204, 2, 255]))
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let quality = tessera_core::websites::Quality { source: tessera_icons::SourceKind::Manifest, pixels: 192, opaque: true, vector: false, unverified: false, flat: false };
        let replica = fixture._daemon.as_ref().unwrap().state().join("replica.db");
        let mut core = tessera_core::Vault::unlock(&replica, crate::testing::MASTER.as_bytes()).unwrap();
        core.remember_website_icon("shared.example", &png.into_inner(), &quality).unwrap();
        drop(core);

        fixture.controller.load_entries(false);
        let effects = fixture.settle();
        let icons: Vec<(String, u32)> = effects
            .iter()
            .filter_map(|effect| match effect {
                Effect::Ui(Update::WebsiteIcon { site, quality, .. }) => Some((site.clone(), *quality)),
                _ => None,
            })
            .collect();
        assert!(icons.contains(&("shared.example".to_owned(), 256)), "{icons:?}");
        let shown = fixture.controller.icons.shown("shared.example");
        assert!(shown.ends_with("tiles/shared.example.png?q=0"), "{shown}");
    }

    #[test]
    fn hidden_space_unlocks_with_its_password_and_lock_returns_to_unlock() {
        let daemon = Daemon::start();
        let client = daemon.client();
        client.create_hidden_space_open("quiet hidden").unwrap();
        client.lock_session();
        assert!(client.unlock("quiet hidden").is_ok());
        let status = client.status().unwrap();
        assert!(status.hidden, "{status:?}");
        let hidden = status.hidden_status.unwrap();
        assert!(hidden.opaque_rows >= 64 && hidden.entries == 0);
        client.save_entry(&json!({ "kind": "login", "title": "Hidden entry", "values": { "password": "secret" } })).unwrap();
        assert_eq!(client.status().unwrap().hidden_status.unwrap().entries, 1);
        client.lock_session();
        assert!(client.unlock(crate::testing::MASTER).is_ok(), "the ordinary password opens the ordinary vault again");
        assert!(!client.status().unwrap().hidden);
        let listed = format!("{:?}", client.entries().unwrap());
        assert!(!listed.contains("Hidden entry"));
        client.lock_session();
        assert!(client.unlock("quiet hidden").is_ok());
        assert!(format!("{:?}", client.entries().unwrap()).contains("Hidden entry"));
        client.lock_session();
        assert!(client.unlock("wrong password").is_err());
    }

    #[test]
    fn restoring_a_backup_creates_a_vault_with_the_backup_password() {
        let mut fixture = Fixture::empty_daemon();
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../core/tests/fixtures/backup.tessera");
        fixture.controller.restore_backup(path.to_owned(), Zeroizing::new(crate::testing::MASTER.into()), "Desk".into());
        let events = updates(&fixture.settle());
        assert!(events.iter().any(|update| update.starts_with("entries ")), "{events:?}");
        let status = fixture.controller.client.status().unwrap();
        assert!(status.unlocked);
        assert!(status.vault);
        let (entries, _) = fixture.controller.client.entries().unwrap();
        assert_eq!(entries.len(), 2);
        assert!(entries.iter().all(|entry| !entry["title"].as_str().unwrap_or_default().is_empty()));
    }

    #[test]
    fn locking_forgets_the_last_quick_search() {
        let mut fixture = Fixture::offline();
        let controller = &mut fixture.controller;
        controller.remember_search("hidden site".into());
        controller.lock_session(true);
        controller.take_effects();
        assert!(controller.last_search.is_empty());
        assert!(controller.last_search_time.is_none());
    }

    fn answers(fixture: &mut Fixture, screen: &str) -> Vec<Value> {
        screens(&fixture.settle(), screen)
    }

    #[test]
    fn joining_by_a_link_brings_the_vault_and_a_bad_link_is_explained() {
        let host = Daemon::start();
        host.client().save_entry(&json!({ "kind": "login", "title": "Shared login", "values": { "password": "secret" } })).unwrap();
        let invite = host.client().invite(Some("Desk")).unwrap();
        let mut fixture = Fixture::empty_daemon();
        fixture.controller.join_link(Zeroizing::new("not a link".into()));
        let refused = answers(&mut fixture, "joinLink");
        assert_eq!(refused[0]["failed"], "this is not a Tessera pairing link");
        fixture.controller.join_link(Zeroizing::new(format!("tessera pair '{}'", *invite.link)));
        assert_eq!(answers(&mut fixture, "joinLink"), [Value::Null]);
        let status = fixture.controller.client.status().unwrap();
        assert!(status.vault && !status.unlocked, "the master password is asked for next");
        fixture.controller.client.unlock(crate::testing::MASTER).unwrap();
        let (entries, _) = fixture.controller.client.entries().unwrap();
        assert_eq!(entries.len(), 1);
    }

    #[test]
    fn a_scanned_new_computer_is_added_after_one_answer() {
        let mut host = Fixture::unlocked();
        let mut newcomer = Fixture::empty_daemon();
        newcomer.controller.join_start();
        let shown = answers(&mut newcomer, "join");
        let Some(link) = shown[0]["link"].as_str().map(str::to_owned) else {
            assert_eq!(shown[0]["stage"], "no-network");
            return;
        };
        host.controller.guest_expect(Zeroizing::new("https://example.com".into()));
        assert_eq!(answers(&mut host, "guest")[0]["failed"], "this is not a Tessera pairing link");
        host.controller.guest_expect(Zeroizing::new(link));
        let asked = (0..200).any(|_| {
            thread::sleep(Duration::from_millis(100));
            host.controller.guest_status();
            answers(&mut host, "guest").iter().any(|guest| guest["state"] == "asking" && guest["kind"] == "desktop")
        });
        assert!(asked, "the question waits for the name of the new computer");
        host.controller.guest_answer(true);
        host.settle();
        let joined = (0..200).any(|_| {
            thread::sleep(Duration::from_millis(100));
            newcomer.controller.join_status();
            answers(&mut newcomer, "join")[0]["stage"] == "joined"
        });
        assert!(joined, "the new computer gets the vault");
        host.controller.guest_stop();
        host.settle();
        assert!(newcomer.controller.client.status().unwrap().joined_through.is_some());
        newcomer.controller.join_leave();
        newcomer.settle();
        assert!(!newcomer.controller.client.status().unwrap().vault);
    }

    #[test]
    fn a_wrong_unlock_password_ends_the_loading_state() {
        let mut fixture = Fixture::unlocked();
        fixture.controller.lock_session(true);
        fixture.settle();
        fixture.controller.take_effects();
        fixture.controller.unlock(Zeroizing::new("not it".into()));
        let events = updates(&fixture.settle());
        assert!(events.iter().any(|update| update == "loading true"), "{events:?}");
        assert!(events.iter().any(|update| update == "loading false"), "a failed unlock stops the spinner: {events:?}");
        assert!(events.iter().any(|update| update.starts_with("error ")), "{events:?}");
    }

    #[test]
    fn a_website_that_does_not_open_is_said_and_the_window_stays() {
        let mut fixture = Fixture::unlocked();
        fixture.controller.open_url("https://example.com".into());
        assert_eq!(updates(&fixture.controller.take_effects()), Vec::<String>::new(), "nothing closes before the browser answers");
        fixture.controller.url_opened(false);
        assert_eq!(updates(&fixture.controller.take_effects()), ["error The website could not be opened. Check that a browser is installed."]);
        fixture.controller.url_opened(true);
        assert_eq!(updates(&fixture.controller.take_effects()), ["hide"]);
    }

    #[test]
    fn undo_is_offered_only_with_the_message_it_belongs_to() {
        let mut fixture = Fixture::unlocked();
        let path = fixture.controller.client.save_entry(&json!({ "kind": "login", "title": "Old mail", "values": {} })).unwrap();
        fixture.controller.delete_entries(vec![path]);
        let events = updates(&fixture.settle());
        assert_eq!(events.iter().rfind(|update| update.starts_with("undo ")).map(String::as_str), Some("undo true"), "{events:?}");
        fixture.controller.change_password(
            Zeroizing::new(crate::testing::MASTER.into()),
            Zeroizing::new("second ordinary".into()),
            Zeroizing::new("second ordinary".into()),
        );
        let events = updates(&fixture.settle());
        let retired = events.iter().position(|update| update == "undo false").expect("the older undo is taken back");
        let changed = events.iter().position(|update| update == "done Master password changed").unwrap();
        assert!(retired < changed, "{events:?}");
        assert!(fixture.controller.pending_undo.is_none());
    }

    #[test]
    fn changing_the_master_password_reports_the_finished_dialog() {
        let mut fixture = Fixture::unlocked();
        fixture.controller.change_password(
            Zeroizing::new(crate::testing::MASTER.into()),
            Zeroizing::new("second ordinary".into()),
            Zeroizing::new("second ordinary".into()),
        );
        let events = updates(&fixture.settle());
        assert!(events.iter().any(|update| update == "done Master password changed"), "{events:?}");
        assert!(events.iter().any(|update| update == "change password finished"), "{events:?}");
        let mut refused = Fixture::unlocked();
        refused.controller.change_password(
            Zeroizing::new(crate::testing::MASTER.into()),
            Zeroizing::new("short".into()),
            Zeroizing::new("short".into()),
        );
        let events = updates(&refused.controller.take_effects());
        assert!(!events.iter().any(|update| update == "change password finished"), "a refused change does not close the dialog: {events:?}");
        refused.controller.change_password(
            Zeroizing::new("wrong horse battery".into()),
            Zeroizing::new("second ordinary".into()),
            Zeroizing::new("second ordinary".into()),
        );
        let events = updates(&refused.settle());
        assert!(events.iter().any(|update| update == "change password wrong current"), "the wrong current password is flagged: {events:?}");
        assert!(events.iter().any(|update| update == "error The current password is wrong"), "{events:?}");
        assert!(!events.iter().any(|update| update == "change password finished"), "a wrong current password does not close the dialog: {events:?}");
    }

    fn hidden_fixture() -> Fixture {
        let mut fixture = Fixture::unlocked();
        fixture.controller.create_hidden_space(Zeroizing::new(HIDDEN.into()), Zeroizing::new(HIDDEN.into()));
        fixture.settle();
        fixture.controller.lock_session(true);
        fixture.settle();
        fixture.controller.unlock(Zeroizing::new(HIDDEN.into()));
        fixture.settle();
        assert!(fixture.controller.client.unlocked() && fixture.controller.hidden_space(), "the hidden password opens the new space");
        fixture.controller.take_effects();
        fixture
    }

    const HIDDEN: &str = "quiet hidden room";

    #[test]
    fn a_hidden_space_is_created_and_deleted_from_the_ordinary_vault_without_the_master_password() {
        let mut fixture = Fixture::unlocked();
        fixture.controller.create_hidden_space(Zeroizing::new("short".into()), Zeroizing::new("short".into()));
        assert_eq!(updates(&fixture.settle()), ["hidden space false The hidden password needs at least 8 characters"]);
        fixture.controller.create_hidden_space(Zeroizing::new(HIDDEN.into()), Zeroizing::new("quiet hidden rooms".into()));
        assert_eq!(updates(&fixture.settle()), ["hidden space false The passwords do not match"]);
        fixture.controller.create_hidden_space(Zeroizing::new(crate::testing::MASTER.into()), Zeroizing::new(crate::testing::MASTER.into()));
        let events = updates(&fixture.settle());
        assert!(events.iter().any(|update| update.starts_with("hidden space false ") && update.contains("different")), "{events:?}");
        fixture.controller.create_hidden_space(Zeroizing::new(HIDDEN.into()), Zeroizing::new(HIDDEN.into()));
        let events = updates(&fixture.settle());
        assert!(events.iter().any(|update| update == "hidden space true "), "{events:?}");
        assert!(events.iter().any(|update| update == "done Hidden space created. Unlock with the hidden password to open it."), "{events:?}");
        let opened = fixture._daemon.as_ref().unwrap().request(&[json!({ "op": "unlock", "password": HIDDEN }), json!({ "op": "status" })]);
        assert_eq!(opened["ok"]["hidden"], json!(true), "{opened}");

        fixture.controller.delete_hidden_space(Zeroizing::new("not the space".into()));
        assert_eq!(updates(&fixture.settle()), ["hidden space false Wrong password"]);
        fixture.controller.delete_hidden_space(Zeroizing::new(HIDDEN.into()));
        let events = updates(&fixture.settle());
        assert!(events.iter().any(|update| update == "hidden space true "), "{events:?}");
        assert!(events.iter().any(|update| update == "done Hidden space deleted"), "{events:?}");
        assert!(!events.iter().any(|update| update == "clear secrets"), "the ordinary vault stays open: {events:?}");
        assert!(fixture.controller.client.unlocked());
        let refused = fixture._daemon.as_ref().unwrap().request(&[json!({ "op": "unlock", "password": HIDDEN })]);
        assert_eq!(refused["error"]["code"], json!("wrong-password"), "{refused}");
    }

    #[test]
    fn the_ordinary_vault_unlocks_after_a_hidden_session_and_shows_its_entries() {
        let mut fixture = hidden_fixture();
        fixture.controller.save_entry(json!({ "kind": "login", "title": "Hidden entry", "values": { "password": "secret" } }));
        fixture.settle();
        fixture.controller.lock_session(true);
        fixture.settle();
        fixture.controller.unlock(Zeroizing::new(crate::testing::MASTER.into()));
        let events = updates(&fixture.settle());
        assert!(events.iter().any(|update| update.starts_with("entries ")), "{events:?}");
        assert_eq!(events.iter().rfind(|update| update.starts_with("loading ")).map(String::as_str), Some("loading false"), "the unlock spinner stops: {events:?}");
        assert!(fixture.controller.client.unlocked() && !fixture.controller.hidden_space(), "{events:?}");
        fixture.controller.lock_session(true);
        let events = updates(&fixture.settle());
        assert!(events.iter().any(|update| update == "loading false") && !events.iter().any(|update| update == "loading true"), "a locked screen never shows Unlocking…: {events:?}");
        fixture.controller.unlock(Zeroizing::new(crate::testing::MASTER.into()));
        let events = updates(&fixture.settle());
        assert!(events.iter().any(|update| update.starts_with("entries ")), "the next unlock goes through: {events:?}");
    }

    #[test]
    fn a_change_to_the_vault_ends_its_spinner() {
        let mut fixture = Fixture::unlocked();
        let path = fixture.controller.client.save_entry(&json!({ "kind": "login", "title": "Mail", "values": { "password": "secret" } })).unwrap();
        fixture.controller.delete_entries(vec![path]);
        let events = updates(&fixture.settle());
        assert!(events.iter().any(|update| update.starts_with("done ")), "{events:?}");
        assert_eq!(events.iter().rfind(|update| update.starts_with("loading ")).map(String::as_str), Some("loading false"), "{events:?}");
        assert!(!fixture.controller.reading_value);
    }

    #[test]
    fn an_entry_list_that_arrives_after_the_session_closed_ends_the_spinner() {
        let mut fixture = Fixture::unlocked();
        fixture.controller.lock_session(true);
        fixture.settle();
        fixture.controller.unlock(Zeroizing::new(crate::testing::MASTER.into()));
        for effect in fixture.controller.take_effects() {
            let Effect::Work(work) = effect else { continue };
            let replies = Mutex::new(Vec::new());
            work(&|reply| replies.lock().unwrap().push(reply));
            for reply in replies.into_inner().unwrap() {
                reply(&mut fixture.controller);
            }
        }
        assert!(fixture.controller.client.unlocked() && fixture.controller.loading_entries);
        fixture.controller.take_effects();
        let token = fixture.controller.session_generation;
        let entries = fixture.controller.client.entries();
        assert!(entries.is_ok());
        fixture.controller.client.lock_session();
        fixture.controller.entries_answered(token, entries);
        let events = updates(&fixture.controller.take_effects());
        assert!(!fixture.controller.loading_entries, "{events:?}");
        assert!(events.iter().any(|update| update == "loading false") && events.iter().any(|update| update == "unlock"), "{events:?}");
    }

    #[test]
    fn deleting_the_open_hidden_space_locks_silently() {
        let mut fixture = hidden_fixture();
        fixture.controller.delete_hidden_space(Zeroizing::new(crate::testing::MASTER.into()));
        assert_eq!(updates(&fixture.settle()), ["hidden space false Wrong password"]);
        assert!(fixture.controller.client.unlocked(), "a wrong password keeps the space open");
        fixture.controller.delete_hidden_space(Zeroizing::new(HIDDEN.into()));
        let events = updates(&fixture.settle());
        assert!(events.iter().any(|update| update == "clear secrets") && events.iter().any(|update| update == "unlock"), "{events:?}");
        assert!(!events.iter().any(|update| update.starts_with("error ") || update.starts_with("done ") || update.starts_with("hidden space ")), "the lock says nothing: {events:?}");
        assert!(!fixture.controller.client.unlocked());
        let refused = fixture._daemon.as_ref().unwrap().request(&[json!({ "op": "unlock", "password": HIDDEN })]);
        assert_eq!(refused["error"]["code"], json!("wrong-password"), "{refused}");
    }

    #[test]
    fn a_hidden_space_deleted_on_another_device_locks_silently() {
        let mut fixture = hidden_fixture();
        let deleted = fixture._daemon.as_ref().unwrap().unlocked(&[json!({ "op": "delete-hidden-space", "password": HIDDEN })]);
        assert_eq!(deleted["ok"]["closed"], json!(false), "{deleted}");
        fixture.controller.load_entries(true);
        let events = updates(&fixture.settle());
        assert!(events.iter().any(|update| update == "clear secrets") && events.iter().any(|update| update == "unlock"), "{events:?}");
        assert!(!events.iter().any(|update| update.starts_with("error ")), "no password message: {events:?}");
        assert!(!fixture.controller.client.unlocked());
    }

    #[test]
    fn a_status_check_locks_silently_when_the_open_hidden_space_was_deleted_elsewhere() {
        let mut fixture = hidden_fixture();
        let deleted = fixture._daemon.as_ref().unwrap().unlocked(&[json!({ "op": "delete-hidden-space", "password": HIDDEN })]);
        assert_eq!(deleted["ok"]["closed"], json!(false), "{deleted}");
        fixture.controller.refresh_status();
        let events = updates(&fixture.settle());
        assert!(events.iter().any(|update| update == "clear secrets") && events.iter().any(|update| update == "unlock"), "no open but empty space: {events:?}");
        assert!(!events.iter().any(|update| update.starts_with("error ")), "{events:?}");
        assert!(!fixture.controller.client.unlocked());
    }

    #[test]
    fn a_session_the_daemon_ends_before_the_list_shows_still_locks_fully() {
        let mut fixture = Fixture::unlocked();
        let changed = fixture._daemon.as_ref().unwrap().unlocked(&[json!({ "op": "change-password", "current": crate::testing::MASTER, "new": "a new long password" })]);
        assert!(changed.get("ok").is_some(), "{changed}");
        fixture.controller.load_entries(true);
        let events = updates(&fixture.settle());
        assert!(events.iter().any(|update| update == "clear secrets") && events.iter().any(|update| update == "unlock"), "{events:?}");
        assert!(!fixture.controller.reading_value && !fixture.controller.loading_entries);
    }

    #[test]
    fn showing_hidden_fields_inside_a_hidden_space_takes_that_space_password() {
        let mut fixture = hidden_fixture();
        fixture.controller.verify_password(Zeroizing::new(crate::testing::MASTER.into()));
        assert_eq!(updates(&fixture.settle()), ["password false Wrong password"], "the master password does not open this space's fields");
        fixture.controller.verify_password(Zeroizing::new(HIDDEN.into()));
        assert_eq!(updates(&fixture.settle()), ["password true "]);
    }

    #[test]
    fn locking_while_a_change_runs_stops_the_spinner() {
        let mut fixture = Fixture::unlocked();
        fixture.controller.change_password(
            Zeroizing::new(crate::testing::MASTER.into()),
            Zeroizing::new("second ordinary".into()),
            Zeroizing::new("second ordinary".into()),
        );
        fixture.controller.lock_session(true);
        let events = updates(&fixture.settle());
        let spinner = events.iter().rev().find(|update| update.starts_with("loading "));
        assert_eq!(spinner.map(String::as_str), Some("loading false"), "the unlock screen must not stay on Unlocking…: {events:?}");
    }

    #[test]
    fn a_failed_listen_load_reports_the_screen() {
        let mut fixture = Fixture::offline();
        fixture.controller.load_listen();
        let events = updates(&fixture.settle());
        assert!(events.iter().any(|update| update == "screen failed listen"), "the failed listen load is reported: {events:?}");
        assert!(events.iter().any(|update| update == "error The Tessera daemon is not running"), "{events:?}");
    }

    fn saved(fixture: &Fixture, title: &str) -> String {
        let reply = fixture._daemon.as_ref().unwrap().unlocked(&[json!({ "op": "create", "kind": "login", "fields": [{ "name": "title", "value": title }, { "name": "password", "value": "s3cret" }] })]);
        reply["ok"]["id"].as_str().unwrap().to_owned()
    }

    #[test]
    fn a_change_asked_for_during_a_read_is_done_after_it() {
        let mut fixture = Fixture::unlocked();
        let (first, second) = (saved(&fixture, "First"), saved(&fixture, "Second"));
        fixture.controller.load_entries(false);
        fixture.settle();
        fixture.controller.load_details(first.clone(), false, false, 30);
        fixture.controller.delete_entries(vec![first]);
        let events = updates(&fixture.settle());
        assert!(events.contains(&"done 1 entry moved to the trash".to_owned()), "{events:?}");
        fixture.controller.load_details(second, false, false, 30);
        fixture.controller.undo();
        let events = updates(&fixture.settle());
        assert!(events.contains(&"done 1 entry restored from the trash".to_owned()), "{events:?}");
        fixture.controller.load_entries(false);
        fixture.controller.change_password(secret(crate::testing::MASTER), secret("second ordinary"), secret("second ordinary"));
        let events = updates(&fixture.settle());
        assert!(events.contains(&"change password finished".to_owned()), "{events:?}");
    }

    #[test]
    fn everything_a_person_asks_for_during_a_read_is_answered() {
        let mut fixture = Fixture::unlocked();
        let xml = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures/keepassxc.xml").to_str().unwrap().to_owned();
        fixture.controller.preview_import(xml.clone(), secret(""), String::new(), 1);
        let preview = fixture
            .settle()
            .into_iter()
            .find_map(|effect| if let Effect::Ui(Update::ImportPreview(preview, _)) = effect { serde_json::to_value(preview).ok() } else { None })
            .expect("the file is read");
        let key = preview["rows"][0]["key"].as_str().unwrap().to_owned();
        fixture.controller.load_entries(false);
        fixture.controller.preview_import_row(xml.clone(), secret(""), String::new(), key.clone());
        fixture.controller.verify_password(secret(crate::testing::MASTER));
        fixture.controller.import_file(xml, secret(""), String::new(), "folders".into(), String::new(), 2);
        let events = updates(&fixture.settle());
        assert!(events.iter().any(|update| update.starts_with("import row ") && update.contains(&key)), "{events:?}");
        assert!(events.contains(&"password true ".to_owned()), "{events:?}");
        assert!(events.iter().any(|update| update.starts_with("import done ") && update.ends_with(" 2")), "{events:?}");
    }

    #[test]
    fn the_open_trash_follows_other_devices_and_empties_what_is_left() {
        let mut fixture = Fixture::unlocked();
        let (first, second) = (saved(&fixture, "First"), saved(&fixture, "Second"));
        let elsewhere = |fixture: &Fixture, op: &str, id: &str| fixture._daemon.as_ref().unwrap().unlocked(&[json!({ "op": op, "id": id })]);
        fixture.controller.open_main("trash".into());
        fixture.controller.load_entries(false);
        fixture.controller.load_trash();
        fixture.settle();
        elsewhere(&fixture, "trash", &first);
        elsewhere(&fixture, "trash", &second);
        fixture.controller.refresh_status();
        let effects = fixture.settle();
        assert_eq!(screens(&effects, "trash").last().and_then(Value::as_array).map(Vec::len), Some(2));
        elsewhere(&fixture, "purge", &first);
        fixture.controller.empty_trash(vec![first, second]);
        let events = updates(&fixture.settle());
        assert!(events.contains(&"done Trash emptied".to_owned()), "{events:?}");
        assert!(fixture.controller.client.trashed().unwrap().is_empty());
    }

    #[test]
    fn answers_from_before_a_lock_change_nothing_after_it() {
        let mut fixture = Fixture::unlocked();
        fixture.controller.watch_devices();
        fixture.controller.invite(String::new());
        fixture.controller.load_generated();
        let asked = fixture.controller.take_effects();
        fixture.controller.lock();
        fixture.settle();
        fixture.controller.unlock(secret(crate::testing::MASTER));
        fixture.settle();
        for effect in asked {
            if let Effect::Work(work) = effect {
                let replies = Mutex::new(Vec::new());
                work(&|reply| replies.lock().unwrap().push(reply));
                for reply in replies.into_inner().unwrap() {
                    reply(&mut fixture.controller);
                }
            }
        }
        let effects = fixture.settle();
        assert!(screens(&effects, "devices").is_empty() && screens(&effects, "invite").is_empty());
        assert!(!updates(&effects).iter().any(|update| update == "generated" || update == "unlock"));
    }

    #[test]
    fn a_repeated_save_is_done_once() {
        let mut fixture = Fixture::unlocked();
        let request = json!({ "originalPath": "", "kind": "login", "group": "", "title": "Once", "values": { "password": "s3cret" } });
        fixture.controller.load_entries(false);
        fixture.controller.save_entry(request.clone());
        fixture.controller.save_entry(request.clone());
        let events = updates(&fixture.settle());
        assert_eq!(events.iter().filter(|update| update.starts_with("saved ")).count(), 1, "{events:?}");
        assert!(!events.iter().any(|update| update.starts_with("duplicate ")), "{events:?}");
        fixture.controller.save_entry(json!({ "originalPath": "", "kind": "login", "group": "", "title": "Twice", "values": { "password": "s3cret" } }));
        fixture.controller.save_entry(json!({ "originalPath": "", "kind": "login", "group": "", "title": "Twice", "values": { "password": "s3cret" } }));
        let events = updates(&fixture.settle());
        assert!(!events.iter().any(|update| update.starts_with("duplicate ")), "{events:?}");
    }

    #[test]
    fn nothing_is_left_to_undo_or_to_do_after_the_vault_locks() {
        let mut fixture = Fixture::unlocked();
        let path = saved(&fixture, "Mail");
        fixture.controller.delete_entries(vec![path.clone()]);
        fixture.settle();
        assert!(fixture.controller.pending_undo.is_some());
        fixture.controller.load_entries(false);
        fixture.controller.empty_trash(vec![path]);
        fixture.controller.lock();
        let events = updates(&fixture.settle());
        assert!(events.contains(&"undo false".to_owned()), "{events:?}");
        assert!(fixture.controller.pending_undo.is_none());
        fixture.controller.unlock(secret(crate::testing::MASTER));
        fixture.settle();
        assert_eq!(fixture.controller.client.trashed().unwrap().len(), 1, "a change that did not start before the lock is given up");
    }

    #[test]
    fn a_daemon_that_stopped_locks_the_window_and_is_said() {
        let mut fixture = Fixture::unlocked();
        fixture.controller.refresh_status();
        fixture.settle();
        assert!(!fixture.controller.unreachable);
        fixture._daemon.as_mut().unwrap().kill();
        fixture.controller.refresh_status();
        let events = updates(&fixture.settle());
        assert!(events.contains(&"clear secrets".to_owned()), "{events:?}");
        assert!(fixture.controller.unreachable && fixture.controller.status.is_none());
    }

    #[test]
    #[cfg(unix)]
    fn a_vault_folder_that_cannot_be_written_is_not_called_a_missing_service() {
        use std::os::unix::fs::PermissionsExt;
        let mut fixture = Fixture::unlocked();
        let state = fixture._daemon.as_ref().unwrap().state();
        let files: Vec<_> = std::fs::read_dir(&state).unwrap().map(|file| file.unwrap().path()).filter(|path| path.is_file()).collect();
        let allow = |file: u32, folder: u32| {
            for path in &files {
                std::fs::set_permissions(path, std::fs::Permissions::from_mode(file)).unwrap();
            }
            std::fs::set_permissions(&state, std::fs::Permissions::from_mode(folder)).unwrap();
        };
        fixture.controller.lock_session(true);
        fixture.settle();
        allow(0o400, 0o500);
        fixture.controller.refresh_status();
        fixture.settle();
        let (unreachable, trouble) = (fixture.controller.unreachable, fixture.controller.vault_trouble.clone());
        allow(0o600, 0o700);
        assert!(unreachable && trouble.contains("could not be read or written"), "{unreachable} {trouble}");
        fixture.controller.refresh_status();
        fixture.settle();
        assert!(!fixture.controller.unreachable && fixture.controller.vault_trouble.is_empty());
    }

    #[test]
    fn a_failed_refresh_keeps_the_vault_open() {
        let mut fixture = Fixture::unlocked();
        fixture.controller.load_entries(false);
        fixture.settle();
        fixture.controller.load_entries(true);
        fixture.controller.take_effects();
        let token = fixture.controller.session_generation;
        fixture.controller.entries_answered(token, Err(Failure::from("the database is busy")));
        let events = updates(&fixture.settle());
        assert!(events.contains(&"error the database is busy".to_owned()), "{events:?}");
        assert!(!events.contains(&"unlock".to_owned()), "{events:?}");
        assert!(fixture.controller.client.unlocked());
        assert!(!fixture.controller.refreshing);
    }

    #[test]
    fn hidden_entries_are_known_as_hidden_before_the_list_shows() {
        let mut fixture = hidden_fixture();
        fixture.controller.lock();
        fixture.settle();
        assert!(!fixture.controller.hidden_space());
        fixture.controller.unlock(secret(HIDDEN));
        let unlocking = fixture.controller.take_effects();
        for effect in unlocking {
            if let Effect::Work(work) = effect {
                let replies = Mutex::new(Vec::new());
                work(&|reply| replies.lock().unwrap().push(reply));
                for reply in replies.into_inner().unwrap() {
                    reply(&mut fixture.controller);
                }
            }
        }
        assert!(fixture.controller.hidden_space(), "website icons of a hidden space are never asked for, whichever answer comes first");
    }

    #[test]
    fn a_sync_that_reached_nobody_does_not_claim_success() {
        let mut fixture = Fixture::unlocked();
        fixture.controller.refresh_status();
        fixture.settle();
        fixture.controller.sync_now();
        let events = updates(&fixture.settle());
        assert!(!events.iter().any(|update| update.contains("Synced")), "{events:?}");
        assert!(events.iter().any(|update| update.starts_with("status ")), "{events:?}");
        assert_eq!(fixture.controller.status.as_ref().unwrap().last_sync, fixture.controller.client.status().unwrap().last_sync);
    }

    #[test]
    fn an_edit_of_an_entry_changed_elsewhere_is_loaded_again_instead_of_lost() {
        let mut fixture = Fixture::unlocked();
        let path = saved(&fixture, "Mail");
        let snapshot = fixture.controller.client.editable(&path).unwrap().snapshot;
        fixture._daemon.as_ref().unwrap().unlocked(&[json!({ "op": "update", "id": path, "fields": [{ "name": "notes", "value": "changed elsewhere" }] })]);
        fixture.controller.save_entry_from("main".into(), json!({ "originalPath": path, "kind": "login", "group": "", "title": "Mail", "snapshot": snapshot, "values": { "password": "mine" } }));
        let effects = fixture.settle();
        assert_eq!(screens(&effects, "editorConflict"), [json!({ "editor": "main", "path": path })]);
        assert!(updates(&effects).iter().any(|update| update.starts_with("error ")));
        assert!(!fixture.controller.reading_value);
    }

    #[test]
    fn pages_asked_for_while_the_entries_load_are_answered_after_them() {
        let mut fixture = Fixture::unlocked();
        fixture.controller.load_entries(false);
        fixture.controller.load_listen();
        fixture.controller.load_activity();
        let effects = fixture.settle();
        assert_eq!(screens(&effects, "listen").len(), 1);
        let events = updates(&effects);
        assert!(events.iter().any(|update| update.starts_with("activity ") && !update.starts_with("activity failed")), "{events:?}");
    }

    #[test]
    fn the_shortcut_without_a_vault_opens_the_setup_window() {
        let mut fixture = Fixture::empty_daemon();
        fixture.controller.refresh_status();
        fixture.settle();
        assert!(fixture.controller.needs_setup());
        fixture.controller.quick();
        let events = updates(&fixture.settle());
        assert!(events.iter().any(|update| update == "main welcome"), "the setup window opens instead of a quick window: {events:?}");
        assert!(!events.iter().any(|update| update.starts_with("open ")), "no quick window without a vault: {events:?}");
        fixture.controller.show();
        let events = updates(&fixture.settle());
        assert!(events.iter().any(|update| update == "main welcome"), "{events:?}");
    }

    fn blamed(effects: &[Effect]) -> Vec<String> {
        effects
            .iter()
            .filter_map(|effect| match effect {
                Effect::Ui(Update::Screen { screen: "wizardField", data }) => Some(data.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn restoring_a_damaged_or_wrong_backup_opens_no_vault() {
        let mut fixture = Fixture::empty_daemon();
        let directory = tempfile::tempdir().unwrap();
        let not_backup = directory.path().join("not-a-backup.tessera");
        std::fs::write(&not_backup, b"hello").unwrap();
        fixture.controller.restore_backup(not_backup.to_string_lossy().into_owned(), Zeroizing::new(crate::testing::MASTER.into()), "Desk".into());
        assert_eq!(blamed(&fixture.settle()), ["\"file\""]);
        assert!(!fixture.controller.client.status().unwrap().vault, "a refused restore leaves no vault");

        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../core/tests/fixtures/backup.tessera");
        fixture.controller.restore_backup(path.to_owned(), Zeroizing::new("wrong horse battery".into()), "Desk".into());
        assert_eq!(blamed(&fixture.settle()), ["\"password\""]);
        assert!(!fixture.controller.client.status().unwrap().vault, "a wrong password leaves no vault");
    }

    #[test]
    fn restoring_a_huge_file_is_refused_before_reading_it() {
        let mut fixture = Fixture::empty_daemon();
        let directory = tempfile::tempdir().unwrap();
        let huge = directory.path().join("huge.tessera");
        let file = std::fs::File::create(&huge).unwrap();
        file.set_len(25 * 1024 * 1024).unwrap();
        fixture.controller.restore_backup(huge.to_string_lossy().into_owned(), Zeroizing::new(crate::testing::MASTER.into()), "Desk".into());
        let events = updates(&fixture.settle());
        assert!(events.iter().any(|update| update == "error This file is too big to be a backup"), "{events:?}");
    }
}
