use std::fs;
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use ashpd::desktop::remote_desktop::{DeviceType, KeyState, RemoteDesktop, SelectDevicesOptions, StartOptions};
use ashpd::desktop::{CreateSessionOptions, PersistMode};
use futures_lite::future;
use zbus::Connection;
use zeroize::Zeroizing;

use super::TypeFailure;
use super::keymap::{self, Layout, Press, Step, Table, supported};
use crate::settings;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(60);
const KEY_TIMEOUT: Duration = Duration::from_secs(2);
const KEY_PAUSE: Duration = Duration::from_millis(25);
const FOCUS_WAIT: Duration = Duration::from_secs(2);
const POLL: Duration = Duration::from_millis(40);
const PAUSE_LIMIT: u32 = 3;
const LAYOUT_WAIT: Duration = Duration::from_secs(1);
const LINGER: Duration = Duration::from_millis(500);
const RESTORE_TOKEN_FILE: &str = "remote-input.token";
const LAYOUT_FILE: &str = "keyboard-layout";
const DEFAULT_MODEL: &str = "pc105";
const LEDS: &str = "/sys/class/leds";
const SUPER: u32 = 125;
const SHIFT: u32 = 42;
const CONTROL: u32 = 29;
const ALT: u32 = 56;

#[derive(Clone, Default)]
pub struct Typer {
    generation: Arc<AtomicU64>,
    restore: Arc<Mutex<Option<String>>>,
    turn: Arc<Mutex<()>>,
}

impl Typer {
    pub fn cancel(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
    }

    pub fn type_text(
        &self,
        text: Zeroizing<String>,
        allowed: impl Fn() -> bool + Send + 'static,
        done: impl FnOnce(Result<(), TypeFailure>) + Send + 'static,
    ) {
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let current = self.generation.clone();
        let restore = self.restore.clone();
        let turn = self.turn.clone();
        thread::spawn(move || {
            let _turn = turn.lock().unwrap_or_else(PoisonError::into_inner);
            let live = || current.load(Ordering::SeqCst) == generation;
            if !live() {
                return;
            }
            let typed = if text.is_empty() {
                Err(TypeFailure::stop(crate::native::tr("The selected value is empty")))
            } else if text.chars().any(|character| !supported(character)) {
                Err(TypeFailure::offer(crate::native::tr("Auto-Type cannot type this value. Copy it instead.")))
            } else if super::x11::available() {
                super::x11::type_text(&text, &live, &allowed)
            } else if portal_typing() {
                future::block_on(type_into_portal(&text, &restore, &live, &allowed))
            } else {
                Err(TypeFailure::offer(crate::native::tr("Auto-Type is not available here. Copy the value instead.")))
            };
            if live() {
                done(typed);
            }
        });
    }
}

fn portal_typing() -> bool {
    static FOUND: OnceLock<()> = OnceLock::new();
    if FOUND.get().is_some() {
        return true;
    }
    if super::guard::check("RemoteDesktop").is_err() {
        return false;
    }
    let found = future::block_on(async {
        let Ok(connection) = Connection::session().await else {
            return false;
        };
        let Ok(reply) = connection
            .call_method(Some("org.freedesktop.portal.Desktop"), "/org/freedesktop/portal/desktop", Some("org.freedesktop.DBus.Introspectable"), "Introspect", &())
            .await
        else {
            return false;
        };
        reply.body().deserialize::<String>().is_ok_and(|xml| xml.contains("org.freedesktop.portal.RemoteDesktop"))
    });
    if found {
        let _ = FOUND.set(());
    }
    found
}

pub fn runtime_file(name: &str) -> Option<PathBuf> {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from)?;
    let directory = runtime.join("tessera-desktop");
    fs::DirBuilder::new().recursive(true).mode(0o700).create(&directory).ok()?;
    fs::set_permissions(&directory, fs::Permissions::from_mode(0o700)).ok()?;
    Some(directory.join(name))
}

pub fn write_private(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    let temporary = path.with_extension("new");
    let mut file = fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&temporary)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    fs::rename(&temporary, path)
}

fn token_path() -> PathBuf {
    settings::config_dir().join(RESTORE_TOKEN_FILE)
}

fn load_token() -> Option<String> {
    fs::read_to_string(token_path()).ok().map(|token| token.trim().to_owned()).filter(|token| !token.is_empty())
}

fn store_token(token: &str) {
    let path = token_path();
    if let Some(parent) = path.parent() {
        let _ = fs::DirBuilder::new().recursive(true).mode(0o700).create(parent);
    }
    if let Err(error) = write_private(&path, token) {
        eprintln!("Cannot remember the remote input permission: {error}");
    }
}

