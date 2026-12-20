#![no_main]

use arbitrary::Unstructured;
use fuzz_support::{check_import, csv_line, text};
use libfuzzer_sys::fuzz_target;
use tessera_core::import::{self, Format, Unlock};

const FORMATS: [Format; 4] = [
    Format::BitwardenJson,
    Format::BitwardenCsv,
    Format::BitwardenEncryptedJson,
    Format::BitwardenRestrictedJson,
];

fn structured(data: &[u8]) {
    let mut u = Unstructured::new(data);
    let Ok(choice) = u.int_in_range(0..=2) else {
        return;
    };
    let count = u.int_in_range(0..=4).unwrap_or(0);
    match choice {
        0 => {
            let mut items = Vec::with_capacity(count);
            for index in 0..count {
                let Ok(name) = text(&mut u) else {
                    return;
                };
                let Ok(notes) = text(&mut u) else {
                    return;
                };
                let Ok(username) = text(&mut u) else {
                    return;
                };
                let Ok(password) = text(&mut u) else {
                    return;
                };
                let Ok(uri) = text(&mut u) else {
                    return;
                };
                let kind = u.int_in_range(0..=6u64).unwrap_or(1);
                let item_type = u.int_in_range(0..=5u64).unwrap_or(1);
                let mut item = serde_json::json!({
                    "id": format!("item-{index}"),
                    "type": item_type,
                    "name": name,
                    "notes": notes,
                    "favorite": u.arbitrary::<bool>().unwrap_or(false),
                    "login": {
                        "username": username,
                        "password": password,
                        "totp": "",
                        "uris": [{"uri": uri}]
                    },
                    "secureNote": {"type": kind}
                });
                if u.arbitrary::<bool>().unwrap_or(false) {
                    item["fields"] = serde_json::json!([{"name": "Custom", "value": name, "type": 1}]);
                }
                items.push(item);
            }
            let document = serde_json::json!({
                "encrypted": false,
                "folders": [{"id": "f1", "name": "Folder"}],
                "collections": [{"id": "c1", "name": "Collection"}],
                "items": items
            });
            let bytes = serde_json::to_vec(&document).unwrap();
            if let Ok(parsed) = import::read(Format::BitwardenJson, &bytes, None) {
                check_import(Format::BitwardenJson, &parsed, Some(count));
            }
        }
        1 => {
            let mut document = String::from("folder,favorite,type,name,notes,fields,reprompt,login_uri,login_username,login_password,login_totp\n");
            for index in 0..count {
                let Ok(name) = text(&mut u) else {
                    return;
                };
                let Ok(notes) = text(&mut u) else {
                    return;
                };
                let Ok(username) = text(&mut u) else {
                    return;
                };
                let Ok(password) = text(&mut u) else {
                    return;
                };
                let Ok(uri) = text(&mut u) else {
                    return;
                };
                let kind = if u.arbitrary::<bool>().unwrap_or(false) { "note" } else { "login" };
                let cells = [format!("Folder{index}"), "0".to_owned(), kind.to_owned(), name, notes, String::new(), "0".to_owned(), uri, username, password, String::new()];
                let refs: Vec<&str> = cells.iter().map(String::as_str).collect();
                document.push_str(&csv_line(&refs));
                document.push('\n');
            }
            if let Ok(parsed) = import::read(Format::BitwardenCsv, document.as_bytes(), None) {
                check_import(Format::BitwardenCsv, &parsed, Some(count));
            }
        }
        _ => {
            let Ok(salt) = text(&mut u) else {
                return;
            };
            let Ok(data) = text(&mut u) else {
                return;
            };
            let kdf_type = u.int_in_range(0..=2u64).unwrap_or(0);
            let iterations = u.arbitrary::<u32>().unwrap_or(0);
            let memory = u.arbitrary::<u32>().unwrap_or(0);
            let parallelism = u.arbitrary::<u32>().unwrap_or(0);
            let document = serde_json::json!({
                "encrypted": true,
                "passwordProtected": true,
                "kdfType": kdf_type,
                "kdfIterations": iterations,
                "kdfMemory": memory,
                "kdfParallelism": parallelism,
                "salt": salt,
                "data": format!("2.AAAAAAAAAAAAAAAAAAAAAA==|{data}|AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA="),
                "encKeyValidation_DO_NOT_EDIT": "2.AAAAAAAAAAAAAAAAAAAAAA==|AAAA|AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA="
            });
            let bytes = serde_json::to_vec(&document).unwrap();
            let secret = Unlock { password: Some(b"export-secret"), key_file: None };
            if let Ok(parsed) = import::read(Format::BitwardenEncryptedJson, &bytes, Some(&secret)) {
                check_import(Format::BitwardenEncryptedJson, &parsed, None);
            }
        }
    }
}

fuzz_target!(|data: &[u8]| {
    if data.first() == Some(&0) {
        structured(&data[1..]);
        return;
    }
    let secret = Unlock { password: Some(b"export-secret"), key_file: None };
    let _ = import::detect("file.bin", data);
    for format in FORMATS {
        if let Ok(parsed) = import::read(format, data, Some(&secret)) {
            check_import(format, &parsed, None);
        }
    }
});
