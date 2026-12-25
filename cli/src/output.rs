use std::io::IsTerminal;

use tessera_api::Entry;
#[cfg(test)]
use tessera_api::ImportReport;
use tessera_core::Kind;

pub fn date(millis: u64) -> String {
    match local_time(millis) {
        Some([year, month, day, hour, minute]) => format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}"),
        None => format!("{} s since 1970", millis / 1000),
    }
}

#[cfg(unix)]
fn local_time(millis: u64) -> Option<[i32; 5]> {
    let seconds = (millis / 1000) as libc::time_t;
    let mut time: libc::tm = unsafe { std::mem::zeroed() };
    if unsafe { libc::localtime_r(&seconds, &mut time) }.is_null() {
        return None;
    }
    Some([time.tm_year + 1900, time.tm_mon + 1, time.tm_mday, time.tm_hour, time.tm_min])
}

#[cfg(windows)]
fn local_time(millis: u64) -> Option<[i32; 5]> {
    use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows_sys::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    const UNIX_EPOCH: u64 = 116_444_736_000_000_000;
    let ticks = millis.checked_mul(10_000)?.checked_add(UNIX_EPOCH)?;
    let file = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let (mut utc, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    if unsafe { FileTimeToSystemTime(&file, &mut utc) == 0 || SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut local) == 0 } {
        return None;
    }
    Some([local.wYear, local.wMonth, local.wDay, local.wHour, local.wMinute].map(i32::from))
}

pub fn ago(millis: u64, now: u64) -> String {
    match now.saturating_sub(millis) / 1000 {
        0..60 => "just now".to_owned(),
        seconds => format!("{} min ago", seconds / 60),
    }
}

pub fn kind(kind: Kind) -> &'static str {
    match kind {
        Kind::Login => "login",
        Kind::Note => "note",
        Kind::Card => "card",
        Kind::Ssh => "ssh key",
        Kind::Group => "group",
        Kind::Usage => "usage",
        Kind::Generated => "generated password",
        Kind::Activity => "activity",
        Kind::Inbox => "inbox",
        Kind::InboxKey => "inbox key",
        Kind::AppIcon => "app icon",
        Kind::WebsiteIcon => "website icon",
    }
}

pub fn short(id: &tessera_core::Id) -> String {
    id.to_string()[..8].to_owned()
}

pub fn table(entries: &[Entry]) -> String {
    let rows: Vec<[String; 5]> = entries
        .iter()
        .map(|entry| {
            let mut marks = Vec::new();
            if entry.kind != Kind::Login {
                marks.push(kind(entry.kind).to_owned());
            }
            if entry.totp {
                marks.push("2fa".to_owned());
            }
            if entry.attachments > 0 {
                marks.push(format!("{} file{}", entry.attachments, if entry.attachments == 1 { "" } else { "s" }));
            }
            [
                short(&entry.id),
                fallback(&entry.title, "(untitled)"),
                entry.username.clone().unwrap_or_default(),
                entry.group.as_ref().map(|group| group.name.clone()).unwrap_or_default(),
                marks.join(", "),
            ]
        })
        .collect();
    let mut widths = [0usize; 5];
    for row in &rows {
        for (width, cell) in widths.iter_mut().zip(row) {
            *width = (*width).max(cell.chars().count());
        }
    }
    let dim = std::io::stdout().is_terminal();
    rows.iter()
        .map(|row| {
            let cells: Vec<String> = row
                .iter()
                .zip(widths)
                .enumerate()
                .map(|(index, (cell, width))| {
                    let padded = format!("{cell:<width$}");
                    if index == 0 && dim { format!("\x1b[2m{padded}\x1b[0m") } else { padded }
                })
                .collect();
            cells.join("  ").trim_end().to_owned()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn fallback(text: &str, empty: &str) -> String {
    if text.trim().is_empty() { empty.to_owned() } else { text.to_owned() }
}

pub fn size(bytes: u64) -> String {
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..1_048_576 => format!("{:.1} KiB", bytes as f64 / 1024.0),
        _ => format!("{:.1} MiB", bytes as f64 / 1_048_576.0),
    }
}

#[cfg(test)]
pub fn imported(report: &ImportReport) -> String {
    let added = match report.added {
        0 => None,
        1 => Some("added 1 entry".to_owned()),
        count => Some(format!("added {count} entries")),
    };
    let merged = (report.merged > 0).then(|| format!("updated {}", report.merged));
    let skipped = (report.skipped > 0).then(|| format!("{} already here", report.skipped));
    let parts: Vec<String> = [added, merged, skipped].into_iter().flatten().collect();
    let Some(first) = parts.first() else {
        return "The backup holds nothing new".to_owned();
    };
    let mut text = parts.join(", ");
    text.replace_range(..1, &first[..1].to_uppercase());
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn import_reports_say_only_what_happened() {
        let report = |added, merged, skipped| imported(&ImportReport { added, merged, skipped });
        assert_eq!(report(1, 0, 0), "Added 1 entry");
        assert_eq!(report(3, 2, 4), "Added 3 entries, updated 2, 4 already here");
        assert_eq!(report(0, 0, 18), "18 already here");
        assert_eq!(report(0, 0, 0), "The backup holds nothing new");
    }

    #[test]
    fn dates_are_local_minutes() {
        let text = date(951_782_400_000);
        assert_eq!(text.len(), 16, "{text}");
        assert!(text.starts_with("2000-02-2"), "{text}");
    }

    #[test]
    fn ages_read_naturally() {
        assert_eq!(ago(1_000, 30_000), "just now");
        assert_eq!(ago(0, 130_000), "2 min ago");
        assert_eq!(ago(5_000, 1_000), "just now");
    }

    #[test]
    fn sizes_read_naturally() {
        assert_eq!(size(12), "12 B");
        assert_eq!(size(1536), "1.5 KiB");
        assert_eq!(size(10 * 1_048_576), "10.0 MiB");
    }
}
