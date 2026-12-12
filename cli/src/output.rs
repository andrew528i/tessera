use std::io::IsTerminal;

use tessera_api::Entry;
use tessera_core::Kind;

pub fn date(millis: u64) -> String {
    let seconds = (millis / 1000) as libc::time_t;
    let mut time: libc::tm = unsafe { std::mem::zeroed() };
    if unsafe { libc::localtime_r(&seconds, &mut time) }.is_null() {
        return format!("{seconds} s since 1970");
    }
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        time.tm_year + 1900,
        time.tm_mon + 1,
        time.tm_mday,
        time.tm_hour,
        time.tm_min
    )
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
mod tests {
    use super::*;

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
