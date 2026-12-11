#![no_main]

use libfuzzer_sys::fuzz_target;
use tessera_core::Item;

fuzz_target!(|data: &[u8]| {
    let Some(split) = data.iter().position(|byte| *byte == 0) else {
        return;
    };
    let (Ok(first), Ok(second)) = (
        serde_json::from_slice::<Item>(&data[..split]),
        serde_json::from_slice::<Item>(&data[split + 1..]),
    ) else {
        return;
    };
    let mut left = first.clone();
    let mut right = second.clone();
    let merged_left = left.merge(&second);
    let merged_right = right.merge(&first);
    assert_eq!(merged_left.is_ok(), merged_right.is_ok());
    if merged_left.is_ok() {
        assert_eq!(left, right);
        let mut again = left.clone();
        again.merge(&second).unwrap();
        assert_eq!(again, left);
    }
});
