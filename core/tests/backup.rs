use tempfile::TempDir;
use tessera_core::backup::{self, Imported};
use tessera_core::crypto::KdfParams;
use tessera_core::generated::Origin;
use tessera_core::item::field;
use tessera_core::{Change, Error, Id, Kind, Vault};

const PASSWORD: &[u8] = b"correct horse battery";
const NOW: u64 = 1_800_000_000_000;

fn kdf() -> KdfParams {
    KdfParams::with_cost(KdfParams::MIN_MEMORY_KIB, KdfParams::MIN_ITERATIONS, 1).unwrap()
}

fn vault(password: &[u8]) -> (TempDir, Vault) {
    let directory = TempDir::new().unwrap();
    let vault = Vault::create(&directory.path().join("replica.db"), password, kdf()).unwrap();
    (directory, vault)
}

fn login(vault: &mut Vault, title: &str, username: &str, password: &str) -> Id {
    vault
        .create_item(
            Kind::Login,
            &[Change::set(field::TITLE, title), Change::set(field::USERNAME, username), Change::secret(field::PASSWORD, password)],
        )
        .unwrap()
}

fn titles(vault: &mut Vault) -> Vec<String> {
    let mut titles: Vec<String> = vault.entries().unwrap().iter().map(|item| item.value(field::TITLE).unwrap_or_default().to_owned()).collect();
    titles.sort();
    titles
}

#[test]
fn a_backup_brings_back_entries_groups_files_trash_history_and_generated_passwords() {
    let (_old, mut source) = vault(PASSWORD);
    let work = source.create_group("Work").unwrap();
    let mail = login(&mut source, "Mail", "me@example.com", "first");
    source.update(mail, &[Change::secret(field::PASSWORD, "second")]).unwrap();
    source.move_to(mail, Some(work)).unwrap();
    let file = source.attach(mail, "codes.txt", b"4f2a-91bc").unwrap();
    let note = source.create_item(Kind::Note, &[Change::set(field::TITLE, "Wi-Fi"), Change::set(field::NOTES, "ASUS")]).unwrap();
    let old = login(&mut source, "Old forum", "me", "hunter2");
    source.trash_item(old).unwrap();
    source.keep_generated("Fresh-Generated-1", &Origin { domain: Some("shop.example".into()), ..Default::default() }, NOW).unwrap();

    assert!(matches!(source.backup(b"wrong horse battery", kdf(), NOW), Err(Error::WrongPassword)));
    let sealed = source.backup(PASSWORD, kdf(), NOW).unwrap();
    assert_eq!(backup::info(&sealed).unwrap().created, NOW);
    assert!(matches!(backup::open(&sealed, b"wrong horse battery"), Err(Error::WrongPassword)));

    let (_new, mut restored) = vault(PASSWORD);
    let (_, opened) = backup::open(&sealed, PASSWORD).unwrap();
    let imported = restored.import(&opened).unwrap();
    assert_eq!(imported.skipped, 0);
    assert_eq!(imported.merged, 0);

    assert_eq!(titles(&mut restored), ["Mail", "Wi-Fi"]);
    assert_eq!(restored.item(note).unwrap().value(field::NOTES), Some("ASUS"));
    let entry = restored.item(mail).unwrap().clone();
    assert_eq!(entry.value(field::PASSWORD), Some("second"));
    let earlier = entry.history.iter().filter_map(|version| version.fields.get(field::PASSWORD));
    assert!(earlier.map(|value| value.value.as_str()).any(|value| value == "first"), "older passwords stay in the history");
    assert_eq!(restored.group_of(mail).unwrap().map(|group| group.name), Some("Work".into()));
    assert_eq!(restored.attachment(mail, file).unwrap().as_slice(), b"4f2a-91bc");
    assert_eq!(restored.trashed().unwrap().iter().map(|item| item.id).collect::<Vec<_>>(), [old]);
    assert_eq!(restored.generated(NOW).unwrap().iter().map(|kept| kept.password.as_str()).collect::<Vec<_>>(), ["Fresh-Generated-1"]);
}

#[test]
fn a_backup_keeps_an_entry_option() {
    let (_old, mut source) = vault(PASSWORD);
    let note = source.create_item(Kind::Note, &[Change::set(field::TITLE, "Plan"), Change::set(field::NOTES, "# Trip\n- tickets")]).unwrap();
    assert!(source.item(note).unwrap().markdown());
    let sealed = source.backup(PASSWORD, kdf(), NOW).unwrap();
    let (_new, mut restored) = vault(PASSWORD);
    let (_, opened) = backup::open(&sealed, PASSWORD).unwrap();
    restored.import(&opened).unwrap();
    assert!(restored.item(note).unwrap().markdown());
    assert_eq!(restored.item(note).unwrap().value(field::NOTES), Some("# Trip\n- tickets"));
}

#[test]
fn a_backup_keeps_the_billing_address_of_a_card() {
    let (_old, mut source) = vault(PASSWORD);
    let card = source
        .create_item(Kind::Card, &[Change::set(field::TITLE, "Visa"), Change::set(field::BILLING_POSTAL, "10117"), Change::set(field::BILLING_COUNTRY, "Germany")])
        .unwrap();
    let sealed = source.backup(PASSWORD, kdf(), NOW).unwrap();
    let (_new, mut restored) = vault(PASSWORD);
    let (_, opened) = backup::open(&sealed, PASSWORD).unwrap();
    restored.import(&opened).unwrap();
    assert_eq!(restored.item(card).unwrap().value(field::BILLING_POSTAL), Some("10117"));
    assert_eq!(restored.item(card).unwrap().value(field::BILLING_COUNTRY), Some("Germany"));
}

