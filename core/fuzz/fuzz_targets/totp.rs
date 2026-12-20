#![no_main]

use libfuzzer_sys::fuzz_target;
use tessera_core::totp::{self, Totp};

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    if let Ok(parsed) = Totp::parse(text) {
        let uri = parsed.uri();
        let again = match Totp::parse(&uri) {
            Ok(again) => again,
            Err(error) => {
                if fuzz_support::known("F-11") {
                    return;
                }
                panic!("a rendered TOTP link parses again: {error:?}");
            }
        };
        if !(fuzz_support::known("F-05") || fuzz_support::known("F-06")) {
            assert_eq!(again, parsed);
        }
        let code = again.code(1_700_000_000);
        assert_eq!(code.len(), parsed.digits as usize);
        assert!(again.remaining(1_700_000_000) <= parsed.period);
        let normalized = totp::normalize(text).expect("a parsed TOTP normalizes");
        if !(fuzz_support::known("F-05") || fuzz_support::known("F-06")) {
            assert_eq!(Totp::parse(&normalized).unwrap(), parsed);
        }
    }
    let _ = totp::replacement(text, text, "Site");
});
