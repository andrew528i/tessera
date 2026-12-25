use std::fs;
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{Atom, AtomEnum, ClientMessageEvent, ConnectionExt, EventMask, KeyButMask, Window};
use x11rb::protocol::xtest::ConnectionExt as XtestExt;
use x11rb::rust_connection::RustConnection;

use super::TypeFailure;
use super::keymap::keysym;
use super::typing::{caps_lock_refused, focused_blocking, runtime_file, window_changed, write_private};

const KEY_PRESS: u8 = 2;
const KEY_RELEASE: u8 = 3;
const MAPPING_SETTLE: Duration = Duration::from_millis(100);
const KEY_SETTLE: Duration = Duration::from_millis(25);
const FOCUS_RETURN: Duration = Duration::from_millis(150);
const PORTION_SETTLE: Duration = Duration::from_millis(500);
const KEYCODE_FILE: &str = "x11-keycode";
const CAPS_LOCK: u32 = 0xFFE5;
const LOCK_WAIT: Duration = Duration::from_secs(1);
const PREFIX: &str = "x11:";
const POINTER_ROOT: Window = 1;

static WATCHER: Mutex<Option<(RustConnection, Window)>> = Mutex::new(None);

pub fn available() -> bool {
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|value| !value.is_empty());
    let x11 = std::env::var_os("DISPLAY").is_some_and(|value| !value.is_empty());
    x11 && !wayland
}

fn display() -> String {
    std::env::var("DISPLAY").unwrap_or_default()
}

fn failure(what: &str, error: impl std::fmt::Display) -> TypeFailure {
    eprintln!("X11 {what} failed: {error}");
    TypeFailure::offer(crate::native::tr("The desktop stopped accepting keys. Auto-Type stopped."))
}

fn spares(keysyms: &[u32], per: usize, first: u8) -> Vec<u8> {
    let rows = keysyms.chunks_exact(per).enumerate();
    rows.filter(|(_, row)| row.iter().all(|symbol| *symbol == 0)).filter_map(|(index, _)| first.checked_add(u8::try_from(index).ok()?)).collect()
}

fn portions(symbols: &[u32], room: usize) -> Vec<(Vec<u32>, &[u32])> {
    let mut portions = Vec::new();
    let mut start = 0;
    let mut distinct = Vec::new();
    for (index, symbol) in symbols.iter().enumerate() {
        if distinct.contains(symbol) {
            continue;
        }
        if distinct.len() == room {
            portions.push((std::mem::take(&mut distinct), &symbols[start..index]));
            start = index;
        }
        distinct.push(*symbol);
    }
    if !distinct.is_empty() {
        portions.push((distinct, &symbols[start..]));
    }
    portions
}

fn ours(row: &[u32]) -> bool {
    let mut symbols = row.iter().filter(|symbol| **symbol != 0);
    symbols.next().is_some_and(|first| symbols.all(|symbol| symbol == first))
}

fn caps_lock(connection: &impl Connection, root: Window) -> Option<bool> {
    let pointer = connection.query_pointer(root).ok()?.reply().ok()?;
    Some(pointer.mask.contains(KeyButMask::LOCK))
}

fn caps_lock_becomes(connection: &impl Connection, root: Window, on: bool) -> bool {
    let started = std::time::Instant::now();
    while started.elapsed() < LOCK_WAIT {
        if caps_lock(connection, root) == Some(on) {
            return true;
        }
        thread::sleep(KEY_SETTLE);
    }
    false
}

