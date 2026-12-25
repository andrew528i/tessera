use std::io;
use std::ptr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, GetKeyboardLayout, GetKeyboardLayoutList, HKL, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE,
    MAPVK_VK_TO_VSC_EX, MAPVK_VSC_TO_VK_EX, MapVirtualKeyExW, SendInput, ToUnicodeEx, VK_CAPITAL, VK_CONTROL, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_RCONTROL, VK_RETURN, VK_RMENU,
    VK_RSHIFT, VK_RWIN, VK_SHIFT, VK_TAB, VkKeyScanExW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId, PostMessageW, SetForegroundWindow, WM_INPUTLANGCHANGEREQUEST};
use zeroize::Zeroizing;

use super::target::{self, Window};
use crate::platform::{TypeFailure, guard, typeable};

const FOCUS_WAIT: Duration = Duration::from_secs(2);
const POLL: Duration = Duration::from_millis(20);
const PAUSE_LIMIT: u32 = 3;
const SWITCH_WAIT: Duration = Duration::from_millis(600);
const KEY_PAUSE: Duration = Duration::from_millis(8);
const LATIN: [(u16, &str, &str); 6] = [
    (0x02, "1234567890-=", "!@#$%^&*()_+"),
    (0x10, "qwertyuiop[]", "QWERTYUIOP{}"),
    (0x1e, "asdfghjkl;'`", "ASDFGHJKL:\"~"),
    (0x2b, "\\", "|"),
    (0x2c, "zxcvbnm,./", "ZXCVBNM<>?"),
    (0x39, " ", " "),
];
const HELD: [u16; 8] = [VK_LSHIFT, VK_RSHIFT, VK_LCONTROL, VK_RCONTROL, VK_LMENU, VK_RMENU, VK_LWIN, VK_RWIN];
const COMPOSING_LANGUAGES: [usize; 3] = [0x04, 0x11, 0x12];
const SHIFT: u8 = 1;
const CONTROL: u8 = 2;
const ALT: u8 = 4;
const KEEP_STATE: u32 = 4;

#[derive(Default)]
pub struct Typer {
    generation: Arc<AtomicU64>,
    turn: Arc<Mutex<()>>,
}

impl Typer {
    pub fn cancel(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
    }

    pub fn type_text(&self, text: Zeroizing<String>, allowed: impl Fn() -> bool + Send + 'static, done: impl FnOnce(Result<(), TypeFailure>) + Send + 'static) {
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let current = self.generation.clone();
        let turn = self.turn.clone();
        thread::spawn(move || {
            let _turn = turn.lock().unwrap_or_else(PoisonError::into_inner);
            let live = || current.load(Ordering::SeqCst) == generation;
            if !live() {
                return;
            }
            let typed = if text.is_empty() {
                Err(TypeFailure::stop(crate::native::tr("The selected value is empty")))
            } else if text.chars().any(|character| !typeable(character)) {
                Err(TypeFailure::offer(crate::native::tr("Auto-Type cannot type this value. Copy it instead.")))
            } else {
                type_into_target(&text, &live, &allowed)
            };
            if live() {
                done(typed);
            }
        });
    }
}

fn type_into_target(text: &str, live: &impl Fn() -> bool, allowed: &impl Fn() -> bool) -> Result<(), TypeFailure> {
    guard::check("Auto-Type").map_err(TypeFailure::stop)?;
    let Some(target) = target::remembered() else {
        return Err(TypeFailure::offer(crate::native::tr("Auto-Type is not available here. Copy the value instead.")));
    };
    if target::out_of_reach(&target) {
        return Err(TypeFailure::offer(crate::native::tr("This window runs as administrator, so Windows does not let Tessera type into it. Copy the value instead.")));
    }
    if !focus(&target, live, allowed) {
        return if live() { Err(TypeFailure::window_changed()) } else { Ok(()) };
    }
    release_held().map_err(refused)?;
    let codes_only = target.reads_key_codes();
    let mut switch = Switch::new(&target);
    let plan = if codes_only || target.takes_text() {
        None
    } else {
        let Some(plan) = plan(text, switch.original, &layouts()) else {
            return Err(TypeFailure::offer(crate::native::tr("Your keyboard layouts cannot type every character of this value. Copy it instead.")));
        };
        if !plan.iter().all(|&layout| switch.to(layout)) {
            return Err(TypeFailure::offer(crate::native::tr("The keyboard layout could not be switched. Auto-Type stopped.")));
        }
        Some(plan)
    };
    if codes_only && text.chars().any(|character| latin(character, false).is_none() && matches!(stroke(character, switch.original, false), Stroke::Text(_))) {
        return Err(TypeFailure::offer(crate::native::tr("Your keyboard layouts cannot type every character of this value. Copy it instead.")));
    }
    let mut pauses = 0;
    for (index, character) in text.chars().enumerate() {
        if !live() {
            return Ok(());
        }
        if !allowed() {
            pauses += 1;
            if pauses > PAUSE_LIMIT || !returned(live, allowed) {
                return if live() { Err(TypeFailure::window_changed()) } else { Ok(()) };
            }
        }
        if let Some(plan) = &plan
            && !switch.to(plan[index])
        {
            return Err(TypeFailure::offer(crate::native::tr("The keyboard layout could not be switched. Auto-Type stopped.")));
        }
        press(character, unsafe { GetForegroundWindow() }, codes_only).map_err(refused)?;
        thread::sleep(KEY_PAUSE);
    }
    Ok(())
}

