#![no_main]

use libfuzzer_sys::fuzz_target;
use tessera_core::Item;
use tessera_core::item::MAX_HISTORY;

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
    if merged_left.is_err() {
        assert_eq!(left, first);
        assert_eq!(right, second);
        return;
    }
    let mut right_formatted = right.clone();
    if fuzz_support::known("F-07") {
        left.format = 0;
        right_formatted.format = 0;
    }
    assert_eq!(left, right_formatted, "merge order changes the result");
    assert_eq!(left.id, first.id);
    assert_eq!(left.kind, first.kind);
    assert_eq!(left.created, first.created.min(second.created));
    let mut again = left.clone();
    again.merge(&second).unwrap();
    assert_eq!(again, left, "merge is not idempotent");
    let mut self_merge = left.clone();
    self_merge.merge(&left).unwrap();
    assert_eq!(self_merge, left, "merging a value with itself changes it");
    assert!(left.history.len() <= MAX_HISTORY);
    if first.purged.is_some() || second.purged.is_some() {
        assert!(left.is_purged());
        assert!(left.fields.is_empty() && left.attachments.is_empty() && left.history.is_empty());
    } else {
        for name in first.fields.keys().chain(second.fields.keys()) {
            assert!(left.fields.contains_key(name), "merge lost field {name}");
        }
        for id in first.attachments.keys().chain(second.attachments.keys()) {
            assert!(left.attachments.contains_key(id), "merge lost attachment {id}");
        }
    }
});
