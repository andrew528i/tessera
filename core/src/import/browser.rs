use zeroize::Zeroizing;

use crate::error::Result;
use crate::import::{Draft, Format, Parsed, Warning, entry_limit};
use crate::item::{Kind, field};
use crate::vault::Change;

use super::keepassxc::{content_key, csv_rows};

pub(super) struct Login {
    pub title: String,
    pub username: String,
    pub password: Option<Zeroizing<String>>,
    pub urls: Vec<String>,
    pub notes: String,
    pub otp: Option<Zeroizing<String>>,
    pub key: Option<String>,
}

impl Login {
    pub(super) fn new() -> Self {
        Self {
            title: String::new(),
            username: String::new(),
            password: None,
            urls: Vec::new(),
            notes: String::new(),
            otp: None,
            key: None,
        }
    }

    pub(super) fn title(&self) -> String {
        if !self.title.trim().is_empty() {
            return self.title.trim().to_owned();
        }
        if let Some(url) = self.urls.first() {
            let host = crate::site::host(url);
            if !host.is_empty() {
                return host;
            }
        }
        if !self.username.is_empty() {
            return self.username.clone();
        }
        "Untitled".to_owned()
    }

    pub(super) fn push_url(&mut self, url: &str) {
        let url = url.trim();
        if url.is_empty() || self.urls.iter().any(|known| known.eq_ignore_ascii_case(url)) {
            return;
        }
        self.urls.push(url.to_owned());
    }
}

pub(super) fn header(first: &str) -> Option<Vec<String>> {
    let rows = csv_rows(first.trim_start_matches('\u{feff}'));
    let header = rows.first()?;
    Some(
        header
            .iter()
            .map(|name| name.trim().trim_start_matches('\u{feff}').to_lowercase())
            .collect(),
    )
}

pub(super) fn has(names: &[String], wanted: &str) -> bool {
    names.iter().any(|name| name == wanted)
}

pub(super) fn column(names: &[String], wanted: &[&str]) -> Option<usize> {
    names.iter().position(|name| wanted.contains(&name.as_str()))
}

pub(super) fn finish(entries: Vec<Login>, format: Format) -> Result<Parsed> {
    let mut drafts = Vec::with_capacity(entries.len());
    let mut warnings = Vec::new();
    for (position, found) in entries.into_iter().enumerate() {
        let (mut draft, more) = to_draft(&found);
        draft.key = found.key.filter(|key| !key.is_empty()).unwrap_or_else(|| content_key(position, &draft));
        warnings.extend(more);
        drafts.push(draft);
    }
    entry_limit(drafts.len())?;
    Ok(Parsed { format, drafts, skipped: Vec::new(), warnings, backup: None })
}

fn to_draft(found: &Login) -> (Draft, Vec<Warning>) {
    let title = found.title();
    let mut changes = vec![Change::set(field::TITLE, title.clone())];
    if !found.username.is_empty() {
        changes.push(Change::set(field::USERNAME, found.username.clone()));
    }
    if let Some(password) = found.password.as_deref() {
        changes.push(Change::secret(field::PASSWORD, password.to_owned()));
    }
    if !found.notes.is_empty() {
        changes.push(Change::set(field::NOTES, found.notes.clone()));
    }
    if !found.urls.is_empty() {
        changes.push(Change::set(field::URLS, found.urls.join("\n")));
    }
    let mut warnings = Vec::new();
    if let Some(otp) = found.otp.as_deref() {
        match crate::totp::normalize(otp) {
            Ok(uri) => changes.push(Change::secret(field::TOTP, uri)),
            Err(_) => {
                changes.push(Change::secret("custom.TOTP", otp.to_owned()));
                warnings.push(Warning::Totp(title.clone()));
            }
        }
    }
    let draft = Draft {
        key: String::new(),
        kind: Kind::Login,
        group: None,
        changes,
        recycle: false,
        expired: false,
        warnings: warnings.clone(),
    };
    (draft, warnings)
}