pub fn type_text(text: &str, live: &impl Fn() -> bool, allowed: &impl Fn() -> bool) -> Result<(), TypeFailure> {
    let (connection, screen_number) = x11rb::connect(None).map_err(|error| failure("connection", error))?;
    let setup = connection.setup();
    let root = setup.roots[screen_number].root;
    let count = setup.max_keycode - setup.min_keycode + 1;
    let mapping = connection
        .get_keyboard_mapping(setup.min_keycode, count)
        .map_err(|error| failure("keyboard mapping", error))?
        .reply()
        .map_err(|error| failure("keyboard mapping", error))?;
    let per = usize::from(mapping.keysyms_per_keycode);
    let keycodes = if per > 0 { spares(&mapping.keysyms, per, setup.min_keycode) } else { Vec::new() };
    if keycodes.is_empty() {
        eprintln!("X11 has no free keycode to type with");
        return Err(TypeFailure::offer(crate::native::tr("Auto-Type is not available here. Copy the value instead.")));
    };
    thread::sleep(FOCUS_RETURN);
    if live() && !allowed() {
        activate(&connection, root, &super::linux::typing_window())?;
    }
    if !focused_blocking(live, allowed)? {
        return Ok(());
    }
    let symbols: Vec<u32> = text.chars().map(keysym).collect();
    let portions = portions(&symbols, keycodes.len());
    let borrowed = &keycodes[..portions.iter().map(|(distinct, _)| distinct.len()).max().unwrap_or_default()];
    if let Some(path) = runtime_file(KEYCODE_FILE) {
        let lines: Vec<String> = std::iter::once(display()).chain(borrowed.iter().map(u8::to_string)).collect();
        let _ = write_private(&path, &(lines.join("\n") + "\n"));
    }
    let map = |symbols: &[u32]| -> Result<(), TypeFailure> {
        for (index, keycode) in borrowed.iter().enumerate() {
            connection
                .change_keyboard_mapping(1, *keycode, per as u8, &vec![symbols.get(index).copied().unwrap_or_default(); per])
                .map_err(|error| failure("keyboard mapping", error))?
                .check()
                .map_err(|error| failure("keyboard mapping", error))?;
        }
        connection.flush().map_err(|error| failure("flush", error))
    };
    let fake_key = |kind: u8, code: u8| -> Result<(), TypeFailure> {
        connection
            .xtest_fake_input(kind, code, 0, root, 0, 0, 0)
            .map_err(|error| failure("key", error))?
            .check()
            .map_err(|error| failure("key", error))?;
        connection.flush().map_err(|error| failure("flush", error))
    };
    let caps_lock_key = mapping
        .keysyms
        .chunks_exact(per)
        .position(|row| row.first() == Some(&CAPS_LOCK))
        .and_then(|index| u8::try_from(index).ok())
        .and_then(|index| setup.min_keycode.checked_add(index));
    let toggle = |on: bool| -> bool {
        caps_lock_key.is_some_and(|code| fake_key(KEY_PRESS, code).and(fake_key(KEY_RELEASE, code)).is_ok() && caps_lock_becomes(&connection, root, on))
    };
    let caps_lock_was_on = caps_lock(&connection, root) == Some(true);
    let mut typed = if caps_lock_was_on && !toggle(false) { Err(caps_lock_refused()) } else { Ok(()) };
    if typed.is_ok() {
        typed = portions.iter().try_for_each(|(distinct, symbols)| {
            map(distinct)?;
            thread::sleep(MAPPING_SETTLE);
            for symbol in *symbols {
                if !live() {
                    return Ok(());
                }
                if !allowed() {
                    return Err(window_changed());
                }
                let keycode = distinct.iter().position(|known| known == symbol).map(|index| borrowed[index]).unwrap_or_default();
                fake_key(KEY_PRESS, keycode).and(fake_key(KEY_RELEASE, keycode))?;
                thread::sleep(KEY_SETTLE);
            }
            thread::sleep(PORTION_SETTLE);
            Ok(())
        });
    }
    if caps_lock_was_on && caps_lock(&connection, root) == Some(false) && !toggle(true) {
        eprintln!("Cannot turn Caps Lock back on after Auto-Type");
    }
    if map(&[]).is_ok()
        && let Some(path) = runtime_file(KEYCODE_FILE)
    {
        let _ = fs::remove_file(path);
    }
    typed
}

pub fn repair_keymap() {
    let Some(path) = runtime_file(KEYCODE_FILE) else {
        return;
    };
    let Ok(text) = fs::read_to_string(&path) else {
        return;
    };
    let _ = fs::remove_file(&path);
    let mut lines = text.lines();
    if lines.next().is_none_or(|saved| saved != display()) || !available() {
        return;
    }
    let Ok((connection, _)) = x11rb::connect(None) else {
        return;
    };
    let mut cleared = false;
    for keycode in lines.filter_map(|line| line.parse::<u8>().ok()) {
        let Some(mapping) = connection.get_keyboard_mapping(keycode, 1).ok().and_then(|cookie| cookie.reply().ok()) else {
            continue;
        };
        let per = usize::from(mapping.keysyms_per_keycode);
        if per == 0 || !ours(&mapping.keysyms) {
            continue;
        }
        cleared |= connection.change_keyboard_mapping(1, keycode, per as u8, &vec![0u32; per]).ok().and_then(|cookie| cookie.check().ok()).is_some();
    }
    if cleared {
        let _ = connection.flush();
        eprintln!("Cleared the keys an interrupted Auto-Type left in the keyboard map");
    }
}

