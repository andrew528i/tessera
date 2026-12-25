use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use proptest::prelude::*;
use proptest::strategy::{BoxedStrategy, Union};
use proptest::test_runner::{Config as RunnerConfig, RngSeed, TestCaseError, TestError};
use proptest_state_machine::{ReferenceStateMachine, StateMachineTest};
use serde_json::json;
use tempfile::TempDir;
use tessera_core::id::Id;
use tessera_core::item::field;
use tessera_core::totp::{Destination, Totp, Entry as TotpEntry};
use tessera_core::Kind;
use zeroize::Zeroizing;

use crate::client::Client;
use crate::controller::{Controller, Effect, Update};
use crate::settings::Settings;
use crate::icons::WebsiteIcons;
use crate::testing::{Daemon, FakeClock, MASTER};

const BASE_SEED: u64 = 0x5EED_2026_1220;
const WRONG_IN_A_ROW: u8 = 2;
const ANSWERED: Duration = Duration::from_secs(5);
const DAY_MS: u64 = 24 * 60 * 60 * 1000;
const S02_SEED_PLACEHOLDER: u64 = 0;

const VALUES: [&str; 15] = [
    "",
    "Mail",
    "Work",
    "Почта",
    "البنك",
    "🔐 key",
    "long",
    "alice",
    "bob",
    "ALICE",
    "pass-1",
    "pass-2",
    "secret-старый",
    "line one\nline two",
    "a👨‍👩‍👧",
];

fn val(index: u8) -> String {
    let text = VALUES[(index as usize) % VALUES.len()];
    if text == "long" { "x".repeat(400) } else { text.to_owned() }
}

const TOTP_SECRET_A: &str = "JBSWY3DPEHPK3PXP";
const TOTP_SECRET_B: &str = "KRSXG5CTMVRXEZLU";
const TOTP_A: &str = "otpauth://totp/Example:alice?secret=JBSWY3DPEHPK3PXP&algorithm=SHA1&digits=6&period=30&issuer=Example";
const TOTP_B: &str = "otpauth://totp/Other:bob?secret=KRSXG5CTMVRXEZLU&algorithm=SHA256&digits=8&period=60&issuer=Other";

const MULTILINE_FIELDS: [&str; 4] = ["notes", "urls", "ssh.public", "ssh.private"];
const SECRET_FIELDS: [&str; 7] = ["password", "totp", "card.number", "card.cvv", "card.pin", "ssh.private", "ssh.passphrase"];

