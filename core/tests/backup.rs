use tempfile::TempDir;
use tessera_core::backup::{self, Imported};
use tessera_core::crypto::KdfParams;
use tessera_core::generated::Origin;
use tessera_core::import::{self, Format, Parsed, Unlock};
use tessera_core::item::field;
use tessera_core::sync::Replica;
use tessera_core::{Change, Error, Id, ImportChoices, ImportReport, Kind, Placement, RowStatus, Vault};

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

const MONTH: u64 = 31 * 24 * 60 * 60 * 1000;

fn parsed(sealed: &[u8]) -> Parsed {
    import::read(Format::TesseraBackup, sealed, Some(&Unlock { password: Some(PASSWORD), key_file: None })).unwrap()
}

fn status(vault: &mut Vault, sealed: &[u8], id: Id) -> (RowStatus, bool) {
    let row = vault.import_preview(&parsed(sealed)).unwrap().rows.into_iter().find(|row| row.key == id.to_string()).unwrap();
    (row.status, row.checked_by_default)
}

fn restore(vault: &mut Vault, sealed: &[u8]) -> ImportReport {
    vault.import_choices(&parsed(sealed), &Placement::KeepFolders, "Desk", NOW, &ImportChoices::default()).unwrap()
}

fn old_passwords(vault: &mut Vault, id: Id) -> Vec<String> {
    let item = vault.item(id).unwrap();
    item.history.iter().filter_map(|version| version.fields.get(field::PASSWORD)).map(|value| value.value.clone()).collect()
}

fn second_device(first: &std::path::Path) -> (TempDir, std::path::PathBuf) {
    let directory = TempDir::new().unwrap();
    let path = directory.path().join("replica.db");
    let source = Replica::open(first).unwrap();
    Replica::open(&path).unwrap().join(&source.header().unwrap().unwrap(), &source.statements().unwrap()).unwrap();
    send(first, &path, "first");
    (directory, path)
}

fn send(from: &std::path::Path, to: &std::path::Path, name: &str) {
    let source = Replica::open(from).unwrap();
    let page = source.serve_pull("nobody", 0).unwrap();
    assert!(!page.more);
    Replica::open(to).unwrap().accept_push(name, source.log().unwrap(), &page).unwrap();
}

#[test]
fn an_entry_in_the_trash_comes_back_with_its_newer_fields_and_the_undo_puts_it_there_again() {
    let (_directory, mut vault) = vault(PASSWORD);
    let work = vault.create_group("Work").unwrap();
    let mail = login(&mut vault, "Mail", "me", "at-the-backup");
    vault.move_to(mail, Some(work)).unwrap();
    let note = login(&mut vault, "Same", "me", "never-changed");
    let sealed = vault.backup(PASSWORD, kdf(), NOW).unwrap();
    vault.update(mail, &[Change::secret(field::PASSWORD, "after-the-backup")]).unwrap();
    vault.trash_many(&[mail, note]).unwrap();
    let before: Vec<_> = [mail, note].map(|id| vault.item(id).unwrap().content()).into();

    for id in [mail, note] {
        let (found, ticked) = status(&mut vault, &sealed, id);
        assert!(matches!(found, RowStatus::Update { existing_id, .. } if existing_id == id) && ticked, "{found:?}");
    }
    let report = restore(&mut vault, &sealed);
    assert_eq!((report.added, report.updated), (0, 2));
    assert_eq!(titles(&mut vault), ["Mail", "Same"]);
    assert_eq!(vault.item(mail).unwrap().value(field::PASSWORD), Some("after-the-backup"), "the newer field wins");
    assert!(old_passwords(&mut vault, mail).contains(&"at-the-backup".to_owned()), "the older one stays in History");
    assert_eq!(vault.group_of(mail).unwrap().map(|group| group.id), Some(work));
    assert_eq!(restore(&mut vault, &sealed).added, 0);
    assert_eq!(titles(&mut vault), ["Mail", "Same"]);

    let preview = vault.undo_preview(report.activity).unwrap();
    assert_eq!((preview.entries, preview.edited), (2, 0));
    vault.undo_import(report.activity).unwrap();
    assert!(titles(&mut vault).is_empty(), "both lie in the trash again");
    assert_eq!([mail, note].map(|id| vault.item(id).unwrap().content()).to_vec(), before);
    assert_eq!(vault.trashed().unwrap().len(), 2);
}