struct Atoms {
    active: Atom,
    net_name: Atom,
    name: Atom,
    class: Atom,
    gtk_id: Atom,
    desktop: Atom,
    pid: Atom,
    state: Atom,
    utf8: Atom,
}

impl Atoms {
    fn intern(connection: &impl Connection) -> Option<Self> {
        let atom = |name: &str| -> Option<Atom> { connection.intern_atom(false, name.as_bytes()).ok()?.reply().ok().map(|reply| reply.atom) };
        Some(Self {
            active: atom("_NET_ACTIVE_WINDOW")?,
            net_name: atom("_NET_WM_NAME")?,
            name: atom("WM_NAME")?,
            class: atom("WM_CLASS")?,
            gtk_id: atom("_GTK_APPLICATION_ID")?,
            desktop: atom("_KDE_NET_WM_DESKTOP_FILE")?,
            pid: atom("_NET_WM_PID")?,
            state: atom("WM_STATE")?,
            utf8: atom("UTF8_STRING")?,
        })
    }
}

fn text_property(connection: &impl Connection, window: Window, atom: Atom, kind: Atom) -> Option<String> {
    let reply = connection.get_property(false, window, atom, kind, 0, 1024).ok()?.reply().ok()?;
    let value = String::from_utf8_lossy(&reply.value).trim_matches('\u{0}').trim().to_owned();
    (!value.is_empty()).then_some(value)
}

fn number_property(connection: &impl Connection, window: Window, atom: Atom, kind: impl Into<Atom>) -> Option<u32> {
    connection.get_property(false, window, atom, kind, 0, 1).ok()?.reply().ok()?.value32()?.next()
}

fn class_name(raw: &[u8]) -> String {
    let parts: Vec<&[u8]> = raw.split(|byte| *byte == 0).collect();
    parts.iter().skip(1).find(|part| !part.is_empty()).or_else(|| parts.first()).map(|part| String::from_utf8_lossy(part).into_owned()).unwrap_or_default()
}

fn active_window(connection: &impl Connection, root: Window, atoms: &Atoms) -> Option<Window> {
    number_property(connection, root, atoms.active, AtomEnum::WINDOW).filter(|window| *window != 0)
}

pub fn active_target() -> Option<Option<(String, String, String, String)>> {
    let (connection, screen_number) = x11rb::connect(None).ok()?;
    let root = connection.setup().roots[screen_number].root;
    let atoms = Atoms::intern(&connection)?;
    let window = keyboard_window(&connection, root, &atoms).or_else(|| active_window(&connection, root, &atoms))?;
    if number_property(&connection, window, atoms.pid, AtomEnum::CARDINAL) == Some(std::process::id()) {
        return Some(None);
    }
    let caption = text_property(&connection, window, atoms.net_name, atoms.utf8)
        .or_else(|| text_property(&connection, window, atoms.name, AtomEnum::STRING.into()))
        .unwrap_or_default();
    let class = connection
        .get_property(false, window, atoms.class, AtomEnum::STRING, 0, 1024)
        .ok()
        .and_then(|cookie| cookie.reply().ok())
        .map(|reply| class_name(&reply.value))
        .unwrap_or_default();
    let desktop = text_property(&connection, window, atoms.gtk_id, atoms.utf8)
        .or_else(|| text_property(&connection, window, atoms.gtk_id, AtomEnum::STRING.into()))
        .or_else(|| text_property(&connection, window, atoms.desktop, AtomEnum::STRING.into()))
        .unwrap_or_default();
    Some(Some((format!("{PREFIX}{window}"), caption, class, desktop)))
}

fn watcher() -> Option<(RustConnection, Window)> {
    let (connection, screen_number) = x11rb::connect(None).ok()?;
    let root = connection.setup().roots[screen_number].root;
    Some((connection, root))
}

