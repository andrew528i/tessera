use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

use serde::{Deserialize, Serialize};

use crate::clock::now_millis;
use crate::error::{Error, Result};

const FREE: u32 = 2;
const FIRST_SECONDS: u64 = 5;
const MAX_SECONDS: u64 = 300;

#[derive(Clone, Default, Serialize, Deserialize)]
struct State {
    #[serde(default)]
    failures: u32,
    #[serde(default)]
    until: Option<u64>,
    #[serde(default)]
    seconds: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    boot: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    boot_until: Option<u64>,
}

struct Boot {
    id: String,
    millis: u64,
}

#[cfg(target_os = "macos")]
fn boot() -> Option<Boot> {
    let mut id = [0u8; 64];
    let mut length = id.len();
    let mut now = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    let read = unsafe {
        libc::sysctlbyname(c"kern.bootsessionuuid".as_ptr(), id.as_mut_ptr().cast(), &mut length, std::ptr::null_mut(), 0) == 0
            && libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut now) == 0
    };
    if !read {
        return None;
    }
    let id = std::ffi::CStr::from_bytes_until_nul(&id).ok()?.to_str().ok()?.to_owned();
    let millis = u64::try_from(now.tv_sec).ok()?.checked_mul(1000)?.checked_add(u64::try_from(now.tv_nsec).ok()? / 1_000_000)?;
    (!id.is_empty()).then_some(Boot { id, millis })
}

#[cfg(windows)]
fn boot() -> Option<Boot> {
    use windows_sys::Win32::System::SystemInformation::GetTickCount64;
    const SHARED_BOOT_ID: usize = 0x7ffe_02c4;
    let id = unsafe { std::ptr::with_exposed_provenance::<u32>(SHARED_BOOT_ID).read_volatile() };
    (id != 0).then(|| Boot { id: format!("windows-{id}"), millis: unsafe { GetTickCount64() } })
}

#[cfg(not(any(target_os = "macos", windows)))]
fn boot() -> Option<Boot> {
    let id = std::fs::read_to_string("/proc/sys/kernel/random/boot_id").ok()?.trim().to_owned();
    let uptime = std::fs::read_to_string("/proc/uptime").ok()?;
    let (seconds, hundredths) = uptime.split_whitespace().next()?.split_once('.')?;
    let millis = seconds.parse::<u64>().ok()?.checked_mul(1000)?.checked_add(hundredths.parse::<u64>().ok()? * 10)?;
    if id.is_empty() || hundredths.len() != 2 {
        return None;
    }
    Some(Boot { id, millis })
}

fn unstored() -> MutexGuard<'static, HashMap<PathBuf, State>> {
    static UNSTORED: OnceLock<Mutex<HashMap<PathBuf, State>>> = OnceLock::new();
    UNSTORED.get_or_init(|| Mutex::new(HashMap::new())).lock().unwrap_or_else(PoisonError::into_inner)
}

fn state_file(path: &Path) -> PathBuf {
    let mut name = path.file_name().map(|name| name.to_os_string()).unwrap_or_else(|| "vault".into());
    name.push(".attempts");
    path.with_file_name(name)
}

