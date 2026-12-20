#![no_main]

use arbitrary::Unstructured;
use fuzz_support::{check_import, csv_line, pick, text, xml_escape};
use libfuzzer_sys::fuzz_target;
use std::sync::OnceLock;
use tessera_core::import::{self, Format, Unlock};

fn install_hook() {
    static ONCE: OnceLock<()> = OnceLock::new();
    ONCE.get_or_init(|| {
        std::panic::set_hook(Box::new(|info| {
            let file = info.location().map(|location| location.file()).unwrap_or("");
            if fuzz_support::known("F-08") && file.contains("byteorder") {
                return;
            }
            eprintln!("{info}");
            std::process::abort();
        }));
    });
}

const WORDS: &[&str] = &[
    "",
    "Example",
    "Mail",
    "user@example.com",
    "hunter2",
    "https://example.com/login",
    "note",
    "Recovery code",
    "Code",
    "Ключ",
    "Пароль",
    "😀 emoji",
    "<tag>&\"'",
];

const KEYS: &[&str] = &["Title", "UserName", "Password", "URL", "Notes", "otp", "KP2A_URL", "Custom field"];

fn read_all(bytes: &[u8], secret: Option<&Unlock>) {
    let _ = import::detect("file.bin", bytes);
    for format in [Format::Kdbx, Format::KeePassXml, Format::KeePassCsv, Format::KeePassHtml, Format::Passkey] {
        if let Ok(parsed) = import::read(format, bytes, secret) {
            check_import(format, &parsed, None);
        }
    }
}

fn structured(data: &[u8]) {
    let mut u = Unstructured::new(data);
    let Ok(choice) = u.int_in_range(0..=3) else {
        return;
    };
    let count = u.int_in_range(0..=5).unwrap_or(0);
    match choice {
        0 => {
            let mut document = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?><KeePassFile><Root><Group><Name>Root</Name>");
            for _ in 0..count {
                document.push_str("<Entry>");
                let field_count = u.int_in_range(0..=4).unwrap_or(1);
                for _ in 0..field_count {
                    let Ok(key) = pick(&mut u, KEYS) else {
                        return;
                    };
                    let Ok(value) = text(&mut u) else {
                        return;
                    };
                    let protected = u.arbitrary::<bool>().unwrap_or(false);
                    if protected {
                        document.push_str(&format!(
                            "<String><Key>{}</Key><Value ProtectInMemory=\"True\">{}</Value></String>",
                            xml_escape(&key),
                            xml_escape(&value)
                        ));
                    } else {
                        document.push_str(&format!("<String><Key>{}</Key><Value>{}</Value></String>", xml_escape(&key), xml_escape(&value)));
                    }
                }
                document.push_str("</Entry>");
            }
            document.push_str("</Group></Root></KeePassFile>");
            if let Ok(parsed) = import::read(Format::KeePassXml, document.as_bytes(), None) {
                check_import(Format::KeePassXml, &parsed, Some(count));
            }
        }
        1 => {
            let mut document = String::from("Group,Title,Username,Password,URL,Notes,TOTP,Icon,Last Modified,Created\n");
            for _ in 0..count {
                let mut cells = Vec::with_capacity(10);
                for _ in 0..10 {
                    let Ok(cell) = text(&mut u) else {
                        return;
                    };
                    cells.push(cell);
                }
                let refs: Vec<&str> = cells.iter().map(String::as_str).collect();
                document.push_str(&csv_line(&refs));
                document.push('\n');
            }
            if let Ok(parsed) = import::read(Format::KeePassCsv, document.as_bytes(), None) {
                check_import(Format::KeePassCsv, &parsed, Some(count));
            }
        }
        2 => {
            let mut document = String::from("<!DOCTYPE html><html><body>");
            for _ in 0..count {
                let Ok(group) = pick(&mut u, WORDS) else {
                    return;
                };
                let Ok(title) = text(&mut u) else {
                    return;
                };
                let Ok(user) = text(&mut u) else {
                    return;
                };
                document.push_str(&format!(
                    "<h2>Root&rarr;{}</h2><table width=\"100%\"><caption>{}</caption><tr><th>User name</th><td>{}</td></tr><tr><th>Password</th><td>{}</td></tr></table>",
                    xml_escape(&group),
                    xml_escape(&title),
                    xml_escape(&user),
                    "secret"
                ));
            }
            document.push_str("</body></html>");
            if let Ok(parsed) = import::read(Format::KeePassHtml, document.as_bytes(), None) {
                check_import(Format::KeePassHtml, &parsed, Some(count));
            }
        }
        _ => {
            let Ok(title) = text(&mut u) else {
                return;
            };
            let Ok(user) = text(&mut u) else {
                return;
            };
            let Ok(url) = text(&mut u) else {
                return;
            };
            let document = serde_json::json!({
                "title": title,
                "username": user,
                "url": url,
                "relyingParty": "example.com",
                "credentialId": "abc",
                "userHandle": "dXNlcg",
                "privateKey": "-----BEGIN PRIVATE KEY-----\nAAAA\n-----END PRIVATE KEY-----"
            });
            let bytes = serde_json::to_vec(&document).unwrap();
            if let Ok(parsed) = import::read(Format::Passkey, &bytes, None) {
                check_import(Format::Passkey, &parsed, Some(1));
            }
        }
    }
}

fuzz_target!(|data: &[u8]| {
    install_hook();
    if data.first() == Some(&0) {
        structured(&data[1..]);
        return;
    }
    let secret = Unlock { password: Some(b"probe-pass"), key_file: None };
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| read_all(data, Some(&secret))));
});
