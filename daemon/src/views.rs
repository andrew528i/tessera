use std::collections::BTreeMap;

use tessera_api::{AttachmentView, Entry, FieldView, GroupRef, ItemView, OptionView, PasskeyView, VersionView};
use tessera_core::item::{CUSTOM_PREFIX, ORDERED_FIELDS, Value, Version, field};
use tessera_core::totp::Totp;
use tessera_core::{Group, Id, Item, Kind};

pub fn entry(item: &Item, groups: &[Group], used: &BTreeMap<Id, u64>) -> Entry {
    let group = item
        .group()
        .and_then(|id| groups.iter().find(|group| group.id == id))
        .map(|group| GroupRef { id: group.id, name: group.name.clone() });
    let modified = item
        .fields
        .values()
        .map(|field| field.stamp.millis)
        .chain(item.attachments.values().map(|attachment| attachment.stamp.millis))
        .max()
        .unwrap_or(item.created.millis);
    Entry {
        id: item.id,
        kind: item.kind,
        title: item.value(field::TITLE).unwrap_or_default().to_owned(),
        username: item.value(field::USERNAME).map(str::to_owned),
        urls: urls(item),
        group,
        password: item.value(field::PASSWORD).is_some(),
        totp: item.value(field::TOTP).is_some(),
        totp_period: item.value(field::TOTP).and_then(|uri| Totp::parse(uri).ok()).map(|totp| totp.period),
        attachments: item.live_attachments().count(),
        created: item.created.millis,
        modified,
        trashed: item.trashed_at(),
        used: used.get(&item.id).copied(),
        tags: item.tags(),
    }
}

pub fn urls(item: &Item) -> Vec<String> {
    item.value(field::URLS)
        .map(|urls| urls.lines().map(str::trim).filter(|url| !url.is_empty()).map(str::to_owned).collect())
        .unwrap_or_default()
}

pub fn item(item: &Item, groups: &[Group], used: &BTreeMap<Id, u64>) -> ItemView {
    ItemView {
        entry: entry(item, groups, used),
        fields: fields(&item.content()),
        attachments: item
            .live_attachments()
            .map(|(id, attachment)| AttachmentView { id: *id, name: attachment.name.clone(), size: attachment.size })
            .collect(),
        history: item.visible_history().len(),
        revision: tessera_core::item::revision(item),
        options: item.options().into_iter().map(|(name, value)| OptionView { name, value }).collect(),
        markdown: item.markdown(),
        passkey_added: tessera_core::webauthn::added(item),
        changes: item.current_changes(),
        passkeys: tessera_core::webauthn::Passkey::all(item)
            .into_iter()
            .filter_map(|passkey| {
                Some(PasskeyView {
                    added: tessera_core::webauthn::added_for(item, &passkey.credential_id)?,
                    credential: tessera_core::webauthn::encode(&passkey.credential_id),
                    rp_id: passkey.rp_id.clone(),
                    user_name: passkey.user_name.clone(),
                    label: passkey.label.clone(),
                    discoverable: passkey.discoverable,
                })
            })
            .collect(),
    }
}

pub fn history(item: &Item) -> Vec<VersionView> {
    item.visible_history()
        .iter()
        .zip(item.version_changes())
        .rev()
        .map(|(version, changes): (&Version, _)| VersionView { version: version.stamp, at: version.stamp.millis, fields: fields(&version.fields), changes })
        .collect()
}

fn fields(content: &BTreeMap<String, Value>) -> Vec<FieldView> {
    let mut names: Vec<&String> = content.keys().collect();
    names.sort_by_key(|name| {
        let known = ORDERED_FIELDS.iter().position(|candidate| candidate == name);
        (known.unwrap_or(ORDERED_FIELDS.len()), name.strip_prefix(CUSTOM_PREFIX).map(str::to_lowercase))
    });
    names
        .into_iter()
        .map(|name| {
            let value = &content[name];
            FieldView {
                name: name.clone(),
                value: (!value.protected).then(|| value.value.clone()),
                protected: value.protected,
            }
        })
        .collect()
}

pub fn has_group(groups: &[Group], id: Id) -> bool {
    groups.iter().any(|group| group.id == id)
}

pub fn is_entry(kind: Kind) -> bool {
    kind != Kind::Group && !kind.is_record()
}
