use std::fs::File;
use std::io::{BufRead, BufReader, IsTerminal, Write};

use tessera_api::Entry;

use crate::output;

pub fn matches(entry: &Entry, query: &str) -> bool {
    let query = query.to_lowercase();
    entry.title.to_lowercase().contains(&query)
        || entry.username.as_deref().is_some_and(|username| username.to_lowercase().contains(&query))
        || entry.urls.iter().any(|url| url.to_lowercase().contains(&query))
        || entry.group.as_ref().is_some_and(|group| group.name.to_lowercase().contains(&query))
}

pub fn candidates<'a>(entries: &'a [Entry], query: &str) -> Vec<&'a Entry> {
    let query = query.trim();
    let lowered = query.to_lowercase();
    let is_hex = query.len() >= 6 && query.chars().all(|character| character.is_ascii_hexdigit());
    if is_hex {
        let by_id: Vec<&Entry> = entries.iter().filter(|entry| entry.id.to_string().starts_with(&lowered)).collect();
        if !by_id.is_empty() {
            return by_id;
        }
    }
    let exact: Vec<&Entry> = entries.iter().filter(|entry| entry.title.to_lowercase() == lowered).collect();
    if !exact.is_empty() {
        return exact;
    }
    entries.iter().filter(|entry| matches(entry, query)).collect()
}

pub fn resolve<'a>(entries: &'a [Entry], query: &str) -> Result<&'a Entry, String> {
    let found = candidates(entries, query);
    match found.as_slice() {
        [] => Err(format!("nothing matches \"{query}\"")),
        [single] => Ok(single),
        many => pick(many).ok_or_else(|| {
            let listed: Vec<Entry> = many.iter().map(|entry| (*entry).clone()).collect();
            format!("\"{query}\" matches several items, use one of the ids:\n{}", output::table(&listed))
        }),
    }
}

fn pick<'a>(entries: &[&'a Entry]) -> Option<&'a Entry> {
    if !std::io::stdin().is_terminal() || !std::io::stderr().is_terminal() {
        return None;
    }
    let tty = File::open("/dev/tty").ok()?;
    let mut stderr = std::io::stderr();
    let listed: Vec<Entry> = entries.iter().map(|entry| (*entry).clone()).collect();
    for (index, line) in output::table(&listed).lines().enumerate() {
        let _ = writeln!(stderr, "{:>3}  {line}", index + 1);
    }
    let _ = write!(stderr, "Which one? ");
    let _ = stderr.flush();
    let mut answer = String::new();
    BufReader::new(tty).read_line(&mut answer).ok()?;
    let choice: usize = answer.trim().parse().ok()?;
    entries.get(choice.checked_sub(1)?).copied()
}

#[cfg(test)]
mod tests {
    use tessera_api::GroupRef;
    use tessera_core::{Id, Kind};

    use super::*;

    fn entry(byte: u8, title: &str, username: &str, url: &str) -> Entry {
        Entry {
            id: Id([byte; 16]),
            kind: Kind::Login,
            title: title.into(),
            username: Some(username.into()),
            urls: vec![url.into()],
            group: Some(GroupRef { id: Id([0; 16]), name: "Work".into() }),
            password: true,
            totp: false,
            totp_period: None,
            attachments: 0,
            created: 0,
            modified: 0,
            trashed: None,
            used: None,
            tags: Vec::new(),
        }
    }

    #[test]
    fn exact_titles_beat_substrings_and_ids_beat_titles() {
        let entries = vec![
            entry(0xaa, "Mail", "me", "https://mail.example.com"),
            entry(0xbb, "Mail archive", "old", "https://archive.example.com"),
            entry(0xcc, "abcdef", "x", "https://x.example.com"),
        ];
        assert_eq!(candidates(&entries, "mail").len(), 1);
        assert_eq!(candidates(&entries, "archive.example")[0].id, Id([0xbb; 16]));
        assert_eq!(candidates(&entries, "bbbbbb")[0].id, Id([0xbb; 16]));
        assert_eq!(candidates(&entries, "abcdef")[0].id, Id([0xcc; 16]));
        assert_eq!(candidates(&entries, "example").len(), 3);
        assert!(candidates(&entries, "nothing").is_empty());
    }
}