async fn type_into_portal(text: &str, restore: &Mutex<Option<String>>, live: &impl Fn() -> bool, allowed: &impl Fn() -> bool) -> Result<(), TypeFailure> {
    super::guard::check("RemoteDesktop").map_err(|error| unavailable(&error))?;
    let mut keyboard = Keyboard::detect().await;
    let steps = keyboard.plan(text)?;
    let portal = RemoteDesktop::new().await.map_err(|error| unavailable(&error.to_string()))?;
    let session = requested(live, async { portal.create_session(CreateSessionOptions::default()).await }).await?;
    let typed = async {
        let token = load_token().or_else(|| restore.lock().unwrap_or_else(PoisonError::into_inner).clone());
        let devices = SelectDevicesOptions::default()
            .set_devices(DeviceType::KEYBOARD)
            .set_persist_mode(PersistMode::ExplicitlyRevoked)
            .set_restore_token(token.as_deref());
        requested(live, async { portal.select_devices(&session, devices).await?.response() }).await?;
        let started = requested(live, async { portal.start(&session, None, StartOptions::default()).await?.response() }).await?;
        if let Some(token) = started.restore_token() {
            *restore.lock().unwrap_or_else(PoisonError::into_inner) = Some(token.to_owned());
            store_token(token);
        }
        if !focused(live, allowed).await? {
            return Ok(());
        }
        let (portal, session) = (&portal, &session);
        match steps {
            Some(steps) => {
                let press = |code: u32, state| async move { portal.notify_keyboard_keycode(session, code as i32, state, Default::default()).await };
                let mut keys = Keys::new(&press);
                let caps_lock_was_on = caps_lock();
                let result = match keyboard.caps_lock_off(caps_lock_was_on, &mut keys).await {
                    Ok(()) => run(&steps, &mut keyboard, &mut keys, live, allowed).await,
                    Err(failure) => Err(failure),
                };
                keys.release_all().await;
                keyboard.restore(&mut keys).await;
                keyboard.caps_lock_back(caps_lock_was_on, &mut keys).await;
                keys.release_all().await;
                result?;
            }
            None => {
                let press = |symbol: u32, state| async move { portal.notify_keyboard_keysym(session, symbol as i32, state, Default::default()).await };
                type_keysyms(text, &press, live, allowed).await?;
            }
        }
        async_io::Timer::after(LINGER).await;
        Ok(())
    }
    .await;
    let closed = future::or(async { session.close().await.map_err(|error| error.to_string()) }, async {
        async_io::Timer::after(KEY_TIMEOUT).await;
        Err("no answer".to_owned())
    })
    .await;
    if let Err(error) = closed {
        eprintln!("The remote input session did not close: {error}");
    }
    typed
}

async fn focused(live: &impl Fn() -> bool, allowed: &impl Fn() -> bool) -> Result<bool, TypeFailure> {
    let started = Instant::now();
    loop {
        if !live() {
            return Ok(false);
        }
        if allowed() {
            return Ok(true);
        }
        if started.elapsed() >= FOCUS_WAIT {
            return Err(window_changed());
        }
        async_io::Timer::after(POLL).await;
    }
}

pub fn focused_blocking(live: &impl Fn() -> bool, allowed: &impl Fn() -> bool) -> Result<bool, TypeFailure> {
    future::block_on(focused(live, allowed))
}

pub fn window_changed() -> TypeFailure {
    TypeFailure::focus_lost(crate::native::tr("Window changed during Auto-Type. Typing stopped."))
}

fn keys_refused() -> TypeFailure {
    TypeFailure::offer(crate::native::tr("The desktop stopped accepting keys. Auto-Type stopped."))
}

fn layout_refused() -> TypeFailure {
    TypeFailure::offer(crate::native::tr("The keyboard layout could not be switched. Auto-Type stopped."))
}

fn unavailable(error: &str) -> TypeFailure {
    eprintln!("Remote input is not available: {error}");
    TypeFailure::offer(crate::native::tr("Auto-Type is not available here. Copy the value instead."))
}

async fn requested<T>(live: &impl Fn() -> bool, request: impl Future<Output = Result<T, ashpd::Error>>) -> Result<T, TypeFailure> {
    let cancelled = async {
        while live() {
            async_io::Timer::after(POLL).await;
        }
        Err(TypeFailure::stop(String::new()))
    };
    let deadline = async {
        async_io::Timer::after(REQUEST_TIMEOUT).await;
        Err(TypeFailure::offer(crate::native::tr("The desktop did not answer the Auto-Type permission request. Copy the value instead.")))
    };
    future::or(async { request.await.map_err(permission_failure) }, future::or(cancelled, deadline)).await
}

fn permission_failure(error: ashpd::Error) -> TypeFailure {
    match error {
        ashpd::Error::Response(response) => {
            eprintln!("Remote input was not allowed: {response:?}");
            TypeFailure::offer(crate::native::tr("Auto-Type was not allowed. Copy the value instead."))
        }
        error => unavailable(&error.to_string()),
    }
}

async fn timed<T>(request: impl Future<Output = Result<T, ashpd::Error>>) -> Result<T, TypeFailure> {
    future::or(
        async {
            request.await.map_err(|error| {
                eprintln!("Remote input failed: {error}");
                keys_refused()
            })
        },
        async {
            async_io::Timer::after(KEY_TIMEOUT).await;
            eprintln!("Remote input did not answer a key within {KEY_TIMEOUT:?}");
            Err(keys_refused())
        },
    )
    .await
}