struct Switch {
    window: HWND,
    thread: u32,
    original: HKL,
    current: HKL,
}

impl Switch {
    fn new(target: &Window) -> Self {
        let thread = target.thread();
        let original = unsafe { GetKeyboardLayout(thread) };
        Self { window: target.handle(), thread, original, current: original }
    }

    fn to(&mut self, layout: HKL) -> bool {
        if layout == self.current {
            return true;
        }
        ask(self.window, layout);
        let asked = Instant::now();
        while asked.elapsed() < SWITCH_WAIT {
            if unsafe { GetKeyboardLayout(self.thread) } == layout {
                self.current = layout;
                return true;
            }
            thread::sleep(KEY_PAUSE);
        }
        self.current = ptr::null_mut();
        false
    }
}

impl Drop for Switch {
    fn drop(&mut self) {
        if self.current == self.original {
            return;
        }
        ask(self.window, self.original);
        let front = unsafe { GetForegroundWindow() };
        let shown = unsafe { GetKeyboardLayout(GetWindowThreadProcessId(front, ptr::null_mut())) };
        if front != self.window && shown == self.current {
            ask(front, self.original);
        }
    }
}

fn ask(window: HWND, layout: HKL) {
    unsafe { PostMessageW(window, WM_INPUTLANGCHANGEREQUEST, 0, layout.expose_provenance() as isize) };
}

fn layouts() -> Vec<HKL> {
    let mut found = [ptr::null_mut(); 64];
    let count = unsafe { GetKeyboardLayoutList(found.len() as i32, found.as_mut_ptr()) };
    found[..usize::try_from(count).unwrap_or(0)].to_vec()
}

fn plan(text: &str, original: HKL, installed: &[HKL]) -> Option<Vec<HKL>> {
    let has = |layout: HKL, character: char| matches!(stroke(character, layout, false), Stroke::Key { .. });
    let known: Vec<HKL> = std::iter::once(original).chain(installed.iter().copied()).collect();
    if let Some(&layout) = known.iter().find(|&&layout| text.chars().all(|character| has(layout, character))) {
        return Some(vec![layout; text.chars().count()]);
    }
    let mut current = original;
    text.chars()
        .map(|character| {
            current = *std::iter::once(&current).chain(&known).find(|&&layout| has(layout, character))?;
            Some(current)
        })
        .collect()
}

fn refused(error: io::Error) -> TypeFailure {
    eprintln!("Windows did not accept the typed keys: {error}");
    TypeFailure::offer(crate::native::tr("Windows did not accept the typed keys. Copy the value instead."))
}

fn focus(target: &Window, live: &impl Fn() -> bool, allowed: &impl Fn() -> bool) -> bool {
    let started = Instant::now();
    while live() && started.elapsed() < FOCUS_WAIT {
        if allowed() {
            return true;
        }
        if unsafe { GetForegroundWindow() } != target.handle() {
            unsafe { SetForegroundWindow(target.handle()) };
        }
        thread::sleep(POLL);
    }
    false
}

