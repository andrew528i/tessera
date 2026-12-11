#![no_main]

use libfuzzer_sys::fuzz_target;
use tessera_core::totp::Totp;

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    if let Ok(totp) = Totp::parse(text) {
        let again = Totp::parse(&totp.uri()).unwrap();
        assert_eq!(again, totp);
        assert_eq!(again.code(1_700_000_000).len(), totp.digits as usize);
    }
});