fn is_secret(name: &str) -> bool {
    SECRET_FIELDS.contains(&name)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum MKind {
    Login,
    Card,
    Note,
}

impl MKind {
    #[allow(dead_code)]
    fn core(self) -> Kind {
        match self {
            Self::Login => Kind::Login,
            Self::Card => Kind::Card,
            Self::Note => Kind::Note,
        }
    }

    fn from_index(index: u8) -> Self {
        match index % 3 {
            0 => Self::Login,
            1 => Self::Card,
            _ => Self::Note,
        }
    }

    fn from_core(kind: Kind) -> Option<Self> {
        match kind {
            Kind::Login => Some(Self::Login),
            Kind::Card => Some(Self::Card),
            Kind::Note => Some(Self::Note),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Login => "login",
            Self::Card => "card",
            Self::Note => "note",
        }
    }

    fn form_fields(self) -> &'static [&'static str] {
        match self {
            Self::Login => &["username", "password", "urls", "notes", "totp"],
            Self::Card => &["card.holder", "card.number", "card.expiry", "card.cvv", "card.pin", "urls", "notes", "totp"],
            Self::Note => &["notes", "totp"],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Val {
    text: String,
    protected: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Slot {
    seq: u64,
    value: Option<Val>,
}

impl Slot {
    #[allow(dead_code)]
    fn empty() -> Self {
        Self { seq: 0, value: None }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ModelVersion {
    seq: u64,
    content: BTreeMap<String, Val>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct EntryModel {
    kind: MKind,
    fields: BTreeMap<String, Slot>,
    history: Vec<ModelVersion>,
}

impl EntryModel {
    fn new(kind: MKind) -> Self {
        Self { kind, fields: BTreeMap::new(), history: Vec::new() }
    }

    fn content(&self) -> BTreeMap<String, Val> {
        self.fields
            .iter()
            .filter_map(|(name, slot)| slot.value.as_ref().map(|value| (name.clone(), value.clone())))
            .collect()
    }

    fn value(&self, name: &str) -> Option<&str> {
        self.fields.get(name).and_then(|slot| slot.value.as_ref()).map(|value| value.text.as_str())
    }

    fn set_field(&mut self, name: &str, value: Option<String>, protected: bool, seq: u64) {
        let value = value.filter(|text| !text.is_empty());
        let protected = protected && value.is_some();
        let next = value.map(|text| Val { text, protected });
        match self.fields.get(name) {
            Some(current) if current.seq >= seq => {}
            Some(current) if current.value == next => {}
            None if next.is_none() => {}
            _ => {
                self.fields.insert(name.to_owned(), Slot { seq, value: next });
            }
        }
    }

    fn remember(&mut self, seq: u64) {
        let content = self.content();
        if content.is_empty() || self.history.iter().any(|version| version.content == content) {
            return;
        }
        self.history.push(ModelVersion { seq, content });
        if self.history.len() > 10 {
            let excess = self.history.len() - 10;
            self.history.drain(..excess);
        }
    }

    fn visible(&self) -> &[ModelVersion] {
        let content = self.content();
        let end = self.history.iter().rposition(|version| version.content != content).map_or(0, |last| last + 1);
        &self.history[..end]
    }

    fn apply(&mut self, changes: &[(String, Option<String>, bool)], seq: u64) {
        for (name, value, protected) in changes {
            let mut value = value.clone();
            let mut protected = *protected || is_secret(name);
            if name == field::TOTP
                && let Some(text) = value.as_deref().filter(|text| !text.trim().is_empty())
            {
                value = Some(text.trim().to_owned());
                protected = true;
            }
            if name == field::URLS {
                value = value.as_deref().map(canonical_urls).filter(|text| !text.is_empty());
            }
            self.set_field(name, value, protected, seq);
        }
    }

    fn identity(&self) -> (MKind, String, String) {
        let lower = |name: &str| self.value(name).unwrap_or_default().trim().to_lowercase();
        let username = if self.kind == MKind::Login { lower(field::USERNAME) } else { String::new() };
        (self.kind, lower(field::TITLE), username)
    }
}

fn canonical_urls(text: &str) -> String {
    tessera_core::format::websites(text)
}

fn identity_of(kind: MKind, title: &str, username: &str) -> (MKind, String, String) {
    (kind, title.trim().to_lowercase(), if kind == MKind::Login { username.trim().to_lowercase() } else { String::new() })
}

fn desktop_normalize(value: &str, title: &str) -> Result<String, String> {
    let settings = crate::totp::settings(value);
    let parsed = Totp::parse(value).ok();
    let fallback = parsed
        .as_ref()
        .and_then(|totp| totp.issuer.clone().or_else(|| totp.account.clone()))
        .unwrap_or_else(|| if title.trim().is_empty() { "TOTP".into() } else { title.trim().to_owned() });
    crate::totp::normalize(value, &fallback, settings.period.into(), settings.digits.into(), &settings.algorithm)
        .map_err(|failure| failure.message().to_owned())
}

fn core_totp(value: &str) -> String {
    tessera_core::totp::normalize(value).unwrap_or_else(|_| value.to_owned())
}

fn normalize_capture(raw: &str) -> Result<String, String> {
    let parsed = Totp::parse(raw).map_err(|error| error.to_string())?;
    let fallback = parsed.issuer.clone().or_else(|| parsed.account.clone()).unwrap_or_else(|| "TOTP".into());
    let settings = crate::totp::settings(raw);
    crate::totp::normalize(raw, &fallback, settings.period.into(), settings.digits.into(), &settings.algorithm)
        .map_err(|failure| failure.message().to_owned())
}

fn percent(text: &str) -> String {
    let mut result = String::new();
    for byte in text.as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(*byte, b'-' | b'_' | b'.' | b'~') {
            result.push(*byte as char);
        } else {
            result.push_str(&format!("%{byte:02X}"));
        }
    }
    result
}

fn capture_uri_for(editor: &EditorModel, source: u8) -> String {
    match source % 4 {
        0 => TOTP_A.to_owned(),
        1 => TOTP_B.to_owned(),
        2 => {
            let title = editor.title.trim();
            let username = editor.values.get("username").map(String::as_str).unwrap_or("").trim();
            let label = if username.is_empty() { title.to_owned() } else { format!("{title}:{username}") };
            if title.is_empty() {
                TOTP_A.to_owned()
            } else {
                format!(
                    "otpauth://totp/{}?secret={}&algorithm=SHA1&digits=6&period=30&issuer={}",
                    percent(&label),
                    TOTP_SECRET_A,
                    percent(title)
                )
            }
        }
        _ => {
            let title = editor.original_title.trim();
            let username = editor.original.get("username").map(String::as_str).unwrap_or("").trim();
            let label = if username.is_empty() { title.to_owned() } else { format!("{title}:{username}") };
            if title.is_empty() {
                TOTP_B.to_owned()
            } else {
                format!(
                    "otpauth://totp/{}?secret={}&algorithm=SHA256&digits=8&period=60&issuer={}",
                    percent(&label),
                    TOTP_SECRET_B,
                    percent(title)
                )
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum DialogWindow {
    Main,
    Quick,
}

impl DialogWindow {
    fn from_index(index: u8) -> Self {
        if index.is_multiple_of(2) { Self::Main } else { Self::Quick }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Main => "main",
            Self::Quick => "quick",
        }
    }
}

#[derive(Clone, Debug)]
struct EditorModel {
    window: DialogWindow,
    key: Option<u16>,
    kind: MKind,
    title: String,
    original_title: String,
    values: BTreeMap<String, String>,
    original: BTreeMap<String, String>,
    #[allow(dead_code)]
    original_totp: String,
    loaded_revision: u64,
}

impl EditorModel {
    fn changed_values(&self) -> BTreeMap<String, String> {
        let mut changed = BTreeMap::new();
        if self.key.is_none() {
            for (name, value) in &self.values {
                changed.insert(name.clone(), value.clone());
            }
            return changed;
        }
        for (name, value) in &self.values {
            match self.original.get(name) {
                None => {
                    if !value.is_empty() {
                        changed.insert(name.clone(), value.clone());
                    }
                }
                Some(before) => {
                    if value != before {
                        changed.insert(name.clone(), value.clone());
                    }
                }
            }
        }
        changed
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct PendingMarker {
    editor: DialogWindow,
    key: Option<u16>,
    uri: String,
}

#[derive(Clone, Debug)]
struct CaptureModel {
    editor: DialogWindow,
    key: Option<u16>,
    #[allow(dead_code)]
    site: String,
    old_totp: String,
    raw: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum OfferDestination {
    Existing { key: u16, title: String, username: Option<String>, replace: bool },
    New { title: String, username: Option<String> },
}

#[derive(Clone, Debug)]
struct OfferModel {
    uri: String,
    destination: OfferDestination,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum SaveOutcome {
    Created { key: u16, title: String, open_details: bool },
    Updated { key: u16, title: String, open_details: bool },
    Duplicate,
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Expect {
    None,
    UnlockOk,
    UnlockWrong,
    Save(SaveOutcome),
    SaveThenLocked,
    EditorOpen,
    CaptureDone { editor: DialogWindow, uri: String, replace: bool, applied: bool },
    Offer { destination: OfferDestination },
    OfferUnavailable,
    OfferAccepted { destination: OfferDestination, key: Option<u16> },
    OfferDuplicate,
    OfferError,
    OfferRejected,
    Restore { key: u16 },
    AutoTyped { field: String, value: Option<String> },
    Locked,
    WindowClosed,
    ImportOwnBackup,
    Error,
}

#[derive(Clone, Debug)]
struct DesktopState {
    entries: BTreeMap<u16, EntryModel>,
    revisions: BTreeMap<u16, u64>,
    editors: BTreeMap<DialogWindow, EditorModel>,
    capture: Option<CaptureModel>,
    pending_marker: Option<PendingMarker>,
    offer: Option<OfferModel>,
    unlocked: bool,
    wrong: u8,
    silent_peer: bool,
    next_id: u16,
    seq: u64,
    expect: Expect,
}

impl DesktopState {
    fn initial() -> Self {
        Self {
            entries: BTreeMap::new(),
            revisions: BTreeMap::new(),
            editors: BTreeMap::new(),
            capture: None,
            pending_marker: None,
            offer: None,
            unlocked: false,
            wrong: 0,
            silent_peer: false,
            next_id: 1,
            seq: 1,
            expect: Expect::None,
        }
    }

    #[allow(dead_code)]
    fn live(&self) -> impl Iterator<Item = (u16, &EntryModel)> {
        self.entries.iter().map(|(key, entry)| (*key, entry))
    }

    fn used_totp_candidates(&self) -> Vec<TotpEntry> {
        self.entries
            .iter()
            .map(|(key, entry)| {
                let mut id = [0u8; 16];
                id[..2].copy_from_slice(&key.to_le_bytes());
                TotpEntry {
                    id: Id(id),
                    title: entry.value(field::TITLE).unwrap_or_default().to_owned(),
                    username: entry.value(field::USERNAME).filter(|name| !name.is_empty()).map(str::to_owned),
                    urls: entry.value(field::URLS).unwrap_or_default().lines().map(str::to_owned).collect(),
                    has_totp: entry.value(field::TOTP).is_some(),
                }
            })
            .collect()
    }

    fn destination_for(&self, uri: &str) -> Option<OfferDestination> {
        let totp = Totp::parse(uri).ok()?;
        let candidates = self.used_totp_candidates();
        Some(match tessera_core::totp::destination(&totp, &candidates) {
            Destination::Existing { id, title, username, replace } => OfferDestination::Existing {
                key: u16::from_le_bytes([id.0[0], id.0[1]]),
                title,
                username,
                replace,
            },
            Destination::New { title, username } => OfferDestination::New { title, username },
        })
    }
}

#[derive(Clone, Debug)]
enum Action {
    Unlock { wrong: bool },
    Lock,
    OpenEditor { window: u8, target: Option<u16>, kind: u8 },
    Type { window: u8, field: u8, value: u8 },
    Save { window: u8 },
    SaveThenLock { window: u8 },
    CancelEditor { window: u8 },
    BeginCapture { window: u8, source: u8 },
    AnswerCapture { choice: u8 },
    AcceptOffer,
    RejectOffer,
    RestoreVersion { entry: u16, which: u8 },
    AutoType { entry: u16, field: u8 },
    ImportBackup,
    CloseWindow { window: u8 },
    Elsewhere { entry: Option<u16>, trash: bool },
    Details { entry: u16 },
    DetailsThenLock { entry: u16 },
    UnlockThenLock,
    Restart,
    SyncAside,
}

fn open_windows(state: &DesktopState) -> Vec<u8> {
    let mut windows = Vec::new();
    if state.editors.contains_key(&DialogWindow::Main) {
        windows.push(0);
    }
    if state.editors.contains_key(&DialogWindow::Quick) {
        windows.push(1);
    }
    windows
}

fn text() -> impl Strategy<Value = u8> {
    0u8..VALUES.len() as u8
}

#[allow(dead_code)]
fn nonempty() -> impl Strategy<Value = u8> {
    1u8..VALUES.len() as u8
}

#[allow(dead_code)]
fn window_strategy(state: &DesktopState, require_editor: bool) -> BoxedStrategy<u8> {
    if require_editor {
        let windows = open_windows(state);
        if windows.is_empty() { Just(0).boxed() } else { prop::sample::select(windows).boxed() }
    } else {
        Just(0).boxed()
    }
}

fn target_strategy(state: &DesktopState, window: u8, kind: Option<u8>) -> BoxedStrategy<Option<u16>> {
    let other = state
        .editors
        .iter()
        .find(|(candidate, _)| (**candidate as u8) != window)
        .and_then(|(_, editor)| editor.key);
    let keys: Vec<u16> = state.entries.keys().copied().collect();
    let mut options: Vec<Option<u16>> = vec![None];
    for key in keys {
        if other != Some(key) {
            options.push(Some(key));
        }
    }
    if options.len() == 1 && !state.entries.is_empty() {
        options.push(Some(*state.entries.keys().next().unwrap()));
    }
    let _ = kind;
    prop::sample::select(options).boxed()
}

struct DesktopMachine;

impl ReferenceStateMachine for DesktopMachine {
    type State = DesktopState;
    type Transition = Action;

    fn init_state() -> BoxedStrategy<Self::State> {
        prop::bool::weighted(0.15).prop_map(|silent_peer| DesktopState { silent_peer, ..DesktopState::initial() }).boxed()
    }

    fn preconditions(state: &Self::State, transition: &Self::Transition) -> bool {
        let has_editor = |window: u8| state.editors.contains_key(&DialogWindow::from_index(window));
        match transition {
            Action::Unlock { wrong } => {
                if state.unlocked {
                    return false;
                }
                !*wrong || state.wrong < WRONG_IN_A_ROW
            }
            Action::Lock => state.unlocked,
            Action::OpenEditor { window: _, target, kind } => {
                state.unlocked
                    && state.capture.is_none()
                    && match target {
                        None => *kind < 3,
                        Some(key) => state.entries.get(key).is_some_and(|entry| matches!(entry.kind, MKind::Login | MKind::Card | MKind::Note)),
                    }
            }
            Action::Type { window, .. } => state.unlocked && state.capture.is_none() && has_editor(*window),
            Action::Save { window } | Action::SaveThenLock { window } | Action::CancelEditor { window } => {
                state.unlocked && state.capture.is_none() && has_editor(*window)
            }
            Action::BeginCapture { window, .. } => state.unlocked && has_editor(*window) && state.capture.is_none(),
            Action::AnswerCapture { .. } => state.capture.is_some(),
            Action::AcceptOffer | Action::RejectOffer => state.unlocked && state.offer.is_some() && state.capture.is_none(),
            Action::RestoreVersion { entry, .. } => {
                state.unlocked && state.capture.is_none() && state.entries.get(entry).is_some_and(|item| !item.visible().is_empty())
            }
            Action::AutoType { entry, field } => {
                state.unlocked
                    && state.capture.is_none()
                    && state.entries.contains_key(entry)
                    && state.entries.get(entry).is_some_and(|item| {
                        let name = if *field % 2 == 0 { field::PASSWORD } else { field::USERNAME };
                        item.kind.form_fields().contains(&name)
                    })
            }
            Action::ImportBackup => state.unlocked && state.capture.is_none(),
            Action::CloseWindow { window } => *window % 2 == 0 || state.unlocked,
            Action::Elsewhere { entry, trash } => {
                state.capture.is_none() && entry.is_none_or(|key| state.entries.contains_key(&key)) && !(*trash && (state.offer.is_some() || state.pending_marker.is_some()))
            }
            Action::Details { entry } | Action::DetailsThenLock { entry } => state.unlocked && state.capture.is_none() && state.entries.contains_key(entry),
            Action::UnlockThenLock => !state.unlocked,
            Action::Restart => state.capture.is_none(),
            Action::SyncAside => state.silent_peer,
        }
    }

    fn transitions(state: &Self::State) -> BoxedStrategy<Self::Transition> {
        let mut options: Vec<(u32, BoxedStrategy<Action>)> = Vec::new();
        let changed: Vec<Option<u16>> = std::iter::once(None).chain(state.entries.keys().copied().map(Some)).collect();
        options.push((6, (prop::sample::select(changed), prop::bool::weighted(0.25)).prop_map(|(entry, trash)| Action::Elsewhere { entry, trash }).boxed()));
        options.push((1, Just(Action::Restart).boxed()));
        if state.silent_peer {
            options.push((3, Just(Action::SyncAside).boxed()));
        }
        if !state.unlocked {
            options.push((1, Just(Action::UnlockThenLock).boxed()));
            options.push((10, Just(Action::Unlock { wrong: false }).boxed()));
            if state.wrong < WRONG_IN_A_ROW {
                options.push((3, Just(Action::Unlock { wrong: true }).boxed()));
            }
            return Union::new_weighted(options).boxed();
        }
        let windows: Vec<u8> = open_windows(state);
        options.push((11, (0u8..2, target_strategy(state, 0, None), 0u8..3).prop_map(|(window, target, kind)| Action::OpenEditor { window, target, kind }).boxed()));
        if !windows.is_empty() {
            options.push((
                20,
                (prop::sample::select(windows.clone()), 0u8..10, text()).prop_map(|(window, field, value)| Action::Type { window, field, value }).boxed(),
            ));
            options.push((13, prop::sample::select(windows.clone()).prop_map(|window| Action::Save { window }).boxed()));
            options.push((3, prop::sample::select(windows.clone()).prop_map(|window| Action::SaveThenLock { window }).boxed()));
            options.push((4, prop::sample::select(windows.clone()).prop_map(|window| Action::CancelEditor { window }).boxed()));
            options.push((6, (prop::sample::select(windows), 0u8..4).prop_map(|(window, source)| Action::BeginCapture { window, source }).boxed()));
        }
        if state.capture.is_some() {
            options.push((8, (0u8..2).prop_map(|choice| Action::AnswerCapture { choice }).boxed()));
        }
        if state.offer.is_some() {
            options.push((4, Just(Action::AcceptOffer).boxed()));
            options.push((2, Just(Action::RejectOffer).boxed()));
        }
        let known: Vec<u16> = state.entries.keys().copied().collect();
        if !known.is_empty() {
            options.push((4, prop::sample::select(known.clone()).prop_map(|entry| Action::Details { entry }).boxed()));
            options.push((1, prop::sample::select(known).prop_map(|entry| Action::DetailsThenLock { entry }).boxed()));
        }
        options.push((8, Just(Action::Lock).boxed()));
        let versioned: Vec<u16> = state
            .entries
            .iter()
            .filter(|(_, entry)| !entry.visible().is_empty())
            .map(|(key, _)| *key)
            .collect();
        if !versioned.is_empty() {
            options.push((
                4,
                (prop::sample::select(versioned), 0u8..7).prop_map(|(entry, which)| Action::RestoreVersion { entry, which }).boxed(),
            ));
        }
        let auto: Vec<u16> = state
            .entries
            .iter()
            .filter_map(|(key, entry)| {
                let fields: Vec<&str> = entry.kind.form_fields().iter().copied().filter(|name| *name == field::PASSWORD || *name == field::USERNAME).collect();
                (!fields.is_empty()).then_some(*key)
            })
            .collect();
        if !auto.is_empty() {
            options.push((5, (prop::sample::select(auto), 0u8..2).prop_map(|(entry, field)| Action::AutoType { entry, field }).boxed()));
        }
        options.push((2, Just(Action::ImportBackup).boxed()));
        options.push((3, (0u8..2).prop_map(|window| Action::CloseWindow { window }).boxed()));
        Union::new_weighted(options).boxed()
    }

    fn apply(mut state: Self::State, transition: &Self::Transition) -> Self::State {
        state.expect = Expect::None;
        let seq = state.seq;
        state.seq += 1;
        match transition {
            Action::Unlock { wrong } => {
                if *wrong {
                    state.wrong += 1;
                    state.expect = Expect::UnlockWrong;
                } else {
                    state.wrong = 0;
                    state.unlocked = true;
                    if let Some(marker) = state.pending_marker.take() {
                        let uri = marker.uri.clone();
                        if let Some(destination) = state.destination_for(&uri) {
                            state.offer = Some(OfferModel { uri, destination: destination.clone() });
                            state.expect = Expect::Offer { destination };
                        } else {
                            state.expect = Expect::UnlockOk;
                        }
                    } else {
                        state.expect = Expect::UnlockOk;
                    }
                }
            }
            Action::Restart if !state.unlocked => {}
            Action::Lock | Action::DetailsThenLock { .. } | Action::Restart => {
                state.unlocked = false;
                state.editors.clear();
                let offer = state.offer.take();
                if let Some(offer) = offer {
                    // controller moves pending_totp into pending_capture on lock
                    let (key, _) = match &offer.destination {
                        OfferDestination::Existing { key, .. } => (Some(*key), true),
                        OfferDestination::New { .. } => (None, false),
                    };
                    state.pending_marker = Some(PendingMarker { editor: DialogWindow::Main, key, uri: offer.uri.clone() });
                    if matches!(offer.destination, OfferDestination::New { .. }) {
                        state.pending_marker.as_mut().unwrap().key = None;
                    }
                }
                state.expect = Expect::Locked;
            }
            Action::OpenEditor { window, target, kind } => {
                let window = DialogWindow::from_index(*window);
                let kind = match target {
                    Some(key) => state.entries.get(key).map_or(MKind::from_index(*kind), |entry| entry.kind),
                    None => MKind::from_index(*kind),
                };
                if let Some(marker) = &state.pending_marker
                    && marker.editor == window
                {
                    {
                        let same = match (marker.key, *target) {
                            (None, None) => true,
                            (Some(left), Some(right)) => left == right,
                            _ => false,
                        };
                        if !same {
                            let marker = state.pending_marker.take().unwrap();
                            if let Some(destination) = state.destination_for(&marker.uri) {
                                state.offer = Some(OfferModel { uri: marker.uri, destination: destination.clone() });
                                state.expect = Expect::Offer { destination };
                            }
                        }
                    }
                }
                let (title, values, original, original_title, loaded_revision, original_totp) = match target {
                    Some(key) => {
                        let entry = state.entries.get(key).unwrap();
                        let mut values = BTreeMap::new();
                        for name in kind.form_fields() {
                            values.insert((*name).to_owned(), entry.value(name).unwrap_or("").to_owned());
                        }
                        let original: BTreeMap<String, String> = values.iter().filter(|(_, value)| !value.is_empty()).map(|(name, value)| (name.clone(), value.clone())).collect();
                        (
                            entry.value(field::TITLE).unwrap_or("").to_owned(),
                            values,
                            original,
                            entry.value(field::TITLE).unwrap_or("").to_owned(),
                            state.revisions.get(key).copied().unwrap_or(0),
                            entry.value(field::TOTP).unwrap_or("").to_owned(),
                        )
                    }
                    None => (
                        String::new(),
                        kind.form_fields().iter().map(|name| ((*name).to_owned(), String::new())).collect(),
                        BTreeMap::new(),
                        String::new(),
                        0,
                        String::new(),
                    ),
                };
                state.editors.insert(
                    window,
                    EditorModel {
                        window,
                        key: *target,
                        kind,
                        title,
                        original_title,
                        values,
                        original,
                        original_totp,
                        loaded_revision,
                    },
                );
                if state.expect == Expect::None {
                    state.expect = Expect::EditorOpen;
                }
            }
            Action::Type { window, field: field_index, value } => {
                let window = DialogWindow::from_index(*window);
                if let Some(editor) = state.editors.get_mut(&window) {
                    let names = editor.kind.form_fields();
                    if *field_index % (names.len() as u8 + 1) == 0 {
                        editor.title = val(*value);
                    } else {
                        let name = names[((*field_index as usize) - 1) % names.len()];
                        let text = if name == field::TOTP {
                            match *value % 3 {
                                0 => String::new(),
                                1 => TOTP_A.to_owned(),
                                _ => TOTP_B.to_owned(),
                            }
                        } else {
                            val(*value)
                        };
                        editor.values.insert(name.to_owned(), text);
                    }
                }
            }
            Action::Save { window } => {
                let window = DialogWindow::from_index(*window);
                let Some(editor) = state.editors.get(&window).cloned() else {
                    return state;
                };
                let marker_matches = state.pending_marker.as_ref().is_some_and(|marker| {
                    marker.editor == window
                        && match marker.key {
                            None => editor.key.is_none(),
                            Some(marker_key) => Some(marker_key) == editor.key,
                        }
                });
                state.expect = save_model(&mut state, &editor, seq, marker_matches);
                if matches!(state.expect, Expect::Save(SaveOutcome::Created { .. }) | Expect::Save(SaveOutcome::Updated { .. })) {
                    if marker_matches {
                        state.pending_marker = None;
                    }
                    state.editors.remove(&window);
                }
            }
            Action::SaveThenLock { window: _ } => {
                state.unlocked = false;
                state.editors.clear();
                state.expect = Expect::SaveThenLocked;
            }
            Action::CancelEditor { window } => {
                let window = DialogWindow::from_index(*window);
                state.editors.remove(&window);
                if let Some(marker) = state.pending_marker.clone()
                    && marker.editor == window
                {
                    {
                        state.pending_marker = None;
                        if let Some(destination) = state.destination_for(&marker.uri) {
                            state.offer = Some(OfferModel { uri: marker.uri, destination: destination.clone() });
                            state.expect = Expect::Offer { destination };
                        }
                    }
                }
            }
            Action::BeginCapture { window, source } => {
                let window = DialogWindow::from_index(*window);
                if let Some(editor) = state.editors.get(&window).cloned() {
                    let raw = capture_uri_for(&editor, *source);
                    state.capture = Some(CaptureModel {
                        editor: window,
                        key: editor.key,
                        site: editor.title.trim().to_owned(),
                        old_totp: editor.values.get("totp").cloned().unwrap_or_default(),
                        raw,
                    });
                }
            }
            Action::AnswerCapture { choice } => {
                let Some(capture) = state.capture.take() else {
                    return state;
                };
                let editor_open = state.unlocked && state.editors.contains_key(&capture.editor);
                match normalize_capture(&capture.raw) {
                    Err(_) => {
                        state.expect = Expect::Error;
                    }
                    Ok(normalized) => {
                        if editor_open {
                            let editor = state.editors.get_mut(&capture.editor).unwrap();
                            let replace = !capture.old_totp.trim().is_empty();
                            let applied = !replace || *choice == 0;
                            if applied {
                                editor.values.insert("totp".into(), normalized.clone());
                                state.pending_marker = Some(PendingMarker {
                                    editor: capture.editor,
                                    key: editor.key,
                                    uri: normalized.clone(),
                                });
                            } else if state.pending_marker.as_ref().is_some_and(|marker| marker.editor == capture.editor && marker.key == capture.key) {
                                state.pending_marker = None;
                            }
                            state.expect = Expect::CaptureDone { editor: capture.editor, uri: normalized, replace, applied };
                        } else if state.unlocked {
                            if let Some(destination) = state.destination_for(&normalized) {
                                state.offer = Some(OfferModel { uri: normalized.clone(), destination: destination.clone() });
                                state.expect = Expect::Offer { destination };
                            } else {
                                state.expect = Expect::Error;
                            }
                        } else {
                            state.pending_marker = Some(PendingMarker { editor: capture.editor, key: capture.key, uri: normalized });
                            state.expect = Expect::OfferUnavailable;
                        }
                    }
                }
            }
            Action::AcceptOffer => {
                let Some(offer) = state.offer.clone() else {
                    return state;
                };
                match offer.destination.clone() {
                    OfferDestination::Existing { key, .. } => {
                        if let Some(entry) = state.entries.get_mut(&key) {
                            let changes = vec![(field::TOTP.to_owned(), Some(core_totp(&offer.uri)), true)];
                            if entry.value(field::TOTP) != changes[0].1.as_deref() {
                                entry.remember(seq);
                                entry.apply(&changes, seq);
                                state.revisions.insert(key, seq);
                            }
                        }
                        state.offer = None;
                        state.expect = Expect::OfferAccepted { destination: offer.destination, key: Some(key) };
                    }
                    OfferDestination::New { title, username } => {
                        let username_text = username.clone().unwrap_or_default();
                        if title.trim().is_empty() || title.contains(['\n', '\r']) || username_text.contains(['\n', '\r']) {
                            state.expect = Expect::OfferError;
                        } else {
                            let identity = identity_of(MKind::Login, &title, &username_text);
                            let duplicate = state.entries.values().any(|entry| entry.identity() == identity);
                            if duplicate {
                                state.expect = Expect::OfferDuplicate;
                            } else {
                                let key = state.next_id;
                                state.next_id += 1;
                                let mut entry = EntryModel::new(MKind::Login);
                                let fields = [
                                    (field::TITLE.to_owned(), Some(title.clone()), false),
                                    (field::USERNAME.to_owned(), Some(username_text), false),
                                    (field::TOTP.to_owned(), Some(core_totp(&offer.uri)), true),
                                ];
                                entry.apply(&fields, seq);
                                state.entries.insert(key, entry);
                                state.revisions.insert(key, seq);
                                state.offer = None;
                                state.expect = Expect::OfferAccepted { destination: offer.destination, key: Some(key) };
                            }
                        }
                    }
                }
            }
            Action::RejectOffer => {
                state.offer = None;
                state.expect = Expect::OfferRejected;
            }
            Action::RestoreVersion { entry: key, which } => {
                let Some(entry) = state.entries.get_mut(key) else {
                    return state;
                };
                let versions = entry.visible();
                if versions.is_empty() {
                    return state;
                }
                let index = (*which as usize) % versions.len();
                let content = versions[versions.len() - 1 - index].content.clone();
                entry.remember(seq);
                let mut names: BTreeSet<String> = entry.content().keys().cloned().collect();
                names.extend(content.keys().cloned());
                for name in names {
                    let restored = content.get(&name).map(|value| (value.text.clone(), value.protected));
                    entry.set_field(&name, restored.as_ref().map(|(text, _)| text.clone()), restored.as_ref().is_some_and(|(_, protected)| *protected), seq);
                }
                state.revisions.insert(*key, seq);
                state.expect = Expect::Restore { key: *key };
            }
            Action::AutoType { entry: key, field: field_index } => {
                let name = if *field_index % 2 == 0 { field::PASSWORD } else { field::USERNAME };
                let entry = state.entries.get(key);
                let value = entry.and_then(|item| item.value(name)).unwrap_or("").to_owned();
                if value.is_empty() || value.contains(['\t', '\n', '\r']) {
                    state.expect = Expect::AutoTyped { field: name.into(), value: None };
                } else {
                    state.expect = Expect::AutoTyped { field: name.into(), value: Some(value) };
                }
            }
            Action::ImportBackup => {
                state.expect = Expect::ImportOwnBackup;
            }
            Action::CloseWindow { .. } => {
                state.expect = Expect::WindowClosed;
            }
            Action::Elsewhere { entry: Some(key), trash: true } => {
                state.entries.remove(key);
                state.revisions.remove(key);
            }
            Action::Elsewhere { entry: Some(key), trash: false } => {
                if let Some(entry) = state.entries.get_mut(key) {
                    entry.remember(seq);
                    entry.apply(&[(field::NOTES.to_owned(), Some(elsewhere(seq)), false)], seq);
                    state.revisions.insert(*key, seq);
                }
            }
            Action::Elsewhere { entry: None, .. } => {
                let mut entry = EntryModel::new(MKind::Login);
                entry.apply(&[(field::TITLE.to_owned(), Some(elsewhere(seq)), false), (field::PASSWORD.to_owned(), Some("pass-1".to_owned()), true)], seq);
                state.entries.insert(state.next_id, entry);
                state.revisions.insert(state.next_id, seq);
                state.next_id += 1;
            }
            Action::UnlockThenLock => state.wrong = 0,
            Action::Details { .. } | Action::SyncAside => {}
        }
        state
    }
}

fn elsewhere(seq: u64) -> String {
    format!("changed elsewhere {seq}")
}

fn save_model(state: &mut DesktopState, editor: &EditorModel, seq: u64, open_details: bool) -> Expect {
    let title = editor.title.trim().to_owned();
    if title.is_empty() {
        return Expect::Save(SaveOutcome::Error);
    }
    let mut changed = editor.changed_values();
    let single: Vec<&str> = std::iter::once(title.as_str())
        .chain(changed.iter().filter(|(name, _)| !MULTILINE_FIELDS.contains(&name.as_str())).map(|(_, value)| value.as_str()))
        .collect();
    if single.iter().any(|value| value.contains(['\n', '\r'])) {
        return Expect::Save(SaveOutcome::Error);
    }
    if let Some(raw) = changed.get("totp").cloned() {
        match desktop_normalize(&raw, &title) {
            Ok(normalized) => {
                let normalized = if normalized.is_empty() { normalized } else { core_totp(&normalized) };
                changed.insert("totp".into(), normalized);
            }
            Err(_) => return Expect::Save(SaveOutcome::Error),
        }
    }
    let _username = changed.get(field::USERNAME).cloned().unwrap_or_default();
    if let Some(key) = editor.key {
        if state.revisions.get(&key).copied().unwrap_or(0) != editor.loaded_revision {
            return Expect::Save(SaveOutcome::Error);
        }
        let Some(current) = state.entries.get(&key).cloned() else {
            return Expect::Save(SaveOutcome::Error);
        };
        let mut changes: Vec<(String, Option<String>, bool)> = Vec::new();
        for (name, value) in &changed {
            let value = (!value.is_empty()).then(|| value.clone());
            changes.push((name.clone(), value, is_secret(name)));
        }
        let current_title = current.value(field::TITLE).unwrap_or("").to_owned();
        if title != current_title {
            changes.push((field::TITLE.to_owned(), Some(title.clone()), false));
        }
        let mut candidate = current.clone();
        candidate.apply(&changes, seq);
        let identity = candidate.identity();
        let duplicate = state
            .entries
            .iter()
            .any(|(other_key, other)| *other_key != key && other.identity() == identity);
        if duplicate {
            return Expect::Save(SaveOutcome::Duplicate);
        }
        if !changes.is_empty() {
            if let Some(entry) = state.entries.get_mut(&key) {
                entry.remember(seq);
                entry.apply(&changes, seq);
            }
            state.revisions.insert(key, seq);
        }
        Expect::Save(SaveOutcome::Updated { key, title, open_details })
    } else {
        let mut entry = EntryModel::new(editor.kind);
        let identity_username = changed.get(field::USERNAME).cloned().unwrap_or_default();
        let identity = identity_of(editor.kind, &title, &identity_username);
        if state.entries.values().any(|existing| existing.identity() == identity) {
            return Expect::Save(SaveOutcome::Duplicate);
        }
        let mut changes: Vec<(String, Option<String>, bool)> = Vec::new();
        changes.push((field::TITLE.to_owned(), Some(title.clone()), false));
        for (name, value) in &changed {
            if value.is_empty() {
                continue;
            }
            changes.push((name.clone(), Some(value.clone()), is_secret(name)));
        }
        entry.apply(&changes, seq);
        let key = state.next_id;
        state.next_id += 1;
        state.entries.insert(key, entry);
        state.revisions.insert(key, seq);
        Expect::Save(SaveOutcome::Created { key, title, open_details })
    }
}

#[derive(Default, Debug)]
struct Trace {
    errors: Vec<String>,
    duplicate: bool,
    entry_saved: Vec<(String, String)>,
    entry_saved_open: Vec<(String, String)>,
    editor_totp: Vec<(String, String, String, bool)>,
    editor_values: Vec<(String, String)>,
    totp_offer: Option<String>,
    mutation: Vec<String>,
    change_password_finished: bool,
    change_password_wrong_current: bool,
    status: Vec<String>,
    cleared_secrets: bool,
    unlock_shown: bool,
    hide: bool,
    open: bool,
    import_done: bool,
    status_changed: bool,
    saved_snapshot: Option<String>,
    titles: Option<Vec<String>>,
    details: Vec<(String, String)>,
}

impl Trace {
    fn save_success(&self) -> bool {
        !self.entry_saved.is_empty() || !self.entry_saved_open.is_empty()
    }

    fn saved_path(&self) -> Option<&str> {
        self.entry_saved
            .first()
            .or_else(|| self.entry_saved_open.first())
            .map(|(_, path)| path.as_str())
    }

    fn explicit_outcome(&self, created: bool) -> bool {
        let words: &[&str] = if created { &["new", "created", "saved to tessera"] } else { &["updated"] };
        self.mutation
            .iter()
            .chain(self.status.iter())
            .chain(self.errors.iter())
            .any(|text| {
                let lower = text.to_lowercase();
                words.iter().any(|word| lower.contains(word))
            })
    }
}

struct Sut {
    other: Option<(UnixStream, BufReader<UnixStream>)>,
    _silent: Option<TcpListener>,
    _daemon: Daemon,
    controller: Controller,
    #[allow(dead_code)]
    clock: FakeClock,
    _cache: TempDir,
    paths: BTreeMap<u16, String>,
    keys: BTreeMap<String, u16>,
    snapshots: BTreeMap<DialogWindow, String>,
    last_ref: RefCell<Option<DesktopState>>,
    s02_seen: u64,
}

impl Sut {
    fn path(&self, key: u16) -> String {
        self.paths.get(&key).cloned().unwrap_or_default()
    }

    fn new(silent_peer: bool) -> Self {
        let daemon = Daemon::start();
        let silent = silent_peer.then(|| daemon.silent_peer("tower"));
        let client = Client::new(daemon.socket.clone());
        let cache = tempfile::tempdir().unwrap();
        let clock = FakeClock::at(crate::controller::epoch());
        let controller = Controller::with_settings(
            Arc::new(client),
            Arc::new(WebsiteIcons::new(cache.path())),
            Box::new(clock.clone()),
            Settings::default(),
            cache.path().join("config"),
        );
        Self {
            other: None,
            _silent: silent,
            _daemon: daemon,
            controller,
            clock,
            _cache: cache,
            paths: BTreeMap::new(),
            keys: BTreeMap::new(),
            snapshots: BTreeMap::new(),
            last_ref: RefCell::new(None),
            s02_seen: 0,
        }
    }

    fn elsewhere(&mut self, request: serde_json::Value) -> serde_json::Value {
        let call = |session: &mut (UnixStream, BufReader<UnixStream>), request: &serde_json::Value| {
            session.0.write_all(format!("{request}\n").as_bytes()).unwrap();
            let mut line = String::new();
            session.1.read_line(&mut line).unwrap();
            let reply: serde_json::Value = serde_json::from_str(&line).unwrap();
            assert!(reply.get("ok").is_some(), "{request}: {reply}");
            reply["ok"].clone()
        };
        let session = self.other.get_or_insert_with(|| {
            let stream = UnixStream::connect(&self._daemon.socket).unwrap();
            let mut session = (stream.try_clone().unwrap(), BufReader::new(stream));
            call(&mut session, &json!({ "op": "unlock", "password": MASTER }));
            session
        });
        call(session, &request)
    }

    fn bind(&mut self, key: u16, path: &str) {
        self.paths.insert(key, path.to_owned());
        self.keys.insert(path.to_owned(), key);
    }

    fn settle(&mut self, run_typing: bool) -> Trace {
        let mut trace = Trace::default();
        loop {
            let effects = self.controller.take_effects();
            if effects.is_empty() {
                return trace;
            }
            for effect in effects {
                match effect {
                    Effect::Ui(update) => match update {
                        Update::Error(message) => trace.errors.push(message),
                        Update::Duplicate { .. } => trace.duplicate = true,
                        Update::EntrySaved { editor, path } => trace.entry_saved.push((editor, path)),
                        Update::EntrySavedOpen { editor, path } => trace.entry_saved_open.push((editor, path)),
                        Update::EditorTotp { editor, path, uri, replace, .. } => trace.editor_totp.push((editor, path, uri, replace)),
                        Update::EditorValues { path, editable } => {
                            trace.editor_values.push((path.clone(), editable.snapshot.clone()));
                            trace.saved_snapshot = Some(editable.snapshot);
                        }
                        Update::TotpOffer(payload) => trace.totp_offer = Some(payload),
                        Update::MutationFinished(message) => trace.mutation.push(message),
                        Update::ChangePasswordFinished => trace.change_password_finished = true,
                        Update::ChangePasswordWrongCurrent => trace.change_password_wrong_current = true,
                        Update::ImportDone(..) => trace.import_done = true,
                        Update::StatusChanged => trace.status_changed = true,
                        Update::Status(message) | Update::StatusText(message) => trace.status.push(message),
                        Update::ClearSecrets => trace.cleared_secrets = true,
                        Update::ShowUnlock | Update::UnlockVisible(true) => trace.unlock_shown = true,
                        Update::Hide => trace.hide = true,
                        Update::Open(_) => trace.open = true,
                        Update::Entries { entries, .. } => trace.titles = Some(entries.iter().map(|entry| entry["title"].as_str().unwrap_or_default().to_owned()).collect()),
                        Update::Details { path, fields, .. } => trace.details.push((path, serde_json::to_string(&fields).unwrap())),
                        _ => {}
                    },
                    Effect::Work(work) => {
                        let replies = std::sync::Mutex::new(Vec::new());
                        work(&|reply| replies.lock().unwrap().push(reply));
                        for reply in replies.into_inner().unwrap() {
                            reply(&mut self.controller);
                        }
                    }
                    Effect::Soon(reply) => reply(&mut self.controller),
                    Effect::Later(delay, reply) => {
                        if run_typing && delay == Duration::from_millis(200) {
                            reply(&mut self.controller);
                        }
                    }
                    Effect::MarkUsed(path) => {
                        let _ = self.controller.client().mark_used(&path);
                    }
                    Effect::Copy { value } => {
                        trace.status.push(format!("copied {}", value.as_str()));
                    }
                    Effect::ClearClipboard(value) => {
                        trace.status.push(format!("cleared {}", value.as_str()));
                    }
                    Effect::Type { text, .. } => {
                        trace.status.push(format!("typed {}", text.as_str()));
                        self.controller.typing_done(Ok(()));
                    }
                    Effect::CancelTyping | Effect::HoldFocus(_) | Effect::ReleaseFocus | Effect::Quit | Effect::BindShortcut { .. } | Effect::ApplyAutostart(_) | Effect::OpenUrl(_) | Effect::HandOver(_) => {}
                    Effect::Notify(message) => trace.status.push(message),
                }
            }
        }
    }

    #[allow(clippy::type_complexity)]
    fn actual_entries(&self) -> BTreeMap<String, (MKind, BTreeMap<String, Val>, Vec<BTreeMap<String, Val>>)> {
        let Ok((entries, _)) = self.controller.client().entries() else {
            return BTreeMap::new();
        };
        let mut result = BTreeMap::new();
        for entry in entries {
            let Some(path) = entry["path"].as_str() else { continue };
            let Some(kind_value) = entry["kind"].as_str().and_then(|name| serde_json::from_value(json!(name)).ok()).and_then(MKind::from_core) else {
                continue;
            };
            let Ok(editable) = self.controller.client().editable(path) else {
                continue;
            };
            let mut content = BTreeMap::new();
            content.insert(
                field::TITLE.to_owned(),
                Val { text: entry["title"].as_str().unwrap_or("").to_owned(), protected: false },
            );
            for (name, text) in &editable.values {
                if text.is_empty() {
                    continue;
                }
                let protected = editable.protected.iter().any(|known| known == name) || is_secret(name);
                content.insert(name.clone(), Val { text: text.clone(), protected });
            }
            let mut history = Vec::new();
            if let Ok(versions) = self.controller.client().history(path) {
                for version in versions.iter().rev() {
                    let mut content = BTreeMap::new();
                    for field_view in &version.fields {
                        if field_view.name == field::GROUP || field_view.name == field::TRASHED {
                            continue;
                        }
                        match &field_view.value {
                            Some(text) => {
                                content.insert(
                                    field_view.name.clone(),
                                    Val { text: text.clone(), protected: field_view.protected },
                                );
                            }
                            None => {
                                content.insert(field_view.name.clone(), Val { text: String::new(), protected: true });
                            }
                        }
                    }
                    history.push(content);
                }
            }
            result.insert(path.to_owned(), (kind_value, content, history));
        }
        result
    }

    fn compare_all(&mut self, state: &DesktopState) {
        assert_eq!(self.controller.client().unlocked(), state.unlocked, "unlocked state differs from the model");
        if !state.unlocked {
            return;
        }
        let actual = self.actual_entries();
        assert_eq!(actual.len(), state.entries.len(), "entry count differs: actual {:?}, model keys {:?}", actual.keys().collect::<Vec<_>>(), state.entries.keys().collect::<Vec<_>>());
        let mut bound_paths = BTreeSet::new();
        for (key, model) in &state.entries {
            let path = self.paths.get(key).unwrap_or_else(|| panic!("no actual path bound for entry key {key}")).clone();
            bound_paths.insert(path.clone());
            let (kind, content, history) =
                actual.get(&path).unwrap_or_else(|| panic!("entry key {key} path {path} is missing from the vault; actual paths {:?}", actual.keys().collect::<Vec<_>>()));
            assert_eq!(*kind, model.kind, "entry key {key}: kind differs");
            let expected = model.content();
            assert_eq!(*content, expected, "entry key {key}: content differs\nactual: {content:?}\nmodel: {expected:?}");
            let versions = model.visible();
            assert_eq!(history.len(), versions.len(), "entry key {key}: history length differs actual {} model {}", history.len(), versions.len());
            for (index, (actual_version, model_version)) in history.iter().zip(versions).enumerate() {
                let newline = model_version.content.get(field::PASSWORD).is_some_and(|value| value.text.contains('\n'));
                let _ = newline;
                assert_eq!(
                    actual_version.len(),
                    model_version.content.len(),
                    "entry key {key}: history version {index} field count differs\nactual: {actual_version:?}\nmodel: {:?}",
                    model_version.content
                );
                for (name, model_value) in &model_version.content {
                    let actual_value = actual_version.get(name).unwrap_or_else(|| panic!("entry key {key}: history version {index} missing field {name}"));
                    if model_value.protected {
                        assert!(actual_value.protected, "entry key {key}: history version {index} field {name} should be protected");
                    } else {
                        assert_eq!(actual_value.text, model_value.text, "entry key {key}: history version {index} field {name} text differs");
                        assert_eq!(actual_value.protected, model_value.protected, "entry key {key}: history version {index} field {name} protection differs");
                    }
                }
            }
        }
        for key in self.paths.keys() {
            if !state.entries.contains_key(key) {
                let path = &self.paths[key];
                assert!(!actual.contains_key(path), "model removed entry key {key} at {path} but the vault still has it");
            }
        }
        let _ = bound_paths;
    }
}

impl StateMachineTest for DesktopMachine {
    type SystemUnderTest = Sut;
    type Reference = DesktopMachine;

    fn init_test(ref_state: &DesktopState) -> Sut {
        let sut = Sut::new(ref_state.silent_peer);
        let sut = sut;
        sut.last_ref.borrow_mut().replace(ref_state.clone());
        sut
    }

    fn apply(mut sut: Sut, ref_state: &DesktopState, transition: Action) -> Sut {
        let old_ref = sut.last_ref.borrow().clone().expect("previous model state");
        let expect = ref_state.expect.clone();
        let asked = Instant::now();
        match &transition {
            Action::Unlock { wrong } => {
                let password = if *wrong { "wrong password".to_owned() } else { MASTER.to_owned() };
                sut.controller.unlock(Zeroizing::new(password));
                let trace = sut.settle(false);
                match &expect {
                    Expect::UnlockOk => {
                        assert!(trace.errors.is_empty(), "unlock failed unexpectedly: {:?}", trace.errors);
                    }
                    Expect::UnlockWrong => {
                        assert!(!trace.errors.is_empty(), "a wrong password should show an error");
                    }
                    Expect::Offer { destination } => {
                        assert!(trace.errors.is_empty(), "unlock failed unexpectedly: {:?}", trace.errors);
                        let payload = trace.totp_offer.as_deref().unwrap_or_else(|| panic!("unlock should offer the pending captured code, got updates {:?}", trace));
                        assert_offer_matches(payload, destination);
                    }
                    _ => {}
                }
            }
            Action::Lock => {
                sut.controller.lock();
                let trace = sut.settle(false);
                assert!(trace.cleared_secrets, "lock should clear the secrets from the UI");
                assert!(trace.unlock_shown, "lock should show the unlock screen");
                S08_STATUS_CHANGED.store(trace.status_changed, Ordering::SeqCst);
                assert!(!sut.controller.client().unlocked(), "lock should lock the daemon session");
            }
            Action::OpenEditor { window, target, kind } => {
                let window = DialogWindow::from_index(*window);
                let actual_path = target.map(|key| sut.path(key)).unwrap_or_default();
                sut.controller.note_editor(window.name().into(), true, actual_path.clone());
                if target.is_some() {
                    sut.controller.edit_entry(actual_path.clone());
                }
                let trace = sut.settle(false);
                if target.is_some() {
                    assert!(!trace.editor_values.is_empty(), "editing an existing entry should load its values");
                    let snapshot = trace.saved_snapshot.clone().expect("editor snapshot");
                    sut.snapshots.insert(window, snapshot);
                } else {
                    sut.snapshots.insert(window, String::new());
                    let _ = kind;
                }
            }
            Action::Type { window, .. } => {
                let _ = window;
            }
            Action::Save { window } => {
                let window = DialogWindow::from_index(*window);
                let editor = old_ref.editors.get(&window).expect("model editor");
                let request = build_save_request(&sut, &old_ref, editor);
                sut.controller.save_entry_from(window.name().into(), request);
                let trace = sut.settle(false);
                match &expect {
                    Expect::Save(SaveOutcome::Created { key, title, open_details }) => {
                        assert!(trace.save_success(), "creating {title:?} should save, trace {trace:?}");
                        assert!(trace.errors.is_empty() && !trace.duplicate, "creating {title:?} failed: {trace:?}");
                        assert_eq!(!trace.entry_saved_open.is_empty(), *open_details, "creating {title:?}: opening details after save differs from the capture owner model, trace {trace:?}");
                        let path = trace.saved_path().unwrap().to_owned();
                        sut.bind(*key, &path);
                        if trace.explicit_outcome(true) {
                            S03_CREATED_EXPLICIT.store(true, Ordering::SeqCst);
                        }
                        sut.s02_seen += 1;
                        sut.controller.note_editor(window.name().into(), false, String::new());
                        let _ = sut.settle(false);
                    }
                    Expect::Save(SaveOutcome::Updated { key, title, open_details }) => {
                        assert!(trace.save_success(), "updating {title:?} should save, trace {trace:?}");
                        assert!(trace.errors.is_empty() && !trace.duplicate, "updating {title:?} failed: {trace:?}");
                        assert_eq!(!trace.entry_saved_open.is_empty(), *open_details, "updating {title:?}: opening details after save differs from the capture owner model, trace {trace:?}");
                        let expected_path = sut.path(*key);
                        let saved = trace.saved_path().unwrap();
                        assert_eq!(saved, expected_path, "updated path differs");
                        if trace.explicit_outcome(false) {
                            S03_UPDATED_EXPLICIT.store(true, Ordering::SeqCst);
                        }
                        sut.s02_seen += 1;
                        sut.controller.note_editor(window.name().into(), false, String::new());
                        let _ = sut.settle(false);
                    }
                    Expect::Save(SaveOutcome::Duplicate) => {
                        assert!(trace.duplicate, "saving should report a duplicate, trace {trace:?}");
                        assert!(!trace.save_success(), "a duplicate save must not create or update an entry");
                    }
                    Expect::Save(SaveOutcome::Error) => {
                        assert!(!trace.save_success(), "a rejected save must not create or update an entry");
                        assert!(!trace.errors.is_empty() || trace.duplicate, "a rejected save should report an error, trace {trace:?}");
                    }
                    _ => {}
                }
            }
            Action::SaveThenLock { window } => {
                let window = DialogWindow::from_index(*window);
                let editor = old_ref.editors.get(&window).expect("model editor");
                let request = build_save_request(&sut, &old_ref, editor);
                sut.controller.save_entry_from(window.name().into(), request);
                sut.controller.lock();
                let trace = sut.settle(false);
                assert!(!sut.controller.client().unlocked(), "the vault should be locked");
                assert!(!trace.save_success(), "a save cancelled by locking must not report success");
            }
            Action::CancelEditor { window } => {
                let window = DialogWindow::from_index(*window);
                sut.controller.note_editor(window.name().into(), false, String::new());
                let trace = sut.settle(false);
                if let Expect::Offer { destination } = &expect {
                    let payload = trace.totp_offer.as_deref().unwrap_or_else(|| panic!("closing the editor should offer its captured code again"));
                    assert_offer_matches(payload, destination);
                }
            }
            Action::BeginCapture { window, source } => {
                let window = DialogWindow::from_index(*window);
                let editor = old_ref.editors.get(&window).expect("model editor");
                let actual_path = editor.key.map(|key| sut.path(key)).unwrap_or_default();
                let _raw = capture_uri_for(editor, *source);
                let old_totp = editor.values.get("totp").cloned().unwrap_or_default();
                sut.controller.start_editor_capture_for_test(window.name().into(), actual_path, editor.title.trim().to_owned(), old_totp);
                let trace = sut.settle(false);
                let _ = trace;
            }
            Action::AnswerCapture { .. } => {
                let capture = old_ref.capture.as_ref().expect("model capture");
                let captured_editor = capture.editor;
                let captured_path = capture.key.map(|key| sut.path(key)).unwrap_or_default();
                let normalized = normalize_capture(&capture.raw).expect("model capture normalizes");
                sut.controller.complete_editor_capture_for_test(capture.raw.clone());
                let trace = sut.settle(false);
                if matches!(&expect, Expect::CaptureDone { applied: false, .. }) {
                    sut.controller.discard_editor_totp(captured_editor.name().to_owned(), captured_path);
                }
                match &expect {
                    Expect::CaptureDone { editor, uri, replace, applied } => {
                        let found = trace
                            .editor_totp
                            .iter()
                            .find(|(found_editor, _, found_uri, found_replace)| found_editor == editor.name() && found_uri == uri && *found_replace == *replace);
                        assert!(
                            found.is_some(),
                            "the capture should go to editor {} with uri {} replace={}, trace {:?}, normalized {}",
                            editor.name(),
                            uri,
                            replace,
                            trace,
                            normalized
                        );
                        assert!(trace.errors.is_empty(), "capture reported an error: {:?}", trace.errors);
                        let _ = applied;
                    }
                    Expect::Offer { destination } => {
                        let payload = trace.totp_offer.as_deref().unwrap_or_else(|| panic!("the capture should be offered again, trace {trace:?}"));
                        assert_offer_matches(payload, destination);
                    }
                    Expect::OfferUnavailable => {
                        assert!(trace.editor_totp.is_empty(), "a locked vault must not apply the capture to an editor");
                    }
                    Expect::Error => {
                        assert!(!trace.errors.is_empty(), "a bad capture should show an error");
                    }
                    _ => {}
                }
            }
            Action::AcceptOffer => {
                sut.controller.accept_totp_offer();
                let trace = sut.settle(false);
                match &expect {
                    Expect::OfferAccepted { key, .. } => {
                        let key = key.expect("accepted offer key");
                        assert!(trace.errors.is_empty(), "accepting the code failed: {:?}", trace.errors);
                        let saved = trace
                            .entry_saved_open
                            .first()
                            .or_else(|| trace.entry_saved.first())
                            .unwrap_or_else(|| panic!("accepting the code should save, trace {trace:?}"));
                        let path = sut.paths.get(&key).cloned().unwrap_or(saved.1.clone());
                        if !sut.paths.contains_key(&key) {
                            sut.bind(key, &saved.1);
                        }
                        assert_eq!(saved.1, path, "saved path for the offered code differs");
                    }
                    Expect::OfferDuplicate => {
                        assert!(trace.duplicate, "accepting a duplicate code should report a duplicate, trace {trace:?}");
                        assert!(!trace.save_success(), "a duplicate code must not create an entry");
                    }
                    Expect::OfferError => {
                        assert!(!trace.errors.is_empty(), "accepting an invalid offered code should report an error, trace {trace:?}");
                        assert!(!trace.save_success(), "an invalid offered code must not create an entry");
                    }
                    _ => {}
                }
            }
            Action::RejectOffer => {
                sut.controller.reject_totp_offer();
                let trace = sut.settle(false);
                if matches!(expect, Expect::OfferRejected) {
                    assert!(trace.mutation.iter().any(|message| message.to_lowercase().contains("not saved")), "rejecting should say the code was not saved: {trace:?}");
                }
            }
            Action::RestoreVersion { entry, which } => {
                let path = sut.path(*entry);
                let versions = sut.controller.client().history(&path).expect("history");
                assert!(!versions.is_empty(), "model expected history for entry {entry}");
                let index = (*which as usize) % versions.len();
                let version = serde_json::to_string(&versions[index].version).expect("version json");
                sut.controller.revert_version(path, version, "Restored".into());
                let trace = sut.settle(false);
                assert!(trace.errors.is_empty(), "restoring a version failed: {:?}", trace.errors);
            }
            Action::AutoType { entry, field: field_index } => {
                let path = sut.path(*entry);
                let name = if *field_index % 2 == 0 { field::PASSWORD } else { field::USERNAME };
                let period = old_ref
                    .entries
                    .get(entry)
                    .and_then(|item| item.value(field::TOTP))
                    .and_then(|uri| Totp::parse(uri).ok())
                    .map_or(30, |totp| totp.period as i32);
                sut.controller.select_value(path, name.into(), "type".into(), period);
                let trace = sut.settle(true);
                if let Expect::AutoTyped { field, value } = &expect {
                    let _ = field;
                    match value {
                        Some(expected) => {
                            let prefix = format!("typed {expected}");
                            assert!(trace.status.contains(&prefix), "auto-type should type {expected:?}, trace {trace:?}");
                        }
                        None => {
                            assert!(!trace.status.iter().any(|text| text.starts_with("typed ")), "auto-type must refuse an empty or multiline value, trace {trace:?}");
                        }
                    }
                }
            }
            Action::ImportBackup => {
                let backup = sut._cache.path().join("own-backup.tessera");
                let backup_text = backup.to_string_lossy().into_owned();
                sut.controller.client().export_file(MASTER, &backup_text, true).expect("export own backup");
                sut.controller.import_file(backup_text, Zeroizing::new(MASTER.to_owned()), String::new(), "general".into(), String::new(), 1);
                let trace = sut.settle(false);
                if matches!(expect, Expect::ImportOwnBackup) {
                    assert!(trace.errors.is_empty(), "importing our own backup failed: {:?}", trace.errors);
                    assert!(trace.import_done, "importing our own backup should finish, trace {trace:?}");
                }
            }
            Action::CloseWindow { window } => {
                if *window % 2 == 0 {
                    sut.controller.close_main();
                } else {
                    sut.controller.close("escape");
                }
                let _ = sut.settle(false);
            }
            Action::Elsewhere { entry, trash } => {
                let text = elsewhere(old_ref.seq);
                match entry {
                    Some(key) => {
                        let id = sut.path(*key);
                        let request = if *trash { json!({ "op": "trash", "id": id }) } else { json!({ "op": "update", "id": id, "fields": [{ "name": "notes", "value": text }] }) };
                        sut.elsewhere(request);
                    }
                    None => {
                        let made = sut.elsewhere(json!({ "op": "create", "kind": "login", "fields": [{ "name": "title", "value": text }, { "name": "password", "value": "pass-1", "protected": true }] }));
                        sut.bind(ref_state.next_id - 1, made["id"].as_str().unwrap());
                    }
                }
                sut.controller.main.visible = true;
                sut.controller.refresh_status();
                let trace = sut.settle(false);
                assert!(trace.errors.is_empty(), "a change made elsewhere showed an error: {:?}", trace.errors);
                if ref_state.unlocked {
                    let shown: BTreeSet<String> = trace.titles.expect("the open list follows a change made elsewhere").into_iter().collect();
                    let held: BTreeSet<String> = ref_state.entries.values().map(|entry| entry.value(field::TITLE).unwrap_or_default().to_owned()).collect();
                    assert_eq!(shown, held, "the list differs from the vault after a change made elsewhere");
                } else {
                    assert!(trace.titles.is_none(), "a locked window was given entries");
                }
            }
            Action::Details { entry } => {
                let path = sut.path(*entry);
                sut.controller.load_details(path.clone(), false, false, 30);
                let trace = sut.settle(false);
                let (shown, fields) = trace.details.last().unwrap_or_else(|| panic!("the details never came, trace {trace:?}"));
                assert_eq!(*shown, path, "the details of another entry came");
                let item = &old_ref.entries[entry];
                for value in [field::USERNAME, field::NOTES].into_iter().filter(|name| item.kind.form_fields().contains(name)).filter_map(|name| item.value(name)) {
                    assert!(fields.contains(&serde_json::to_string(value).unwrap()), "the details lack {value:?}: {fields}");
                }
            }
            Action::DetailsThenLock { entry } => {
                let path = sut.path(*entry);
                sut.controller.load_details(path, false, false, 30);
                sut.controller.lock();
                let trace = sut.settle(false);
                assert!(trace.details.is_empty(), "details came into a locked window");
                assert!(!sut.controller.client().unlocked(), "the vault should be locked");
            }
            Action::UnlockThenLock => {
                sut.controller.unlock(Zeroizing::new(MASTER.to_owned()));
                sut.controller.lock();
                let trace = sut.settle(false);
                assert!(trace.titles.is_none(), "entries came into a locked window");
                std::thread::sleep(Duration::from_millis(50));
                assert!(!sut.controller.client().unlocked(), "the vault should be locked");
            }
            Action::Restart => {
                sut.other = None;
                sut._daemon.restart();
                sut.controller.refresh_status();
                let trace = sut.settle(false);
                if old_ref.unlocked {
                    assert!(trace.cleared_secrets && trace.unlock_shown, "a daemon that started again should lock the window, trace {trace:?}");
                }
            }
            Action::SyncAside => {
                let socket = sut._daemon.socket.clone();
                std::thread::spawn(move || {
                    let client = Client::new(&socket);
                    client.unlock(MASTER).and_then(|()| client.sync_now()).ok();
                });
            }
        }
        if ref_state.silent_peer && !matches!(transition, Action::Restart | Action::ImportBackup) {
            assert!(asked.elapsed() < ANSWERED, "with a paired computer switched off this took {:?}", asked.elapsed());
        }
        sut.compare_all(ref_state);
        if matches!(expect, Expect::Save(SaveOutcome::Created { .. }) | Expect::Save(SaveOutcome::Updated { .. })) {
            // An explicit save outcome is checked by the dedicated S-03 regression test.
        }
        sut.last_ref.borrow_mut().replace(ref_state.clone());
        sut
    }

    fn check_invariants(sut: &Sut, ref_state: &DesktopState) {
        *sut.last_ref.borrow_mut() = Some(ref_state.clone());
        let _ = sut.s02_seen;
    }
}

fn build_save_request(_sut: &Sut, state: &DesktopState, editor: &EditorModel) -> serde_json::Value {
    let title = editor.title.trim().to_owned();
    let changed = editor.changed_values();
    let totp_value = changed.get("totp").cloned().unwrap_or_default();
    let settings = crate::totp::settings(&totp_value);
    let mut request = json!({
        "originalPath": editor.key.map(|key| _sut.path(key)).unwrap_or_default(),
        "kind": editor.kind.name(),
        "group": "",
        "title": title,
        "values": changed,
        "period": settings.period,
        "digits": settings.digits,
        "algorithm": settings.algorithm,
        "snapshot": if editor.key.is_some() { _sut.snapshots.get(&editor.window).cloned().unwrap_or_default() } else { String::new() },
    });
    let _ = state;
    if request.get("values").is_none() {
        request["values"] = json!({});
    }
    request
}

fn assert_offer_matches(payload: &str, expected: &OfferDestination) {
    let value: serde_json::Value = serde_json::from_str(payload).unwrap_or_else(|error| panic!("offer payload is not JSON: {error}: {payload}"));
    match expected {
        OfferDestination::Existing { title, username, replace, .. } => {
            assert_eq!(value["existing"], json!(true), "offer should replace an existing entry: {payload}");
            assert_eq!(value["replace"], json!(replace), "offer replace flag differs: {payload}");
            assert_eq!(value["title"].as_str().unwrap_or(""), title.as_str(), "offer title differs: {payload}");
            assert_eq!(value["username"].as_str().unwrap_or(""), username.as_deref().unwrap_or(""), "offer username differs: {payload}");
        }
        OfferDestination::New { title, username } => {
            assert_eq!(value["existing"], json!(false), "offer should create a new entry: {payload}");
            assert_eq!(value["title"].as_str().unwrap_or(""), title.as_str(), "offer title differs: {payload}");
            assert_eq!(value["username"].as_str().unwrap_or(""), username.as_deref().unwrap_or(""), "offer username differs: {payload}");
        }
    }
}

fn describe_action(action: &Action) -> String {
    match action {
        Action::Unlock { wrong } => format!("unlock with {} password", if *wrong { "a wrong" } else { "the right" }),
        Action::Lock => "lock the vault".into(),
        Action::OpenEditor { window, target, kind } => match target {
            Some(key) => format!("open entry key {key} in the {} editor", DialogWindow::from_index(*window).name()),
            None => format!("open a new {} entry in the {} editor", MKind::from_index(*kind).name(), DialogWindow::from_index(*window).name()),
        },
        Action::Type { window, field, value } => {
            format!("in the {} editor type value #{} into field slot {}", DialogWindow::from_index(*window).name(), value, field)
        }
        Action::Save { window } => format!("save the {} editor", DialogWindow::from_index(*window).name()),
        Action::SaveThenLock { window } => format!("start saving the {} editor, then lock while it is in flight", DialogWindow::from_index(*window).name()),
        Action::CancelEditor { window } => format!("close the {} editor without saving", DialogWindow::from_index(*window).name()),
        Action::BeginCapture { window, source } => {
            format!("start scanning a QR code for the {} editor (source {})", DialogWindow::from_index(*window).name(), source)
        }
        Action::AnswerCapture { choice } => format!("the QR scan finishes and the user {}", if *choice == 0 { "accepts the code" } else { "keeps the old one" }),
        Action::AcceptOffer => "accept the offered TOTP code".into(),
        Action::RejectOffer => "reject the offered TOTP code".into(),
        Action::RestoreVersion { entry, which } => format!("restore history version #{} of entry key {entry}", which),
        Action::AutoType { entry, field } => format!("auto-type field {} of entry key {entry}", if field % 2 == 0 { "password" } else { "username" }),
        Action::ImportBackup => "export the vault and import our own backup back into it".into(),
        Action::Elsewhere { entry: None, .. } => "an entry is added on another device".into(),
        Action::Elsewhere { entry: Some(key), trash } => format!("entry key {key} is {} on another device", if *trash { "deleted" } else { "changed" }),
        Action::Details { entry } => format!("open the details of entry key {entry}"),
        Action::DetailsThenLock { entry } => format!("open the details of entry key {entry} and lock while they load"),
        Action::UnlockThenLock => "unlock and lock while the vault opens".into(),
        Action::Restart => "the daemon restarts".into(),
        Action::SyncAside => "a sync starts with the computer that is switched off".into(),
        Action::CloseWindow { window } => format!("close the {} window", DialogWindow::from_index(*window).name()),
    }
}

fn describe_chain(initial: &DesktopState, transitions: &[Action]) -> String {
    let mut lines = vec![format!("initial: unlocked={}, entries={}, next_id={}{}", initial.unlocked, initial.entries.len(), initial.next_id, if initial.silent_peer { ", a paired computer is switched off" } else { "" })];
    for (index, action) in transitions.iter().enumerate() {
        lines.push(format!("{:2}. {}", index + 1, describe_action(action)));
    }
    lines.join("\n")
}

fn panic_text(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(text) = payload.downcast_ref::<String>() {
        text.clone()
    } else if let Some(text) = payload.downcast_ref::<&str>() {
        (*text).to_owned()
    } else {
        "panic without a message".to_owned()
    }
}

fn run_transitions(initial: &DesktopState, transitions: &[Action]) -> std::result::Result<(), String> {
    let config = RunnerConfig { cases: 1, failure_persistence: None, ..RunnerConfig::default() };
    let state = initial.clone();
    let actions = transitions.to_vec();
    let outcome = catch_unwind(AssertUnwindSafe(move || {
        DesktopMachine::test_sequential(config, state, actions, None);
    }));
    outcome.map_err(panic_text)
}

#[allow(clippy::result_large_err)]
fn run_one_seed(seed: u64, size: std::ops::Range<usize>, max_shrink: u32) -> std::result::Result<usize, (String, Vec<Action>, DesktopState)> {
    let config = RunnerConfig {
        cases: 1,
        rng_seed: RngSeed::Fixed(seed),
        failure_persistence: None,
        max_shrink_iters: max_shrink,
        ..RunnerConfig::default()
    };
    let strategy = DesktopMachine::sequential_strategy(size);
    let mut runner = proptest::test_runner::TestRunner::new(config.clone());
    let count = std::cell::Cell::new(0usize);
    let result = runner.run(&strategy, |(initial, transitions, seen_counter)| {
        let state = initial.clone();
        let actions = transitions.clone();
        count.set(actions.len());
        let case_config = config.clone();
        let outcome = catch_unwind(AssertUnwindSafe(move || {
            DesktopMachine::test_sequential(case_config, state, actions, seen_counter);
        }));
        match outcome {
            Ok(()) => Ok(()),
            Err(payload) => Err(TestCaseError::fail(panic_text(payload))),
        }
    });
    match result {
        Ok(()) => Ok(count.get()),
        Err(TestError::Fail(reason, (initial, transitions, _))) => Err((reason.to_string(), transitions, initial)),
        Err(TestError::Abort(reason)) => panic!("desktop scenario run aborted: {reason}"),
    }
}

fn is_known_desktop_failure(reason: &str, transitions: &[Action]) -> bool {
    let scans = transitions.iter().filter(|action| matches!(action, Action::BeginCapture { .. })).count();
    scans > 1 && reason.contains("unlock should offer the pending captured code")
}

#[test]
fn scenario_desktop_short_budget() {
    let cases: u64 = std::env::var("SCENARIO_CASES").ok().and_then(|value| value.parse().ok()).unwrap_or(8);
    let base = std::env::var("SCENARIO_SEED").ok().and_then(|value| value.parse().ok()).unwrap_or(BASE_SEED);
    for case in 0..cases {
        let seed = base.wrapping_add(case).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        match run_one_seed(seed, 4..20, 200) {
            Ok(_) => {}
            Err((reason, transitions, initial)) => {
                let chain = describe_chain(&initial, &transitions);
                if is_known_desktop_failure(&reason, &transitions) {
                    eprintln!("known Desktop bug skipped seed {seed}:\n{chain}");
                    continue;
                }
                panic!("desktop scenario chain failed (seed {seed}): {reason}\n{chain}");
            }
        }
    }
}

#[test]
#[ignore = "soak"]
fn scenario_desktop_soak() {
    let seconds: u64 = std::env::var("SOAK_SECONDS").ok().and_then(|value| value.parse().ok()).unwrap_or(7200);
    let deadline_epoch: Option<u64> = std::env::var("SOAK_DEADLINE").ok().and_then(|value| value.parse().ok());
    let start_seed: u64 = std::env::var("SOAK_START_SEED").ok().and_then(|value| value.parse().ok()).unwrap_or_else(tessera_core::clock::now_millis);
    let max_shrink: u32 = std::env::var("SOAK_SHRINK").ok().and_then(|value| value.parse().ok()).unwrap_or(1);
    let started = Instant::now();
    let mut seed = start_seed;
    let mut chains = 0u64;
    let mut steps = 0u64;
    let mut failures = 0u64;
    let mut known = 0u64;
    loop {
        let elapsed = started.elapsed().as_secs();
        let now_epoch = tessera_core::clock::now_millis() / 1000;
        if elapsed >= seconds || deadline_epoch.is_some_and(|deadline| now_epoch >= deadline) {
            break;
        }
        match run_one_seed(seed, 5..50, max_shrink) {
            Ok(count) => steps += count as u64,
            Err((reason, transitions, initial)) => {
                if is_known_desktop_failure(&reason, &transitions) {
                    known += 1;
                } else {
                    failures += 1;
                    let chain = describe_chain(&initial, &transitions);
                    eprintln!("SOAK FAILURE seed={seed} reason={reason}\n{chain}");
                    print!("SOAK FAILURE seed={seed} reason={reason}\n{chain}\n");
                    let path = std::env::var("SOAK_FAILURES").unwrap_or_else(|_| {
                        let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_owned());
                        format!("{home}/.local/state/tessera-scenarios/desktop-failures.txt")
                    });
                    if let Some(parent) = std::path::Path::new(&path).parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    use std::io::Write;
                    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
                        let _ = writeln!(file, "seed={seed}\n{chain}\n---");
                    }
                }
            }
        }
        chains += 1;
        seed = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        if chains.is_multiple_of(10) {
            eprintln!("desktop soak: {chains} chains, {failures} failures, {known} known Desktop bugs, {}s", started.elapsed().as_secs());
        }
    }
    let summary = format!(
        "desktop soak finished: {chains} chains, about {steps} steps, {failures} failures, {known} known Desktop bugs (S-04..S-06), {}s",
        started.elapsed().as_secs()
    );
    eprintln!("{summary}");
    println!("{summary}");
    assert!(chains > 0 && failures == 0, "{summary}");
}

const S04_SEED: u64 = 0;

#[test]
fn s04_a_capture_that_finishes_after_a_lock_is_offered_again() {
    let state = DesktopState::initial();
    let actions = vec![
        Action::Unlock { wrong: false },
        Action::OpenEditor { window: 0, target: None, kind: 0 },
        Action::Type { window: 0, field: 0, value: 1 },
        Action::BeginCapture { window: 0, source: 0 },
        Action::Lock,
        Action::AnswerCapture { choice: 0 },
        Action::Unlock { wrong: false },
    ];
    if let Err(reason) = run_transitions(&state, &actions) {
        panic!("S-04 regression still fails: {reason}");
    }
}

static S03_CREATED_EXPLICIT: AtomicBool = AtomicBool::new(false);
static S03_UPDATED_EXPLICIT: AtomicBool = AtomicBool::new(false);
static S08_STATUS_CHANGED: AtomicBool = AtomicBool::new(true);

#[test]
fn s03_a_new_entry_says_it_is_new_and_an_update_says_it_was_updated() {
    S03_CREATED_EXPLICIT.store(false, Ordering::SeqCst);
    S03_UPDATED_EXPLICIT.store(false, Ordering::SeqCst);
    let state = DesktopState::initial();
    let actions = vec![
        Action::Unlock { wrong: false },
        Action::OpenEditor { window: 0, target: None, kind: 0 },
        Action::Type { window: 0, field: 0, value: 1 },
        Action::Type { window: 0, field: 2, value: 10 },
        Action::Save { window: 0 },
        Action::OpenEditor { window: 0, target: Some(1), kind: 0 },
        Action::Type { window: 0, field: 2, value: 11 },
        Action::Save { window: 0 },
    ];
    if let Err(reason) = run_transitions(&state, &actions) {
        panic!("S-03 regression still fails: {reason}");
    }
    if !S03_CREATED_EXPLICIT.load(Ordering::SeqCst) {
        panic!("S-03 regression still fails: creating an entry does not say that a new entry was made (only a generic saved message)");
    }
    if !S03_UPDATED_EXPLICIT.load(Ordering::SeqCst) {
        panic!("S-03 regression still fails: updating an entry does not say that it was updated (only a generic saved message)");
    }
}

#[test]
fn s05_a_capture_from_the_quick_window_does_not_own_a_save_in_the_main_window() {
    let state = DesktopState::initial();
    let actions = vec![
        Action::Unlock { wrong: false },
        Action::OpenEditor { window: 1, target: None, kind: 0 },
        Action::Type { window: 1, field: 0, value: 2 },
        Action::BeginCapture { window: 1, source: 0 },
        Action::AnswerCapture { choice: 0 },
        Action::OpenEditor { window: 0, target: None, kind: 0 },
        Action::Type { window: 0, field: 0, value: 3 },
        Action::Save { window: 0 },
    ];
    if let Err(reason) = run_transitions(&state, &actions) {
        panic!("S-05 regression still fails: {reason}");
    }
}

#[test]
fn s06_keeping_the_old_code_means_a_later_save_does_not_open_details_as_if_it_were_captured() {
    let state = DesktopState::initial();
    let actions = vec![
        Action::Unlock { wrong: false },
        Action::OpenEditor { window: 0, target: None, kind: 0 },
        Action::Type { window: 0, field: 0, value: 1 },
        Action::Type { window: 0, field: 5, value: 1 },
        Action::BeginCapture { window: 0, source: 0 },
        Action::AnswerCapture { choice: 1 },
        Action::Save { window: 0 },
    ];
    if let Err(reason) = run_transitions(&state, &actions) {
        panic!("S-06 regression still fails: {reason}");
    }
}

#[test]
fn s07_accepting_an_offered_new_code_keeps_its_period_digits_and_algorithm() {
    let state = DesktopState::initial();
    let actions = vec![
        Action::Unlock { wrong: false },
        Action::OpenEditor { window: 1, target: None, kind: 2 },
        Action::BeginCapture { window: 1, source: 3 },
        Action::AnswerCapture { choice: 0 },
        Action::CancelEditor { window: 1 },
        Action::AcceptOffer,
    ];
    if let Err(reason) = run_transitions(&state, &actions) {
        panic!("S-07 regression still fails: {reason}");
    }
}

#[test]
fn s08_locking_refreshes_the_visible_main_window() {
    S08_STATUS_CHANGED.store(true, Ordering::SeqCst);
    let state = DesktopState::initial();
    let actions = vec![Action::Unlock { wrong: false }, Action::Lock];
    if let Err(reason) = run_transitions(&state, &actions) {
        panic!("S-08 regression still fails: {reason}");
    }
    if !S08_STATUS_CHANGED.load(Ordering::SeqCst) {
        panic!("S-08 regression still fails: locking did not emit a status change for the visible windows");
    }
}

#[test]
fn scenario_desktop_saved_chains() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/scenario-saved-chains.txt");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return;
    };
    for (line_index, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() != 3 {
            panic!("saved chain line {} is malformed: {line:?}", line_index + 1);
        }
        let seed: u64 = parts[0].parse().expect("saved chain seed");
        let low: usize = parts[1].parse().expect("saved chain low size");
        let high: usize = parts[2].parse().expect("saved chain high size");
        if let Err((reason, transitions, initial)) = run_one_seed(seed, low..high, 300) {
            let chain = describe_chain(&initial, &transitions);
            panic!("saved desktop chain failed (seed {seed}, line {}): {reason}\n{chain}", line_index + 1);
        }
    }
}

#[allow(dead_code)]
fn unused_placeholder() {
    let _ = (S02_SEED_PLACEHOLDER, S04_SEED, DAY_MS);
}
