use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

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
}

#[derive(Clone, Default)]
struct Memory {
    state: State,
    deadline: Option<Instant>,
}

fn attempts() -> MutexGuard<'static, HashMap<PathBuf, Memory>> {
    static ATTEMPTS: OnceLock<Mutex<HashMap<PathBuf, Memory>>> = OnceLock::new();
    ATTEMPTS.get_or_init(|| Mutex::new(HashMap::new())).lock().unwrap_or_else(PoisonError::into_inner)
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

fn store(path: &Path, state: &State) {
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let Ok(bytes) = serde_json::to_vec(state) else {
        return;
    };
    let target = state_file(path);
    let result = (|| -> std::io::Result<()> {
        let mut file = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&target)?;
        let _ = file.set_permissions(std::fs::Permissions::from_mode(0o600));
        file.write_all(&bytes)?;
        file.sync_all()
    })();
    if let Err(error) = result {
        eprintln!("tessera: cannot store the password attempts: {error}");
    }
}

fn from_disk(path: &Path) -> Memory {
    let state = load(path);
    let deadline = state.until.and_then(|until| {
        let now = now_millis();
        if until <= now {
            return None;
        }
        let wait = state.seconds.unwrap_or(MAX_SECONDS).clamp(1, MAX_SECONDS);
        let remaining = (until - now).min(wait.saturating_mul(1000));
        Some(Instant::now() + Duration::from_millis(remaining))
    });
    Memory { state, deadline }
}

fn current(attempts: &mut HashMap<PathBuf, Memory>, path: &Path) -> Memory {
    attempts.entry(path.to_path_buf()).or_insert_with(|| from_disk(path)).clone()
}

fn remaining(mem: &Memory) -> Option<u32> {
    let deadline = mem.deadline?;
    let now = Instant::now();
    if deadline <= now {
        return None;
    }
    let millis = deadline.duration_since(now).as_millis();
    let seconds = u64::try_from(millis.div_ceil(1000)).unwrap_or(u64::from(u32::MAX)).max(1);
    let cap = mem.state.seconds.unwrap_or(MAX_SECONDS).clamp(1, MAX_SECONDS);
    Some(u32::try_from(seconds.min(cap)).unwrap_or(u32::MAX))
}

pub fn check(path: &Path) -> Result<()> {
    let mut attempts = attempts();
    let mem = current(&mut attempts, path);
    match remaining(&mem) {
        Some(seconds) => Err(Error::Throttled { seconds }),
        None => Ok(()),
    }
}

pub fn failed(path: &Path) -> Result<()> {
    let mut attempts = attempts();
    let mut mem = current(&mut attempts, path);
    mem.state.failures = mem.state.failures.saturating_add(1);
    if mem.state.failures <= FREE {
        mem.state.until = None;
        mem.state.seconds = None;
        mem.deadline = None;
        store(path, &mem.state);
        attempts.insert(path.to_path_buf(), mem);
        return Ok(());
    }
    let step = mem.state.failures - FREE - 1;
    let seconds = FIRST_SECONDS.saturating_mul(1u64 << step.min(6)).min(MAX_SECONDS);
    mem.state.until = Some(now_millis() + seconds * 1000);
    mem.state.seconds = Some(seconds);
    mem.deadline = Some(Instant::now() + Duration::from_secs(seconds));
    store(path, &mem.state);
    attempts.insert(path.to_path_buf(), mem);
    Err(Error::Throttled { seconds: u32::try_from(seconds).unwrap_or(u32::MAX) })
}

pub fn succeed(path: &Path) {
    attempts().remove(path);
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
        let state = State { failures: 3, until: Some(now_millis() + 60 * 60 * 1000), seconds: Some(5) };
        store(&path, &state);
        assert!(matches!(check(&path), Err(Error::Throttled { seconds }) if seconds <= 5));
        succeed(&path);
    }

    #[test]
    fn the_wait_does_not_grow_when_the_clock_moves_forward() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("replica.db");
        assert!(failed(&path).is_ok());
        assert!(failed(&path).is_ok());
        assert!(matches!(failed(&path), Err(Error::Throttled { seconds: 5 })));
        let mut moved = load(&path);
        moved.until = Some(0);
        store(&path, &moved);
        assert!(matches!(check(&path), Err(Error::Throttled { seconds }) if seconds <= 5), "the monotonic deadline still holds");
        succeed(&path);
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
