use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use aws_lc_rs::constant_time::verify_slices_are_equal;
use aws_lc_rs::digest::{SHA256, digest};
use aws_lc_rs::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};
use tessera_api::{ApiError, BrowserPendingView, BrowserView, ErrorCode};
use tessera_core::clock::now_millis;

const FILE: &str = "browsers.json";
const PENDING_LIFETIME: Duration = Duration::from_secs(5 * 60);
const MAX_PENDING: usize = 4;
const MAX_NAME: usize = 64;
const TOKEN_LENGTHS: std::ops::RangeInclusive<usize> = 32..=128;

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Paired {
    id: String,
    name: String,
    digest: String,
    added: u64,
}

struct Pending {
    code: String,
    name: String,
    digest: String,
    asked: Instant,
}

pub struct Browsers {
    path: PathBuf,
    paired: Mutex<Vec<Paired>>,
    pending: Mutex<Vec<Pending>>,
}

#[derive(Debug)]
pub enum Asked {
    Paired,
    Waiting(String),
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn fingerprint(token: &str) -> String {
    hex(digest(&SHA256, token.as_bytes()).as_ref())
}

fn random(length: usize) -> Result<Vec<u8>, ApiError> {
    let mut bytes = vec![0u8; length];
    SystemRandom::new().fill(&mut bytes).map_err(|_| ApiError::new(ErrorCode::Internal, "no randomness for the pairing code"))?;
    Ok(bytes)
}

fn invalid(message: &str) -> ApiError {
    ApiError::new(ErrorCode::Invalid, message)
}

impl Browsers {
    pub fn load(state: &Path) -> Self {
        let path = state.join(FILE);
        let paired = std::fs::read(&path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
        Self { path, paired: Mutex::new(paired), pending: Mutex::new(Vec::new()) }
    }

    fn store(&self, paired: &[Paired]) -> Result<(), ApiError> {
        let bytes = serde_json::to_vec_pretty(paired).map_err(|error| ApiError::new(ErrorCode::Internal, error.to_string()))?;
        let temporary = self.path.with_extension("json.new");
        std::fs::write(&temporary, bytes)
            .and_then(|()| std::fs::rename(&temporary, &self.path))
            .map_err(|error| ApiError::new(ErrorCode::Internal, format!("cannot store the paired browsers: {error}")))
    }

    pub fn allowed(&self, token: &str) -> bool {
        if !TOKEN_LENGTHS.contains(&token.len()) {
            return false;
        }
        let wanted = fingerprint(token);
        lock(&self.paired).iter().filter(|paired| verify_slices_are_equal(paired.digest.as_bytes(), wanted.as_bytes()).is_ok()).count() > 0
    }

    pub fn ask(&self, name: &str, token: &str) -> Result<Asked, ApiError> {
        if !TOKEN_LENGTHS.contains(&token.len()) || !token.chars().all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_')) {
            return Err(invalid("the browser key is not valid"));
        }
        let name = name.trim();
        if name.is_empty() || name.chars().count() > MAX_NAME || name.chars().any(char::is_control) {
            return Err(invalid("the browser name is not valid"));
        }
        if self.allowed(token) {
            return Ok(Asked::Paired);
        }
        let digest = fingerprint(token);
        let mut pending = lock(&self.pending);
        pending.retain(|waiting| waiting.asked.elapsed() < PENDING_LIFETIME);
        if let Some(waiting) = pending.iter().find(|waiting| waiting.digest == digest) {
            return Ok(Asked::Waiting(waiting.code.clone()));
        }
        if pending.len() >= MAX_PENDING {
            return Err(ApiError::new(ErrorCode::Throttled { seconds: PENDING_LIFETIME.as_secs() as u32 }, "too many browsers are waiting for approval"));
        }
        let code = loop {
            let bytes = random(4)?;
            let number = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) % 1_000_000;
            let code = format!("{number:06}");
            if !pending.iter().any(|waiting| waiting.code == code) {
                break code;
            }
        };
        pending.push(Pending { code: code.clone(), name: name.to_owned(), digest, asked: Instant::now() });
        eprintln!("tesserad: a browser asks to be paired");
        Ok(Asked::Waiting(code))
    }

    pub fn pending(&self) -> Vec<BrowserPendingView> {
        let mut pending = lock(&self.pending);
        pending.retain(|waiting| waiting.asked.elapsed() < PENDING_LIFETIME);
        pending.iter().map(|waiting| BrowserPendingView { code: waiting.code.clone(), name: waiting.name.clone() }).collect()
    }