fn returned(live: &impl Fn() -> bool, allowed: &impl Fn() -> bool) -> bool {
    let started = Instant::now();
    while live() && started.elapsed() < FOCUS_WAIT {
        if allowed() {
            return true;
        }
        thread::sleep(POLL);
    }
    false
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stroke {
    Key { key: u16, held: u8 },
    Text(char),
}

fn composes(layout: HKL) -> bool {
    COMPOSING_LANGUAGES.contains(&(layout.expose_provenance() & 0x3ff))
}

fn stroke(character: char, layout: HKL, caps: bool) -> Stroke {
    match character {
        '\n' => return Stroke::Key { key: VK_RETURN, held: 0 },
        '\t' => return Stroke::Key { key: VK_TAB, held: 0 },
        _ => {}
    }
    let mut units = [0u16; 2];
    let [unit] = *character.encode_utf16(&mut units) else {
        return Stroke::Text(character);
    };
    if composes(layout) {
        return Stroke::Text(character);
    }
    let found = unsafe { VkKeyScanExW(unit, layout) };
    let (key, held) = (found as u16 & 0xff, (found as u16 >> 8) as u8);
    if found == -1 || held & !(SHIFT | CONTROL | ALT) != 0 {
        return Stroke::Text(character);
    }
    [held, held ^ SHIFT]
        .into_iter()
        .find(|&held| produced(key, held, caps, layout) == Some(unit))
        .map_or(Stroke::Text(character), |held| Stroke::Key { key, held })
}

fn produced(key: u16, held: u8, caps: bool, layout: HKL) -> Option<u16> {
    let mut state = [0u8; 256];
    for (bit, key) in [(SHIFT, VK_SHIFT), (CONTROL, VK_CONTROL), (ALT, VK_MENU)] {
        if held & bit != 0 {
            state[usize::from(key)] = 0x80;
        }
    }
    state[usize::from(VK_CAPITAL)] = u8::from(caps);
    let mut text = [0u16; 8];
    let scan = unsafe { MapVirtualKeyExW(u32::from(key), MAPVK_VK_TO_VSC_EX, layout) };
    let length = unsafe { ToUnicodeEx(u32::from(key), scan, state.as_ptr(), text.as_mut_ptr(), text.len() as i32, KEEP_STATE, layout) };
    (length == 1).then_some(text[0])
}

fn latin(character: char, caps: bool) -> Option<(u16, bool)> {
    LATIN.iter().find_map(|(first, plain, shifted)| {
        let place = |row: &str| row.chars().position(|known| known == character);
        let (offset, shift) = place(plain).map(|offset| (offset, false)).or_else(|| place(shifted).map(|offset| (offset, true)))?;
        Some((first + offset as u16, shift != (caps && character.is_ascii_alphabetic())))
    })
}

fn press(character: char, window: HWND, codes_only: bool) -> io::Result<()> {
    let layout = unsafe { GetKeyboardLayout(GetWindowThreadProcessId(window, ptr::null_mut())) };
    let caps = unsafe { GetKeyState(i32::from(VK_CAPITAL)) } & 1 != 0;
    let typed = stroke(character, layout, caps);
    if codes_only
        && matches!(typed, Stroke::Text(_))
        && matches!(stroke('a', layout, false), Stroke::Text(_))
        && let Some((scan, shift)) = latin(character, caps)
    {
        let key = unsafe { MapVirtualKeyExW(u32::from(scan), MAPVK_VSC_TO_VK_EX, layout) } as u16;
        let mut events = vec![event(key, scan, 0), event(key, scan, KEYEVENTF_KEYUP)];
        if shift {
            events.insert(0, key_event(VK_LSHIFT, layout, false));
            events.push(key_event(VK_LSHIFT, layout, true));
        }
        return send(&events);
    }
    match typed {
        Stroke::Key { key, held } => {
            let modifiers: Vec<u16> = [(SHIFT, VK_LSHIFT), (CONTROL, VK_LCONTROL), (ALT, if held & CONTROL != 0 { VK_RMENU } else { VK_LMENU })]
                .into_iter()
                .filter_map(|(bit, modifier)| (held & bit != 0).then_some(modifier))
                .collect();
            let mut events: Vec<INPUT> = modifiers.iter().map(|&modifier| key_event(modifier, layout, false)).collect();
            events.push(key_event(key, layout, false));
            events.push(key_event(key, layout, true));
            events.extend(modifiers.iter().rev().map(|&modifier| key_event(modifier, layout, true)));
            send(&events)
        }
        Stroke::Text(character) => {
            let mut units = [0u16; 2];
            let events: Vec<INPUT> = character
                .encode_utf16(&mut units)
                .iter()
                .flat_map(|&unit| [KEYEVENTF_UNICODE, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP].map(|flags| event(0, unit, flags)))
                .collect();
            send(&events)
        }
    }
}

fn release_held() -> io::Result<()> {
    let layout = unsafe { GetKeyboardLayout(0) };
    let events: Vec<INPUT> = HELD.into_iter().filter(|&key| unsafe { GetAsyncKeyState(i32::from(key)) } < 0).map(|key| key_event(key, layout, true)).collect();
    if events.is_empty() { Ok(()) } else { send(&events) }
}

fn key_event(key: u16, layout: HKL, up: bool) -> INPUT {
    let scan = unsafe { MapVirtualKeyExW(u32::from(key), MAPVK_VK_TO_VSC_EX, layout) };
    let extended = scan & 0xff00 != 0 || key == VK_RMENU || key == VK_RCONTROL;
    event(key, (scan & 0xff) as u16, if extended { KEYEVENTF_EXTENDEDKEY } else { 0 } | if up { KEYEVENTF_KEYUP } else { 0 })
}

fn event(key: u16, scan: u16, flags: u32) -> INPUT {
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: key, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }
}