fn activate(connection: &impl Connection, root: Window, window: &str) -> Result<(), TypeFailure> {
    let (Some(window), Some(atoms)) = (window.strip_prefix(PREFIX).and_then(|id| id.parse::<Window>().ok()), Atoms::intern(connection)) else {
        return Ok(());
    };
    let request = ClientMessageEvent::new(32, window, atoms.active, [2, 0, 0, 0, 0]);
    connection
        .send_event(false, root, EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY, request)
        .map_err(|error| failure("window", error))?;
    connection.flush().map_err(|error| failure("flush", error))
}

fn focused_window(connection: &impl Connection) -> Option<Window> {
    connection.get_input_focus().ok()?.reply().ok().map(|reply| reply.focus)
}

fn keyboard_window(connection: &impl Connection, root: Window, atoms: &Atoms) -> Option<Window> {
    let mut window = focused_window(connection)?;
    while window > POINTER_ROOT && window != root {
        if connection.get_property(false, window, atoms.state, AtomEnum::ANY, 0, 0).ok()?.reply().ok()?.type_ != u32::from(AtomEnum::NONE) {
            return Some(window);
        }
        window = connection.query_tree(window).ok()?.reply().ok()?.parent;
    }
    None
}

fn belongs_to(connection: &impl Connection, root: Window, mut window: Window, expected: Window) -> bool {
    while window > POINTER_ROOT && window != root {
        if window == expected {
            return true;
        }
        let Some(parent) = connection.query_tree(window).ok().and_then(|cookie| cookie.reply().ok()).map(|reply| reply.parent) else {
            return false;
        };
        window = parent;
    }
    false
}

pub fn is_active(window: &str) -> bool {
    let Some(expected) = window.strip_prefix(PREFIX).and_then(|id| id.parse::<Window>().ok()) else {
        return false;
    };
    let mut cached = WATCHER.lock().unwrap_or_else(PoisonError::into_inner);
    if cached.is_none() {
        *cached = watcher();
    }
    let Some((connection, root)) = cached.as_ref() else {
        return false;
    };
    if let Some(window) = focused_window(connection) {
        return belongs_to(connection, *root, window, expected);
    }
    *cached = None;
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_unused_keycode_is_borrowed_for_typing() {
        let used = [0x61, 0x41, 0, 0];
        let free = [0, 0, 0, 0];
        let keysyms: Vec<u32> = [used, used, free, used].concat();
        assert_eq!(spares(&keysyms, 4, 8), [10]);
        assert!(spares(&[used, used].concat(), 4, 8).is_empty(), "a real key is never overwritten");
        assert!(spares(&[], 4, 8).is_empty());
    }

    #[test]
    fn a_text_is_typed_in_portions_that_fit_the_unused_keys() {
        assert_eq!(portions(&[1, 2, 1, 2], 2), [(vec![1, 2], &[1, 2, 1, 2][..])], "the keys change once for the whole text");
        assert_eq!(portions(&[1, 2, 1, 3, 1, 2], 2), [(vec![1, 2], &[1, 2, 1][..]), (vec![3, 1], &[3, 1][..]), (vec![2], &[2][..])]);
        assert!(portions(&[], 2).is_empty());
    }

    #[test]
    fn a_key_left_behind_is_recognised_by_its_repeated_symbol() {
        assert!(ours(&[0x6F0, 0x6F0, 0x6F0, 0x6F0]));
        assert!(ours(&[0x6F0, 0x6F0, 0x6F0, 0x6F0, 0, 0, 0, 0]), "XKB may report only the first group of the borrowed key");
        assert!(!ours(&[0x61, 0x41, 0, 0]), "a real key of the layout is left alone");
        assert!(!ours(&[0, 0, 0, 0]));
    }

    #[test]
    fn the_class_part_of_wm_class_names_the_application() {
        assert_eq!(class_name(b"navigator\0firefox\0"), "firefox");
        assert_eq!(class_name(b"tessera\0"), "tessera");
        assert_eq!(class_name(b""), "");
    }

    #[test]
    fn x11_is_the_typing_path_only_without_wayland() {
        if std::env::var_os("WAYLAND_DISPLAY").is_some_and(|value| !value.is_empty()) {
            assert!(!available());
        }
    }
}
