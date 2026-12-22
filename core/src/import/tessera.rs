use crate::backup;
use crate::error::Result;
use crate::import::{Draft, Format, Parsed, Unlock, entry_limit, password};
use crate::item::{Kind, Item, field};
use crate::vault::Change;

pub(super) fn read(bytes: &[u8], secret: Option<&Unlock>) -> Result<Parsed> {
    let password = password(secret, "the password the backup was made with")?;
    let (_, backup) = backup::open(bytes, password)?;
    let groups: std::collections::BTreeMap<crate::Id, String> = backup
        .items
        .iter()
        .filter(|item| item.kind == Kind::Group && !item.is_purged())
        .map(|item| (item.id, item.value(field::TITLE).unwrap_or_default().to_owned()))
        .collect();
    let entries: Vec<&Item> = backup
        .items
        .iter()
        .filter(|item| !item.is_purged() && item.kind != Kind::Group && !item.kind.is_record())
        .collect();
    entry_limit(entries.len())?;
    let drafts = entries
        .into_iter()
        .map(|item| Draft {
            key: item.id.to_string(),
            kind: item.kind,
            group: item.group().and_then(|group| groups.get(&group)).cloned(),
            changes: item
                .content()
                .into_iter()
                .map(|(name, value)| Change { name, value: Some(value.value.clone()), protected: value.protected })
                .chain(item.options().into_iter().map(|(name, value)| Change::set(&name, value)))
                .collect(),
            recycle: item.trashed_at().is_some(),
            expired: false,
            warnings: Vec::new(),
        })
        .collect();
    Ok(Parsed { format: Format::TesseraBackup, drafts, skipped: Vec::new(), warnings: Vec::new(), backup: Some(backup) })
}