#[test]
fn an_older_field_in_the_trash_gives_way_to_a_newer_one_in_the_backup() {
    let (directory, mut desk) = vault(PASSWORD);
    let mail = login(&mut desk, "Mail", "me", "old");
    let (_phone, phone_path) = second_device(&directory.path().join("replica.db"));
    desk.update(mail, &[Change::set(field::USERNAME, "desk-name")]).unwrap();
    desk.trash_item(mail).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(5));
    let mut phone = Vault::unlock(&phone_path, PASSWORD).unwrap();
    phone.update(mail, &[Change::secret(field::PASSWORD, "from-the-phone")]).unwrap();
    let sealed = phone.backup(PASSWORD, kdf(), NOW).unwrap();
    restore(&mut desk, &sealed);
    let item = desk.item(mail).unwrap().clone();
    assert!(item.trashed_at().is_none());
    assert_eq!((item.value(field::USERNAME), item.value(field::PASSWORD)), (Some("desk-name"), Some("from-the-phone")), "field by field, like any merge");
    assert!(old_passwords(&mut desk, mail).contains(&"old".to_owned()));
}

#[test]
fn an_entry_restored_after_every_device_deleted_it_for_good_stays_and_comes_only_once() {
    let (directory, mut desk) = vault(PASSWORD);
    let desk_path = directory.path().join("replica.db");
    let work = desk.create_group("Work").unwrap();
    let mail = login(&mut desk, "Mail", "me", "first");
    desk.update(mail, &[Change::secret(field::PASSWORD, "second"), Change::set(field::PASSKEY_RP, "example.com"), Change::secret(field::PASSKEY_KEY, "a2V5")]).unwrap();
    desk.move_to(mail, Some(work)).unwrap();
    desk.attach(mail, "codes.txt", b"4f2a-91bc").unwrap();
    desk.mark_used(mail).unwrap();
    let sealed = desk.backup(PASSWORD, kdf(), NOW).unwrap();
    desk.trash_item(mail).unwrap();
    let (_phone, phone_path) = second_device(&desk_path);
    let mut phone = Vault::unlock(&phone_path, PASSWORD).unwrap();
    let later = tessera_core::clock::now_millis() + MONTH;
    assert_eq!((desk.purge_expired(later).unwrap(), phone.purge_expired(later).unwrap()), (1, 1));

    let report = restore(&mut desk, &sealed);
    assert_eq!(report.added, 1);
    let id = desk.entries().unwrap()[0].id;
    let check = |vault: &mut Vault| {
        assert_eq!(titles(vault), ["Mail"]);
        assert_eq!(old_passwords(vault, id), ["first"]);
        let item = vault.item(id).unwrap();
        assert_eq!((item.value(field::PASSWORD), item.value(field::PASSKEY_KEY)), (Some("second"), Some("a2V5")));
        assert_eq!(vault.group_of(id).unwrap().map(|group| group.name), Some("Work".into()));
    };
    check(&mut desk);
    let file = *desk.item(id).unwrap().live_attachments().next().unwrap().0;
    assert_eq!(desk.attachment(id, file).unwrap().as_slice(), b"4f2a-91bc");
    desk.mark_used(id).unwrap();
    assert!(desk.used().unwrap().contains_key(&id));

    assert!(matches!(status(&mut desk, &sealed, mail), (RowStatus::Copy, false)), "the same backup knows the entry under its new id");
    let again = ImportChoices { keys: Some(vec![mail.to_string()]), ..ImportChoices::default() };
    assert_eq!(restore(&mut desk, &sealed).added, 0);
    desk.update(id, &[Change::secret(field::PASSWORD, "third")]).unwrap();
    assert!(matches!(status(&mut desk, &sealed, mail).0, RowStatus::Update { existing_id, .. } if existing_id == id));
    let report = desk.import_choices(&parsed(&sealed), &Placement::KeepFolders, "Desk", NOW, &again).unwrap();
    assert_eq!(report.added, 0);
    assert_eq!(desk.item(id).unwrap().value(field::PASSWORD), Some("third"));

    restore(&mut phone, &sealed);
    assert_eq!(phone.entries().unwrap()[0].id, id, "two devices that restore the same backup make the same entry");
    send(&phone_path, &desk_path, "phone");
    send(&desk_path, &phone_path, "first");
    for vault in [&mut desk, &mut phone] {
        assert_eq!(titles(vault), ["Mail"], "no deletion of the past takes it away and none is double");
        assert_eq!(vault.item(id).unwrap().value(field::PASSWORD), Some("third"));
    }
}
