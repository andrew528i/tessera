#![no_main]

use libfuzzer_sys::fuzz_target;
use tessera_icons::{manifest_icons_from, parse};

fn safe_address(address: &str) -> bool {
    address.starts_with("https://")
        && address.len() <= 2048
        && !address.chars().any(|character| character.is_control() || character.is_whitespace())
}

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let parsed = parse(text, "https://example.com/dir/page");
    if let Some(declared) = parsed {
        assert!(declared.icons.len() <= 32, "too many icon candidates");
        assert!(declared.pictures.len() <= 32, "too many picture candidates");
        assert!(declared.icons.iter().all(|candidate| safe_address(&candidate.address)));
        assert!(declared.pictures.iter().all(|candidate| safe_address(&candidate.address)));
        assert!(declared.icons.iter().all(|candidate| candidate.sizes.is_none_or(|sizes| sizes <= u32::from(u16::MAX) * 4)));
        if let Some(manifest) = &declared.manifest {
            assert_eq!(manifest.scheme(), "https");
        }
    }
    let manifest = manifest_icons_from(text, "https://example.com/manifest.json");
    assert!(manifest.len() <= 32);
    assert!(manifest.iter().all(|candidate| safe_address(&candidate.address)));
});
