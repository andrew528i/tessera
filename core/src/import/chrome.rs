use zeroize::Zeroizing;

use crate::error::Result;
use crate::import::{Format, Parsed, corrupt};

use super::browser::{Login, column, finish, has, header};
use super::keepassxc::csv_rows;

pub(super) fn looks_like_csv(first: &str) -> bool {
    let Some(names) = header(first) else {
        return false;
    };
    has(&names, "name")
        && has(&names, "url")
        && has(&names, "username")
        && has(&names, "password")
        && !has(&names, "title")
        && !has(&names, "type")
}

pub(super) fn csv(bytes: &[u8]) -> Result<Parsed> {
    let text = std::str::from_utf8(bytes).map_err(|_| corrupt("Chrome CSV"))?;
    let rows = csv_rows(text.trim_start_matches('\u{feff}'));
    let Some((header, rows)) = rows.split_first() else {
        return Err(corrupt("Chrome CSV"));
    };
    let names: Vec<String> = header.iter().map(|name| name.trim().trim_start_matches('\u{feff}').to_lowercase()).collect();
    let title_column = column(&names, &["name"]).ok_or_else(|| corrupt("Chrome CSV"))?;
    let url_column = column(&names, &["url"]).ok_or_else(|| corrupt("Chrome CSV"))?;
    let username_column = column(&names, &["username"]).ok_or_else(|| corrupt("Chrome CSV"))?;
    let password_column = column(&names, &["password"]).ok_or_else(|| corrupt("Chrome CSV"))?;
    let notes_column = column(&names, &["note"]);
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
        entries.push(login);
    }
    finish(entries, Format::ChromeCsv)
}