struct Keys<'a, P> {
    press: &'a P,
    held: Vec<u32>,
}

impl<'a, P, F> Keys<'a, P>
where
    P: Fn(u32, KeyState) -> F,
    F: Future<Output = Result<(), ashpd::Error>>,
{
    fn new(press: &'a P) -> Self {
        Self { press, held: Vec::new() }
    }

    async fn down(&mut self, code: u32) -> Result<(), TypeFailure> {
        self.held.push(code);
        timed((self.press)(code, KeyState::Pressed)).await
    }

    async fn up(&mut self, code: u32) -> Result<(), TypeFailure> {
        timed((self.press)(code, KeyState::Released)).await?;
        if let Some(position) = self.held.iter().rposition(|held| *held == code) {
            self.held.remove(position);
        }
        Ok(())
    }

    async fn tap(&mut self, press: Press) -> Result<(), TypeFailure> {
        let modifiers: Vec<u32> = press.modifiers().collect();
        for modifier in &modifiers {
            self.down(*modifier).await?;
        }
        self.down(press.code).await?;
        self.up(press.code).await?;
        for modifier in modifiers.iter().rev() {
            self.up(*modifier).await?;
        }
        Ok(())
    }

    async fn release_all(&mut self) {
        while let Some(code) = self.held.pop() {
            let _ = timed((self.press)(code, KeyState::Released)).await;
        }
    }
}

