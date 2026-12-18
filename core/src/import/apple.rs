use zeroize::Zeroizing;

use crate::error::Result;
use crate::import::{Format, Parsed, corrupt};

use super::browser::{Login, column, finish, has, header};
use super::keepassxc::csv_rows;
use super::onepassword::zip_read_matching;

pub(super) fn looks_like_csv(first: &str) -> bool {
    let Some(names) = header(first) else {
        return false;
    };
    if !(has(&names, "title") && has(&names, "username") && has(&names, "password")) {
        return false;
    }
    let url = has(&names, "url") || has(&names, "website");
    if !url {
        return false;
    }
    if has(&names, "otpauth") {
        return !has(&names, "favorite") && !has(&names, "archived") && !has(&names, "tags");
    }
    names.len() == 4 && has(&names, "url")
}

pub(super) fn zip_format(bytes: &[u8]) -> Option<Format> {
    super::onepassword::zip_entries(bytes)?;
    csv_inside_zip(bytes).map(|_| Format::AppleCsv)
}

fn csv_inside_zip(bytes: &[u8]) -> Option<zeroize::Zeroizing<Vec<u8>>> {
    let entries = super::onepassword::zip_entries(bytes)?;
    for entry in entries {
        let name = entry.name.trim_start_matches("./");
        if !name.to_ascii_lowercase().ends_with(".csv") {
            continue;
        }
        let data = zip_read_matching(bytes, |candidate| candidate.trim_start_matches("./") == name).ok()??;
        let first = crate::import::head_text(data.as_slice())?;
        if looks_like_csv(first) {
            return Some(data);
        }
    }
    None
}

pub(super) fn csv(bytes: &[u8]) -> Result<Parsed> {
    let data = if bytes.starts_with(&[0x50, 0x4b, 0x03, 0x04]) {
        csv_inside_zip(bytes).ok_or_else(|| corrupt("Apple Passwords export"))?
    } else {
        zeroize::Zeroizing::new(bytes.to_vec())
    };
    let text = std::str::from_utf8(data.as_slice()).map_err(|_| corrupt("Apple Passwords CSV"))?;
    let rows = csv_rows(text.trim_start_matches('\u{feff}'));
    let Some((header, rows)) = rows.split_first() else {
        return Err(corrupt("Apple Passwords CSV"));
    };
    let names: Vec<String> = header.iter().map(|name| name.trim().trim_start_matches('\u{feff}').to_lowercase()).collect();
    let title_column = column(&names, &["title"]).ok_or_else(|| corrupt("Apple Passwords CSV"))?;
    let url_column = column(&names, &["url", "website"]).ok_or_else(|| corrupt("Apple Passwords CSV"))?;
    let username_column = column(&names, &["username"]).ok_or_else(|| corrupt("Apple Passwords CSV"))?;
    let password_column = column(&names, &["password"]).ok_or_else(|| corrupt("Apple Passwords CSV"))?;
    let notes_column = column(&names, &["notes", "note"]);
    let otp_column = column(&names, &["otpauth"]);
    let mut entries = Vec::with_capacity(rows.len());
    for row in rows {
        if row.iter().all(|cell| cell.trim().is_empty()) {
            continue;
        }
        let cell = |index: Option<usize>| index.and_then(|index| row.get(index)).map_or("", String::as_str);
        let mut login = Login::new();
        login.title = cell(Some(title_column)).to_owned();
        login.username = cell(Some(username_column)).to_owned();
        if !cell(Some(password_column)).is_empty() {
            login.password = Some(Zeroizing::new(cell(Some(password_column)).to_owned()));
        }
        login.notes = cell(notes_column).to_owned();
        login.push_url(cell(Some(url_column)));
        if !cell(otp_column).trim().is_empty() {
            login.otp = Some(Zeroizing::new(cell(otp_column).trim().to_owned()));
        }
        entries.push(login);
    }
    finish(entries, Format::AppleCsv)
}