#[test]
fn an_option_on_a_non_note_in_a_backup_is_dropped_without_failing_the_import() {
    let (_old, mut source) = vault(PASSWORD);
    let login_id = login(&mut source, "Mail", "me@example.com", "pass");
    login(&mut source, "Bank", "me", "bank-pass");
    let sealed = source.backup(PASSWORD, kdf(), NOW).unwrap();
    let (_, mut opened) = backup::open(&sealed, PASSWORD).unwrap();
    let stamp = tessera_core::clock::Stamp { millis: NOW + 1000, counter: 1, device: Id([9; 16]) };
    for item in &mut opened.items {
        if item.id == login_id {
            item.options.insert("option.markdown".to_owned(), tessera_core::item::OptionField { value: Some("on".to_owned()), stamp });
        }
    }
    let resealed = backup::seal(&opened, PASSWORD, kdf(), NOW + 1000).unwrap();
    let (_, opened) = backup::open(&resealed, PASSWORD).unwrap();
    let (_new, mut restored) = vault(PASSWORD);
    let imported = restored.import(&opened).unwrap();
    assert_eq!(imported, Imported { added: 2, merged: 0, skipped: 0 }, "the stray option does not fail the whole backup");
    assert_eq!(titles(&mut restored), ["Bank", "Mail"]);
    let mail = restored.item(login_id).unwrap();
    assert!(mail.options().is_empty(), "the option is dropped on import");
    assert!(!mail.has_option("option.markdown"));
}

#[test]
fn importing_into_a_vault_in_use_joins_groups_skips_copies_and_never_reverts_newer_edits() {
    let (_old, mut source) = vault(PASSWORD);
    let work = source.create_group("Work").unwrap();
    let github = login(&mut source, "GitHub", "octocat", "old-pass");
    source.move_to(github, Some(work)).unwrap();
    login(&mut source, "Bank", "me", "bank-pass");
    let sealed = source.backup(PASSWORD, kdf(), NOW).unwrap();
    let (_, opened) = backup::open(&sealed, PASSWORD).unwrap();

    let (_other, mut target) = vault(b"another master password");
    let theirs = target.create_group("Work").unwrap();
    login(&mut target, "Bank", "me", "bank-pass");
    login(&mut target, "Mail", "me@example.com", "mail-pass");
    let imported = target.import(&opened).unwrap();
    assert_eq!(imported, Imported { added: 1, merged: 0, skipped: 1 }, "the very same Bank login is not added twice");
    assert_eq!(titles(&mut target), ["Bank", "GitHub", "Mail"]);
    assert_eq!(target.groups().unwrap().iter().map(|group| group.name.as_str()).collect::<Vec<_>>(), ["Work"]);
    assert_eq!(target.group_of(github).unwrap().map(|group| group.id), Some(theirs), "GitHub lands in the Work group that was already there");

    let again = target.import(&opened).unwrap();
    assert_eq!(again, Imported { added: 0, merged: 0, skipped: 2 }, "a second import finds everything already here");
    target.update(github, &[Change::secret(field::PASSWORD, "new-pass")]).unwrap();
    let older = target.import(&opened).unwrap();
    assert_eq!(older.added, 0);
    assert_eq!(target.item(github).unwrap().value(field::PASSWORD), Some("new-pass"), "an older backup does not undo a newer change");
    assert_eq!(titles(&mut target), ["Bank", "GitHub", "Mail"]);
}

#[test]
fn a_purged_entry_stays_gone_after_an_old_backup_is_imported() {
    let (_dir, mut vault) = vault(PASSWORD);
    let id = login(&mut vault, "Gone", "me", "pass");
    let sealed = vault.backup(PASSWORD, kdf(), NOW).unwrap();
    vault.trash_item(id).unwrap();
    vault.purge_item(id).unwrap();
    let (_, opened) = backup::open(&sealed, PASSWORD).unwrap();
    assert_eq!(vault.import(&opened).unwrap(), Imported { added: 0, merged: 0, skipped: 1 });
    assert!(vault.entries().unwrap().is_empty());
}

#[test]
fn a_backup_may_bring_back_an_entry_that_exists_here_and_both_stay_editable() {
    let (_old, mut source) = vault(PASSWORD);
    login(&mut source, "Bank", "me", "old-pass");
    let sealed = source.backup(PASSWORD, kdf(), NOW).unwrap();
    let (_, opened) = backup::open(&sealed, PASSWORD).unwrap();

    let (_dir, mut target) = vault(PASSWORD);
    let ours = login(&mut target, "Bank", "me", "new-pass");
    assert_eq!(target.import(&opened).unwrap().added, 1, "an import is never refused for a duplicate");
    assert_eq!(titles(&mut target), ["Bank", "Bank"]);
    let theirs = target.entries().unwrap().into_iter().map(|item| item.id).find(|id| *id != ours).unwrap();
    target.update(theirs, &[Change::set(field::NOTES, "from the backup")]).unwrap();
    target.update(ours, &[Change::set(field::TITLE, " bank")]).unwrap();
    target.update(ours, &[Change::set(field::USERNAME, "you")]).unwrap();
    let back = target.update(ours, &[Change::set(field::USERNAME, "ME")]);
    assert!(matches!(back, Err(Error::Duplicate { id }) if id == theirs), "leaving a duplicate is fine, going back to it is not");
}