async fn run<P, F>(steps: &[Step], keyboard: &mut Keyboard, keys: &mut Keys<'_, P>, live: &impl Fn() -> bool, allowed: &impl Fn() -> bool) -> Result<(), TypeFailure>
where
    P: Fn(u32, KeyState) -> F,
    F: Future<Output = Result<(), ashpd::Error>>,
{
    let mut pauses = 0;
    for step in steps {
        if !live() {
            return Ok(());
        }
        if !allowed() {
            if !paused(live, allowed, keys, &mut pauses).await? {
                return Ok(());
            }
            keyboard.reapply(keys).await?;
        }
        match step {
            Step::Layout(index) => {
                keyboard.switch(*index, keys).await?;
                if !focused(live, allowed).await? {
                    return Ok(());
                }
            }
            Step::Key(press) => keys.tap(*press).await?,
        }
        async_io::Timer::after(KEY_PAUSE).await;
    }
    Ok(())
}

async fn paused<P, F>(live: &impl Fn() -> bool, allowed: &impl Fn() -> bool, keys: &mut Keys<'_, P>, pauses: &mut u32) -> Result<bool, TypeFailure>
where
    P: Fn(u32, KeyState) -> F,
    F: Future<Output = Result<(), ashpd::Error>>,
{
    keys.release_all().await;
    *pauses += 1;
    if *pauses > PAUSE_LIMIT {
        return Err(window_changed());
    }
    focused(live, allowed).await
}

async fn type_keysyms<P, F>(text: &str, press: &P, live: &impl Fn() -> bool, allowed: &impl Fn() -> bool) -> Result<(), TypeFailure>
where
    P: Fn(u32, KeyState) -> F,
    F: Future<Output = Result<(), ashpd::Error>>,
{
    let mut keys = Keys::new(press);
    let mut typed = Ok(());
    let mut pauses = 0;
    for character in text.chars() {
        if !live() {
            break;
        }
        if !allowed() {
            match paused(live, allowed, &mut keys, &mut pauses).await {
                Ok(true) => {}
                Ok(false) => break,
                Err(failure) => {
                    typed = Err(failure);
                    break;
                }
            }
        }
        let symbol = keymap::keysym(character);
        typed = match keys.down(symbol).await {
            Ok(()) => keys.up(symbol).await,
            Err(failure) => Err(failure),
        };
        if typed.is_err() {
            break;
        }
        async_io::Timer::after(KEY_PAUSE).await;
    }
    keys.release_all().await;
    typed
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Chord {
    modifiers: [Option<u32>; 3],
    key: u32,
}

enum Switch {
    Kde { connection: Connection, layouts: String },
    Gnome { ids: Vec<String>, chord: Option<Chord> },
}

struct Keyboard {
    tables: Vec<Option<Table>>,
    original: usize,
    active: Option<usize>,
    switch: Option<Switch>,
}

impl Keyboard {
    async fn detect() -> Self {
        if let Some(keyboard) = Self::kde().await {
            return keyboard;
        }
        if let Some(keyboard) = Self::gnome() {
            return keyboard;
        }
        Self { tables: Vec::new(), original: 0, active: Some(0), switch: None }
    }

    async fn kde() -> Option<Self> {
        let connection = Connection::session().await.ok()?;
        let layouts = kde_layouts(&connection).await?;
        let original = kde_layout(&connection).await? as usize;
        if original >= layouts.len() {
            return None;
        }
        let (model, options) = kxkb_settings();
        let tables = layouts.iter().map(|layout| Table::compile(layout, &model, &options)).collect();
        let layouts = layouts.iter().map(|layout| format!("{}({})", layout.name, layout.variant)).collect::<Vec<_>>().join(",");
        Some(Self { tables, original, active: Some(original), switch: Some(Switch::Kde { connection, layouts }) })
    }

    fn gnome() -> Option<Self> {
        let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
        if !desktop.split(':').any(|part| part.eq_ignore_ascii_case("GNOME")) {
            return None;
        }
        let sources = pairs(&gsettings("org.gnome.desktop.input-sources", "sources")?);
        if sources.is_empty() {
            return None;
        }
        let ids: Vec<String> = sources.iter().map(|(kind, id)| format!("{kind}:{id}")).collect();
        let options = quoted(&gsettings("org.gnome.desktop.input-sources", "xkb-options").unwrap_or_default()).join(",");
        let tables: Vec<Option<Table>> = sources
            .iter()
            .map(|(kind, id)| {
                let (name, variant) = id.split_once('+').unwrap_or((id.as_str(), ""));
                (kind == "xkb").then(|| Table::compile(&Layout::new(name, variant), DEFAULT_MODEL, &options)).flatten()
            })
            .collect();
        let original = gnome_current(&ids).unwrap_or(0);
        let chord = tables[original].as_ref().or_else(|| tables.iter().flatten().next()).and_then(|table| {
            quoted(&gsettings("org.gnome.desktop.wm.keybindings", "switch-input-source").unwrap_or_default())
                .iter()
                .find_map(|accelerator| chord(accelerator, table))
        });
        Some(Self { tables, original, active: Some(original), switch: Some(Switch::Gnome { ids, chord }) })
    }

    fn plan(&self, text: &str) -> Result<Option<Vec<Step>>, TypeFailure> {
        if self.switch.is_none() {
            eprintln!("The keyboard layouts of this desktop are unknown, so the value is typed as key symbols");
            return Ok(None);
        }
        keymap::plan(text, &self.tables, self.original).map(Some).map_err(|_| {
            eprintln!("No keyboard layout of this session can type a character of the value");
            TypeFailure::offer(crate::native::tr("Your keyboard layouts cannot type every character of this value. Copy it instead."))
        })
    }

    async fn reapply<P, F>(&mut self, keys: &mut Keys<'_, P>) -> Result<(), TypeFailure>
    where
        P: Fn(u32, KeyState) -> F,
        F: Future<Output = Result<(), ashpd::Error>>,
    {
        match self.active {
            Some(index) if index != self.original => {
                self.active = None;
                self.switch(index, keys).await
            }
            _ => Ok(()),
        }
    }

    async fn switch<P, F>(&mut self, index: usize, keys: &mut Keys<'_, P>) -> Result<(), TypeFailure>
    where
        P: Fn(u32, KeyState) -> F,
        F: Future<Output = Result<(), ashpd::Error>>,
    {
        if self.active == Some(index) {
            return Ok(());
        }
        let switched = match &self.switch {
            Some(Switch::Kde { connection, layouts }) => {
                if self.active == Some(self.original) {
                    remember_layout(self.original, layouts);
                }
                kde_switch(connection, index).await
            }
            Some(Switch::Gnome { ids, chord }) => gnome_switch(ids, *chord, index, keys).await,
            None => false,
        };
        if !switched {
            self.active = None;
            return Err(layout_refused());
        }
        self.active = Some(index);
        if index == self.original {
            forget_layout();
        }
        Ok(())
    }

    fn caps_lock_key(&self) -> Option<u32> {
        self.tables.get(self.original).into_iter().chain(&self.tables).flatten().find_map(|table| table.plain_key("Caps_Lock"))
    }

    async fn caps_lock_off<P, F>(&self, was_on: Option<bool>, keys: &mut Keys<'_, P>) -> Result<(), TypeFailure>
    where
        P: Fn(u32, KeyState) -> F,
        F: Future<Output = Result<(), ashpd::Error>>,
    {
        if was_on.is_none() {
            eprintln!("No keyboard shows its Caps Lock light, so Auto-Type cannot check Caps Lock");
        }
        if was_on != Some(true) {
            return Ok(());
        }
        let Some(code) = self.caps_lock_key() else {
            return Err(caps_lock_refused());
        };
        keys.tap(Press { code, modifiers: [None, None] }).await?;
        if caps_lock_becomes(false).await { Ok(()) } else { Err(caps_lock_refused()) }
    }

    async fn caps_lock_back<P, F>(&self, was_on: Option<bool>, keys: &mut Keys<'_, P>)
    where
        P: Fn(u32, KeyState) -> F,
        F: Future<Output = Result<(), ashpd::Error>>,
    {
        if was_on != Some(true) || caps_lock() != Some(false) {
            return;
        }
        let Some(code) = self.caps_lock_key() else {
            return;
        };
        if keys.tap(Press { code, modifiers: [None, None] }).await.is_err() || !caps_lock_becomes(true).await {
            eprintln!("Cannot turn Caps Lock back on after Auto-Type");
        }
    }

    async fn restore<P, F>(&mut self, keys: &mut Keys<'_, P>)
    where
        P: Fn(u32, KeyState) -> F,
        F: Future<Output = Result<(), ashpd::Error>>,
    {
        if self.active != Some(self.original) && self.switch(self.original, keys).await.is_err() {
            eprintln!("Cannot switch the keyboard layout back to the one in use before Auto-Type");
        }
    }
}

async fn kde_layouts(connection: &Connection) -> Option<Vec<Layout>> {
    let reply = connection.call_method(Some("org.kde.keyboard"), "/Layouts", Some("org.kde.KeyboardLayouts"), "getLayoutsList", &()).await.ok()?;
    let layouts: Vec<(String, String, String)> = reply.body().deserialize().ok()?;
    (!layouts.is_empty()).then(|| layouts.into_iter().map(|(name, variant, _)| Layout { name, variant }).collect())
}

async fn kde_layout(connection: &Connection) -> Option<u32> {
    let reply = connection.call_method(Some("org.kde.keyboard"), "/Layouts", Some("org.kde.KeyboardLayouts"), "getLayout", &()).await.ok()?;
    reply.body().deserialize().ok()
}

async fn kde_switch(connection: &Connection, index: usize) -> bool {
    let index = index as u32;
    let arguments = (index,);
    let request = connection.call_method(Some("org.kde.keyboard"), "/Layouts", Some("org.kde.KeyboardLayouts"), "setLayout", &arguments);
    let answered = future::or(async { request.await.ok().and_then(|reply| reply.body().deserialize::<bool>().ok()) }, async {
        async_io::Timer::after(KEY_TIMEOUT).await;
        None
    })
    .await;
    if answered != Some(true) {
        return false;
    }
    let started = Instant::now();
    while started.elapsed() < LAYOUT_WAIT {
        if kde_layout(connection).await == Some(index) {
            return true;
        }
        async_io::Timer::after(POLL).await;
    }
    false
}

fn kxkb_settings() -> (String, String) {
    let text = fs::read_to_string(config_home().join("kxkbrc")).unwrap_or_default();
    let mut group = String::new();
    let (mut model, mut options) = (DEFAULT_MODEL.to_owned(), String::new());
    for line in text.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix('[').and_then(|line| line.strip_suffix(']')) {
            group = name.to_owned();
        } else if group == "Layout"
            && let Some((key, value)) = line.split_once('=')
        {
            match key.trim() {
                "Model" if !value.trim().is_empty() => model = value.trim().to_owned(),
                "Options" => options = value.trim().to_owned(),
                _ => {}
            }
        }
    }
    (model, options)
}

fn config_home() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .unwrap_or_default()
}

fn remember_layout(original: usize, layouts: &str) {
    if let Some(path) = runtime_file(LAYOUT_FILE)
        && let Err(error) = write_private(&path, &format!("{original}\n{layouts}\n"))
    {
        eprintln!("Cannot remember the keyboard layout: {error}");
    }
}

fn forget_layout() {
    if let Some(path) = runtime_file(LAYOUT_FILE) {
        let _ = fs::remove_file(path);
    }
}

pub fn repair_layout() {
    let Some(path) = runtime_file(LAYOUT_FILE) else {
        return;
    };
    let Ok(text) = fs::read_to_string(&path) else {
        return;
    };
    let mut lines = text.lines();
    let (Some(Ok(original)), Some(saved)) = (lines.next().map(str::parse::<usize>), lines.next()) else {
        forget_layout();
        return;
    };
    let repaired = future::block_on(async {
        let connection = Connection::session().await.ok()?;
        let layouts = kde_layouts(&connection).await?;
        let current = layouts.iter().map(|layout| format!("{}({})", layout.name, layout.variant)).collect::<Vec<_>>().join(",");
        if current != saved || kde_layout(&connection).await? as usize == original {
            return Some(false);
        }
        kde_switch(&connection, original).await.then_some(true)
    });
    match repaired {
        Some(true) => {
            forget_layout();
            eprintln!("Switched the keyboard layout back after an interrupted Auto-Type");
        }
        Some(false) => forget_layout(),
        None => eprintln!("Cannot switch the keyboard layout back after an interrupted Auto-Type yet"),
    }
}

fn caps_lock() -> Option<bool> {
    let lights: Vec<String> = fs::read_dir(LEDS)
        .ok()?
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().ends_with("::capslock"))
        .filter_map(|entry| fs::read_to_string(entry.path().join("brightness")).ok())
        .collect();
    (!lights.is_empty()).then(|| lights.iter().any(|brightness| brightness.trim().parse::<u32>().is_ok_and(|value| value > 0)))
}

async fn caps_lock_becomes(on: bool) -> bool {
    let started = Instant::now();
    while started.elapsed() < LAYOUT_WAIT {
        if caps_lock() == Some(on) {
            return true;
        }
        async_io::Timer::after(POLL).await;
    }
    false
}

pub fn caps_lock_refused() -> TypeFailure {
    TypeFailure::offer(crate::native::tr("Caps Lock is on and could not be turned off for Auto-Type. Copy the value instead."))
}

fn gsettings(schema: &str, key: &str) -> Option<String> {
    let data = std::env::var("XDG_DATA_DIRS").unwrap_or_default();
    let data = data.split(':').filter(|directory| !directory.is_empty()).chain(["/usr/local/share", "/usr/share"]).collect::<Vec<_>>().join(":");
    let output = Command::new("gsettings").args(["get", schema, key]).env("XDG_DATA_DIRS", data).output().ok()?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn quoted(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut current: Option<String> = None;
    for character in text.chars() {
        match (&mut current, character) {
            (None, '\'') => current = Some(String::new()),
            (Some(_), '\'') => found.extend(current.take()),
            (Some(value), character) => value.push(character),
            (None, _) => {}
        }
    }
    found
}

fn pairs(text: &str) -> Vec<(String, String)> {
    quoted(text).chunks_exact(2).map(|pair| (pair[0].clone(), pair[1].clone())).collect()
}

fn gnome_order(ids: &[String]) -> Vec<String> {
    let recent: Vec<String> = pairs(&gsettings("org.gnome.desktop.input-sources", "mru-sources").unwrap_or_default())
        .into_iter()
        .map(|(kind, id)| format!("{kind}:{id}"))
        .filter(|id| ids.contains(id))
        .collect();
    let mut order = recent.clone();
    order.extend(ids.iter().filter(|id| !recent.contains(id)).cloned());
    order
}

fn gnome_current(ids: &[String]) -> Option<usize> {
    let first = gnome_order(ids).into_iter().next()?;
    ids.iter().position(|id| *id == first)
}

fn chord(accelerator: &str, table: &Table) -> Option<Chord> {
    let mut modifiers = [None; 3];
    let mut rest = accelerator.trim();
    let mut count = 0;
    while let Some(after) = rest.strip_prefix('<') {
        let (name, tail) = after.split_once('>')?;
        let code = match name.to_ascii_lowercase().as_str() {
            "super" | "meta" | "mod4" => SUPER,
            "shift" => SHIFT,
            "control" | "ctrl" | "primary" => CONTROL,
            "alt" | "mod1" => ALT,
            _ => return None,
        };
        *modifiers.get_mut(count)? = Some(code);
        count += 1;
        rest = tail;
    }
    let key = table.plain_key(rest)?;
    (count > 0).then_some(Chord { modifiers, key })
}

async fn gnome_switch<P, F>(ids: &[String], chord: Option<Chord>, index: usize, keys: &mut Keys<'_, P>) -> bool
where
    P: Fn(u32, KeyState) -> F,
    F: Future<Output = Result<(), ashpd::Error>>,
{
    let (Some(chord), Some(target)) = (chord, ids.get(index)) else {
        return false;
    };
    let Some(steps) = gnome_order(ids).iter().position(|id| id == target) else {
        return false;
    };
    let pressed = async {
        for modifier in chord.modifiers.iter().flatten() {
            keys.down(*modifier).await?;
        }
        for _ in 0..steps {
            keys.down(chord.key).await?;
            keys.up(chord.key).await?;
            async_io::Timer::after(KEY_PAUSE).await;
        }
        for modifier in chord.modifiers.iter().flatten().rev() {
            keys.up(*modifier).await?;
        }
        Ok::<(), TypeFailure>(())
    }
    .await
    .is_ok();
    keys.release_all().await;
    let started = Instant::now();
    while pressed && started.elapsed() < LAYOUT_WAIT {
        if gnome_current(ids) == Some(index) {
            return true;
        }
        async_io::Timer::after(POLL).await;
    }
    false
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use super::*;

    fn logged<'a>(log: &'a RefCell<Vec<(u32, bool)>>, fail_on: Option<(u32, KeyState)>) -> impl Fn(u32, KeyState) -> std::future::Ready<Result<(), ashpd::Error>> + 'a {
        move |code: u32, state: KeyState| {
            log.borrow_mut().push((code, state == KeyState::Pressed));
            std::future::ready(if Some((code, state)) == fail_on { Err(ashpd::Error::NoResponse) } else { Ok(()) })
        }
    }

    fn shifted(code: u32) -> Step {
        Step::Key(Press { code, modifiers: [Some(SHIFT), None] })
    }

    fn still_down(log: &[(u32, bool)]) -> Vec<u32> {
        let mut down = Vec::new();
        for (code, pressed) in log {
            if *pressed {
                down.push(*code);
            } else {
                down.retain(|held| held != code);
            }
        }
        down
    }

    fn plain_keyboard() -> Keyboard {
        Keyboard { tables: Vec::new(), original: 0, active: Some(0), switch: None }
    }

    #[test]
    fn shift_wraps_only_its_own_key() {
        let log = RefCell::new(Vec::new());
        let press = logged(&log, None);
        let mut keys = Keys::new(&press);
        let result = future::block_on(run(&[shifted(3), Step::Key(Press { code: 30, modifiers: [None, None] })], &mut plain_keyboard(), &mut keys, &|| true, &|| true));
        assert_eq!(result, Ok(()));
        assert_eq!(log.take(), [(SHIFT, true), (3, true), (3, false), (SHIFT, false), (30, true), (30, false)]);
    }

    #[test]
    fn a_failing_key_never_leaves_shift_pressed() {
        for failing in [(3, KeyState::Pressed), (3, KeyState::Released), (SHIFT, KeyState::Released)] {
            let log = RefCell::new(Vec::new());
            let press = logged(&log, Some(failing));
            let mut keys = Keys::new(&press);
            let result = future::block_on(run(&[shifted(3)], &mut plain_keyboard(), &mut keys, &|| true, &|| true));
            future::block_on(keys.release_all());
            assert!(result.is_err(), "{failing:?}");
            let log = log.take();
            assert_eq!(still_down(&log).into_iter().filter(|code| *code == SHIFT).count(), 0, "{failing:?}: {log:?}");
            assert_eq!(log.last(), Some(&(SHIFT, false)), "{failing:?}: Shift is released last");
        }
    }

    #[test]
    fn a_key_the_desktop_never_answers_times_out_and_is_released() {
        let log = RefCell::new(Vec::new());
        let press = |code: u32, state: KeyState| {
            log.borrow_mut().push((code, state == KeyState::Pressed));
            let hang = code == 3 && state == KeyState::Pressed;
            async move {
                if hang {
                    future::pending::<()>().await;
                }
                Ok::<(), ashpd::Error>(())
            }
        };
        let mut keys = Keys::new(&press);
        let started = Instant::now();
        let result = future::block_on(run(&[shifted(3)], &mut plain_keyboard(), &mut keys, &|| true, &|| true));
        future::block_on(keys.release_all());
        assert_eq!(result.map_err(|failure| failure.offer_copy), Err(true), "the value can still be copied");
        assert!(started.elapsed() < KEY_TIMEOUT * 2);
        assert!(still_down(&log.take()).is_empty());
    }

    #[test]
    fn caps_lock_is_only_touched_when_it_is_on_and_a_key_turns_it_off() {
        let log = RefCell::new(Vec::new());
        let press = logged(&log, None);
        let mut keys = Keys::new(&press);
        let keyboard = plain_keyboard();
        assert_eq!(future::block_on(keyboard.caps_lock_off(Some(false), &mut keys)), Ok(()));
        assert_eq!(future::block_on(keyboard.caps_lock_off(None, &mut keys)), Ok(()));
        assert_eq!(future::block_on(keyboard.caps_lock_off(Some(true), &mut keys)), Err(caps_lock_refused()), "without a Caps Lock key nothing is typed");
        assert!(caps_lock_refused().offer_copy);
        assert!(log.take().is_empty());
        let us = Keyboard { tables: vec![Table::compile(&Layout::new("us", ""), DEFAULT_MODEL, "")], original: 0, active: Some(0), switch: None };
        assert_eq!(us.caps_lock_key(), Some(58));
    }

    #[test]
    fn a_switch_that_was_not_confirmed_is_switched_back_afterwards() {
        let log = RefCell::new(Vec::new());
        let press = logged(&log, None);
        let mut keys = Keys::new(&press);
        let mut keyboard = plain_keyboard();
        assert_eq!(future::block_on(keyboard.switch(1, &mut keys)), Err(layout_refused()));
        assert!(layout_refused().offer_copy);
        assert_eq!(keyboard.active, None, "the live layout is unknown, so restore switches back");
        assert_eq!(future::block_on(keyboard.switch(0, &mut keys)), Err(layout_refused()), "the original layout is asked for again");
    }

    #[test]
    fn typing_stops_when_the_window_changes_and_presses_nothing_after() {
        let log = RefCell::new(Vec::new());
        let press = logged(&log, None);
        let mut keys = Keys::new(&press);
        let checks = Cell::new(0);
        let allowed = || {
            checks.set(checks.get() + 1);
            checks.get() == 1
        };
        let steps = [Step::Key(Press { code: 30, modifiers: [None, None] }), shifted(3)];
        let result = future::block_on(run(&steps, &mut plain_keyboard(), &mut keys, &|| true, &allowed));
        assert_eq!(result, Err(window_changed()));
        assert_eq!(log.take(), [(30, true), (30, false)]);
    }

    #[test]
    fn typing_pauses_while_the_focus_is_away_and_goes_on_with_the_next_key() {
        let log = RefCell::new(Vec::new());
        let press = logged(&log, None);
        let mut keys = Keys::new(&press);
        let checks = Cell::new(0);
        let allowed = || {
            checks.set(checks.get() + 1);
            !matches!(checks.get(), 2 | 3 | 5)
        };
        let key = |code| Step::Key(Press { code, modifiers: [None, None] });
        let steps = [key(30), shifted(31), key(32)];
        let result = future::block_on(run(&steps, &mut plain_keyboard(), &mut keys, &|| true, &allowed));
        assert_eq!(result, Ok(()));
        assert_eq!(log.take(), [(30, true), (30, false), (42, true), (31, true), (31, false), (42, false), (32, true), (32, false)], "every key once, in order, no modifier held over a pause");
    }

    #[test]
    fn typing_that_keeps_losing_the_focus_stops() {
        let log = RefCell::new(Vec::new());
        let press = logged(&log, None);
        let mut keys = Keys::new(&press);
        let checks = Cell::new(0);
        let allowed = || {
            checks.set(checks.get() + 1);
            checks.get() % 2 == 1
        };
        let steps: Vec<Step> = (30..36).map(|code| Step::Key(Press { code, modifiers: [None, None] })).collect();
        let result = future::block_on(run(&steps, &mut plain_keyboard(), &mut keys, &|| true, &allowed));
        assert_eq!(result, Err(window_changed()));
        assert_eq!(log.take().len(), 2 * 4, "the fourth take-away stops before its key");
    }

    #[test]
    fn a_cancelled_typing_presses_nothing_more() {
        let log = RefCell::new(Vec::new());
        let press = logged(&log, None);
        let mut keys = Keys::new(&press);
        let result = future::block_on(run(&[shifted(3)], &mut plain_keyboard(), &mut keys, &|| false, &|| true));
        assert_eq!(result, Ok(()));
        assert!(log.take().is_empty());
        let log = RefCell::new(Vec::new());
        let press = logged(&log, None);
        assert_eq!(future::block_on(type_keysyms("secret", &press, &|| false, &|| true)), Ok(()));
        assert!(log.take().is_empty());
    }

    #[test]
    fn keysyms_are_pressed_one_by_one_with_the_names_keymaps_carry() {
        let log = RefCell::new(Vec::new());
        let press = logged(&log, None);
        assert_eq!(future::block_on(type_keysyms("@П", &press, &|| true, &|| true)), Ok(()));
        assert_eq!(log.take(), [(0x40, true), (0x40, false), (0x6F0, true), (0x6F0, false)]);
    }

    #[test]
    fn focus_is_awaited_after_the_permission_dialog_and_a_wrong_window_fails_closed() {
        let checks = Cell::new(0);
        let allowed = || {
            checks.set(checks.get() + 1);
            checks.get() >= 3
        };
        assert_eq!(future::block_on(focused(&|| true, &allowed)), Ok(true));
        assert_eq!(future::block_on(focused(&|| false, &|| true)), Ok(false));
        let started = Instant::now();
        assert_eq!(future::block_on(focused(&|| true, &|| false)), Err(window_changed()));
        assert!(started.elapsed() >= FOCUS_WAIT);
    }

    #[test]
    fn a_denied_or_cancelled_permission_offers_copy_instead_of_copying() {
        let denied = permission_failure(ashpd::Error::Response(ashpd::desktop::ResponseError::Cancelled));
        assert!(denied.offer_copy);
        assert_eq!(denied.message, "Auto-Type was not allowed. Copy the value instead.");
        let other = permission_failure(ashpd::Error::Response(ashpd::desktop::ResponseError::Other));
        assert!(other.offer_copy);
    }

    #[test]
    fn a_cancelled_request_stops_waiting_for_the_portal() {
        let result = future::block_on(requested(&|| false, future::pending::<Result<(), ashpd::Error>>()));
        assert_eq!(result.map_err(|failure| failure.offer_copy), Err(false));
    }

    #[test]
    fn gnome_settings_lists_and_shortcuts_are_read() {
        assert_eq!(pairs("[('xkb', 'us'), ('xkb', 'de+nodeadkeys'), ('ibus', 'mozc-jp')]"), [
            ("xkb".to_owned(), "us".to_owned()),
            ("xkb".to_owned(), "de+nodeadkeys".to_owned()),
            ("ibus".to_owned(), "mozc-jp".to_owned())
        ]);
        assert!(pairs("@a(ss) []").is_empty());
        assert_eq!(quoted("['<Super>space', 'XF86Keyboard']"), ["<Super>space", "XF86Keyboard"]);
        let us = Table::compile(&Layout::new("us", ""), DEFAULT_MODEL, "").unwrap();
        assert_eq!(chord("<Super>space", &us), Some(Chord { modifiers: [Some(SUPER), None, None], key: 57 }));
        assert_eq!(chord("<Primary><Shift>space", &us), Some(Chord { modifiers: [Some(CONTROL), Some(SHIFT), None], key: 57 }));
        assert_eq!(chord("XF86Keyboard", &us), None);
        assert_eq!(chord("<Hyper>space", &us), None);
    }

    #[test]
    fn a_private_file_is_written_whole_and_unreadable_to_others() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("token");
        write_private(&path, "first").unwrap();
        write_private(&path, "second").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "second");
        assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        assert!(!path.with_extension("new").exists());
    }
}
