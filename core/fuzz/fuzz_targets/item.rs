#![no_main]

use std::sync::OnceLock;

use libfuzzer_sys::fuzz_target;
use tessera_core::crypto::KdfParams;
use tessera_core::{Header, Id, Keys};

fn keys() -> &'static Keys {
    static KEYS: OnceLock<Keys> = OnceLock::new();
    KEYS.get_or_init(|| {
        let kdf = KdfParams::with_cost(KdfParams::MIN_MEMORY_KIB, KdfParams::MIN_ITERATIONS, 1).unwrap();
        Header::create(b"fuzz", kdf).unwrap().1
    })
}

fuzz_target!(|data: &[u8]| {
    if data.len() < 20 {
        return;
    }
    let id = Id::from_slice(&data[..16]).unwrap();
    let epoch = u32::from_be_bytes(data[16..20].try_into().unwrap());
    let blob = &data[20..];
    let _ = keys().open_item(id, epoch, blob);
    let _ = keys().open_attachment(id, epoch, blob);
});
