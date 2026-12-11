use std::sync::{Mutex, MutexGuard, PoisonError};

use tessera_core::{Error, Result};
use zeroize::Zeroizing;

pub const LIFETIME_MILLIS: u64 = 5 * 60 * 1000;
pub const SAME_MILLIS: u64 = 2 * 60 * 1000;
pub const MAX_SENDER: usize = 64;
const KEEP: usize = 10;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RelayedCode {
    pub code: Zeroizing<String>,
    pub sender: String,
    pub received: u64,
    pub device: String,
}

#[derive(Default)]
pub struct Codes {
    list: Mutex<Vec<RelayedCode>>,
}

impl Codes {
    pub fn add(&self, code: &str, sender: &str, device: &str, now: u64) -> Result<bool> {
        let code = code.trim();
        if !(4..=10).contains(&code.len()) || !code.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(Error::Invalid("codes have 4 to 10 digits".into()));
        }
        let sender = sender.trim();
        let sender = if sender.is_empty() { "SMS" } else { sender };
        if sender.chars().count() > MAX_SENDER || sender.chars().any(char::is_control) {
            return Err(Error::Invalid(format!("senders have up to {MAX_SENDER} printable characters")));
        }
        let mut list = self.lock();
        list.retain(|known| now.saturating_sub(known.received) < LIFETIME_MILLIS);
        let repeated = list.iter().any(|known| {
            known.code.as_str() == code && known.sender.eq_ignore_ascii_case(sender) && now.saturating_sub(known.received) < SAME_MILLIS
        });
        if repeated {
            return Ok(false);
        }
        list.insert(0, RelayedCode { code: Zeroizing::new(code.to_owned()), sender: sender.to_owned(), received: now, device: device.to_owned() });
        list.truncate(KEEP);
        Ok(true)
    }

    pub fn recent(&self, now: u64) -> Vec<RelayedCode> {
        let mut list = self.lock();
        list.retain(|known| now.saturating_sub(known.received) < LIFETIME_MILLIS);
        list.clone()
    }

    fn lock(&self) -> MutexGuard<'_, Vec<RelayedCode>> {
        self.list.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn codes(store: &Codes, now: u64) -> Vec<(String, String, String)> {
        store.recent(now).into_iter().map(|code| (code.code.to_string(), code.sender, code.device)).collect()
    }

    #[test]
    fn the_same_sms_from_two_profiles_counts_once_and_codes_expire() {
        let store = Codes::default();
        assert!(store.add("482913", "Bank", "Pixel, owner", 1_000).unwrap());
        assert!(!store.add(" 482913 ", "bank", "Pixel, work", 31_000).unwrap());
        assert!(store.add("482913", "Shop", "Pixel, work", 32_000).unwrap());
        assert!(store.add("111222", "Bank", "Pixel, owner", 33_000).unwrap());
        assert_eq!(codes(&store, 40_000), [
            ("111222".into(), "Bank".into(), "Pixel, owner".into()),
            ("482913".into(), "Shop".into(), "Pixel, work".into()),
            ("482913".into(), "Bank".into(), "Pixel, owner".into()),
        ]);
        assert!(store.add("482913", "Bank", "Pixel, owner", 1_000 + SAME_MILLIS).unwrap());
        assert_eq!(store.recent(1_000 + LIFETIME_MILLIS).len(), 3);
        assert!(store.recent(33_000 + LIFETIME_MILLIS).len() == 1);
        assert!(store.recent(10_000_000).is_empty());
    }

    #[test]
    fn only_digit_codes_and_short_printable_senders_are_kept() {
        let store = Codes::default();
        for code in ["123", "12345678901", "12a456", ""] {
            assert!(store.add(code, "Bank", "Pixel", 0).is_err(), "{code}");
        }
        assert!(store.add("123456", &"x".repeat(MAX_SENDER + 1), "Pixel", 0).is_err());
        assert!(store.add("123456", "Bank\n", "Pixel", 0).is_ok());
        assert!(store.add("654321", "Ba\u{7}nk", "Pixel", 0).is_err());
        assert!(store.add("777777", "  ", "Pixel", 0).unwrap());
        assert_eq!(store.recent(0)[0].sender, "SMS");
        for index in 0..20 {
            store.add(&format!("{:06}", 100_000 + index), "Bank", "Pixel", 1).unwrap();
        }
        assert_eq!(store.recent(1).len(), KEEP);
        assert_eq!(store.recent(1)[0].code.as_str(), "100019");
    }
}