    pub fn answer(&self, code: &str, allow: bool) -> Result<(), ApiError> {
        let mut pending = lock(&self.pending);
        pending.retain(|waiting| waiting.asked.elapsed() < PENDING_LIFETIME);
        let index = pending.iter().position(|waiting| waiting.code == code).ok_or_else(|| ApiError::new(ErrorCode::NotFound, "this pairing request has expired"))?;
        let waiting = pending.remove(index);
        if !allow {
            eprintln!("tesserad: a browser was refused");
            return Ok(());
        }
        let mut paired = lock(&self.paired);
        let mut updated = paired.clone();
        updated.push(Paired { id: hex(&random(8)?), name: waiting.name, digest: waiting.digest, added: now_millis() });
        self.store(&updated)?;
        *paired = updated;
        eprintln!("tesserad: a browser was paired");
        Ok(())
    }

    pub fn list(&self) -> Vec<BrowserView> {
        lock(&self.paired).iter().map(|paired| BrowserView { id: paired.id.clone(), name: paired.name.clone(), added: paired.added }).collect()
    }

    pub fn remove(&self, id: &str) -> Result<(), ApiError> {
        let mut paired = lock(&self.paired);
        let updated: Vec<Paired> = paired.iter().filter(|candidate| candidate.id != id).cloned().collect();
        if updated.len() == paired.len() {
            return Err(ApiError::new(ErrorCode::NotFound, "this browser is not paired"));
        }
        self.store(&updated)?;
        *paired = updated;
        eprintln!("tesserad: a paired browser was removed");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOKEN: &str = "abcdefghijklmnopqrstuvwxyz0123456789ABCDEFG";

    fn code(asked: Asked) -> String {
        match asked {
            Asked::Waiting(code) => code,
            Asked::Paired => panic!("already paired"),
        }
    }

    #[test]
    fn a_browser_is_allowed_only_after_the_user_approves_its_code() {
        let directory = tempfile::TempDir::new().unwrap();
        let browsers = Browsers::load(directory.path());
        assert!(!browsers.allowed(TOKEN));
        let first = code(browsers.ask("Firefox", TOKEN).unwrap());
        assert_eq!(first.len(), 6);
        assert_eq!(code(browsers.ask("Firefox", TOKEN).unwrap()), first, "asking again shows the same code");
        assert_eq!(browsers.pending().len(), 1);
        assert!(!browsers.allowed(TOKEN), "waiting is not allowed");
        assert_eq!(browsers.answer("000000", true).unwrap_err().code, ErrorCode::NotFound);
        browsers.answer(&first, true).unwrap();
        assert!(browsers.allowed(TOKEN));
        assert!(matches!(browsers.ask("Firefox", TOKEN).unwrap(), Asked::Paired));
        assert!(!browsers.allowed(&TOKEN.replace('a', "b")));
        let reloaded = Browsers::load(directory.path());
        assert!(reloaded.allowed(TOKEN), "pairing survives a restart");
        let stored = std::fs::read_to_string(directory.path().join(FILE)).unwrap();
        assert!(!stored.contains(TOKEN), "only a digest of the key is stored");
        let id = reloaded.list()[0].id.clone();
        reloaded.remove(&id).unwrap();
        assert!(!reloaded.allowed(TOKEN));
        assert!(!Browsers::load(directory.path()).allowed(TOKEN));
    }

    #[test]
    fn refused_and_malformed_requests_pair_nothing() {
        let directory = tempfile::TempDir::new().unwrap();
        let browsers = Browsers::load(directory.path());
        let asked = code(browsers.ask("Brave", TOKEN).unwrap());
        browsers.answer(&asked, false).unwrap();
        assert!(!browsers.allowed(TOKEN));
        assert!(browsers.pending().is_empty());
        assert_eq!(browsers.ask("Brave", "short").unwrap_err().code, ErrorCode::Invalid);
        assert_eq!(browsers.ask("Brave", &format!("{TOKEN}!")).unwrap_err().code, ErrorCode::Invalid);
        assert_eq!(browsers.ask(" ", TOKEN).unwrap_err().code, ErrorCode::Invalid);
        assert_eq!(browsers.ask(&"x".repeat(65), TOKEN).unwrap_err().code, ErrorCode::Invalid);
        for index in 0..MAX_PENDING {
            browsers.ask("Brave", &format!("{TOKEN}{index}")).unwrap();
        }
        assert!(matches!(browsers.ask("Brave", &format!("{TOKEN}x")).unwrap_err().code, ErrorCode::Throttled { .. }));
    }
}
