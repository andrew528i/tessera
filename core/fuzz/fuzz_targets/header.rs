#![no_main]

use libfuzzer_sys::fuzz_target;
use tessera_core::Header;

fuzz_target!(|data: &[u8]| {
    if let Ok(header) = Header::from_bytes(data) {
        assert_eq!(Header::from_bytes(&header.to_bytes()).unwrap(), header);
    }
});
