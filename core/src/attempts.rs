use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::error::{Error, Result};

const FREE: u32 = 2;
const FIRST_SECONDS: u64 = 5;
const MAX_SECONDS: u64 = 300;

struct State {
    failures: u32,
    until: Option<Instant>,
}

static STATES: Mutex<Option<HashMap<PathBuf, State>>> = Mutex::new(None);

pub fn check(path: &Path) -> Result<()> {
    let now = Instant::now();
    let states = STATES.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(state) = states.as_ref().and_then(|states| states.get(path)) else {
        return Ok(());
    };
    let Some(until) = state.until else {
        return Ok(());
    };
    if until <= now {
        return Ok(());
    }
    let millis = until.duration_since(now).as_millis();
    let seconds = u32::try_from(millis.div_ceil(1000)).unwrap_or(1).max(1);
    Err(Error::Throttled { seconds })
}

pub fn failed(path: &Path) -> Result<()> {
    let now = Instant::now();
    let mut states = STATES.lock().unwrap_or_else(PoisonError::into_inner);
    let state = states.get_or_insert_with(HashMap::new).entry(path.to_path_buf()).or_insert(State { failures: 0, until: None });
    state.failures = state.failures.saturating_add(1);
    if state.failures <= FREE {
        state.until = None;
        return Ok(());
    }
    let step = state.failures - FREE - 1;
    let seconds = FIRST_SECONDS.saturating_mul(1u64 << step.min(6)).min(MAX_SECONDS);
    state.until = Some(now + Duration::from_secs(seconds));
    Err(Error::Throttled { seconds: u32::try_from(seconds).unwrap_or(u32::MAX) })
}

pub fn succeed(path: &Path) {
    let mut states = STATES.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(states) = states.as_mut() {
        states.remove(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrong_attempts_grow_the_wait_until_a_good_password_clears_it() {
        let path = Path::new("/tmp/tessera-attempts-test");
        succeed(path);
        assert!(failed(path).is_ok());
        assert!(failed(path).is_ok());
        assert!(matches!(failed(path), Err(Error::Throttled { seconds: 5 })));
        assert!(matches!(check(path), Err(Error::Throttled { .. })));
        assert!(matches!(failed(path), Err(Error::Throttled { seconds: 10 })));
        succeed(path);
        assert!(check(path).is_ok());
    }
}
