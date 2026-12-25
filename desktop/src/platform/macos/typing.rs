use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use zeroize::Zeroizing;

use super::cocoa::{self, Keys};
use crate::platform::{TypeFailure, typeable};

const KEY_PAUSE: Duration = Duration::from_millis(12);
const FOCUS_WAIT: Duration = Duration::from_secs(2);
const POLL: Duration = Duration::from_millis(40);

#[derive(Clone, Default)]
pub struct Typer {
    generation: Arc<AtomicU64>,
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
        let turn = self.turn.clone();
        thread::spawn(move || {
            let _turn = turn.lock().unwrap_or_else(PoisonError::into_inner);
            let live = || current.load(Ordering::SeqCst) == generation;
            if !live() {
                return;
            }
            let typed = refusal(&text).map_or_else(|| into_front_window(&text, &live, &allowed), Err);
            if live() {
                done(typed);
            }
        });
    }
}

fn refusal(text: &str) -> Option<TypeFailure> {
    if text.is_empty() {
        return Some(TypeFailure::stop(crate::native::tr("The selected value is empty")));
    }
    if text.chars().any(|character| !typeable(character)) {
        return Some(TypeFailure::offer(crate::native::tr("Auto-Type cannot type this value. Copy it instead.")));
    }
    if super::guard::check("Auto-Type").is_err() {
        return Some(TypeFailure::offer(crate::native::tr("Auto-Type is not available here. Copy the value instead.")));
    }
    None
}

fn foreign_secure_input() -> Option<String> {
    let owner = cocoa::secure_input_owner()?;
    let front = cocoa::front(false).and_then(|[window, ..]| super::parts(&window).map(|(pid, _)| pid));
    (front != Some(owner)).then(|| cocoa::program_name(owner).unwrap_or_else(|| format!("process {owner}")))
}

fn into_front_window(text: &str, live: &impl Fn() -> bool, allowed: &impl Fn() -> bool) -> Result<(), TypeFailure> {
    if !cocoa::trusted(false) {
        super::permission::ask_accessibility();
        return Err(TypeFailure::permission(crate::native::tr("To type for you, Tessera needs your permission in macOS under Accessibility.")));
    }
    let started = Instant::now();
    while !allowed() {
        if !live() {
            return Ok(());
        }
        if started.elapsed() >= FOCUS_WAIT {
            return Err(TypeFailure::window_changed());
        }
        thread::sleep(POLL);
    }
    let keys = Keys::current();
    for character in text.chars() {
        if !live() {
            return Ok(());
        }
        if !allowed() {
            return Err(TypeFailure::window_changed());
        }
        if !cocoa::trusted(false) {
            return Err(TypeFailure::permission(crate::native::tr("macOS took back the permission to type. Allow Tessera under Accessibility again.")));
        }
        if !keys.press(character) {
            return Err(TypeFailure::offer(crate::native::tr("The desktop stopped accepting keys. Auto-Type stopped.")));
        }
        thread::sleep(KEY_PAUSE);
    }
    if let Some(owner) = foreign_secure_input() {
        eprintln!("{owner} holds Secure Input while Tessera types");
    }
    Ok(())
}
