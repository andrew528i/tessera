use tessera_api::{Entry, GroupView, ItemView};
use tessera_core::{Kind, Tag};

pub const FILES: bool = false;
pub const SSH_KEYS: bool = tessera_core::SSH_KEYS;

pub fn entries(mut entries: Vec<Entry>) -> Vec<Entry> {
    entries.retain(|entry| SSH_KEYS || entry.kind != Kind::Ssh);
    entries.iter_mut().for_each(without_files);
    entries
}

pub fn groups(mut groups: Vec<GroupView>, listed: &[Entry]) -> Vec<GroupView> {
    if !SSH_KEYS {
        for group in &mut groups {
            let hidden = listed.iter().filter(|entry| entry.kind == Kind::Ssh && entry.group.as_ref().is_some_and(|of| of.id == group.id)).count();
            group.count = group.count.saturating_sub(hidden);
        }
    }
    groups
}

pub fn item(mut view: ItemView) -> ItemView {
    without_files(&mut view.entry);
    if !FILES {
        view.attachments.clear();
    }
    view
}

fn without_files(entry: &mut Entry) {
    if !FILES {
        entry.attachments = 0;
        entry.tags.retain(|tag| *tag != Tag::Files);
    }
}

#[cfg(test)]
mod tests {
    use tessera_api::{AttachmentView, GroupRef};
    use tessera_core::Id;

    use super::*;

    fn entry(byte: u8, kind: Kind) -> Entry {
        Entry {
            id: Id([byte; 16]),
            kind,
            title: format!("entry {byte}"),
            username: None,
            urls: Vec::new(),
            group: None,
            password: false,
            totp: false,
            totp_period: None,
            attachments: 2,
            created: 0,
            modified: 0,
            trashed: None,
            used: None,
            tags: vec![Tag::Totp, Tag::Files],
        }
    }

    #[test]
    fn hidden_entries_and_files_are_left_out_only_while_their_flag_is_off() {
        let kept = entries(vec![entry(1, Kind::Login), entry(2, Kind::Ssh), entry(3, Kind::Note)]);
        assert_eq!(kept.iter().any(|entry| entry.kind == Kind::Ssh), SSH_KEYS);
        assert_eq!(kept.len(), if SSH_KEYS { 3 } else { 2 });
        for entry in &kept {
            assert_eq!(entry.attachments, if FILES { 2 } else { 0 });
            assert_eq!(entry.tags.contains(&Tag::Files), FILES);
            assert!(entry.tags.contains(&Tag::Totp));
        }
        let view = item(ItemView {
            entry: entry(1, Kind::Login),
            fields: Vec::new(),
            attachments: vec![AttachmentView { id: Id([7; 16]), name: "scan.pdf".into(), size: 12 }],
            history: 0,
            revision: String::new(),
            options: Vec::new(),
            markdown: false,
            passkey_added: None,
            changes: None,
            passkeys: Vec::new(),
        });
        assert_eq!(view.attachments.is_empty(), !FILES);
        assert_eq!(view.entry.tags.contains(&Tag::Files), FILES);

        let work = GroupRef { id: Id([9; 16]), name: "Work".into() };
        let listed: Vec<Entry> = [Kind::Login, Kind::Ssh, Kind::Ssh]
            .into_iter()
            .enumerate()
            .map(|(index, kind)| Entry { group: Some(work.clone()), ..entry(index as u8, kind) })
            .collect();
        let counted = groups(vec![GroupView { id: work.id, name: work.name.clone(), count: 3 }], &listed);
        assert_eq!(counted[0].count, if SSH_KEYS { 3 } else { 1 });
    }
}