fn load(path: &Path) -> State {
    std::fs::read(state_file(path))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn store(path: &Path, state: &State) -> bool {
    use std::io::Write;
    let Ok(bytes) = serde_json::to_vec(state) else {
        return false;
    };
    let target = state_file(path);
    let result = (|| -> std::io::Result<()> {
        let mut file = crate::files::create_private(&target, false)?;
        let _ = crate::files::restrict(&file);
        file.write_all(&bytes)?;
        file.sync_all()
    })();
    if let Err(error) = &result {
        eprintln!("tessera: cannot store the password attempts: {error}");
    }
    result.is_ok()
}

fn current(path: &Path) -> State {
    unstored().get(path).cloned().unwrap_or_else(|| load(path))
}

fn save(path: &Path, state: &State) {
    let mut unstored = unstored();
    if store(path, state) {
        unstored.remove(path);
    } else {
        unstored.insert(path.to_path_buf(), state.clone());
    }
}

fn remaining(state: &State) -> Option<u32> {
    let until = state.until?;
    let wait = state.seconds.unwrap_or(MAX_SECONDS).clamp(1, MAX_SECONDS) * 1000;
    let left = match (boot(), &state.boot, state.boot_until) {
        (Some(now), Some(id), Some(boot_until)) if *id == now.id => boot_until.saturating_sub(now.millis),
        _ => until.saturating_sub(now_millis()),
    };
    if left == 0 {
        return None;
    }
    Some(u32::try_from(left.min(wait).div_ceil(1000)).unwrap_or(u32::MAX))
}

pub fn check(path: &Path) -> Result<()> {
    match remaining(&current(path)) {
        Some(seconds) => Err(Error::Throttled { seconds }),
        None => Ok(()),
    }
}

pub fn seconds_left(path: &Path) -> u32 {
    remaining(&current(path)).unwrap_or(0)
}

pub fn failed(path: &Path) -> Result<()> {
    let mut state = current(path);
    state.failures = state.failures.saturating_add(1);
    if state.failures <= FREE {
        state = State { failures: state.failures, ..State::default() };
        save(path, &state);
        return Ok(());
    }
    let step = state.failures - FREE - 1;
    let seconds = FIRST_SECONDS.saturating_mul(1u64 << step.min(6)).min(MAX_SECONDS);
    let boot = boot();
    state.until = Some(now_millis() + seconds * 1000);
    state.seconds = Some(seconds);
    state.boot_until = boot.as_ref().map(|boot| boot.millis + seconds * 1000);
    state.boot = boot.map(|boot| boot.id);
    save(path, &state);
    Err(Error::Throttled { seconds: u32::try_from(seconds).unwrap_or(u32::MAX) })
}

pub fn succeed(path: &Path) {
    unstored().remove(path);
    let _ = std::fs::remove_file(state_file(path));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrong_attempts_grow_the_wait_until_a_good_password_clears_it() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("replica.db");
        succeed(&path);
        assert!(failed(&path).is_ok());
        assert!(failed(&path).is_ok());
        assert!(matches!(failed(&path), Err(Error::Throttled { seconds: 5 })));
        assert!(matches!(check(&path), Err(Error::Throttled { .. })));
        assert!(matches!(failed(&path), Err(Error::Throttled { seconds: 10 })));
        assert!(state_file(&path).exists(), "the wait is kept next to the vault");
        succeed(&path);
        assert!(check(&path).is_ok());
        assert!(!state_file(&path).exists());
    }

    #[test]
    fn a_fresh_attempts_state_still_sees_the_wait_after_a_restart() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("replica.db");
        failed(&path).unwrap();
        failed(&path).unwrap();
        let stored = load(&path);
        assert_eq!(stored.failures, 2);
        assert!(matches!(failed(&path), Err(Error::Throttled { .. })));
        let restarted = load(&path);
        assert_eq!(restarted.failures, 3);
        assert!(matches!(check(&path), Err(Error::Throttled { seconds: 5 })));
        succeed(&path);
    }

    #[test]
    fn a_clock_that_moves_back_never_stretches_the_wait() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("replica.db");
        let state = State { failures: 3, until: Some(now_millis() + 60 * 60 * 1000), seconds: Some(5), ..State::default() };
        store(&path, &state);
        assert!(matches!(check(&path), Err(Error::Throttled { seconds }) if seconds <= 5));
        succeed(&path);
    }

    #[test]
    fn a_clock_moved_forward_does_not_end_the_wait_even_after_a_restart() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("replica.db");
        assert!(failed(&path).is_ok());
        assert!(failed(&path).is_ok());
        assert!(matches!(failed(&path), Err(Error::Throttled { seconds: 5 })));
        let mut moved = load(&path);
        moved.until = Some(0);
        store(&path, &moved);
        assert!(matches!(check(&path), Err(Error::Throttled { seconds }) if seconds <= 5), "the time since boot still holds");
        succeed(&path);
    }

    #[test]
    fn after_a_reboot_the_wall_clock_decides_and_never_stretches_the_wait() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("replica.db");
        let earlier = State { failures: 3, until: Some(now_millis() + 3000), seconds: Some(5), boot: Some("an earlier boot".into()), boot_until: Some(u64::MAX) };
        store(&path, &earlier);
        assert!(matches!(check(&path), Err(Error::Throttled { seconds }) if seconds <= 3));
        let over = State { until: Some(now_millis() - 1), ..earlier };
        store(&path, &over);
        assert!(check(&path).is_ok());
        succeed(&path);
    }

    #[test]
    fn a_wait_and_failures_written_by_another_process_are_seen() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("replica.db");
        assert!(check(&path).is_ok());
        store(&path, &State { failures: 2, ..State::default() });
        assert!(matches!(failed(&path), Err(Error::Throttled { seconds: 5 })), "the other process's failures count");
        assert_eq!(seconds_left(&path), 5);
        let boot = boot().unwrap();
        store(&path, &State { failures: 4, until: Some(now_millis() + 10_000), seconds: Some(10), boot: Some(boot.id), boot_until: Some(boot.millis + 10_000) });
        assert!(matches!(check(&path), Err(Error::Throttled { seconds }) if seconds > 5));
        std::fs::remove_file(state_file(&path)).unwrap();
        assert!(check(&path).is_ok(), "a good password in another process ends the wait here too");
        assert_eq!(seconds_left(&path), 0);
    }

    #[test]
    fn a_state_file_that_cannot_be_written_still_throttles_in_memory() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("replica.db");
        std::fs::create_dir(state_file(&path)).unwrap();
        assert!(failed(&path).is_ok());
        assert!(failed(&path).is_ok());
        assert!(matches!(failed(&path), Err(Error::Throttled { seconds: 5 })));
        assert!(matches!(check(&path), Err(Error::Throttled { .. })), "the wait is kept in memory when the file cannot be written");
        succeed(&path);
    }
}
