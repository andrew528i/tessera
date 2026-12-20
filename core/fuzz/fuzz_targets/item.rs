#![no_main]

use std::sync::OnceLock;

use libfuzzer_sys::fuzz_target;
use tessera_core::{Id, Item, Keys};

fn keys() -> &'static Keys {
    static KEYS: OnceLock<Keys> = OnceLock::new();
    KEYS.get_or_init(|| {
        let mut secret = b"TS2".to_vec();
        secret.extend_from_slice(&1u32.to_be_bytes());
        secret.extend_from_slice(&1u32.to_be_bytes());
        secret.extend_from_slice(&1u32.to_be_bytes());
        secret.extend_from_slice(&[0x42; 32]);
        Keys::from_secret(&secret).unwrap()
    })
}

fuzz_target!(|data: &[u8]| {
    if data.is_empty() {
        return;
    }
    if data[0] == 0 {
        let Ok(item) = serde_json::from_slice::<Item>(&data[1..]) else {
            return;
        };
        let plain = serde_json::to_vec(&item).unwrap();
        let again: Item = serde_json::from_slice(&plain).expect("a parsed item serializes and parses back");
        assert_eq!(again, item);
        if tessera_core::format::check_item(&item).is_ok() {
            let blob = keys().seal_item(&item).expect("an item within the limits seals");
            if item.format != tessera_core::format::CURRENT && fuzz_support::known("F-04") {
                return;
            }
            let opened = keys().open_item(item.id, 1, &blob).expect("a sealed item opens with its own key");
            assert_eq!(opened, item);
        }
        return;
    }
    if data.len() < 20 {
        return;
    }
    let id = Id::from_slice(&data[..16]).unwrap();
    let epoch = u32::from_be_bytes(data[16..20].try_into().unwrap());
    let blob = &data[20..];
    if let Ok(item) = keys().open_item(id, epoch, blob)
        && tessera_core::format::check_item(&item).is_ok()
    {
        let sealed = keys().seal_item(&item).expect("an opened item seals again");
        let opened = keys().open_item(item.id, keys().epoch(), &sealed).expect("a resealed item opens");
        assert_eq!(opened, item);
    }
    let _ = keys().open_attachment(id, epoch, blob);
    let _ = keys().open_generated(id, epoch, blob);
});
