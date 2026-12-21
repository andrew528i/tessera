use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::clock::now_millis;
use crate::error::{Error, Result};

const FREE: u32 = 2;
const FIRST_SECONDS: u64 = 5;
const MAX_SECONDS: u64 = 300;

#[derive(Default, Serialize, Deserialize)]
struct State {
    #[serde(default)]
    failures: u32,
    #[serde(default)]
    until: Option<u64>,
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
    use std::os::unix::fs::OpenOptionsExt;
    let Ok(bytes) = serde_json::to_vec(state) else {
        return;
    };
    if let Ok(mut file) = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(state_file(path)) {
        let _ = file.write_all(&bytes);
        let _ = file.sync_all();
    }
}

pub fn check(path: &Path) -> Result<()> {
    let state = load(path);
    let Some(until) = state.until else {
        return Ok(());
    };
    let now = now_millis();
    if until <= now {
        return Ok(());
    }
    let seconds = u32::try_from((until - now).div_ceil(1000)).unwrap_or(1).max(1);
    Err(Error::Throttled { seconds })
}

pub fn failed(path: &Path) -> Result<()> {
    let mut state = load(path);
    state.failures = state.failures.saturating_add(1);
    if state.failures <= FREE {
        state.until = None;
        store(path, &state);
        return Ok(());
    }
    let step = state.failures - FREE - 1;
    let seconds = FIRST_SECONDS.saturating_mul(1u64 << step.min(6)).min(MAX_SECONDS);
    state.until = Some(now_millis() + seconds * 1000);
    store(path, &state);
    Err(Error::Throttled { seconds: u32::try_from(seconds).unwrap_or(u32::MAX) })
}

pub fn succeed(path: &Path) {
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
}
