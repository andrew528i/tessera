#![no_main]

use arbitrary::Unstructured;
use fuzz_support::{check_import, csv_line, stored_zip, text};
use libfuzzer_sys::fuzz_target;
use tessera_core::import::{self, Format};

const FORMATS: [Format; 3] = [Format::ChromeCsv, Format::FirefoxCsv, Format::AppleCsv];

fn structured(data: &[u8]) {
    let mut u = Unstructured::new(data);
    let Ok(choice) = u.int_in_range(0..=3) else {
        return;
    };
    let count = u.int_in_range(0..=5).unwrap_or(0);
    match choice {
        0 => {
            let mut document = String::from("name,url,username,password,note\n");
            for index in 0..count {
                let Ok(title) = text(&mut u) else {
                    return;
                };
                let Ok(url) = text(&mut u) else {
                    return;
                };
                let Ok(username) = text(&mut u) else {
                    return;
                };
                let Ok(password) = text(&mut u) else {
                    return;
                };
                let Ok(note) = text(&mut u) else {
                    return;
                };
                let cells = [format!("{index}{title}"), url, username, password, note];
                let refs: Vec<&str> = cells.iter().map(String::as_str).collect();
                document.push_str(&csv_line(&refs));
                document.push('\n');
            }
            if let Ok(parsed) = import::read(Format::ChromeCsv, document.as_bytes(), None) {
                check_import(Format::ChromeCsv, &parsed, Some(count));
            }
        }
        1 => {
            let mut document = String::from("url,username,password,httpRealm,formActionOrigin,guid\n");
            for index in 0..count {
                let Ok(url) = text(&mut u) else {
                    return;
                };
                let Ok(username) = text(&mut u) else {
                    return;
                };
                let Ok(password) = text(&mut u) else {
                    return;
                };
                let Ok(realm) = text(&mut u) else {
                    return;
                };
                let cells = [url, username, password, realm, String::new(), format!("guid-{index}")];
                let refs: Vec<&str> = cells.iter().map(String::as_str).collect();
                document.push_str(&csv_line(&refs));
                document.push('\n');
            }
            if let Ok(parsed) = import::read(Format::FirefoxCsv, document.as_bytes(), None) {
                check_import(Format::FirefoxCsv, &parsed, Some(count));
            }
        }
        2 => {
            let mut document = String::from("Title,URL,Username,Password,Notes,OTPAuth\n");
            for index in 0..count {
                let Ok(title) = text(&mut u) else {
                    return;
                };
                let Ok(url) = text(&mut u) else {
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
                let cells = [format!("{index}{title}"), url, username, password, notes, String::new()];
                let refs: Vec<&str> = cells.iter().map(String::as_str).collect();
                document.push_str(&csv_line(&refs));
                document.push('\n');
            }
            if let Ok(parsed) = import::read(Format::AppleCsv, document.as_bytes(), None) {
                check_import(Format::AppleCsv, &parsed, Some(count));
            }
        }
        _ => {
            let mut document = String::from("Title,URL,Username,Password,Notes,OTPAuth\n");
            for index in 0..count {
                let Ok(title) = text(&mut u) else {
                    return;
                };
                let Ok(url) = text(&mut u) else {
                    return;
                };
                let Ok(username) = text(&mut u) else {
                    return;
                };
                let Ok(password) = text(&mut u) else {
                    return;
                };
                let cells = [format!("{index}{title}"), url, username, password, String::new(), String::new()];
                let refs: Vec<&str> = cells.iter().map(String::as_str).collect();
                document.push_str(&csv_line(&refs));
                document.push('\n');
            }
            let zip = stored_zip("export.csv", document.as_bytes());
            let _ = import::detect("export.zip", &zip);
            if let Ok(parsed) = import::read(Format::AppleCsv, &zip, None) {
                check_import(Format::AppleCsv, &parsed, Some(count));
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
