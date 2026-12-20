#![no_main]

use libfuzzer_sys::fuzz_target;
use tessera_core::Header;

fuzz_target!(|data: &[u8]| {
    let Ok(header) = Header::from_bytes(data) else {
        return;
    };
    let bytes = header.to_bytes();
    let again = Header::from_bytes(&bytes).expect("a parsed header serializes and parses back");
    assert_eq!(again, header);
    assert_eq!(again.to_bytes(), bytes, "the header encoding is canonical");
    let _ = header.supersedes(&again);
    let _ = header.follows(&again);
    let _ = header.descends_from(&again);
    let _ = header.is_legacy();
    let _ = header.digest();
});
