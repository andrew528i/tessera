#![no_main]

use arbitrary::Unstructured;
use fuzz_support::{check_import, csv_line, stored_zip, text};
use libfuzzer_sys::fuzz_target;
use tessera_core::import::{self, Format};

const FORMATS: [Format; 3] = [Format::OnePassword1pux, Format::OnePassword1pif, Format::OnePasswordCsv];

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
                let Ok(title) = text(&mut u) else {
                    return;
                };
                let Ok(username) = text(&mut u) else {
                    return;
                };
                let Ok(password) = text(&mut u) else {
                    return;
                };
                let Ok(url) = text(&mut u) else {
                    return;
                };
                let categories = ["001", "002", "003", "114", "110", "999"];
                let category = categories[u.int_in_range(0..=categories.len() - 1).unwrap_or(0)];
                items.push(serde_json::json!({
                    "uuid": format!("item-{index}"),
                    "categoryUuid": category,
                    "overview": {"title": title, "url": url, "urls": [{"url": url}]},
                    "details": {
                        "loginFields": [
                            {"designation": "username", "value": username},
                            {"designation": "password", "value": password}
                        ],
                        "password": password
                    }
                }));
            }
            let document = serde_json::json!({
                "accounts": [{
                    "attrs": {"uuid": "a1", "accountName": "Account"},
                    "vaults": [{"attrs": {"uuid": "v1", "name": "Vault"}, "items": items}]
                }]
            });
            let zip = stored_zip("export.data", &serde_json::to_vec(&document).unwrap());
            if let Ok(parsed) = import::read(Format::OnePassword1pux, &zip, None) {
                check_import(Format::OnePassword1pux, &parsed, Some(count));
            }
        }
        1 => {
            let mut records = Vec::new();
            let mut expected = 0;
            let folders = u.int_in_range(0..=2).unwrap_or(0);
            for _ in 0..folders {
                let Ok(title) = text(&mut u) else {
                    return;
                };
                records.push(serde_json::json!({
                    "typeName": "system.folder.Regular",
                    "uuid": format!("folder-{}", records.len()),
                    "title": title
                }));
            }
            for index in 0..count {
                let Ok(title) = text(&mut u) else {
                    return;
                };
                let Ok(username) = text(&mut u) else {
                    return;
                };
                let Ok(password) = text(&mut u) else {
                    return;
                };
                let Ok(notes) = text(&mut u) else {
                    return;
                };
                let kinds = ["webforms.WebForm", "securenotes.SecureNote", "wallet.financial.CreditCard", "ssh.SshKey"];
                let kind = kinds[u.int_in_range(0..=kinds.len() - 1).unwrap_or(0)];
                records.push(serde_json::json!({
                    "typeName": kind,
                    "uuid": format!("item-{index}"),
                    "title": title,
                    "location": "https://example.com/login",
                    "secureContents": {
                        "notesPlain": notes,
                        "fields": [
                            {"designation": "username", "value": username, "name": "username"},
                            {"designation": "password", "value": password, "name": "password"}
                        ],
                        "URLs": [{"url": "https://example.com"}]
                    },
                    "openContents": {"tags": []}
                }));
                expected += 1;
            }
            let mut text = String::from("***761***\n");
            for record in &records {
                text.push_str(&serde_json::to_string(record).unwrap());
                text.push('\n');
            }
            let zip = stored_zip("export.1pif", text.as_bytes());
            if let Ok(parsed) = import::read(Format::OnePassword1pif, &zip, None) {
                check_import(Format::OnePassword1pif, &parsed, Some(expected));
            }
        }
        _ => {
            let mut document = String::from("Title,Website,Username,Password,Notes,OTPAuth,Archived,Tags\n");
            for index in 0..count {
                let Ok(title) = text(&mut u) else {
                    return;
                };
                let Ok(username) = text(&mut u) else {
                    return;
                };
                let Ok(password) = text(&mut u) else {
                    return;
                };
                let Ok(notes) = text(&mut u) else {
                    return;
                };
                let cells = [
                    format!("Title {index}{title}"),
                    "https://example.com".to_owned(),
                    username,
                    password,
                    notes,
                    String::new(),
                    if u.arbitrary::<bool>().unwrap_or(false) { "true".to_owned() } else { String::new() },
                    String::new(),
                ];
                let refs: Vec<&str> = cells.iter().map(String::as_str).collect();
                document.push_str(&csv_line(&refs));
                document.push('\n');
            }
            if let Ok(parsed) = import::read(Format::OnePasswordCsv, document.as_bytes(), None) {
                check_import(Format::OnePasswordCsv, &parsed, Some(count));
            }
        }
    }
}

fuzz_target!(|data: &[u8]| {
    if data.first() == Some(&0) {
        structured(&data[1..]);
        return;
    }
    let _ = import::detect("file.bin", data);
    for format in FORMATS {
        if let Ok(parsed) = import::read(format, data, None) {
            check_import(format, &parsed, None);
        }
    }
});