fn send(events: &[INPUT]) -> io::Result<()> {
    let sent = unsafe { SendInput(events.len() as u32, events.as_ptr(), size_of::<INPUT>() as i32) };
    if sent as usize == events.len() { Ok(()) } else { Err(io::Error::last_os_error()) }
}

#[cfg(test)]
mod tests {
    use tessera_core::windows::wide;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{KLF_NOTELLSHELL, LoadKeyboardLayoutW};

    use super::*;

    fn layout(name: &str) -> HKL {
        unsafe { LoadKeyboardLayoutW(wide(name).as_ptr(), KLF_NOTELLSHELL) }
    }

    fn key(letter: char, held: u8) -> Stroke {
        Stroke::Key { key: letter as u16, held }
    }

    #[test]
    fn letters_are_real_keys_with_and_without_caps_lock() {
        let us = layout("00000409");
        assert_eq!(stroke('a', us, false), key('A', 0));
        assert_eq!(stroke('A', us, false), key('A', SHIFT));
        assert_eq!(stroke('a', us, true), key('A', SHIFT));
        assert_eq!(stroke('A', us, true), key('A', 0));
        assert_eq!(stroke('1', us, true), key('1', 0));
        assert_eq!(stroke('!', us, true), key('1', SHIFT));
    }

    #[test]
    fn a_character_the_layout_lacks_goes_as_text() {
        let (us, russian) = (layout("00000409"), layout("00000419"));
        assert_eq!(stroke('ф', russian, false), key('A', 0));
        assert_eq!(stroke('a', russian, false), Stroke::Text('a'));
        assert_eq!(stroke('ф', us, false), Stroke::Text('ф'));
        assert_eq!(stroke('😀', us, false), Stroke::Text('😀'));
    }

    #[test]
    fn layouts_that_compose_get_text_so_no_input_method_catches_a_password() {
        let layout = |id: usize| ptr::with_exposed_provenance_mut(id);
        for id in [0x0411_0411, 0x0412_0412, 0x0804_0804, 0x0404_0404] {
            assert_eq!(stroke('a', layout(id), false), Stroke::Text('a'), "{id:x}");
        }
        assert!(!composes(layout(0x0409_0409)) && !composes(layout(0x0419_0419)));
    }

    #[test]
    fn programs_that_read_key_codes_get_latin_keys_for_every_ascii_character() {
        let us = layout("00000409");
        for character in (' '..='~').filter(|character| *character != ' ') {
            let (scan, shift) = latin(character, false).unwrap();
            let key = unsafe { MapVirtualKeyExW(u32::from(scan), MAPVK_VSC_TO_VK_EX, us) } as u16;
            assert_eq!(produced(key, if shift { SHIFT } else { 0 }, false, us), Some(character as u16), "{character}");
        }
        assert_eq!(latin('a', true), Some((0x1e, true)));
        assert_eq!(latin('1', true), Some((0x02, false)));
        assert_eq!(latin('ф', false), None);
    }

    #[test]
    fn a_program_that_reads_keys_gets_a_layout_for_every_character() {
        let (us, russian) = (layout("00000409"), layout("00000419"));
        assert_eq!(plan("aB1", russian, &[us, russian]), Some(vec![us; 3]), "one layout for the whole value when there is one");
        assert_eq!(plan("ф1", russian, &[us, russian]), Some(vec![russian; 2]), "the layout stays when it has everything");
        assert_eq!(plan("aф-", us, &[us, russian]), Some(vec![us, russian, russian]));
        assert_eq!(plan("a€", us, &[us, russian]), None);
    }

    #[test]
    fn dead_keys_and_alt_gr_follow_the_german_layout() {
        let german = layout("00000407");
        assert_eq!(stroke('^', german, false), Stroke::Text('^'));
        assert_eq!(stroke('@', german, false), key('Q', CONTROL | ALT));
        assert_eq!(stroke('z', german, false), key('Z', 0));
    }
}
