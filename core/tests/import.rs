use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use proptest::prelude::*;
use tempfile::TempDir;
use tessera_core::backup;
use tessera_core::crypto::KdfParams;
use tessera_core::import::{self, Draft, Format, Lost, Parsed, Unlock, Warning};
use tessera_core::item::field;
use tessera_core::vault::{ConflictChoice, ImportChoices, Placement, RowStatus, UndoPreview};
use tessera_core::{Change, Error, GroupTarget, Id, Kind, Vault};

const WORD: &[u8] = b"probe-pass";
const VAULT_WORD: &[u8] = b"correct horse battery";
const NOW: u64 = 1_800_000_000_000;

const KDBX: &[u8] = include_bytes!("fixtures/keepassxc-argon2d-aes256.kdbx");
const KDBX_ARGON2ID: &[u8] = include_bytes!("fixtures/keepassxc-argon2id-aes256.kdbx");
const KDBX_CHACHA: &[u8] = include_bytes!("fixtures/keepassxc-argon2d-chacha20.kdbx");
const KDBX_TWOFISH: &[u8] = include_bytes!("fixtures/keepassxc-argon2id-twofish.kdbx");
const KDBX_AESKDF: &[u8] = include_bytes!("fixtures/keepassxc-aeskdf-aes256.kdbx");
const KDBX31: &[u8] = include_bytes!("fixtures/keepassxc-3.1-aeskdf-aes256.kdbx");
const KDBX_KEYFILE: &[u8] = include_bytes!("fixtures/keepassxc-keyfile-argon2id.kdbx");
const KEYFILE: &[u8] = include_bytes!("fixtures/keepassxc-keyfile.key");
const XML: &[u8] = include_bytes!("fixtures/keepassxc.xml");
const CSV: &[u8] = include_bytes!("fixtures/keepassxc.csv");
const HTML: &[u8] = include_bytes!("fixtures/keepassxc.html");
const PASSKEY: &[u8] = include_bytes!("fixtures/keepassxc.passkey");
const OP_PUX: &[u8] = include_bytes!("fixtures/onepassword.1pux");
const OP_CSV: &[u8] = include_bytes!("fixtures/onepassword.csv");
const OP_LEGACY_CSV: &[u8] = include_bytes!("fixtures/onepassword-legacy.csv");
const OP_PIF: &[u8] = include_bytes!("fixtures/onepassword-1pif.1pif");
const OP_LARGE: &[u8] = include_bytes!("fixtures/onepassword-large.1pux");
const BW_JSON: &[u8] = include_bytes!("fixtures/bitwarden.json");
const BW_ORG_JSON: &[u8] = include_bytes!("fixtures/bitwarden-org.json");
const BW_CSV: &[u8] = include_bytes!("fixtures/bitwarden.csv");
const BW_ORG_CSV: &[u8] = include_bytes!("fixtures/bitwarden-org.csv");
const BW_ENCRYPTED_PBKDF2: &[u8] = include_bytes!("fixtures/bitwarden-encrypted-pbkdf2.json");
const BW_ENCRYPTED_ARGON2: &[u8] = include_bytes!("fixtures/bitwarden-encrypted-argon2.json");
const BW_RESTRICTED: &[u8] = include_bytes!("fixtures/bitwarden-restricted.json");
const BW_LARGE: &[u8] = include_bytes!("fixtures/bitwarden-large.json");
const CHROME_CSV: &[u8] = include_bytes!("fixtures/chrome.csv");
const CHROME_LARGE: &[u8] = include_bytes!("fixtures/chrome-large.csv");
const FIREFOX_CSV: &[u8] = include_bytes!("fixtures/firefox.csv");
const APPLE_CSV: &[u8] = include_bytes!("fixtures/apple.csv");
const APPLE_LEGACY: &[u8] = include_bytes!("fixtures/apple-legacy.csv");
const APPLE_ZIP: &[u8] = include_bytes!("fixtures/apple-safari.zip");

fn unlock<'a>(password: Option<&'a [u8]>, key_file: Option<&'a [u8]>) -> Unlock<'a> {
    Unlock { password, key_file }
}

fn probe() -> Unlock<'static> {
    unlock(Some(WORD), None)
}

fn value(draft: &Draft, name: &str) -> Option<String> {
    draft.changes.iter().find(|change| change.name == name).and_then(|change| change.value.clone())
}

fn protected(draft: &Draft, name: &str) -> Option<bool> {
    draft.changes.iter().find(|change| change.name == name).map(|change| change.protected)
}

fn titled<'a>(parsed: &'a Parsed, title: &str) -> &'a Draft {
    parsed
        .drafts
        .iter()
        .find(|draft| value(draft, field::TITLE).as_deref() == Some(title))
        .unwrap_or_else(|| panic!("no draft titled {title}; have {:?}", parsed.drafts.iter().map(|draft| value(draft, field::TITLE)).collect::<Vec<_>>()))
}

#[test]
fn a_huge_entry_gets_a_warning_and_does_not_stop_the_rest_of_the_import() {
    let huge_notes = "x".repeat(tessera_core::protocol::MAX_FIELD + 1);
    let document = serde_json::json!({
        "encrypted": false,
        "folders": [],
        "items": [
            { "id": "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa", "type": 2, "name": "Huge note", "notes": huge_notes, "secureNote": { "type": 0 } },
            { "id": "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb", "type": 1, "name": "Small login", "notes": "", "login": { "username": "me", "password": "pw", "uris": [] } }
        ]
    });
    let bytes = serde_json::to_vec(&document).unwrap();
    let parsed = import::read(Format::BitwardenJson, &bytes, None).unwrap();
    let huge = titled(&parsed, "Huge note");
    assert!(huge.warnings.iter().any(|warning| matches!(warning, Warning::TooLarge(title) if title == "Huge note")));
    assert!(parsed.warnings.iter().any(|warning| matches!(warning, Warning::TooLarge(_))));
    assert!(titled(&parsed, "Small login").warnings.is_empty());
    let (_dir, mut vault) = new_vault();
    let preview = vault.import_preview(&parsed).unwrap();
    let row = preview.rows.iter().find(|row| row.title == "Huge note").unwrap();
    assert!(!row.checked_by_default && row.warnings.iter().any(|warning| matches!(warning, Warning::TooLarge(_))));
    let report = vault.import_drafts(&parsed, &Placement::KeepFolders, "phone", NOW).unwrap();
    assert_eq!(report.added, 1);
    assert_eq!(titles(&mut vault), ["Small login"]);
    let (_second_dir, mut second) = new_vault();
    let choices = ImportChoices { keys: Some(vec![row.key.clone(), preview.rows.iter().find(|row| row.title == "Small login").unwrap().key.clone()]), ..ImportChoices::default() };
    let report = second.import_choices(&parsed, &Placement::KeepFolders, "phone", NOW, &choices).unwrap();
    assert_eq!(report.added, 1, "the small login is still added");
    assert_eq!(titles(&mut second), ["Small login"]);
    assert!(report.skipped.iter().any(|skipped| skipped.title == "Huge note" && skipped.reason == import::SkipReason::TooLarge));
}

#[test]
fn a_backup_with_an_oversize_entry_skips_it_without_failing_the_rest() {
    let stamp = tessera_core::clock::Stamp { millis: 1, counter: 0, device: Id([1; 16]) };
    let mut huge = tessera_core::Item::new(Id::random().unwrap(), Kind::Note, stamp);
    huge.set(field::TITLE, Some("Huge".into()), false, stamp);
    huge.set(field::NOTES, Some("x".repeat(tessera_core::protocol::MAX_FIELD + 1)), false, stamp);
    let mut small = tessera_core::Item::new(Id::random().unwrap(), Kind::Note, stamp);
    small.set(field::TITLE, Some("Small".into()), false, stamp);
    small.set(field::NOTES, Some("ok".into()), false, stamp);
    let backup = backup::Backup { items: vec![huge, small], files: Vec::new(), opaque: Vec::new(), vault: None, header_kdf: None };
    let sealed = backup::seal(&backup, VAULT_WORD, kdf(), NOW).unwrap();
    let parsed = import::read(Format::TesseraBackup, &sealed, Some(&unlock(Some(VAULT_WORD), None))).unwrap();
    assert!(titled(&parsed, "Huge").warnings.iter().any(|warning| matches!(warning, Warning::TooLarge(title) if title == "Huge")));
    assert!(titled(&parsed, "Small").warnings.is_empty());
    let (_dir, mut vault) = new_vault();
    let report = vault.import_drafts(&parsed, &Placement::KeepFolders, "phone", NOW).unwrap();
    assert_eq!(report.added, 1);
    assert_eq!(titles(&mut vault), ["Small"]);
    let (_other, mut restored) = new_vault();
    let imported = restored.import(&backup).unwrap();
    assert_eq!((imported.added, imported.skipped), (1, 1), "a direct backup import skips only the oversized entry");
    assert_eq!(titles(&mut restored), ["Small"]);
}

#[test]
fn format_detection_reads_magic_headers_and_falls_back_to_the_extension() {
    assert_eq!(import::detect("anything", KDBX), Some(Format::Kdbx));
    assert_eq!(import::detect("anything", XML), Some(Format::KeePassXml));
    assert_eq!(import::detect("anything", CSV), Some(Format::KeePassCsv));
    assert_eq!(import::detect("anything", HTML), Some(Format::KeePassHtml));
    assert_eq!(import::detect("anything", PASSKEY), Some(Format::Passkey));
    assert_eq!(import::detect("anything", b"TESSERA\x1a\x01\0\0\0{}"), Some(Format::TesseraBackup));
    assert_eq!(import::detect("backup.tessera", b"not a real backup"), Some(Format::TesseraBackup));
    assert_eq!(import::detect("db.kdbx", b""), Some(Format::Kdbx));
    assert_eq!(import::detect("dump.csv", b""), Some(Format::KeePassCsv));
    assert_eq!(import::detect("passkey.passkey", b""), Some(Format::Passkey));
    assert_eq!(import::detect("anything", OP_PUX), Some(Format::OnePassword1pux));
    assert_eq!(import::detect("anything", OP_CSV), Some(Format::OnePasswordCsv));
    assert_eq!(import::detect("anything", OP_LEGACY_CSV), Some(Format::OnePasswordCsv));
    assert_eq!(import::detect("anything", OP_PIF), Some(Format::OnePassword1pif));
    assert_eq!(import::detect("renamed.bin", OP_PUX), Some(Format::OnePassword1pux));
    assert_eq!(import::detect("renamed.bin", OP_PIF), Some(Format::OnePassword1pif));
    assert_eq!(import::detect("export.1pux", b""), Some(Format::OnePassword1pux));
    assert_eq!(import::detect("export.1pif", b""), Some(Format::OnePassword1pif));
    assert_eq!(import::detect("readme.txt", b"hello there"), None);
    assert_eq!(import::detect("", b""), None);
    assert!(import::needs_password(Format::Kdbx));
    assert!(import::needs_password(Format::TesseraBackup));
    assert!(!import::needs_password(Format::KeePassXml));
    assert!(!import::needs_password(Format::KeePassCsv));
    assert!(!import::needs_password(Format::KeePassHtml));
    assert!(!import::needs_password(Format::Passkey));
    assert!(!import::needs_password(Format::OnePassword1pux));
    assert!(!import::needs_password(Format::OnePasswordCsv));
    assert!(!import::needs_password(Format::OnePassword1pif));
    assert_eq!(Format::OnePassword1pux.source().name(), "1Password");
    assert_eq!(Format::OnePasswordCsv.source().name(), "1Password");
    assert_eq!(Format::OnePassword1pif.source().name(), "1Password");
    assert_eq!(Format::OnePassword1pux.name(), "1password 1pux");
}

#[test]
fn every_kdbx_version_cipher_kdf_and_key_file_opens() {
    for bytes in [KDBX, KDBX_ARGON2ID, KDBX_CHACHA, KDBX_TWOFISH, KDBX_AESKDF, KDBX31] {
        let parsed = import::read(Format::Kdbx, bytes, Some(&probe())).unwrap();
        assert_eq!(parsed.format, Format::Kdbx);
        assert_eq!(parsed.drafts.len(), 20);
        assert_eq!(parsed.skipped, []);
        assert!(parsed.drafts.iter().any(|draft| draft.recycle && value(draft, field::TITLE).as_deref() == Some("Recycled")));
    }
    let keyed = import::read(Format::Kdbx, KDBX_KEYFILE, Some(&unlock(Some(WORD), Some(KEYFILE)))).unwrap();
    assert_eq!(keyed.drafts.len(), 20);
    assert!(matches!(import::read(Format::Kdbx, KDBX_KEYFILE, Some(&unlock(None, Some(KEYFILE)))), Err(Error::WrongPassword)));
    assert!(matches!(import::read(Format::Kdbx, KDBX_KEYFILE, Some(&unlock(Some(WORD), None))), Err(Error::WrongPassword)));
    assert!(matches!(import::read(Format::Kdbx, KDBX_KEYFILE, Some(&unlock(Some(WORD), Some(b"wrong key file")))), Err(Error::WrongPassword)));
}

#[test]
fn kdbx_keeps_everything_the_mapping_promises() {
    let parsed = import::read(Format::Kdbx, KDBX, Some(&probe())).unwrap();
    let mail = titled(&parsed, "Mail");
    assert_eq!(mail.kind, Kind::Login);
    assert_eq!(value(mail, field::USERNAME).as_deref(), Some("me@example.com"));
    assert_eq!(value(mail, field::PASSWORD).as_deref(), Some("correct-horse-1"));
    assert_eq!(protected(mail, field::PASSWORD), Some(true));
    assert_eq!(value(mail, field::URLS).as_deref(), Some("https://example.com"));
    assert_eq!(value(mail, field::NOTES).as_deref(), Some("Mail notes\nsecond line"));
    let totp = value(mail, field::TOTP).unwrap();
    assert!(totp.starts_with("otpauth://totp/") && totp.contains("JBSWY3DPEHPK3PXP"), "{totp}");
    assert_eq!(protected(mail, field::TOTP), Some(true));
    assert_eq!(value(mail, "custom.Recovery codes").as_deref(), Some("abc 123"));
    assert_eq!(protected(mail, "custom.Recovery codes"), Some(false));
    assert_eq!(value(mail, "custom.Backup codes").as_deref(), Some("xyz 789"));
    assert_eq!(protected(mail, "custom.Backup codes"), Some(true));
    assert!(parsed.warnings.iter().any(|warning| matches!(warning, Warning::Lost { title, what: Lost::Tags } if title == "Mail")));

    let shop = titled(&parsed, "Shop");
    assert_eq!(value(shop, field::URLS).as_deref(), Some("https://shop.example.com\nhttps://shop.example.com/cart\nhttps://shop.example.com/sale"));

    let note = titled(&parsed, "Note");
    assert_eq!(note.kind, Kind::Note);
    assert_eq!(value(note, field::NOTES).as_deref(), Some("Just a note, no login here"));

    assert_eq!(titled(&parsed, "Git").group.as_deref(), Some("Work"));
    assert_eq!(titled(&parsed, "Server").group.as_deref(), Some("Work / Servers"));

    let passkey = titled(&parsed, "Passkey");
    assert_eq!(value(passkey, field::PASSKEY_RP).as_deref(), Some("pass.example.com"));
    assert_eq!(value(passkey, field::PASSKEY_ID).as_deref(), Some("yrzFJ5lw"));
    assert_eq!(value(passkey, field::PASSKEY_USER).as_deref(), Some("dXNlcg"));
    assert_eq!(value(passkey, field::PASSKEY_NAME).as_deref(), Some("pass@example.com"));
    let key = value(passkey, field::PASSKEY_KEY).unwrap();
    assert_eq!(protected(passkey, field::PASSKEY_KEY), Some(true));
    let der = URL_SAFE_NO_PAD.decode(key.trim_end_matches('=')).unwrap();
    let pem = include_str!("fixtures/keepassxc.passkey");
    let pem_value: serde_json::Value = serde_json::from_str(pem).unwrap();
    let body: String = pem_value["privateKey"].as_str().unwrap().lines().filter(|line| !line.starts_with('-')).collect();
    assert_eq!(der, STANDARD.decode(body.as_bytes()).unwrap());

    let steam = titled(&parsed, "Steam");
    assert!(value(steam, field::TOTP).is_some(), "the engine understands steam codes");
    let hotp = titled(&parsed, "HOTP");
    assert_eq!(value(hotp, "custom.TOTP").as_deref(), Some("otpauth://hotp/HOTP:me?secret=JBSWY3DPEHPK3PXP&counter=0"));
    assert_eq!(protected(hotp, "custom.TOTP"), Some(true));
    assert!(parsed.warnings.iter().any(|warning| matches!(warning, Warning::Totp(title) if title == "HOTP")));

    assert_eq!(titled(&parsed, "Parol 日本語").kind, Kind::Login);
    let quotes = titled(&parsed, "Quotes");
    assert_eq!(value(quotes, field::PASSWORD).as_deref(), Some("p\"q,r\ns"));
    assert_eq!(value(quotes, field::NOTES).as_deref(), Some("has \"quotes\", commas, and\nnew lines"));

    let card = titled(&parsed, "Card");
    assert_eq!(card.kind, Kind::Card);
    assert_eq!(value(card, field::CARD_HOLDER).as_deref(), Some("A Rybalko"));
    assert_eq!(value(card, field::CARD_NUMBER).as_deref(), Some("4111111111111111"));
    assert_eq!(protected(card, field::CARD_NUMBER), Some(true));

    assert_eq!(value(titled(&parsed, "me"), field::PASSWORD).as_deref(), Some("correct-horse-15"));
    assert!(parsed.warnings.iter().any(|warning| matches!(warning, Warning::Expired(title) if title == "Expired")));
    assert!(parsed.warnings.iter().any(|warning| matches!(warning, Warning::Lost { title, what: Lost::Attachments } if title == "Attachment")));
    assert!(parsed.warnings.iter().any(|warning| matches!(warning, Warning::Lost { title, what: Lost::History } if title == "History")));
    assert!(parsed.warnings.iter().any(|warning| matches!(warning, Warning::Lost { title, what: Lost::Icons } if title == "Icon")));
}

#[test]
fn xml_keeps_fields_entities_and_groups() {
    let parsed = import::read(Format::KeePassXml, XML, None).unwrap();
    assert_eq!(parsed.format, Format::KeePassXml);
    assert_eq!(parsed.drafts.len(), 20);
    assert!(parsed.drafts.iter().any(|draft| draft.recycle && value(draft, field::TITLE).as_deref() == Some("Recycled")));
    let mail = titled(&parsed, "Mail");
    assert_eq!(value(mail, field::PASSWORD).as_deref(), Some("correct-horse-1"));
    assert_eq!(protected(mail, field::PASSWORD), Some(true));
    assert_eq!(value(mail, field::NOTES).as_deref(), Some("Mail notes\nsecond line"));
    let totp = value(mail, field::TOTP).unwrap();
    assert!(totp.contains("secret=JBSWY3DPEHPK3PXP") && totp.contains("issuer=Mail"), "entities are decoded: {totp}");
    assert_eq!(value(mail, "custom.Backup codes").as_deref(), Some("xyz 789"));
    assert_eq!(protected(mail, "custom.Backup codes"), Some(true));
    assert_eq!(titled(&parsed, "Server").group.as_deref(), Some("Work / Servers"));
    let passkey = titled(&parsed, "Passkey");
    assert!(value(passkey, field::PASSKEY_KEY).is_some());
    assert_eq!(titled(&parsed, "Card").kind, Kind::Card);
    assert!(parsed.warnings.iter().any(|warning| matches!(warning, Warning::Expired(title) if title == "Expired")));
}

#[test]
fn exports_written_on_windows_read_like_the_same_exports_from_linux() {
    let files = [
        (Format::KeePassCsv, CSV),
        (Format::KeePassXml, XML),
        (Format::KeePassHtml, HTML),
        (Format::OnePasswordCsv, OP_CSV),
        (Format::BitwardenCsv, BW_CSV),
        (Format::ChromeCsv, CHROME_CSV),
        (Format::AppleCsv, APPLE_CSV),
    ];
    for (format, file) in files {
        let text = String::from_utf8(file.to_vec()).unwrap();
        assert!(!text.contains('\r'));
        let expected = import::read(format, file, None).unwrap();
        let parsed = import::read(format, text.replace('\n', "\r\n").as_bytes(), None).unwrap();
        assert_eq!(parsed.drafts.len(), expected.drafts.len(), "{format:?}");
        for (draft, expected) in parsed.drafts.iter().zip(&expected.drafts) {
            for (change, expected) in draft.changes.iter().zip(&expected.changes) {
                let value = change.value.as_deref().map(|value| if change.name == field::PASSWORD { value.replace("\r\n", "\n") } else { value.to_owned() });
                assert_eq!((&change.name, value), (&expected.name, expected.value.clone()), "{format:?}");
            }
        }
    }
}

#[test]
fn csv_reads_ten_columns_with_quotes_and_line_breaks() {
    let parsed = import::read(Format::KeePassCsv, CSV, None).unwrap();
    assert_eq!(parsed.format, Format::KeePassCsv);
    assert_eq!(parsed.drafts.len(), 20);
    assert!(parsed.drafts.iter().any(|draft| draft.recycle && value(draft, field::TITLE).as_deref() == Some("Recycled")));
    let quotes = titled(&parsed, "Quotes");
    assert_eq!(value(quotes, field::PASSWORD).as_deref(), Some("p\"q,r\ns"));
    assert_eq!(value(quotes, field::NOTES).as_deref(), Some("has \"quotes\", commas, and\nnew lines"));
    assert_eq!(titled(&parsed, "Git").group.as_deref(), Some("Work"));
    assert_eq!(titled(&parsed, "Server").group.as_deref(), Some("Work / Servers"));
    assert_eq!(value(titled(&parsed, "Parol 日本語"), field::TITLE).as_deref(), Some("Parol 日本語"));
    assert_eq!(value(titled(&parsed, "Mail"), field::TOTP).as_deref().map(|value| value.starts_with("otpauth://totp/")), Some(true));
    assert!(parsed.warnings.iter().any(|warning| matches!(warning, Warning::Lost { title, what: Lost::Icons } if title == "Icon")));
}

#[test]
fn html_reads_entries_groups_and_table_cells() {
    let parsed = import::read(Format::KeePassHtml, HTML, None).unwrap();
    assert_eq!(parsed.format, Format::KeePassHtml);
    assert_eq!(parsed.drafts.len(), 19);
    let mail = titled(&parsed, "Mail");
    assert_eq!(value(mail, field::USERNAME).as_deref(), Some("me@example.com"));
    assert_eq!(value(mail, field::PASSWORD).as_deref(), Some("correct-horse-1"));
    assert_eq!(value(mail, field::URLS).as_deref(), Some("https://example.com"));
    assert_eq!(value(mail, field::NOTES).as_deref(), Some("Mail notes\nsecond line"));
    assert_eq!(value(mail, "custom.Backup codes").as_deref(), Some("xyz 789"));
    let quotes = titled(&parsed, "Quotes");
    assert_eq!(value(quotes, field::PASSWORD).as_deref(), Some("p\"q,r\ns"));
    assert_eq!(titled(&parsed, "Server").group.as_deref(), Some("Work / Servers"));
}

#[test]
fn a_passkey_file_becomes_a_login_with_a_passkey() {
    let parsed = import::read(Format::Passkey, PASSKEY, None).unwrap();
    assert_eq!(parsed.format, Format::Passkey);
    assert_eq!(parsed.drafts.len(), 1);
    let draft = &parsed.drafts[0];
    assert_eq!(draft.kind, Kind::Login);
    assert_eq!(value(draft, field::TITLE).as_deref(), Some("example.org"));
    assert_eq!(value(draft, field::USERNAME).as_deref(), Some("passkey-user"));
    assert_eq!(value(draft, field::URLS).as_deref(), Some("https://example.org/login"));
    assert_eq!(value(draft, field::PASSKEY_RP).as_deref(), Some("example.org"));
    assert_eq!(value(draft, field::PASSKEY_ID).as_deref(), Some("cHJvYmUtaWQ"));
    assert_eq!(value(draft, field::PASSKEY_USER).as_deref(), Some("cHJvYmUtdXNlcg"));
    assert_eq!(value(draft, field::PASSKEY_NAME).as_deref(), Some("passkey-user"));
    let key = value(draft, field::PASSKEY_KEY).unwrap();
    let der = URL_SAFE_NO_PAD.decode(key.trim_end_matches('=')).unwrap();
    assert_eq!(der, STANDARD.decode(body_of_passkey_fixture().as_bytes()).unwrap());
}

#[test]
fn first_start_keeps_each_sources_folders_as_groups_and_leaves_unfiled_entries_in_general() {
    type RowCase<'a> = (Format, &'a [u8], Option<&'a [u8]>, &'a str, &'a str, &'a [&'a str]);
    let cases: Vec<RowCase> = vec![
        (Format::Kdbx, KDBX, Some(WORD), "Server", "Work / Servers", &["Work", "Work / Servers"]),
        (Format::KeePassXml, XML, None, "Server", "Work / Servers", &["Work", "Work / Servers"]),
        (Format::KeePassCsv, CSV, None, "Server", "Work / Servers", &["Work", "Work / Servers"]),
        (Format::KeePassHtml, HTML, None, "Server", "Work / Servers", &["Work", "Work / Servers"]),
        (Format::BitwardenJson, BW_JSON, None, "Mail — Josué 📧", "Work", &["Work", "Личное"]),
        (Format::BitwardenCsv, BW_CSV, None, "Twitter", "Work", &["Work", "Личное"]),
        (Format::OnePassword1pux, OP_PUX, None, "Mail", "Personal", &["Personal", "Work"]),
        (Format::OnePassword1pif, OP_PIF, None, "Mail", "Work", &["Work"]),
    ];
    for (format, bytes, password, title, nested, expected) in cases {
        let parsed = import::read(format, bytes, Some(&Unlock { password, key_file: None })).unwrap();
        let (_dir, mut vault) = new_vault();
        let report = vault.import_drafts(&parsed, &Placement::KeepFolders, "phone", NOW).unwrap();
        let groups: Vec<String> = vault.groups().unwrap().into_iter().map(|group| group.name).collect();
        for wanted in expected {
            assert!(groups.iter().any(|group| group == wanted), "{format:?} groups {groups:?} miss {wanted}");
        }
        assert!(groups.iter().all(|group| !group.contains('/') || group.contains(" / ")), "{format:?} groups {groups:?}");
        let server_group = vault.groups().unwrap().into_iter().find(|group| group.name == nested).map(|group| group.id);
        let entry_group = vault
            .entries()
            .unwrap()
            .into_iter()
            .find(|entry| entry.value(field::TITLE) == Some(title))
            .and_then(|entry| entry.group());
        assert_eq!(entry_group, server_group, "{format:?} {title} keeps {nested}");
        let unfiled = vault.entries().unwrap().into_iter().find(|entry| entry.value(field::TITLE) == Some("Bare login"));
        if let Some(entry) = unfiled {
            assert_eq!(entry.group(), None, "{format:?} unfiled entries stay in General");
        }
        let used = vault.entries().unwrap().iter().filter_map(|entry| entry.group()).collect::<std::collections::BTreeSet<_>>().len();
        assert_eq!(report.groups, used, "{format:?} counts the groups that received entries");
    }
}

#[test]
fn import_report_counts_weak_and_reused_imported_passwords() {
    let input = parsed(
        Format::KeePassXml,
        vec![
            draft(Kind::Login, None, "Weak", "user", "123456"),
            draft(Kind::Login, None, "Same one", "a", "G7!vQ2#mZ9@kL4$pX8&rT1"),
            draft(Kind::Login, None, "Same two", "b", "G7!vQ2#mZ9@kL4$pX8&rT1"),
            draft(Kind::Note, None, "Note", "", ""),
        ],
    );
    let (_dir, mut vault) = new_vault();
    let report = vault.import_drafts(&input, &Placement::KeepFolders, "phone", NOW).unwrap();
    assert_eq!(report.added, 4);
    assert_eq!(report.groups, 0);
    assert!(report.weak >= 1, "123456 is weak: {}", report.weak);
    assert_eq!(report.reused, 2, "both logins share their password");
    let (_dir2, mut clean) = new_vault();
    let clean_report = clean
        .import_drafts(&parsed(Format::KeePassXml, vec![draft(Kind::Login, None, "Strong", "user", "G7!vQ2#mZ9@kL4$pX8&rT1")]), &Placement::KeepFolders, "phone", NOW)
        .unwrap();
    assert_eq!((clean_report.weak, clean_report.reused), (0, 0));
}

#[test]
fn import_report_names_the_imported_entries_and_the_groups() {
    let (_dir, mut vault) = new_vault();
    let input = parsed(
        Format::KeePassXml,
        vec![
            draft(Kind::Login, Some("Work"), "Mail", "me@example.com", "G7!vQ2#mZ9@kL4$pX8&rT1"),
            draft(Kind::Login, Some("Home"), "Bank", "person", "G7!vQ2#mZ9@kL4$pX8&rT2"),
        ],
    );
    let report = vault.import_drafts(&input, &Placement::KeepFolders, "phone", NOW).unwrap();
    assert_eq!(report.imported.len(), 2);
    let mut entries: Vec<(&str, &str, &str)> = report.imported.iter().map(|entry| (entry.title.as_str(), entry.group.as_str(), entry.outcome.as_str())).collect();
    entries.sort();
    assert_eq!(entries, vec![("Bank", "Home", "new"), ("Mail", "Work", "new")]);
    assert_eq!(report.group_names, vec!["Home".to_owned(), "Work".to_owned()]);
    assert_eq!(report.created_group_names, vec!["Home".to_owned(), "Work".to_owned()]);
    let stored: Vec<Id> = vault.entries().unwrap().iter().map(|item| item.id).collect();
    assert!(report.imported.iter().all(|entry| stored.contains(&entry.id)));

    let keys = vec!["test:Mail:me@example.com".to_owned(), "test:Bank:person".to_owned()];
    let choices = ImportChoices { keys: Some(keys), conflicts: Default::default(), default_conflict: ConflictChoice::KeepBoth };
    let again = vault.import_choices(&input, &Placement::KeepFolders, "phone", NOW, &choices).unwrap();
    assert_eq!(again.copied, 2);
    assert!(again.imported.iter().all(|entry| entry.outcome == "copied"), "{:?}", again.imported);
    assert!(again.imported.iter().any(|entry| entry.title == "Mail (KeePassXC)"), "{:?}", again.imported);
    assert!(again.created_group_names.is_empty());
}

#[test]
fn a_tessera_backup_is_read_as_drafts_and_keeps_the_backup_for_merging() {
    let directory = TempDir::new().unwrap();
    let mut vault = Vault::create(&directory.path().join("replica.db"), VAULT_WORD, kdf()).unwrap();
    let work = vault.create_group("Work").unwrap();
    let mail = vault.create_item(Kind::Login, &[Change::set(field::TITLE, "Mail"), Change::set(field::USERNAME, "me@example.com"), Change::secret(field::PASSWORD, "secret")]).unwrap();
    vault.move_to(mail, Some(work)).unwrap();
    vault.create_item(Kind::Note, &[Change::set(field::TITLE, "Note"), Change::set(field::NOTES, "text")]).unwrap();
    let bytes = vault.backup(VAULT_WORD, kdf(), NOW).unwrap();
    assert_eq!(import::detect("backup.tessera", &bytes), Some(Format::TesseraBackup));
    let parsed = import::read(Format::TesseraBackup, &bytes, Some(&unlock(Some(VAULT_WORD), None))).unwrap();
    assert_eq!(parsed.drafts.len(), 2);
    assert!(parsed.backup.is_some());
    let mail_draft = titled(&parsed, "Mail");
    assert_eq!(mail_draft.group.as_deref(), Some("Work"));
    assert_eq!(value(mail_draft, field::PASSWORD).as_deref(), Some("secret"));
    assert!(matches!(import::read(Format::TesseraBackup, &bytes, Some(&unlock(Some(b"wrong"), None))), Err(Error::WrongPassword)));
    assert!(matches!(import::read(Format::TesseraBackup, &bytes, None), Err(Error::Invalid(_))));
    let mut damaged = bytes.clone();
    *damaged.last_mut().unwrap() ^= 1;
    assert!(matches!(import::read(Format::TesseraBackup, &damaged, Some(&unlock(Some(VAULT_WORD), None))), Err(Error::Corrupt)));
    assert!(matches!(
        import::read(Format::TesseraBackup, &bytes[..bytes.len() - 100], Some(&unlock(Some(VAULT_WORD), None))),
        Err(Error::Corrupt)
    ));
    assert!(matches!(
        import::read(Format::TesseraBackup, &bytes[..bytes.len() - 100], Some(&unlock(Some(b"wrong"), None))),
        Err(Error::WrongPassword)
    ));
}

#[test]
fn wrong_passwords_missing_secrets_and_broken_files_are_reported() {
    assert!(matches!(import::read(Format::Kdbx, KDBX, Some(&unlock(Some(b"wrong-pass"), None))), Err(Error::WrongPassword)));
    assert!(matches!(import::read(Format::Kdbx, KDBX, None), Err(Error::Invalid(_))));
    assert!(matches!(import::read(Format::Kdbx, KDBX, Some(&unlock(None, None))), Err(Error::Invalid(_))));
    assert!(matches!(import::read(Format::Kdbx, &KDBX[..KDBX.len() / 2], Some(&probe())), Err(Error::Corrupt | Error::Invalid(_))));
    for format in [
        Format::KeePassXml,
        Format::KeePassCsv,
        Format::KeePassHtml,
        Format::Passkey,
        Format::OnePassword1pux,
        Format::OnePasswordCsv,
        Format::OnePassword1pif,
        Format::ChromeCsv,
        Format::FirefoxCsv,
        Format::AppleCsv,
    ] {
        assert!(import::read(format, b"definitely not that kind of file", None).is_err(), "{format:?}");
        assert!(import::read(format, &[0xff, 0xfe, 0x00, 0x01], None).is_err(), "{format:?}");
    }
    assert!(import::read(Format::KeePassXml, b"<?xml version=\"1.0\"?><KeePassFile>", None).is_err());
    assert!(import::read(Format::KeePassCsv, b"\"Group\",\"Title\"\n", None).is_err());
}

#[test]
fn sizes_and_entry_counts_have_limits() {
    let huge = vec![b' '; import::MAX_FILE + 1];
    assert!(matches!(import::read(Format::KeePassXml, &huge, None), Err(Error::Invalid(message)) if message.contains("larger")));
    let mut csv = String::from("\"Group\",\"Title\",\"Username\",\"Password\",\"URL\",\"Notes\",\"TOTP\",\"Icon\",\"Last Modified\",\"Created\"\n");
    for index in 0..=import::MAX_ENTRIES {
        csv.push_str(&format!("\"P\",\"T{index}\",\"u\",\"p\",\"\",\"\",\"\",\"0\",\"\",\"\"\n"));
    }
    assert!(matches!(import::read(Format::KeePassCsv, csv.as_bytes(), None), Err(Error::Invalid(message)) if message.contains("more than")));
}

proptest! {
    #[test]
    fn arbitrary_bytes_never_panic(data in prop::collection::vec(any::<u8>(), 0..2048)) {
        let formats = [
            Format::TesseraBackup,
            Format::Kdbx,
            Format::KeePassXml,
            Format::KeePassCsv,
            Format::KeePassHtml,
            Format::Passkey,
            Format::OnePassword1pux,
            Format::OnePasswordCsv,
            Format::OnePassword1pif,
            Format::ChromeCsv,
            Format::FirefoxCsv,
            Format::AppleCsv,
        ];
        let _ = import::detect("file.bin", &data);
        for format in formats {
            let secret = Unlock { password: Some(b"x"), key_file: None };
            let _ = import::read(format, &data, Some(&secret));
        }
    }
}

fn kdf() -> KdfParams {
    KdfParams::with_cost(KdfParams::MIN_MEMORY_KIB, KdfParams::MIN_ITERATIONS, 1).unwrap()
}

fn new_vault() -> (TempDir, Vault) {
    let directory = TempDir::new().unwrap();
    let vault = Vault::create(&directory.path().join("replica.db"), VAULT_WORD, kdf()).unwrap();
    (directory, vault)
}

fn parsed(format: Format, drafts: Vec<Draft>) -> Parsed {
    Parsed { format, drafts, skipped: Vec::new(), warnings: Vec::new(), backup: None }
}

fn draft(kind: Kind, group: Option<&str>, title: &str, username: &str, password: &str) -> Draft {
    let mut changes = vec![Change::set(field::TITLE, title)];
    if kind == Kind::Login {
        changes.push(Change::set(field::USERNAME, username));
    }
    if !password.is_empty() {
        changes.push(Change::secret(field::PASSWORD, password));
    }
    Draft { key: format!("test:{title}:{username}"), kind, group: group.map(str::to_owned), changes, recycle: false, expired: false, warnings: Vec::new() }
}

fn titles(vault: &mut Vault) -> Vec<String> {
    let mut titles: Vec<String> = vault.entries().unwrap().iter().map(|item| item.value(field::TITLE).unwrap_or_default().to_owned()).collect();
    titles.sort();
    titles
}

#[test]
fn every_placement_puts_entries_where_it_says() {
    let (_dir, mut vault) = new_vault();
    let existing = vault.create_group("Work").unwrap();
    let input = parsed(
        Format::KeePassXml,
        vec![
            draft(Kind::Login, Some("Work"), "Git", "git@example.com", "pass-1"),
            draft(Kind::Login, Some("Work / Servers"), "Server", "root", "pass-2"),
            draft(Kind::Note, None, "Scratch", "", "note"),
        ],
    );

    let report = vault.import_drafts(&input, &Placement::KeepFolders, "phone", NOW).unwrap();
    assert_eq!(report.added, 3);
    let groups: Vec<String> = vault.groups().unwrap().into_iter().map(|group| group.name).collect();
    assert_eq!(groups, ["Work", "Work / Servers"]);
    let server_group = vault.groups().unwrap().into_iter().find(|group| group.name == "Work / Servers").unwrap();
    let server = vault.entries().unwrap().into_iter().find(|item| item.value(field::TITLE) == Some("Server")).unwrap().clone();
    assert_eq!(server.group(), Some(server_group.id));
    assert_eq!(vault.groups().unwrap().iter().filter(|group| group.name == "Work").count(), 1);
    let _ = existing;
    let activity = vault.activity().unwrap();
    assert_eq!(activity.len(), 1);
    assert_eq!(activity[0].id, report.activity);
    assert_eq!(activity[0].placement, "folders");
    assert_eq!(activity[0].entries.len(), 3);
    assert_eq!(activity[0].groups.len(), 1, "only the newly created group is listed");

    let (_dir2, mut target) = new_vault();
    let report = target.import_drafts(&input, &Placement::Group("KeePassXC".into()), "desktop", NOW).unwrap();
    assert_eq!(report.added, 3);
    let keepass = target.groups().unwrap().into_iter().find(|group| group.name == "KeePassXC").unwrap();
    assert_eq!(keepass.count, 3);
    for entry in target.entries().unwrap() {
        assert_eq!(entry.group(), Some(keepass.id));
    }
    assert_eq!(target.activity().unwrap()[0].placement, "group KeePassXC");

    let (_dir3, mut plain) = new_vault();
    plain.import_drafts(&input, &Placement::General, "desktop", NOW).unwrap();
    assert!(plain.groups().unwrap().is_empty());
    assert!(plain.entries().unwrap().iter().all(|entry| entry.group().is_none()));
    assert_eq!(plain.activity().unwrap()[0].placement, "no group");
    let (_dir4, mut fresh) = new_vault();
    assert!(matches!(fresh.import_drafts(&input, &Placement::Group("bad/name".into()), "desktop", NOW), Err(Error::Invalid(_))));
}

#[test]
fn exact_copies_are_skipped_and_name_clashes_are_renamed_without_touching_existing_entries() {
    let (_dir, mut vault) = new_vault();
    let existing = vault
        .create_item(
            Kind::Login,
            &[
                Change::set(field::TITLE, "Mail"),
                Change::set(field::USERNAME, "me@example.com"),
                Change::secret(field::PASSWORD, "original"),
            ],
        )
        .unwrap();

    let same = parsed(Format::KeePassXml, vec![draft(Kind::Login, None, "Mail", "me@example.com", "different")]);
    let report = vault.import_drafts(&same, &Placement::General, "phone", NOW).unwrap();
    assert_eq!((report.added, report.copied, report.duplicates, report.renamed), (0, 1, 0, 1));
    assert_eq!(vault.item(existing).unwrap().value(field::PASSWORD), Some("original"), "the existing entry is untouched");
    assert_eq!(titles(&mut vault), ["Mail", "Mail (KeePassXC)"]);

    let second = parsed(Format::KeePassXml, vec![draft(Kind::Login, None, "Mail", "me@example.com", "another")]);
    let report = vault.import_drafts(&second, &Placement::General, "phone", NOW).unwrap();
    assert_eq!((report.added, report.copied, report.duplicates, report.renamed), (0, 1, 0, 1));
    assert_eq!(titles(&mut vault), ["Mail", "Mail (KeePassXC 2)", "Mail (KeePassXC)"]);

    let copies = parsed(
        Format::KeePassXml,
        vec![
            draft(Kind::Login, None, "Shop", "buyer", "one"),
            draft(Kind::Login, None, "Shop", "buyer", "one"),
        ],
    );
    let report = vault.import_drafts(&copies, &Placement::General, "phone", NOW).unwrap();
    assert_eq!((report.added, report.duplicates, report.renamed), (1, 1, 0));
    let report = vault.import_drafts(&copies, &Placement::General, "phone", NOW).unwrap();
    assert_eq!((report.added, report.duplicates, report.renamed), (0, 2, 0));
    let activity = vault.activity().unwrap();
    assert_eq!(activity[0].outcome, "0 added, 0 replaced, 0 copied, 0 updated, 0 skipped, 2 copies skipped, 0 left in recycle bin");
}

#[test]
fn a_bad_draft_rolls_the_whole_import_back() {
    let (_dir, mut vault) = new_vault();
    let mut bad = draft(Kind::Login, None, "Good", "user", "pass");
    bad.changes.push(Change::set("not.a.field", "value"));
    let input = parsed(Format::KeePassXml, vec![draft(Kind::Login, None, "Fine", "user", "pass"), bad]);
    assert!(vault.import_drafts(&input, &Placement::General, "phone", NOW).is_err());
    assert!(vault.entries().unwrap().is_empty());
    assert!(vault.groups().unwrap().is_empty());
    assert!(vault.activity().unwrap().is_empty());
}

#[test]
fn undo_trashes_what_was_imported_removes_empty_groups_and_is_idempotent() {
    let (_dir, mut vault) = new_vault();
    let existing_group = vault.create_group("Work").unwrap();
    let existing = vault.create_item(Kind::Login, &[Change::set(field::TITLE, "Existing"), Change::set(field::USERNAME, "me")]).unwrap();
    vault.move_to(existing, Some(existing_group)).unwrap();
    let input = parsed(
        Format::KeePassXml,
        vec![
            draft(Kind::Login, Some("Work"), "Git", "git@example.com", "pass-1"),
            draft(Kind::Login, Some("Fresh"), "Fresh login", "user", "pass-2"),
            draft(Kind::Note, None, "Note", "", "text"),
        ],
    );
    let report = vault.import_drafts(&input, &Placement::KeepFolders, "phone", NOW).unwrap();
    let git = vault.entries().unwrap().into_iter().find(|item| item.value(field::TITLE) == Some("Git")).unwrap().id;
    let fresh = vault.entries().unwrap().into_iter().find(|item| item.value(field::TITLE) == Some("Fresh login")).unwrap().id;
    vault.update(fresh, &[Change::set(field::TITLE, "Fresh login edited")]).unwrap();

    let preview = vault.undo_preview(report.activity).unwrap();
    assert_eq!(preview, UndoPreview { entries: 3, edited: 1, restored: 0, groups: vec!["Fresh".to_owned()], undone: false });

    assert_eq!(vault.undo_import(report.activity).unwrap(), 3);
    assert!(vault.trashed().unwrap().iter().any(|item| item.id == git));
    assert!(vault.trashed().unwrap().iter().any(|item| item.id == fresh));
    assert!(vault.item(existing).is_ok(), "entries outside the import stay");
    let groups: Vec<String> = vault.groups().unwrap().into_iter().map(|group| group.name).collect();
    assert_eq!(groups, ["Work"], "the created empty group is gone, the reused one stays");
    let activity = vault.activity().unwrap();
    assert!(activity[0].undone.is_some());
    assert_eq!(activity[0].edited, Some(1));
    assert!(vault.undo_preview(report.activity).unwrap().undone);
    assert_eq!(vault.undo_import(report.activity).unwrap(), 0);
    assert!(matches!(vault.undo_import(Id([9; 16])), Err(Error::NotFound)));
}

#[test]
fn a_large_import_arrives_whole_and_is_undone_whole() {
    let (_dir, mut vault) = new_vault();
    let drafts = (0..2500).map(|index| draft(Kind::Login, None, &format!("Site {index}"), &format!("user{index}"), &format!("pass-{index}"))).collect();
    let report = vault.import_drafts(&parsed(Format::KeePassXml, drafts), &Placement::General, "desktop", NOW).unwrap();
    assert_eq!(report.added, 2500);
    assert_eq!(vault.activity().unwrap()[0].entries.len(), 2500);
    assert_eq!(vault.undo_import(report.activity).unwrap(), 2500);
    assert!(vault.entries().unwrap().is_empty());
}

#[test]
fn undo_keeps_a_group_that_still_has_other_entries() {
    let (_dir, mut vault) = new_vault();
    let work = vault.create_group("Work").unwrap();
    let report = vault.import_drafts(&parsed(Format::KeePassXml, vec![draft(Kind::Login, Some("Work"), "Git", "git", "pass")]), &Placement::KeepFolders, "phone", NOW).unwrap();
    assert_eq!(report.added, 1);
    let after = vault
        .import_drafts(&parsed(Format::KeePassXml, vec![draft(Kind::Login, Some("Work"), "Own", "own", "pass")]), &Placement::KeepFolders, "phone", NOW)
        .unwrap();
    let _ = after;
    let groups: Vec<String> = vault.groups().unwrap().into_iter().map(|group| group.name).collect();
    assert_eq!(groups, ["Work"]);
    vault.undo_import(report.activity).unwrap();
    assert_eq!(vault.groups().unwrap().into_iter().find(|group| group.name == "Work").map(|group| group.id), Some(work));
}

#[test]
fn a_backup_import_lists_added_ids_and_undoes_only_them() {
    let (_old, mut source) = new_vault();
    let mail = source
        .create_item(Kind::Login, &[Change::set(field::TITLE, "Mail"), Change::set(field::USERNAME, "me@example.com"), Change::secret(field::PASSWORD, "old")])
        .unwrap();
    let sealed = source.backup(VAULT_WORD, kdf(), NOW).unwrap();
    let (_dir, mut target) = new_vault();
    let existing = target.import(&backup::open(&sealed, VAULT_WORD).unwrap().1).unwrap();
    assert_eq!(existing.added, 1);
    let parsed_once = import::read(Format::TesseraBackup, &sealed, Some(&unlock(Some(VAULT_WORD), None))).unwrap();
    let repeat = target.import_drafts(&parsed_once, &Placement::KeepFolders, "desktop", NOW).unwrap();
    assert_eq!((repeat.added, repeat.duplicates), (0, 1), "an identical backup changes nothing");
    target.update(mail, &[Change::set(field::TITLE, "Mail renamed on target")]).unwrap();
    source.update(mail, &[Change::secret(field::PASSWORD, "newer")]).unwrap();
    let sealed = source.backup(VAULT_WORD, kdf(), NOW).unwrap();
    let merged = target.import_drafts(&import::read(Format::TesseraBackup, &sealed, Some(&unlock(Some(VAULT_WORD), None))).unwrap(), &Placement::KeepFolders, "desktop", NOW).unwrap();
    assert_eq!(merged.added, 0);
    assert_eq!(merged.duplicates, 0);
    assert_eq!(target.item(mail).unwrap().value(field::PASSWORD), Some("newer"), "matching ids merge");
    let activity = target.activity().unwrap();
    assert_eq!(activity[0].id, merged.activity);
    assert_eq!(activity[0].merged, 1);
    assert_eq!(activity[0].entries.len(), 0, "a merged entry is not undone");

    let (_dir2, mut fresh) = new_vault();
    let report = fresh.import_drafts(&parsed_once, &Placement::KeepFolders, "desktop", NOW).unwrap();
    assert_eq!(report.added, 1);
    let added = fresh.entries().unwrap()[0].id;
    assert_eq!(fresh.activity().unwrap()[0].entries, [added]);
    assert_eq!(fresh.undo_import(report.activity).unwrap(), 1);
    assert!(fresh.entries().unwrap().is_empty());
    assert_eq!(fresh.trashed().unwrap().iter().map(|item| item.id).collect::<Vec<_>>(), [added]);
}

#[test]
fn importing_a_tessera_backup_keeps_note_options() {
    let (_old, mut source) = new_vault();
    source.create_item(Kind::Note, &[Change::set(field::TITLE, "Plan"), Change::set(field::NOTES, "# Trip\n- tickets")]).unwrap();
    let sealed = source.backup(VAULT_WORD, kdf(), NOW).unwrap();
    let parsed = import::read(Format::TesseraBackup, &sealed, Some(&unlock(Some(VAULT_WORD), None))).unwrap();

    let (_dir, mut fresh) = new_vault();
    fresh.import_drafts(&parsed, &Placement::KeepFolders, "phone", NOW).unwrap();
    let imported = fresh.entries().unwrap()[0].id;
    assert!(fresh.item(imported).unwrap().markdown(), "a new copy from a backup keeps the option");

    let (_dir2, mut existing) = new_vault();
    let ours = existing
        .create_item(Kind::Note, &[Change::set(field::TITLE, "Plan"), Change::set(field::NOTES, "different words")])
        .unwrap();
    assert!(!existing.item(ours).unwrap().has_option("option.markdown"));
    let preview = existing.import_preview(&parsed).unwrap();
    let key = preview.rows.iter().find(|row| matches!(row.status, RowStatus::Conflict { .. })).unwrap().key.clone();
    let choices = ImportChoices { keys: None, conflicts: [(key, ConflictChoice::KeepBoth)].into_iter().collect(), default_conflict: ConflictChoice::KeepBoth };
    existing.import_choices(&parsed, &Placement::KeepFolders, "phone", NOW, &choices).unwrap();
    let copied = existing.entries().unwrap().into_iter().find(|item| item.id != ours).unwrap().id;
    assert!(existing.item(copied).unwrap().markdown(), "a conflict copy keeps the option");

    let (_dir3, mut replaced) = new_vault();
    let ours = replaced
        .create_item(Kind::Note, &[Change::set(field::TITLE, "Plan"), Change::set(field::NOTES, "different words")])
        .unwrap();
    let preview = replaced.import_preview(&parsed).unwrap();
    let key = preview.rows.iter().find(|row| matches!(row.status, RowStatus::Conflict { .. })).unwrap().key.clone();
    let choices = ImportChoices { keys: None, conflicts: [(key, ConflictChoice::Replace)].into_iter().collect(), default_conflict: ConflictChoice::KeepBoth };
    replaced.import_choices(&parsed, &Placement::KeepFolders, "phone", NOW, &choices).unwrap();
    assert!(replaced.item(ours).unwrap().markdown(), "replacing an entry keeps the option from the backup");
}

#[test]
fn importing_a_tessera_backup_keeps_and_previews_the_billing_address() {
    let (_old, mut source) = new_vault();
    source
        .create_item(Kind::Card, &[Change::set(field::TITLE, "Visa"), Change::set(field::CARD_HOLDER, "Anna"), Change::set(field::BILLING_CITY, "Berlin"), Change::set(field::BILLING_LINE1, "Unter den Linden 1")])
        .unwrap();
    let sealed = source.backup(VAULT_WORD, kdf(), NOW).unwrap();
    let parsed = import::read(Format::TesseraBackup, &sealed, Some(&unlock(Some(VAULT_WORD), None))).unwrap();

    let (_dir, mut fresh) = new_vault();
    let key = fresh.import_preview(&parsed).unwrap().rows[0].key.clone();
    let details = fresh.import_row_details(&parsed, &key).unwrap();
    let names: Vec<&str> = details.fields.iter().map(|field| field.name.as_str()).collect();
    assert_eq!(names, [field::TITLE, field::CARD_HOLDER, field::BILLING_LINE1, field::BILLING_CITY], "billing follows the card fields");
    fresh.import_drafts(&parsed, &Placement::KeepFolders, "phone", NOW).unwrap();
    let imported = fresh.entries().unwrap()[0].id;
    assert_eq!(fresh.item(imported).unwrap().value(field::BILLING_CITY), Some("Berlin"));
}

#[test]
fn an_option_on_a_non_note_in_a_backup_is_dropped_without_failing_the_import() {
    let (_old, mut source) = new_vault();
    let login = source.create_item(Kind::Login, &[Change::set(field::TITLE, "Mail"), Change::set(field::USERNAME, "me")]).unwrap();
    let sealed = source.backup(VAULT_WORD, kdf(), NOW).unwrap();
    let (_, mut opened) = backup::open(&sealed, VAULT_WORD).unwrap();
    let stamp = tessera_core::clock::Stamp { millis: NOW + 1000, counter: 1, device: Id([9; 16]) };
    for item in &mut opened.items {
        if item.id == login {
            item.options.insert("option.markdown".to_owned(), tessera_core::item::OptionField { value: Some("on".to_owned()), stamp });
        }
    }
    let resealed = backup::seal(&opened, VAULT_WORD, kdf(), NOW + 1000).unwrap();
    let parsed_backup = import::read(Format::TesseraBackup, &resealed, Some(&unlock(Some(VAULT_WORD), None))).unwrap();
    let (_dir, mut fresh) = new_vault();
    let report = fresh.import_drafts(&parsed_backup, &Placement::KeepFolders, "phone", NOW).unwrap();
    assert_eq!(report.added, 1, "the stray option does not abort the backup import");
    let imported = fresh.entries().unwrap()[0].id;
    assert!(fresh.item(imported).unwrap().options().is_empty(), "the option on a login is dropped");
    assert!(!fresh.item(imported).unwrap().has_option("option.markdown"));

    let drafts = vec![Draft {
        key: "x".into(),
        kind: Kind::Login,
        group: None,
        changes: vec![Change::set(field::TITLE, "Bank"), Change::set("option.markdown", "on")],
        recycle: false,
        expired: false,
        warnings: Vec::new(),
    }];
    let (_dir2, mut other) = new_vault();
    other.import_drafts(&parsed(Format::KeePassXml, drafts), &Placement::General, "phone", NOW).unwrap();
    let bank = other.entries().unwrap()[0].id;
    assert!(other.item(bank).unwrap().options().is_empty(), "an option change on a login draft is ignored");
}

#[test]
fn replacing_on_import_clears_a_stale_option_and_undo_restores_it() {
    let (_old, mut source) = new_vault();
    source.create_item(Kind::Note, &[Change::set(field::TITLE, "Plan"), Change::set(field::NOTES, "plain backup words")]).unwrap();
    let sealed = source.backup(VAULT_WORD, kdf(), NOW).unwrap();
    let parsed = import::read(Format::TesseraBackup, &sealed, Some(&unlock(Some(VAULT_WORD), None))).unwrap();

    let (_dir, mut target) = new_vault();
    let ours = target
        .create_item(Kind::Note, &[Change::set(field::TITLE, "Plan"), Change::set(field::NOTES, "# Trip\n- tickets")])
        .unwrap();
    target.update(ours, &[Change::set("option.markdown", "on")]).unwrap();
    assert!(target.item(ours).unwrap().markdown());
    let preview = target.import_preview(&parsed).unwrap();
    let key = preview.rows.iter().find(|row| matches!(row.status, RowStatus::Conflict { .. })).unwrap().key.clone();
    let choices = ImportChoices { keys: None, conflicts: [(key, ConflictChoice::Replace)].into_iter().collect(), default_conflict: ConflictChoice::KeepBoth };
    let report = target.import_choices(&parsed, &Placement::KeepFolders, "phone", NOW, &choices).unwrap();
    let replaced = target.item(ours).unwrap();
    assert_eq!(replaced.value(field::NOTES), Some("plain backup words"));
    assert!(!replaced.has_option("option.markdown"), "replace does not keep an option the backup does not have");
    assert!(!replaced.markdown());
    target.undo_import(report.activity).unwrap();
    let undone = target.item(ours).unwrap();
    assert_eq!(undone.value(field::NOTES), Some("# Trip\n- tickets"));
    assert_eq!(undone.option("option.markdown"), Some("on"), "undo import restores the option exactly as it was");
    assert!(undone.markdown());
}

#[test]
fn importing_detects_markdown_notes_without_an_option() {
    let (_old, mut source) = new_vault();
    source.create_item(Kind::Note, &[Change::set(field::TITLE, "Trip"), Change::set(field::NOTES, "plain")]).unwrap();
    let sealed = source.backup(VAULT_WORD, kdf(), NOW).unwrap();
    let (_, mut opened) = backup::open(&sealed, VAULT_WORD).unwrap();
    let stamp = tessera_core::clock::Stamp { millis: NOW + 1000, counter: 1, device: Id([9; 16]) };
    for item in &mut opened.items {
        if item.kind == Kind::Note {
            item.options.clear();
            item.set(field::NOTES, Some("# Trip\n- tickets".into()), false, stamp);
        }
    }
    let resealed = backup::seal(&opened, VAULT_WORD, kdf(), NOW + 1000).unwrap();
    let backup_parsed = import::read(Format::TesseraBackup, &resealed, Some(&unlock(Some(VAULT_WORD), None))).unwrap();
    let (_dir, mut fresh) = new_vault();
    fresh.import_drafts(&backup_parsed, &Placement::KeepFolders, "phone", NOW).unwrap();
    let id = fresh.entries().unwrap()[0].id;
    assert!(fresh.item(id).unwrap().markdown(), "an imported note with Markdown text is detected");

    let drafts = vec![Draft {
        key: "x".into(),
        kind: Kind::Note,
        group: None,
        changes: vec![Change::set(field::TITLE, "Imported"), Change::set(field::NOTES, "# Heading\n- item")],
        recycle: false,
        expired: false,
        warnings: Vec::new(),
    }];
    let (_dir2, mut other) = new_vault();
    other.import_drafts(&parsed(Format::KeePassXml, drafts), &Placement::General, "phone", NOW).unwrap();
    let imported = other.entries().unwrap()[0].id;
    assert!(other.item(imported).unwrap().markdown(), "an external import is detected too");
}

#[test]
fn a_foreign_custom_field_named_like_an_option_is_imported_as_custom() {
    let document = serde_json::json!({
        "encrypted": false,
        "folders": [],
        "items": [{
            "id": "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa",
            "type": 2,
            "name": "My note",
            "notes": "plain words",
            "fields": [{ "name": "option.markdown", "value": "on", "type": 0, "linkedId": null }],
            "secureNote": { "type": 0 }
        }]
    });
    let parsed = import::read(Format::BitwardenJson, document.to_string().as_bytes(), None).unwrap();
    let draft = titled(&parsed, "My note");
    assert_eq!(value(draft, "custom.option.markdown").as_deref(), Some("on"));
    assert!(value(draft, "option.markdown").is_none(), "a foreign option field is never hidden metadata");
}

#[test]
fn activity_rotates_and_stays_out_of_entries_and_backups() {
    let (_dir, mut vault) = new_vault();
    for index in 0..(tessera_core::activity::ACTIVITY_LIMIT as u64 + 2) {
        vault.import_drafts(&parsed(Format::KeePassXml, Vec::new()), &Placement::General, "phone", NOW + index).unwrap();
    }
    let activity = vault.activity().unwrap();
    assert_eq!(activity.len(), tessera_core::activity::ACTIVITY_LIMIT);
    assert_eq!(activity.first().unwrap().time, NOW + tessera_core::activity::ACTIVITY_LIMIT as u64 + 1);
    assert_eq!(activity.last().unwrap().time, NOW + 2);
    assert!(vault.entries().unwrap().is_empty());
    let sealed = vault.backup(VAULT_WORD, kdf(), NOW).unwrap();
    let (_, opened) = backup::open(&sealed, VAULT_WORD).unwrap();
    assert!(opened.items.iter().all(|item| item.kind != Kind::Activity));
}

fn body_of_passkey_fixture() -> String {
    let file: serde_json::Value = serde_json::from_str(include_str!("fixtures/keepassxc.passkey")).unwrap();
    file["privateKey"].as_str().unwrap().lines().filter(|line| !line.starts_with('-')).collect()
}

#[test]
fn export_to_tessera_backup_requires_the_password_and_is_logged() {
    let (_dir, mut vault) = new_vault();
    vault.create_item(Kind::Login, &[Change::set(field::TITLE, "Mail"), Change::secret(field::PASSWORD, "secret")]).unwrap();
    assert!(matches!(vault.export(b"wrong", kdf(), "phone", NOW), Err(Error::WrongPassword)));
    let exported = vault.export(VAULT_WORD, kdf(), "phone", NOW).unwrap();
    let (_, opened) = backup::open(&exported.data, VAULT_WORD).unwrap();
    assert_eq!(opened.items.len(), 1);
    let activity = vault.activity().unwrap();
    assert_eq!(activity[0].action, tessera_core::Action::Export);
    assert_eq!(activity[0].format, "tessera backup");
    assert_eq!(activity[0].outcome, "1 entries exported");
}

fn fixture_files() -> Vec<(Format, Vec<u8>, Option<Vec<u8>>)> {
    vec![
        (Format::Kdbx, KDBX.to_vec(), Some(WORD.to_vec())),
        (Format::KeePassXml, XML.to_vec(), None),
        (Format::KeePassCsv, CSV.to_vec(), None),
        (Format::KeePassHtml, HTML.to_vec(), None),
        (Format::Passkey, PASSKEY.to_vec(), None),
        (Format::OnePassword1pux, OP_PUX.to_vec(), None),
        (Format::OnePasswordCsv, OP_CSV.to_vec(), None),
        (Format::OnePassword1pif, OP_PIF.to_vec(), None),
        (Format::ChromeCsv, CHROME_CSV.to_vec(), None),
        (Format::FirefoxCsv, FIREFOX_CSV.to_vec(), None),
        (Format::AppleCsv, APPLE_CSV.to_vec(), None),
    ]
}

#[test]
fn preview_rows_cover_every_format_with_defaults_recycle_copies_and_conflicts() {
    for (format, bytes, password) in fixture_files() {
        let secret = Unlock { password: password.as_deref(), key_file: None };
        let parsed = import::read(format, &bytes, Some(&secret)).unwrap();
        let again = import::read(format, &bytes, Some(&secret)).unwrap();
        let keys: Vec<String> = parsed.drafts.iter().map(|draft| draft.key.clone()).collect();
        let again_keys: Vec<String> = again.drafts.iter().map(|draft| draft.key.clone()).collect();
        assert_eq!(keys, again_keys, "{format:?} keys are stable across parses");
        assert_eq!(keys.iter().collect::<std::collections::BTreeSet<_>>().len(), keys.len(), "{format:?} keys are unique");

        let (_dir, mut vault) = new_vault();
        let preview = vault.import_preview(&parsed).unwrap();
        assert_eq!(preview.rows.len(), parsed.drafts.len(), "{format:?}");
        for row in &preview.rows {
            assert_eq!(row.checked_by_default, !row.in_recycle_bin && !matches!(row.status, RowStatus::Copy), "{format:?} {}", row.title);
            assert!(row.warnings.iter().all(|warning| !matches!(warning, Warning::Lost { .. } | Warning::Expired(_) | Warning::Totp(_)) || !row.title.is_empty()));
        }
        if parsed.drafts.iter().any(|draft| draft.recycle) {
            assert!(preview.rows.iter().any(|row| row.in_recycle_bin && !row.checked_by_default), "{format:?} keeps recycle bin unchecked");
        }
        if format == Format::Kdbx || format == Format::KeePassXml {
            let expired = preview.rows.iter().find(|row| row.title == "Expired").expect("expired fixture row");
            assert!(expired.expired && expired.checked_by_default && expired.warnings.iter().any(|warning| matches!(warning, Warning::Expired(_))), "{format:?}");
        }

        let (_dir_copy, mut copied) = new_vault();
        copied.import_drafts(&parsed, &Placement::KeepFolders, "phone", NOW).unwrap();
        let preview = copied.import_preview(&parsed).unwrap();
        assert!(preview.rows.iter().any(|row| matches!(row.status, RowStatus::Copy)), "{format:?} finds exact copies after import");
        for row in preview.rows.iter().filter(|row| matches!(row.status, RowStatus::Copy)) {
            assert!(!row.checked_by_default, "{format:?} copy checkbox unchecked");
        }

        let mail = parsed.drafts.iter().find(|draft| value(draft, field::TITLE).as_deref() == Some("Mail")).or_else(|| parsed.drafts.first()).expect("fixture row");
        let mail_key = mail.key.clone();
        let title = value(mail, field::TITLE).unwrap_or_default();
        let username = value(mail, field::USERNAME).unwrap_or_default();
        let urls = value(mail, field::URLS);
        let kind = mail.kind;
        let (_dir2, mut filled) = new_vault();
        let group = filled.create_group("Work").unwrap();
        let mut changes = vec![
            Change::set(field::TITLE, title.clone()),
            Change::set(field::USERNAME, username),
            Change::secret(field::PASSWORD, "different-password"),
        ];
        if let Some(urls) = urls {
            changes.push(Change::set(field::URLS, urls));
        }
        let existing = filled.create_item(kind, &changes).unwrap();
        filled.move_to(existing, Some(group)).unwrap();
        let preview = filled.import_preview(&parsed).unwrap();
        let row = preview.rows.iter().find(|row| row.key == mail_key).unwrap();
        match &row.status {
            RowStatus::Conflict { existing_id, existing_title, existing_group, changed_fields } => {
                assert_eq!(*existing_id, existing);
                assert_eq!(existing_title, &title);
                assert_eq!(existing_group, "Work");
                assert!(changed_fields.iter().any(|name| name == field::PASSWORD), "{format:?} changed fields {changed_fields:?}");
                assert!(changed_fields.iter().all(|name| !name.contains("different-password") && !name.contains("correct-horse")));
            }
            other => panic!("{format:?}: expected Conflict, got {other:?}"),
        }
    }
}

#[test]
fn unticked_entries_and_recycle_entries_follow_the_users_choices() {
    let (_dir, mut vault) = new_vault();
    let mut input = parsed(
        Format::KeePassXml,
        vec![
            draft(Kind::Login, None, "One", "u1", "p1"),
            draft(Kind::Login, None, "Two", "u2", "p2"),
        ],
    );
    input.drafts[0].key = "k1".into();
    input.drafts[1].key = "k2".into();
    let preview = vault.import_preview(&input).unwrap();
    assert!(preview.rows.iter().all(|row| row.checked_by_default));
    let report = vault
        .import_choices(
            &input,
            &Placement::General,
            "phone",
            NOW,
            &ImportChoices { keys: Some(vec!["k1".into()]), conflicts: Default::default(), default_conflict: ConflictChoice::KeepBoth },
        )
        .unwrap();
    assert_eq!((report.added, report.skipped_user), (1, 1));
    assert_eq!(titles(&mut vault), ["One"]);

    let mut recycle = parsed(Format::KeePassXml, vec![draft(Kind::Login, None, "Recycled", "u", "p")]);
    recycle.drafts[0].key = "r".into();
    recycle.drafts[0].recycle = true;
    let preview = vault.import_preview(&recycle).unwrap();
    assert!(!preview.rows[0].checked_by_default);
    let report = vault.import_drafts(&recycle, &Placement::General, "phone", NOW).unwrap();
    assert_eq!((report.added, report.skipped_recycle), (0, 1));
    let report = vault
        .import_choices(
            &recycle,
            &Placement::General,
            "phone",
            NOW,
            &ImportChoices { keys: Some(vec!["r".into()]), conflicts: Default::default(), default_conflict: ConflictChoice::KeepBoth },
        )
        .unwrap();
    assert_eq!(report.added, 1);
    assert_eq!(titles(&mut vault), ["One", "Recycled"]);
}

#[test]
fn conflicts_keep_both_replace_and_skip_alone_and_mixed() {
    let (_dir, mut vault) = new_vault();
    let group = vault.create_group("Work").unwrap();
    let existing = vault
        .create_item(
            Kind::Login,
            &[
                Change::set(field::TITLE, "Mail"),
                Change::set(field::USERNAME, "me@example.com"),
                Change::secret(field::PASSWORD, "old"),
                Change::set(field::PASSKEY_RP, "example.com"),
                Change::secret(field::PASSKEY_KEY, "old-key"),
            ],
        )
        .unwrap();
    vault.move_to(existing, Some(group)).unwrap();
    let mut input = parsed(
        Format::KeePassXml,
        vec![
            draft(Kind::Login, None, "Mail", "me@example.com", "new"),
            draft(Kind::Login, None, "Other", "me@example.com", "new-other"),
        ],
    );
    input.drafts[0].key = "a".into();
    input.drafts[1].key = "b".into();
    let preview = vault.import_preview(&input).unwrap();
    assert!(matches!(preview.rows[0].status, RowStatus::Conflict { .. }));
    assert_eq!(preview.rows[1].status, RowStatus::New);

    let keep = vault.import_drafts(&input, &Placement::General, "phone", NOW).unwrap();
    assert_eq!((keep.added, keep.copied, keep.replaced), (1, 1, 0));
    assert_eq!(vault.item(existing).unwrap().value(field::PASSWORD), Some("old"));
    assert_eq!(titles(&mut vault), ["Mail", "Mail (KeePassXC)", "Other"]);

    let (_dir2, mut target) = new_vault();
    let group = target.create_group("Work").unwrap();
    let existing = target
        .create_item(
            Kind::Login,
            &[
                Change::set(field::TITLE, "Mail"),
                Change::set(field::USERNAME, "me@example.com"),
                Change::secret(field::PASSWORD, "old"),
                Change::set(field::PASSKEY_RP, "example.com"),
                Change::secret(field::PASSKEY_KEY, "old-key"),
            ],
        )
        .unwrap();
    target.move_to(existing, Some(group)).unwrap();
    let one_conflict = parsed(Format::KeePassXml, vec![input.drafts[0].cloned_fixture()]);
    let report = target
        .import_choices(
            &one_conflict,
            &Placement::General,
            "phone",
            NOW,
            &ImportChoices { keys: None, conflicts: Default::default(), default_conflict: ConflictChoice::Replace },
        )
        .unwrap();
    assert_eq!((report.added, report.replaced, report.copied), (0, 1, 0));
    assert_eq!(report.imported.iter().map(|entry| (entry.id, entry.outcome.as_str())).collect::<Vec<_>>(), [(existing, "updated")]);
    let item = target.item(existing).unwrap();
    assert_eq!(item.value(field::PASSWORD), Some("new"));
    assert_eq!(item.value(field::PASSKEY_KEY), Some("old-key"), "replace keeps the passkey when the file lacks one");
    assert_eq!(item.group(), Some(group), "replace keeps the group");
    assert!(item.history.iter().any(|version| version.fields.get(field::PASSWORD).map(|value| value.value.as_str()) == Some("old")));

    let (_dir3, mut skipper) = new_vault();
    skipper
        .create_item(Kind::Login, &[Change::set(field::TITLE, "Mail"), Change::set(field::USERNAME, "me@example.com"), Change::secret(field::PASSWORD, "old")])
        .unwrap();
    let report = skipper
        .import_choices(
            &one_conflict,
            &Placement::General,
            "phone",
            NOW,
            &ImportChoices { keys: None, conflicts: Default::default(), default_conflict: ConflictChoice::Skip },
        )
        .unwrap();
    assert_eq!((report.added, report.replaced, report.copied, report.skipped_user), (0, 0, 0, 1));
    assert_eq!(titles(&mut skipper), ["Mail"]);
    assert!(report.imported.is_empty());

    let (_dir5, mut keeper) = new_vault();
    keeper
        .create_item(Kind::Login, &[Change::set(field::TITLE, "Mail"), Change::set(field::USERNAME, "me@example.com"), Change::secret(field::PASSWORD, "old")])
        .unwrap();
    let report = keeper
        .import_choices(
            &one_conflict,
            &Placement::General,
            "phone",
            NOW,
            &ImportChoices { keys: None, conflicts: Default::default(), default_conflict: ConflictChoice::KeepBoth },
        )
        .unwrap();
    assert_eq!((report.added, report.replaced, report.copied), (0, 0, 1));
    assert_eq!(report.imported.iter().map(|entry| entry.outcome.as_str()).collect::<Vec<_>>(), ["renamed"]);
    assert_ne!(report.imported[0].title, "Mail", "the kept copy gets its own title");

    let (_dir4, mut mixed) = new_vault();
    mixed
        .create_item(Kind::Login, &[Change::set(field::TITLE, "Mail"), Change::set(field::USERNAME, "me@example.com"), Change::secret(field::PASSWORD, "old")])
        .unwrap();
    mixed
        .create_item(Kind::Login, &[Change::set(field::TITLE, "Other"), Change::set(field::USERNAME, "me@example.com"), Change::secret(field::PASSWORD, "old-other")])
        .unwrap();
    let mut conflicts = std::collections::BTreeMap::new();
    conflicts.insert("a".to_owned(), ConflictChoice::Skip);
    let report = mixed
        .import_choices(
            &input,
            &Placement::General,
            "phone",
            NOW,
            &ImportChoices { keys: None, conflicts, default_conflict: ConflictChoice::Replace },
        )
        .unwrap();
    assert_eq!((report.replaced, report.skipped_user, report.copied), (1, 1, 0));
    let other = mixed.entries().unwrap().into_iter().find(|item| item.value(field::TITLE) == Some("Other")).unwrap();
    assert_eq!(other.value(field::PASSWORD), Some("new-other"));
    let mail = mixed.entries().unwrap().into_iter().find(|item| item.value(field::TITLE) == Some("Mail")).unwrap();
    assert_eq!(mail.value(field::PASSWORD), Some("old"));
}

trait CloneFixture {
    fn cloned_fixture(&self) -> Draft;
}

impl CloneFixture for Draft {
    fn cloned_fixture(&self) -> Draft {
        let mut changes = Vec::new();
        for change in &self.changes {
            changes.push(Change { name: change.name.clone(), value: change.value.clone(), protected: change.protected });
        }
        Draft {
            key: self.key.clone(),
            kind: self.kind,
            group: self.group.clone(),
            changes,
            recycle: self.recycle,
            expired: self.expired,
            warnings: self.warnings.clone(),
        }
    }
}

#[test]
fn choices_are_validated_and_a_changed_file_is_rejected() {
    let (_dir, mut vault) = new_vault();
    let parsed = import::read(Format::KeePassCsv, CSV, None).unwrap();
    let again = import::read(Format::KeePassCsv, CSV, None).unwrap();
    let first = parsed.drafts[0].key.clone();
    assert_eq!(first, again.drafts[0].key);
    let preview = vault.import_preview(&parsed).unwrap();
    assert!(preview.rows.iter().any(|row| row.key == first));
    let unknown = ImportChoices { keys: Some(vec!["not-a-key".into()]), conflicts: Default::default(), default_conflict: ConflictChoice::KeepBoth };
    let error = vault.import_choices(&parsed, &Placement::General, "phone", NOW, &unknown).unwrap_err();
    assert!(matches!(&error, Error::Invalid(message) if message == "The file changed since it was read; read it again"), "{error:?}");

    let mut conflicts = std::collections::BTreeMap::new();
    conflicts.insert(first.clone(), ConflictChoice::Replace);
    let not_conflict = ImportChoices { keys: None, conflicts, default_conflict: ConflictChoice::KeepBoth };
    assert!(matches!(vault.import_choices(&parsed, &Placement::General, "phone", NOW, &not_conflict), Err(Error::Invalid(_))));

    let changed = String::from_utf8(CSV.to_vec()).unwrap().replace("correct-horse-1", "changed-password");
    let changed = import::read(Format::KeePassCsv, changed.as_bytes(), None).unwrap();
    let error = vault
        .import_choices(&changed, &Placement::General, "phone", NOW, &ImportChoices { keys: Some(vec![first]), conflicts: Default::default(), default_conflict: ConflictChoice::KeepBoth })
        .unwrap_err();
    assert!(matches!(error, Error::Invalid(message) if message == "The file changed since it was read; read it again"));
    assert!(vault.entries().unwrap().is_empty());
}

#[test]
fn undo_after_replace_restores_the_previous_version_exactly() {
    let (_dir, mut vault) = new_vault();
    let group = vault.create_group("Work").unwrap();
    let existing = vault
        .create_item(
            Kind::Login,
            &[
                Change::set(field::TITLE, "Mail"),
                Change::set(field::USERNAME, "me@example.com"),
                Change::secret(field::PASSWORD, "old"),
                Change::set(field::NOTES, "old notes"),
            ],
        )
        .unwrap();
    vault.move_to(existing, Some(group)).unwrap();
    let input = parsed(Format::KeePassXml, vec![draft(Kind::Login, None, "Mail", "me@example.com", "new")]);
    let report = vault
        .import_choices(
            &input,
            &Placement::General,
            "phone",
            NOW,
            &ImportChoices { keys: None, conflicts: Default::default(), default_conflict: ConflictChoice::Replace },
        )
        .unwrap();
    assert_eq!(report.replaced, 1);
    assert_eq!(vault.item(existing).unwrap().value(field::PASSWORD), Some("new"));
    let preview = vault.undo_preview(report.activity).unwrap();
    assert_eq!(preview.restored, 1);
    assert_eq!(vault.undo_import(report.activity).unwrap(), 0);
    let item = vault.item(existing).unwrap();
    assert_eq!(item.value(field::PASSWORD), Some("old"));
    assert_eq!(item.value(field::NOTES), Some("old notes"));
    assert_eq!(item.group(), Some(group));
    assert!(!item.history.is_empty());
    assert!(vault.undo_preview(report.activity).unwrap().undone);
}

#[test]
fn a_backup_maps_to_new_copy_conflict_update_and_recycle_bin() {
    let (_src, mut source) = new_vault();
    let mail = source
        .create_item(Kind::Login, &[Change::set(field::TITLE, "Mail"), Change::set(field::USERNAME, "me@example.com"), Change::secret(field::PASSWORD, "old")])
        .unwrap();
    let stable = source
        .create_item(Kind::Login, &[Change::set(field::TITLE, "Stable"), Change::set(field::USERNAME, "s"), Change::secret(field::PASSWORD, "same")])
        .unwrap();
    let first = source.backup(VAULT_WORD, kdf(), NOW).unwrap();
    let (_dst, mut target) = new_vault();
    target.import(&backup::open(&first, VAULT_WORD).unwrap().1).unwrap();
    target
        .create_item(Kind::Login, &[Change::set(field::TITLE, "Gmail"), Change::set(field::USERNAME, "me"), Change::secret(field::PASSWORD, "local")])
        .unwrap();
    source.update(mail, &[Change::secret(field::PASSWORD, "newer")]).unwrap();
    source
        .create_item(Kind::Login, &[Change::set(field::TITLE, "Gmail"), Change::set(field::USERNAME, "me"), Change::secret(field::PASSWORD, "from-backup")])
        .unwrap();
    source
        .create_item(Kind::Login, &[Change::set(field::TITLE, "Fresh"), Change::set(field::USERNAME, "f"), Change::secret(field::PASSWORD, "fresh")])
        .unwrap();
    let trashed = source
        .create_item(Kind::Login, &[Change::set(field::TITLE, "Old trash"), Change::set(field::USERNAME, "t"), Change::secret(field::PASSWORD, "trash")])
        .unwrap();
    source.trash_item(trashed).unwrap();
    let second = source.backup(VAULT_WORD, kdf(), NOW + 1).unwrap();
    let parsed = import::read(Format::TesseraBackup, &second, Some(&unlock(Some(VAULT_WORD), None))).unwrap();
    let preview = target.import_preview(&parsed).unwrap();
    let row = |title: &str| preview.rows.iter().find(|row| row.title == title).unwrap_or_else(|| panic!("row {title}"));
    assert!(matches!(row("Stable").status, RowStatus::Copy) && !row("Stable").checked_by_default);
    assert!(matches!(row("Mail").status, RowStatus::Update { ref changed_fields, .. } if changed_fields.iter().any(|name| name == field::PASSWORD)) && row("Mail").checked_by_default);
    assert!(matches!(row("Gmail").status, RowStatus::Conflict { .. }) && row("Gmail").checked_by_default);
    assert!(row("Fresh").status == RowStatus::New && row("Fresh").checked_by_default);
    assert!(row("Old trash").in_recycle_bin && !row("Old trash").checked_by_default);

    let report = target.import_drafts(&parsed, &Placement::General, "dest", NOW + 2).unwrap();
    assert_eq!((report.added, report.copied, report.updated, report.skipped_copies, report.skipped_recycle), (1, 1, 1, 1, 1));
    assert_eq!(target.item(mail).unwrap().value(field::PASSWORD), Some("newer"));
    assert_eq!(target.item(stable).unwrap().value(field::PASSWORD), Some("same"));
    let gmail = target.entries().unwrap().into_iter().filter(|item| item.value(field::TITLE).is_some_and(|title| title.starts_with("Gmail"))).collect::<Vec<_>>();
    assert_eq!(gmail.len(), 2);
    assert_eq!(gmail.iter().find(|item| item.value(field::TITLE) == Some("Gmail")).unwrap().value(field::PASSWORD), Some("local"));
    assert_eq!(target.entries().unwrap().iter().filter(|item| item.value(field::TITLE) == Some("Old trash")).count(), 0);
    let undo = target.undo_preview(report.activity).unwrap();
    assert!(undo.restored >= 1);
    target.undo_import(report.activity).unwrap();
    assert_eq!(target.item(mail).unwrap().value(field::PASSWORD), Some("old"));
}

#[test]
fn import_matching_ignores_the_login_title_and_uses_the_site() {
    let (_dir, mut vault) = new_vault();
    vault
        .create_item(
            Kind::Login,
            &[
                Change::set(field::TITLE, "Gmail"),
                Change::set(field::USERNAME, "me@gmail.com"),
                Change::secret(field::PASSWORD, "old"),
                Change::set(field::URLS, "https://mail.google.com"),
            ],
        )
        .unwrap();
    let mut google = draft(Kind::Login, None, "Google", "me@gmail.com", "new");
    google.changes.push(Change::set(field::URLS, "https://google.com"));
    let preview = vault.import_preview(&parsed(Format::KeePassXml, vec![google])).unwrap();
    match &preview.rows[0].status {
        RowStatus::Conflict { existing_title, changed_fields, .. } => {
            assert_eq!(existing_title, "Gmail");
            assert!(changed_fields.iter().any(|name| name == field::PASSWORD));
            assert!(changed_fields.iter().any(|name| name == field::TITLE));
        }
        other => panic!("expected a conflict, got {other:?}"),
    }

    let (_dir, mut vault) = new_vault();
    vault
        .create_item(
            Kind::Login,
            &[
                Change::set(field::TITLE, "Mail"),
                Change::set(field::USERNAME, "ivan"),
                Change::secret(field::PASSWORD, "old"),
                Change::set(field::URLS, "https://mail.ru"),
            ],
        )
        .unwrap();
    let mut mail = draft(Kind::Login, None, "Mail", "ivan", "new");
    mail.changes.push(Change::set(field::URLS, "https://yandex.ru"));
    let preview = vault.import_preview(&parsed(Format::KeePassXml, vec![mail])).unwrap();
    assert_eq!(preview.rows[0].status, RowStatus::New);
}

#[test]
fn import_matching_handles_subdomains_www_shared_hosts_and_several_urls() {
    let existing = |urls: &str| {
        let (dir, mut vault) = new_vault();
        vault
            .create_item(
                Kind::Login,
                &[
                    Change::set(field::TITLE, "Site"),
                    Change::set(field::USERNAME, "me"),
                    Change::secret(field::PASSWORD, "old"),
                    Change::set(field::URLS, urls),
                ],
            )
            .unwrap();
        (dir, vault)
    };
    let status = |vault: &mut Vault, urls: &str| {
        let mut incoming = draft(Kind::Login, None, "Other title", " ME ", "new");
        incoming.changes.push(Change::set(field::URLS, urls));
        vault.import_preview(&parsed(Format::KeePassXml, vec![incoming])).unwrap().rows.remove(0).status
    };
    let (_dir, mut vault) = existing("https://github.com");
    assert!(matches!(status(&mut vault, "https://gist.github.com/login"), RowStatus::Conflict { .. }));
    let (_dir, mut vault) = existing("https://www.example.com");
    assert!(matches!(status(&mut vault, "https://example.com"), RowStatus::Conflict { .. }));
    let (_dir, mut vault) = existing("https://alice.github.io");
    assert!(matches!(status(&mut vault, "https://blog.alice.github.io"), RowStatus::Conflict { .. }));
    assert_eq!(status(&mut vault, "https://bob.github.io"), RowStatus::New);
    let (_dir, mut vault) = existing("https://one.example.com\nhttps://two.example.com");
    assert!(matches!(status(&mut vault, "https://two.example.com/inbox"), RowStatus::Conflict { .. }));
    let (_dir, mut vault) = existing("https://other.example.com");
    assert!(matches!(status(&mut vault, "https://one.example.com\nhttps://other.example.com/inbox"), RowStatus::Conflict { .. }));
}

#[test]
fn import_matching_handles_app_links_case_and_empty_usernames() {
    let (_dir, mut vault) = new_vault();
    vault
        .create_item(
            Kind::Login,
            &[
                Change::set(field::TITLE, "Slack"),
                Change::set(field::USERNAME, "Me@Example.com"),
                Change::secret(field::PASSWORD, "old"),
                Change::set(field::URLS, "androidapp://com.Slack"),
            ],
        )
        .unwrap();
    let mut app = draft(Kind::Login, None, "Slack work", " me@example.com ", "new");
    app.changes.push(Change::set(field::URLS, "androidapp://com.slack"));
    let preview = vault.import_preview(&parsed(Format::KeePassXml, vec![app])).unwrap();
    assert!(matches!(preview.rows[0].status, RowStatus::Conflict { .. }));
    let mut web = draft(Kind::Login, None, "Slack", "me@example.com", "new");
    web.changes.push(Change::set(field::URLS, "https://slack.com"));
    let preview = vault.import_preview(&parsed(Format::KeePassXml, vec![web])).unwrap();
    assert_eq!(preview.rows[0].status, RowStatus::New);
    let mut other_user = draft(Kind::Login, None, "Slack", "someone@example.com", "new");
    other_user.changes.push(Change::set(field::URLS, "androidapp://com.Slack"));
    assert_eq!(vault.import_preview(&parsed(Format::KeePassXml, vec![other_user])).unwrap().rows[0].status, RowStatus::New, "usernames must match");

    let (_dir, mut vault) = new_vault();
    vault
        .create_item(
            Kind::Login,
            &[
                Change::set(field::TITLE, "Bank"),
                Change::set(field::URLS, "https://bank.example.com"),
                Change::secret(field::PASSWORD, "old"),
            ],
        )
        .unwrap();
    let mut same_title = draft(Kind::Login, None, "Bank", "", "new");
    same_title.changes.push(Change::set(field::URLS, "https://online.bank.example.com"));
    let mut other_title = draft(Kind::Login, None, "Other", "", "new");
    other_title.changes.push(Change::set(field::URLS, "https://bank.example.com"));
    let preview = vault.import_preview(&parsed(Format::KeePassXml, vec![same_title, other_title])).unwrap();
    assert!(matches!(preview.rows[0].status, RowStatus::Conflict { .. }));
    assert_eq!(preview.rows[1].status, RowStatus::New);

    let (_dir, mut vault) = new_vault();
    vault
        .create_item(
            Kind::Login,
            &[Change::set(field::TITLE, "Mail"), Change::set(field::USERNAME, "ivan"), Change::secret(field::PASSWORD, "old")],
        )
        .unwrap();
    let with_site = parsed(
        Format::KeePassXml,
        vec![{
            let mut incoming = draft(Kind::Login, None, "Mail", "ivan", "new");
            incoming.changes.push(Change::set(field::URLS, "https://mail.ru"));
            incoming
        }],
    );
    assert_eq!(vault.import_preview(&with_site).unwrap().rows[0].status, RowStatus::New, "a site on one side only does not match");
    let no_site = parsed(Format::KeePassXml, vec![draft(Kind::Login, None, "Mail", "ivan", "new")]);
    assert!(matches!(vault.import_preview(&no_site).unwrap().rows[0].status, RowStatus::Conflict { .. }));
}

#[test]
fn import_matching_covers_notes_cards_ssh_keys_and_kinds() {
    let (_dir, mut vault) = new_vault();
    vault
        .create_item(
            Kind::Card,
            &[
                Change::set(field::TITLE, "Visa"),
                Change::secret(field::CARD_NUMBER, "4111 1111 1111 1111"),
                Change::set(field::CARD_HOLDER, "A Rybalko"),
                Change::secret(field::CARD_EXPIRY, "0429"),
            ],
        )
        .unwrap();
    let mut card = draft(Kind::Card, None, "My Visa", "", "");
    card.changes.push(Change::secret(field::CARD_NUMBER, "4111111111111111"));
    card.changes.push(Change::set(field::CARD_HOLDER, "A Rybalko"));
    card.changes.push(Change::secret(field::CARD_EXPIRY, "0529"));
    assert!(matches!(vault.import_preview(&parsed(Format::KeePassXml, vec![card])).unwrap().rows[0].status, RowStatus::Conflict { .. }));

    let (_dir, mut vault) = new_vault();
    vault
        .create_item(Kind::Note, &[Change::set(field::TITLE, "Codes"), Change::set(field::NOTES, "old")])
        .unwrap();
    let with_title = parsed(Format::KeePassXml, vec![draft(Kind::Note, None, "Codes", "", "new")]);
    assert!(matches!(vault.import_preview(&with_title).unwrap().rows[0].status, RowStatus::Conflict { .. }));
    let other_title = parsed(Format::KeePassXml, vec![draft(Kind::Note, None, "Other", "", "new")]);
    assert_eq!(vault.import_preview(&other_title).unwrap().rows[0].status, RowStatus::New);

    let (_dir, mut vault) = new_vault();
    vault
        .create_item(
            Kind::Ssh,
            &[
                Change::set(field::TITLE, "Deploy"),
                Change::secret(field::SSH_PRIVATE, "old-private"),
                Change::set(field::SSH_PUBLIC, "ssh-ed25519 AAAA test@example"),
            ],
        )
        .unwrap();
    let mut ssh = draft(Kind::Ssh, None, "Deploy key", "", "");
    ssh.changes.push(Change::secret(field::SSH_PRIVATE, "new-private"));
    ssh.changes.push(Change::set(field::SSH_PUBLIC, "ssh-ed25519 AAAA test@example"));
    assert!(matches!(vault.import_preview(&parsed(Format::KeePassXml, vec![ssh])).unwrap().rows[0].status, RowStatus::Conflict { .. }));
    let mut other_key = draft(Kind::Ssh, None, "Deploy", "", "");
    other_key.changes.push(Change::secret(field::SSH_PRIVATE, "new-private"));
    other_key.changes.push(Change::set(field::SSH_PUBLIC, "ssh-ed25519 BBBB test@example"));
    assert_eq!(vault.import_preview(&parsed(Format::KeePassXml, vec![other_key])).unwrap().rows[0].status, RowStatus::New);

    let (_dir, mut vault) = new_vault();
    vault
        .create_item(
            Kind::Card,
            &[Change::set(field::TITLE, "Wallet"), Change::set(field::CARD_HOLDER, "A Rybalko"), Change::set(field::NOTES, "old")],
        )
        .unwrap();
    let card_no_number = parsed(
        Format::KeePassXml,
        vec![{
            let mut card = draft(Kind::Card, None, "Wallet", "", "");
            card.changes.push(Change::set(field::CARD_HOLDER, "A Rybalko"));
            card.changes.push(Change::set(field::NOTES, "new"));
            card
        }],
    );
    assert!(matches!(vault.import_preview(&card_no_number).unwrap().rows[0].status, RowStatus::Conflict { .. }));
    let other_holder = parsed(
        Format::KeePassXml,
        vec![{
            let mut card = draft(Kind::Card, None, "Wallet", "", "");
            card.changes.push(Change::set(field::CARD_HOLDER, "Someone Else"));
            card.changes.push(Change::set(field::NOTES, "new"));
            card
        }],
    );
    assert_eq!(vault.import_preview(&other_holder).unwrap().rows[0].status, RowStatus::New);
    let other_title = parsed(
        Format::KeePassXml,
        vec![{
            let mut card = draft(Kind::Card, None, "Other wallet", "", "");
            card.changes.push(Change::set(field::CARD_HOLDER, "A Rybalko"));
            card.changes.push(Change::set(field::NOTES, "new"));
            card
        }],
    );
    assert_eq!(vault.import_preview(&other_title).unwrap().rows[0].status, RowStatus::New, "without numbers the title and holder must match");

    let (_dir, mut vault) = new_vault();
    vault
        .create_item(
            Kind::Card,
            &[Change::set(field::TITLE, "Card"), Change::set(field::NOTES, "old")],
        )
        .unwrap();
    let note_same_title = parsed(Format::KeePassXml, vec![draft(Kind::Note, None, "Card", "", "new")]);
    assert_eq!(vault.import_preview(&note_same_title).unwrap().rows[0].status, RowStatus::New, "the kind must match");
}

#[test]
fn import_exact_copies_stay_copies_for_every_kind() {
    for (kind, changes) in [
        (Kind::Login, vec![Change::set(field::TITLE, "Mail"), Change::set(field::USERNAME, "me"), Change::set(field::URLS, "https://mail.ru"), Change::secret(field::PASSWORD, "same")]),
        (Kind::Note, vec![Change::set(field::TITLE, "Codes"), Change::set(field::NOTES, "same")]),
        (Kind::Card, vec![Change::set(field::TITLE, "Visa"), Change::secret(field::CARD_NUMBER, "4111111111111111"), Change::set(field::CARD_HOLDER, "A Rybalko")]),
        (Kind::Ssh, vec![Change::set(field::TITLE, "Deploy"), Change::set(field::SSH_PUBLIC, "ssh-ed25519 AAAA"), Change::secret(field::SSH_PRIVATE, "same")]),
    ] {
        let (_dir, mut vault) = new_vault();
        vault.create_item(kind, &changes).unwrap();
        let draft = Draft { key: "copy".into(), kind, group: None, changes, recycle: false, expired: false, warnings: Vec::new() };
        let preview = vault.import_preview(&parsed(Format::KeePassXml, vec![draft])).unwrap();
        assert_eq!(preview.rows[0].status, RowStatus::Copy, "{kind:?}");
    }
}

#[test]
fn onepassword_pux_maps_every_category_and_reports_losses() {
    let parsed = import::read(Format::OnePassword1pux, OP_PUX, None).unwrap();
    assert_eq!(parsed.format, Format::OnePassword1pux);
    assert_eq!(parsed.drafts.len(), if tessera_core::SSH_KEYS { 28 } else { 27 });
    if tessera_core::SSH_KEYS {
        assert_eq!(parsed.skipped, []);
    } else {
        assert_eq!(parsed.skipped.len(), 1);
        assert_eq!((parsed.skipped[0].title.as_str(), parsed.skipped[0].reason), ("Deploy key", import::SkipReason::Ssh));
    }
    let again = import::read(Format::OnePassword1pux, OP_PUX, None).unwrap();
    let keys: Vec<String> = parsed.drafts.iter().map(|draft| draft.key.clone()).collect();
    let again_keys: Vec<String> = again.drafts.iter().map(|draft| draft.key.clone()).collect();
    assert_eq!(keys, again_keys);
    assert_eq!(keys.iter().collect::<std::collections::BTreeSet<_>>().len(), keys.len());

    let mail = titled(&parsed, "Mail");
    assert_eq!(mail.kind, Kind::Login);
    assert_eq!(mail.group.as_deref(), Some("Personal"));
    assert_eq!(value(mail, field::USERNAME).as_deref(), Some("me@example.com"));
    assert_eq!(value(mail, field::PASSWORD).as_deref(), Some("correct-horse-1"));
    assert_eq!(protected(mail, field::PASSWORD), Some(true));
    assert_eq!(value(mail, field::URLS).as_deref(), Some("https://mail.example.com\nhttps://accounts.example.com/login"));
    assert_eq!(value(mail, field::NOTES).as_deref(), Some("Mail notes\nsecond line"));
    let totp = value(mail, field::TOTP).unwrap();
    assert!(totp.starts_with("otpauth://totp/") && totp.contains("JBSWY3DPEHPK3PXP"), "{totp}");
    assert_eq!(value(mail, "custom.remember").as_deref(), Some("yes"));
    assert_eq!(protected(mail, "custom.remember"), Some(false));
    assert_eq!(value(mail, "custom.PIN").as_deref(), Some("12345"));
    assert_eq!(protected(mail, "custom.PIN"), Some(true));
    assert_eq!(value(mail, "custom.Recovery").as_deref(), Some("code-1"));
    assert_eq!(value(mail, "custom.Address").as_deref(), Some("1 Main St, Springfield, IL, 62704, US"));
    assert_eq!(value(mail, "custom.Email").as_deref(), Some("alt@example.com"));
    assert_eq!(value(mail, "custom.Expires").as_deref(), Some("1700000000"));
    assert!(parsed.warnings.iter().any(|warning| matches!(warning, Warning::Lost { title, what: Lost::Tags } if title == "Mail")));
    assert!(parsed.warnings.iter().any(|warning| matches!(warning, Warning::Lost { title, what: Lost::History } if title == "Mail")));

    let attached = titled(&parsed, "Attached");
    assert!(parsed.warnings.iter().any(|warning| matches!(warning, Warning::Lost { title, what: Lost::Attachments } if title == "Attached")));
    assert_eq!(value(attached, field::USERNAME).as_deref(), Some("attach@example.com"));

    let unicode = titled(&parsed, "Пароль 日本語");
    assert_eq!(value(unicode, field::USERNAME).as_deref(), Some("мария"));
    assert_eq!(value(unicode, field::PASSWORD).as_deref(), Some("секрет-1"));
    assert_eq!(value(unicode, field::NOTES).as_deref(), Some("заметка"));
    assert_eq!(value(unicode, field::URLS).as_deref(), Some("https://пример.рф"));
    assert_eq!(value(unicode, "custom.TOTP").as_deref(), Some("bad!"));
    assert_eq!(protected(unicode, "custom.TOTP"), Some(true));
    assert!(parsed.warnings.iter().any(|warning| matches!(warning, Warning::Totp(title) if title == "Пароль 日本語")));

    assert!(titled(&parsed, "Archived login").recycle);
    assert!(titled(&parsed, "Trashed login").recycle);
    assert_eq!(value(titled(&parsed, "fallback.example.com"), field::USERNAME).as_deref(), Some("fallback"));
    assert_eq!(titled(&parsed, "Untitled").kind, Kind::Login);
    assert_eq!(value(titled(&parsed, "Untitled"), field::TITLE).as_deref(), Some("Untitled"));

    let note = titled(&parsed, "Wifi codes");
    assert_eq!(note.kind, Kind::Note);
    assert_eq!(note.group.as_deref(), Some("Work"));
    assert_eq!(value(note, field::NOTES).as_deref(), Some("Gate code 1234"));
    assert_eq!(value(note, "custom.Router Admin").as_deref(), Some("admin-pass"));
    assert_eq!(protected(note, "custom.Router Admin"), Some(true));
    assert_eq!(value(note, "custom.Network").as_deref(), Some("HomeNet"));

    let card = titled(&parsed, "Visa");
    assert_eq!(card.kind, Kind::Card);
    assert_eq!(value(card, field::CARD_HOLDER).as_deref(), Some("Wendy Appleseed"));
    assert_eq!(value(card, field::CARD_NUMBER).as_deref(), Some("4111111111111111"));
    assert_eq!(protected(card, field::CARD_NUMBER), Some(true));
    assert_eq!(value(card, field::CARD_CVV).as_deref(), Some("123"));
    assert_eq!(protected(card, field::CARD_CVV), Some(true));
    assert_eq!(value(card, field::CARD_PIN).as_deref(), Some("9876"));
    assert_eq!(protected(card, field::CARD_PIN), Some(true));
    assert_eq!(value(card, field::CARD_EXPIRY).as_deref(), Some("0428"));
    assert_eq!(value(card, "custom.bank").as_deref(), Some("Example Bank"));
    assert_eq!(value(card, field::NOTES).as_deref(), Some("Primary card"));
    assert!(parsed.warnings.iter().any(|warning| matches!(warning, Warning::Lost { title, what: Lost::Tags } if title == "Visa")));

    if tessera_core::SSH_KEYS {
        let ssh = titled(&parsed, "Deploy key");
        assert_eq!(ssh.kind, Kind::Ssh);
        assert_eq!(value(ssh, field::SSH_PRIVATE).as_deref().map(|key| key.contains("MFEtest")), Some(true));
        assert_eq!(protected(ssh, field::SSH_PRIVATE), Some(true));
        assert_eq!(value(ssh, field::SSH_PUBLIC).as_deref(), Some("ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAITestPublicKey"));
        assert_eq!(value(ssh, field::NOTES).as_deref(), Some("SSH note"));
    } else {
        assert!(parsed.drafts.iter().all(|draft| draft.kind != Kind::Ssh));
    }

    let password = titled(&parsed, "Generated password");
    assert_eq!(password.kind, Kind::Login);
    assert_eq!(value(password, field::PASSWORD).as_deref(), Some("standalone-secret"));
    assert_eq!(value(password, field::NOTES).as_deref(), Some("generated"));

    let server = titled(&parsed, "Build box");
    assert_eq!(server.kind, Kind::Login);
    assert_eq!(value(server, field::USERNAME).as_deref(), Some("deploy"));
    assert_eq!(value(server, field::PASSWORD).as_deref(), Some("build-secret"));
    assert_eq!(value(server, field::URLS).as_deref(), Some("build.example.com"));
    assert_eq!(value(server, "custom.port").as_deref(), Some("2222"));
    assert_eq!(value(server, field::NOTES).as_deref(), Some("Server notes"));

    let api = titled(&parsed, "API token");
    assert_eq!(api.kind, Kind::Login);
    assert_eq!(value(api, field::USERNAME).as_deref(), Some("api-user"));
    assert_eq!(value(api, field::PASSWORD).as_deref(), Some("tok-123"));
    assert_eq!(value(api, field::URLS).as_deref(), Some("https://api.example.com"));

    let identity = titled(&parsed, "Identity");
    assert_eq!(identity.kind, Kind::Note);
    assert_eq!(value(identity, "custom.full name").as_deref(), Some("Wendy Appleseed"));
    assert_eq!(value(identity, "custom.email").as_deref(), Some("wendy@example.com"));
    assert_eq!(value(identity, "custom.phone").as_deref(), Some("+15550100"));
    assert_eq!(value(identity, "custom.birth date").as_deref(), Some("-1000000000"));

    let document = titled(&parsed, "Passport scan");
    assert_eq!(document.kind, Kind::Note);
    assert_eq!(value(document, field::NOTES).as_deref(), Some("passport.png"));
    assert!(parsed.warnings.iter().any(|warning| matches!(warning, Warning::Lost { title, what: Lost::Attachments } if title == "Passport scan")));

    let crypto = titled(&parsed, "Crypto wallet");
    assert_eq!(crypto.kind, Kind::Note);
    assert_eq!(value(crypto, "custom.seed phrase").as_deref(), Some("seed words"));
    assert_eq!(protected(crypto, "custom.seed phrase"), Some(true));
    assert_eq!(value(crypto, "custom.network").as_deref(), Some("mainnet"));
    for title in ["Software license", "Bank account", "Database", "Driver license", "Outdoor license", "Gym membership", "Passport", "Rewards", "Social security", "Wireless router", "Medical record"] {
        assert_eq!(titled(&parsed, title).kind, Kind::Note, "{title}");
    }
    assert_eq!(value(titled(&parsed, "Software license"), "custom.license key").as_deref(), Some("LIC-123"));
    assert_eq!(protected(titled(&parsed, "Software license"), "custom.license key"), Some(true));
    assert_eq!(value(titled(&parsed, "Database"), "custom.username").as_deref(), Some("dbuser"));
    assert_eq!(protected(titled(&parsed, "Social security"), "custom.number"), Some(true));
    let email = titled(&parsed, "Email account");
    assert_eq!(email.kind, Kind::Login);
    assert_eq!(value(email, field::USERNAME).as_deref(), Some("wendy"));
    assert_eq!(value(email, field::PASSWORD).as_deref(), Some("email-secret"));
    assert_eq!(value(email, field::URLS).as_deref(), Some("imap.example.com"));
    assert!(parsed.drafts.iter().all(|draft| value(draft, field::PASSKEY_KEY).is_none()));
}

#[test]
fn onepassword_csv_and_pif_keep_their_fields() {
    let parsed = import::read(Format::OnePasswordCsv, OP_CSV, None).unwrap();
    assert_eq!(parsed.drafts.len(), 7);
    let git = titled(&parsed, "GitHub");
    assert_eq!(git.kind, Kind::Login);
    assert_eq!(value(git, field::USERNAME).as_deref(), Some("octocat"));
    assert_eq!(value(git, field::PASSWORD).as_deref(), Some("correct-horse-1"));
    assert_eq!(value(git, field::URLS).as_deref(), Some("https://github.com/login"));
    assert!(value(git, field::TOTP).as_deref().is_some_and(|totp| totp.contains("JBSWY3DPEHPK3PXP")));
    assert_eq!(value(git, field::NOTES).as_deref(), Some("Personal account\nsecond line"));
    assert!(parsed.warnings.iter().any(|warning| matches!(warning, Warning::Lost { title, what: Lost::Tags } if title == "GitHub")));
    let quotes = titled(&parsed, "Quotes, \"and\" commas");
    assert_eq!(value(quotes, field::PASSWORD).as_deref(), Some("p\"q,r\ns"));
    assert_eq!(value(quotes, field::NOTES).as_deref(), Some("has \"quotes\" and\nnew line"));
    let archived = titled(&parsed, "Archived login");
    assert!(archived.recycle);
    assert_eq!(value(titled(&parsed, "Пароль 日本語"), field::PASSWORD).as_deref(), Some("секрет-1"));
    assert_eq!(value(titled(&parsed, "notitle.example.com"), field::USERNAME).as_deref(), Some("user"));
    let bad = titled(&parsed, "Bad OTP");
    assert_eq!(value(bad, "custom.TOTP").as_deref(), Some("bad!"));
    assert!(parsed.warnings.iter().any(|warning| matches!(warning, Warning::Totp(title) if title == "Bad OTP")));

    let legacy = import::read(Format::OnePasswordCsv, OP_LEGACY_CSV, None).unwrap();
    assert_eq!(legacy.drafts.len(), 1);
    let legacy = titled(&legacy, "Legacy login");
    assert_eq!(value(legacy, field::NOTES).as_deref(), Some("Old note"));
    assert_eq!(value(legacy, field::USERNAME).as_deref(), Some("legacy@example.com"));
    assert_eq!(value(legacy, field::PASSWORD).as_deref(), Some("legacy-secret"));
    assert_eq!(value(legacy, field::URLS).as_deref(), Some("https://legacy.example.com"));

    let parsed = import::read(Format::OnePassword1pif, OP_PIF, None).unwrap();
    assert_eq!(parsed.drafts.len(), if tessera_core::SSH_KEYS { 6 } else { 5 });
    let again = import::read(Format::OnePassword1pif, OP_PIF, None).unwrap();
    assert_eq!(
        parsed.drafts.iter().map(|draft| draft.key.clone()).collect::<Vec<_>>(),
        again.drafts.iter().map(|draft| draft.key.clone()).collect::<Vec<_>>()
    );
    let mail = titled(&parsed, "Mail");
    assert_eq!(mail.kind, Kind::Login);
    assert_eq!(mail.group.as_deref(), Some("Work"));
    assert_eq!(mail.key, "1pif:UUID_PIF_1");
    assert_eq!(value(mail, field::USERNAME).as_deref(), Some("me@example.com"));
    assert_eq!(value(mail, field::PASSWORD).as_deref(), Some("correct-horse-1"));
    assert_eq!(value(mail, field::URLS).as_deref(), Some("https://mail.example.com\nhttps://accounts.example.com"));
    assert!(value(mail, field::TOTP).as_deref().is_some_and(|totp| totp.contains("JBSWY3DPEHPK3PXP")));
    assert_eq!(value(mail, "custom.remember").as_deref(), Some("yes"));
    assert_eq!(value(mail, "custom.PIN").as_deref(), Some("4321"));
    assert_eq!(protected(mail, "custom.PIN"), Some(true));
    assert_eq!(value(mail, field::NOTES).as_deref(), Some("PIF notes"));
    assert!(parsed.warnings.iter().any(|warning| matches!(warning, Warning::Lost { title, what: Lost::Tags } if title == "Mail")));
    assert!(parsed.warnings.iter().any(|warning| matches!(warning, Warning::Lost { title, what: Lost::History } if title == "Mail")));

    let note = titled(&parsed, "Safe note");
    assert_eq!(note.kind, Kind::Note);
    assert_eq!(value(note, field::NOTES).as_deref(), Some("Note body"));
    assert_eq!(value(note, "custom.Extra").as_deref(), Some("value1"));
    assert_eq!(value(titled(&parsed, "Visa PIF"), field::CARD_NUMBER).as_deref(), Some("4500650012345678"));
    assert_eq!(value(titled(&parsed, "Visa PIF"), field::CARD_EXPIRY).as_deref(), Some("0429"));
    assert_eq!(value(titled(&parsed, "Visa PIF"), field::CARD_HOLDER).as_deref(), Some("Wendy Appleseed"));
    assert_eq!(value(titled(&parsed, "Visa PIF"), field::CARD_CVV).as_deref(), Some("123"));
    let standalone = titled(&parsed, "Standalone PIF");
    assert_eq!(standalone.kind, Kind::Login);
    assert_eq!(value(standalone, field::PASSWORD).as_deref(), Some("pif-secret"));
    assert_eq!(value(standalone, field::URLS).as_deref(), Some("https://pw.example.com"));
    assert!(titled(&parsed, "Old PIF").recycle);
    if tessera_core::SSH_KEYS {
        let ssh = titled(&parsed, "SSH PIF");
        assert_eq!(ssh.kind, Kind::Ssh);
        assert!(value(ssh, field::SSH_PRIVATE).as_deref().is_some_and(|key| key.contains("OPENSSH")));
        assert_eq!(value(ssh, field::SSH_PUBLIC).as_deref(), Some("ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIPifPublic"));
    } else {
        assert!(parsed.skipped.iter().any(|skipped| skipped.title == "SSH PIF" && skipped.reason == import::SkipReason::Ssh));
    }
}

#[test]
fn onepassword_archived_items_are_unchecked_and_large_exports_are_fast() {
    let (_dir, mut vault) = new_vault();
    let parsed = import::read(Format::OnePassword1pux, OP_PUX, None).unwrap();
    let preview = vault.import_preview(&parsed).unwrap();
    let row = |title: &str| preview.rows.iter().find(|row| row.title == title).unwrap_or_else(|| panic!("missing row {title}"));
    assert!(row("Archived login").in_recycle_bin && !row("Archived login").checked_by_default);
    assert!(row("Trashed login").in_recycle_bin && !row("Trashed login").checked_by_default);
    assert!(row("Mail").checked_by_default && row("Mail").status == RowStatus::New);
    assert!(row("Mail").group.as_deref() == Some("Personal"));
    assert!(row("Mail").warnings.iter().any(|warning| matches!(warning, Warning::Lost { what: Lost::Tags, .. })));

    let started = std::time::Instant::now();
    let large = import::read(Format::OnePassword1pux, OP_LARGE, None).unwrap();
    assert_eq!(large.drafts.len(), import::MAX_ENTRIES);
    let keys: std::collections::BTreeSet<&str> = large.drafts.iter().map(|draft| draft.key.as_str()).collect();
    assert_eq!(keys.len(), import::MAX_ENTRIES);
    let preview = vault.import_preview(&large).unwrap();
    assert_eq!(preview.rows.len(), import::MAX_ENTRIES);
    assert!(preview.rows.iter().all(|row| row.status == RowStatus::New && row.checked_by_default));
    let elapsed = started.elapsed();
    assert!(elapsed.as_secs() < 10, "1Password large export took {elapsed:?}");
}

#[test]
fn bitwarden_formats_are_detected_by_content_and_need_the_right_password() {
    assert_eq!(import::detect("anything", BW_JSON), Some(Format::BitwardenJson));
    assert_eq!(import::detect("anything", BW_ORG_JSON), Some(Format::BitwardenJson));
    assert_eq!(import::detect("renamed.bin", BW_JSON), Some(Format::BitwardenJson));
    assert_eq!(import::detect("anything", BW_CSV), Some(Format::BitwardenCsv));
    assert_eq!(import::detect("anything", BW_ORG_CSV), Some(Format::BitwardenCsv));
    assert_eq!(import::detect("anything", BW_ENCRYPTED_PBKDF2), Some(Format::BitwardenEncryptedJson));
    assert_eq!(import::detect("anything", BW_ENCRYPTED_ARGON2), Some(Format::BitwardenEncryptedJson));
    assert_eq!(import::detect("anything", BW_RESTRICTED), Some(Format::BitwardenRestrictedJson));
    assert_eq!(import::detect("anything", BW_LARGE), Some(Format::BitwardenJson));
    assert!(import::needs_password(Format::BitwardenEncryptedJson));
    assert!(!import::needs_password(Format::BitwardenJson));
    assert!(!import::needs_password(Format::BitwardenCsv));
    assert!(!import::needs_password(Format::BitwardenRestrictedJson));
    assert_eq!(Format::BitwardenJson.source().name(), "Bitwarden");
    assert_eq!(Format::BitwardenEncryptedJson.source().name(), "Bitwarden");
    assert_eq!(Format::BitwardenJson.name(), "bitwarden json");
    assert_eq!(Format::BitwardenEncryptedJson.name(), "bitwarden encrypted json");
}

#[test]
fn bitwarden_json_maps_every_item_type_and_reports_losses() {
    let parsed = import::read(Format::BitwardenJson, BW_JSON, None).unwrap();
    assert_eq!(parsed.format, Format::BitwardenJson);
    assert_eq!(parsed.drafts.len(), if tessera_core::SSH_KEYS { 10 } else { 9 });
    assert_eq!(parsed.skipped.len(), if tessera_core::SSH_KEYS { 0 } else { 1 });

    let mail = titled(&parsed, "Mail — Josué 📧");
    assert_eq!(mail.kind, Kind::Login);
    assert_eq!(mail.group.as_deref(), Some("Work"));
    assert_eq!(mail.key, "bitwarden:11111111-1111-4111-8111-111111111111");
    assert_eq!(value(mail, field::USERNAME).as_deref(), Some("josé@example.com"));
    assert_eq!(value(mail, field::PASSWORD).as_deref(), Some("pä$$wörd"));
    assert_eq!(protected(mail, field::PASSWORD), Some(true));
    assert_eq!(value(mail, field::URLS).as_deref(), Some("https://mail.example.com\nhttps://mail.example.org/login?x=1"));
    assert_eq!(value(mail, field::NOTES).as_deref(), Some("Multi-line\nnotes with ü"));
    assert!(value(mail, field::TOTP).as_deref().is_some_and(|totp| totp.starts_with("otpauth://totp/") && totp.contains("JBSWY3DPEHPK3PXP")));
    assert_eq!(protected(mail, field::TOTP), Some(true));
    assert_eq!(value(mail, "custom.Department").as_deref(), Some("R&D"));
    assert_eq!(protected(mail, "custom.Department"), Some(false));
    assert_eq!(value(mail, "custom.Recovery PIN").as_deref(), Some("987654"));
    assert_eq!(protected(mail, "custom.Recovery PIN"), Some(true));
    assert_eq!(value(mail, "custom.Active").as_deref(), Some("true"));
    assert_eq!(value(mail, "custom.Empty"), None);
    assert_eq!(value(mail, "custom.Linked"), None);
    assert_eq!(value(mail, field::PASSKEY_RP).as_deref(), Some("mail.example.com"));
    assert_eq!(value(mail, field::PASSKEY_ID).as_deref(), Some("6NiHiekW4ZY8vYHa-ucbvA"));
    assert_eq!(value(mail, field::PASSKEY_USER).as_deref(), Some("cHJvYmUtdXNlcg"));
    assert_eq!(value(mail, field::PASSKEY_NAME).as_deref(), Some("josé@example.com"));
    let fixture: serde_json::Value = serde_json::from_slice(BW_JSON).unwrap();
    assert_eq!(value(mail, field::PASSKEY_KEY), fixture["items"][0]["login"]["fido2Credentials"][0]["keyValue"].as_str().map(str::to_owned));
    assert_eq!(protected(mail, field::PASSKEY_KEY), Some(true));
    assert!(parsed.warnings.iter().any(|warning| matches!(warning, Warning::Lost { title, what: Lost::History } if title == "Mail — Josué 📧")));
    assert!(parsed.warnings.iter().any(|warning| matches!(warning, Warning::Lost { title, what: Lost::Favorites } if title == "Mail — Josué 📧")));

    let bare = titled(&parsed, "Bare login");
    assert_eq!(bare.kind, Kind::Login);
    assert_eq!(value(bare, field::URLS).as_deref(), Some("https://bare.example"));
    assert_eq!(value(bare, field::USERNAME), None);
    assert_eq!(value(bare, field::PASSWORD), None);
    assert!(value(bare, field::TOTP).as_deref().is_some_and(|totp| totp.starts_with("otpauth://totp/") && totp.contains("JBSWY3DPEHPK3PXP")));

    let files = titled(&parsed, "Attachment login");
    assert!(parsed.warnings.iter().any(|warning| matches!(warning, Warning::Lost { title, what: Lost::Attachments } if title == "Attachment login")));
    assert_eq!(value(files, field::PASSWORD).as_deref(), Some("file-secret"));

    let two = titled(&parsed, "Two passkeys");
    assert_eq!(value(two, field::PASSKEY_ID).as_deref(), Some("6NiHiekW4ZY8vYHa-ucbvA"));
    assert_eq!(value(two, "custom.TOTP").as_deref(), Some("%%% invalid totp %%%"));
    assert_eq!(protected(two, "custom.TOTP"), Some(true));
    assert!(parsed.warnings.iter().any(|warning| matches!(warning, Warning::Totp(title) if title == "Two passkeys")));
    assert_eq!(value(two, "passkey.6NiHiekW4ZY8vYHa-ucbvA.rp").as_deref(), Some("mail.example.com"), "the first key also has its own slot");
    assert_eq!(value(two, "passkey.c2Vjb25kLWNyZWRlbnRpYWw.rp").as_deref(), Some("mail.example.org"), "the second key joins the entry");
    assert_eq!(protected(two, "passkey.c2Vjb25kLWNyZWRlbnRpYWw.key"), Some(true));
    assert!(!parsed.warnings.iter().any(|warning| matches!(warning, Warning::Lost { title, what: Lost::Passkeys } if title == "Two passkeys")), "no key is lost");

    let note = titled(&parsed, "Secure note — 秘密");
    assert_eq!(note.kind, Kind::Note);
    assert_eq!(note.group.as_deref(), Some("Личное"));
    assert_eq!(value(note, field::NOTES).as_deref(), Some("1st line\n2nd line\n3rd line"));
    assert_eq!(value(note, "custom.Text Field").as_deref(), Some("text-field-value"));
    assert_eq!(protected(note, "custom.Text Field"), Some(false));
    assert_eq!(value(note, "custom.Hidden Field").as_deref(), Some("hidden-field-value"));
    assert_eq!(protected(note, "custom.Hidden Field"), Some(true));
    assert_eq!(value(note, "custom.Boolean Field").as_deref(), Some("false"));

    let card = titled(&parsed, "Card Name");
    assert_eq!(card.kind, Kind::Card);
    assert_eq!(card.group.as_deref(), Some("Work"));
    assert_eq!(value(card, field::CARD_HOLDER).as_deref(), Some("Jane Doe"));
    assert_eq!(value(card, field::CARD_NUMBER).as_deref(), Some("4111111111111111"));
    assert_eq!(protected(card, field::CARD_NUMBER), Some(true));
    assert_eq!(value(card, field::CARD_EXPIRY).as_deref(), Some("0731"));
    assert_eq!(value(card, field::CARD_CVV).as_deref(), Some("123"));
    assert_eq!(protected(card, field::CARD_CVV), Some(true));

    let identity = titled(&parsed, "My Identity");
    assert_eq!(identity.kind, Kind::Note);
    assert_eq!(value(identity, field::NOTES).as_deref(), Some("identity note"));
    assert_eq!(value(identity, "custom.First name").as_deref(), Some("Jane"));
    assert_eq!(value(identity, "custom.Email").as_deref(), Some("myemail@gmail.com"));
    assert_eq!(protected(identity, "custom.Email"), Some(false));
    assert_eq!(value(identity, "custom.SSN").as_deref(), Some("123-12-1234"));
    assert_eq!(protected(identity, "custom.SSN"), Some(true));
    assert_eq!(value(identity, "custom.Passport number").as_deref(), Some("123456789"));
    assert_eq!(protected(identity, "custom.Passport number"), Some(true));

    if tessera_core::SSH_KEYS {
        let ssh = titled(&parsed, "My ssh key");
        assert_eq!(ssh.kind, Kind::Ssh);
        assert!(value(ssh, field::SSH_PRIVATE).as_deref().is_some_and(|key| key.contains("probe-private-key")));
        assert_eq!(protected(ssh, field::SSH_PRIVATE), Some(true));
        assert_eq!(value(ssh, field::SSH_PUBLIC).as_deref(), Some("ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIProbePublicKey"));
        assert_eq!(value(ssh, "custom.Key fingerprint").as_deref(), Some("SHA256:probe-fingerprint"));
    } else {
        assert_eq!(parsed.skipped.iter().map(|skipped| (skipped.title.as_str(), skipped.reason)).collect::<Vec<_>>(), [("My ssh key", import::SkipReason::Ssh)]);
    }

    assert!(titled(&parsed, "Deleted login").recycle);
    assert_eq!(titled(&parsed, "fallback.example").kind, Kind::Login);
}

#[test]
fn bitwarden_collections_become_groups() {
    let parsed = import::read(Format::BitwardenJson, BW_ORG_JSON, None).unwrap();
    assert_eq!(titled(&parsed, "Shared login").group.as_deref(), Some("Shared"));
    assert_eq!(titled(&parsed, "Two collections login").group.as_deref(), Some("Shared / Finance"));
    assert_eq!(titled(&parsed, "Collection note").group.as_deref(), Some("Finance"));
}

#[test]
fn bitwarden_csv_maps_logins_notes_fields_and_collections() {
    let parsed = import::read(Format::BitwardenCsv, BW_CSV, None).unwrap();
    assert_eq!(parsed.format, Format::BitwardenCsv);
    assert_eq!(parsed.drafts.len(), 4);
    let twitter = titled(&parsed, "Twitter");
    assert_eq!(twitter.kind, Kind::Login);
    assert_eq!(twitter.group.as_deref(), Some("Work"));
    assert_eq!(value(twitter, field::URLS).as_deref(), Some("twitter.com"));
    assert_eq!(value(twitter, field::USERNAME).as_deref(), Some("me@example.com"));
    assert_eq!(value(twitter, field::PASSWORD).as_deref(), Some("password123"));
    assert!(value(twitter, field::TOTP).as_deref().is_some_and(|totp| totp.contains("JBSWY3DPEHPK3PXP")));
    assert_eq!(value(twitter, "custom.Department").as_deref(), Some("Social"));
    assert_eq!(protected(twitter, "custom.Department"), Some(false));
    assert_eq!(value(twitter, "custom.PIN").as_deref(), Some("1234"));

    let quoted = titled(&parsed, "Some \"Login\"");
    assert_eq!(value(quoted, field::NOTES).as_deref(), Some("line1\nline2"));
    assert_eq!(value(quoted, field::URLS).as_deref(), Some("https://example.com"));

    let note = titled(&parsed, "Secure note");
    assert_eq!(note.kind, Kind::Note);
    assert_eq!(value(note, field::NOTES).as_deref(), Some("This is a secure note."));
    assert_eq!(value(note, field::PASSWORD), None);

    let unicode = titled(&parsed, "Ünïcode");
    assert_eq!(unicode.group.as_deref(), Some("Личное"));
    assert_eq!(value(unicode, field::USERNAME).as_deref(), Some("üser"));
    assert_eq!(value(unicode, field::PASSWORD).as_deref(), Some("sëcret"));
    assert_eq!(value(unicode, "custom.First").as_deref(), Some("one"));
    assert_eq!(value(unicode, "custom.Second").as_deref(), Some("two"));

    let org = import::read(Format::BitwardenCsv, BW_ORG_CSV, None).unwrap();
    assert_eq!(org.drafts.len(), 3);
    assert_eq!(titled(&org, "Shared Twitter").group.as_deref(), Some("Social / Marketing"));
    assert_eq!(titled(&org, "Bank").group.as_deref(), Some("Finance"));
    assert_eq!(value(titled(&org, "Bank"), "custom.PIN").as_deref(), Some("1234"));
    assert_eq!(titled(&org, "Finance note").kind, Kind::Note);
}

#[test]
fn bitwarden_encrypted_exports_open_with_the_file_password() {
    for (bytes, label) in [(BW_ENCRYPTED_PBKDF2, "PBKDF2"), (BW_ENCRYPTED_ARGON2, "Argon2id")] {
        let missing = import::read(Format::BitwardenEncryptedJson, bytes, None);
        assert!(missing.is_err(), "{label}: a password is needed");
        let wrong = import::read(Format::BitwardenEncryptedJson, bytes, Some(&unlock(Some(b"wrong password"), None)));
        assert!(matches!(wrong, Err(Error::WrongPassword)), "{label}: wrong password is refused");
        let parsed = import::read(Format::BitwardenEncryptedJson, bytes, Some(&unlock(Some(b"export-secret"), None))).unwrap();
        assert_eq!(parsed.format, Format::BitwardenEncryptedJson, "{label}");
        assert_eq!(parsed.drafts.len(), 1, "{label}");
        let login = titled(&parsed, "Encrypted login");
        assert_eq!(login.kind, Kind::Login);
        assert_eq!(login.group.as_deref(), Some("Encrypted"));
        assert_eq!(value(login, field::USERNAME).as_deref(), Some("enc@example.com"));
        assert_eq!(value(login, field::PASSWORD).as_deref(), Some("enc-password"));
        assert_eq!(value(login, field::NOTES).as_deref(), Some("encrypted note"));
        assert_eq!(value(login, "custom.Hidden").as_deref(), Some("hidden-enc"));
        assert_eq!(protected(login, "custom.Hidden"), Some(true));
    }
    let mut tampered = BW_ENCRYPTED_PBKDF2.to_vec();
    let position = tampered.windows(6).position(|window| window == b"\"data\"").unwrap();
    let at = position + 30;
    tampered[at] = if tampered[at] == b'A' { b'B' } else { b'A' };
    assert!(import::read(Format::BitwardenEncryptedJson, &tampered, Some(&unlock(Some(b"export-secret"), None))).is_err());
}

#[test]
fn bitwarden_account_restricted_export_explains_what_to_do() {
    let error = import::read(Format::BitwardenRestrictedJson, BW_RESTRICTED, None).err().unwrap();
    let message = error.to_string();
    assert!(message.contains("account-restricted"), "{message}");
    assert!(message.contains("unencrypted JSON"), "{message}");
    assert!(message.contains("password-protected JSON"), "{message}");
}

#[test]
fn bitwarden_trash_is_unchecked_and_a_large_export_is_fast() {
    let (_dir, mut vault) = new_vault();
    let parsed = import::read(Format::BitwardenJson, BW_JSON, None).unwrap();
    let preview = vault.import_preview(&parsed).unwrap();
    let row = |title: &str| preview.rows.iter().find(|row| row.title == title).unwrap_or_else(|| panic!("missing row {title}"));
    assert!(row("Deleted login").in_recycle_bin && !row("Deleted login").checked_by_default);
    assert!(row("Mail — Josué 📧").checked_by_default && row("Mail — Josué 📧").status == RowStatus::New);
    assert!(row("Mail — Josué 📧").warnings.iter().any(|warning| matches!(warning, Warning::Lost { what: Lost::Favorites, .. })));

    let started = std::time::Instant::now();
    let large = import::read(Format::BitwardenJson, BW_LARGE, None).unwrap();
    assert_eq!(large.drafts.len(), 1000);
    let keys: std::collections::BTreeSet<&str> = large.drafts.iter().map(|draft| draft.key.as_str()).collect();
    assert_eq!(keys.len(), 1000);
    let preview = vault.import_preview(&large).unwrap();
    assert_eq!(preview.rows.len(), 1000);
    assert!(preview.rows.iter().all(|row| row.status == RowStatus::New && row.checked_by_default));
    let elapsed = started.elapsed();
    assert!(elapsed.as_secs() < 10, "Bitwarden large export took {elapsed:?}");
}

#[test]
fn preview_of_ten_thousand_entries_is_fast() {
    let (_dir, mut vault) = new_vault();
    let mut drafts = Vec::with_capacity(import::MAX_ENTRIES);
    for index in 0..import::MAX_ENTRIES {
        drafts.push(draft(Kind::Login, None, &format!("Entry {index}"), &format!("user{index}"), "secret"));
    }
    let parsed = parsed(Format::KeePassXml, drafts);
    let started = std::time::Instant::now();
    let preview = vault.import_preview(&parsed).unwrap();
    let elapsed = started.elapsed();
    assert_eq!(preview.rows.len(), import::MAX_ENTRIES);
    assert!(preview.rows.iter().all(|row| matches!(row.status, RowStatus::New) && row.checked_by_default));
    assert!(elapsed.as_secs() < 10, "preview took {elapsed:?}");
}

#[test]
fn browser_exports_are_detected_by_content_and_listed_as_sources() {
    assert_eq!(import::detect("anything", CHROME_CSV), Some(Format::ChromeCsv));
    assert_eq!(import::detect("renamed.bin", CHROME_CSV), Some(Format::ChromeCsv));
    assert_eq!(import::detect("anything", FIREFOX_CSV), Some(Format::FirefoxCsv));
    assert_eq!(import::detect("renamed.bin", FIREFOX_CSV), Some(Format::FirefoxCsv));
    assert_eq!(import::detect("anything", APPLE_CSV), Some(Format::AppleCsv));
    assert_eq!(import::detect("anything", APPLE_LEGACY), Some(Format::AppleCsv));
    assert_eq!(import::detect("anything", APPLE_ZIP), Some(Format::AppleCsv));
    assert_eq!(import::detect("renamed.bin", APPLE_ZIP), Some(Format::AppleCsv));
    assert_eq!(import::detect("anything", b"name,url,username,password\nsite,https://site.example/,u,p\n"), Some(Format::ChromeCsv));
    for format in [Format::ChromeCsv, Format::FirefoxCsv, Format::AppleCsv] {
        assert!(!import::needs_password(format));
    }
    assert_eq!(Format::ChromeCsv.source(), import::Source::Chrome);
    assert_eq!(Format::FirefoxCsv.source(), import::Source::Firefox);
    assert_eq!(Format::AppleCsv.source(), import::Source::Apple);
    assert_eq!(Format::ChromeCsv.source().name(), "Chrome");
    assert_eq!(Format::FirefoxCsv.source().name(), "Firefox");
    assert_eq!(Format::AppleCsv.source().name(), "Apple Passwords");
    assert_eq!(Format::ChromeCsv.name(), "chrome csv");
    assert_eq!(Format::FirefoxCsv.name(), "firefox csv");
    assert_eq!(Format::AppleCsv.name(), "apple passwords csv");
    let sources = import::known_sources();
    let chrome = import::source_info(import::Source::Chrome).unwrap();
    assert_eq!((chrome.title_key, chrome.help_key, chrome.origin), ("import_source_chrome", "import_source_chrome_subtitle", import::SourceOrigin::File));
    assert!(import::source_accepts(import::Source::Chrome, Format::ChromeCsv));
    assert!(import::source_accepts(import::Source::Firefox, Format::FirefoxCsv));
    assert!(import::source_accepts(import::Source::Apple, Format::AppleCsv));
    assert!(sources.iter().any(|info| info.source == import::Source::FirefoxDevice && info.origin == import::SourceOrigin::FoundOnDevice));
    assert!(sources.iter().any(|info| info.source == import::Source::ChromeDevice && info.origin == import::SourceOrigin::FoundOnDevice));
}

#[test]
fn chrome_csv_keeps_notes_title_fallback_and_unicode() {
    let parsed = import::read(Format::ChromeCsv, CHROME_CSV, None).unwrap();
    assert_eq!(parsed.format, Format::ChromeCsv);
    assert_eq!(parsed.drafts.len(), 6);
    assert_eq!(parsed.warnings, []);
    let github = titled(&parsed, "GitHub");
    assert_eq!(value(github, field::USERNAME).as_deref(), Some("octocat"));
    assert_eq!(value(github, field::PASSWORD).as_deref(), Some("correct-horse-battery"));
    assert_eq!(protected(github, field::PASSWORD), Some(true));
    assert_eq!(value(github, field::URLS).as_deref(), Some("https://github.com/login"));
    assert_eq!(value(github, field::NOTES).as_deref(), Some("Personal account, 2FA on phone"));
    let unicode = titled(&parsed, "Почта");
    assert_eq!(value(unicode, field::USERNAME).as_deref(), Some("Иван"));
    assert_eq!(value(unicode, field::PASSWORD).as_deref(), Some("пароль-пример"));
    assert_eq!(value(unicode, field::NOTES).as_deref(), Some("заметка\nвторая строка"));
    let untitled = titled(&parsed, "no-title.example");
    assert_eq!(value(untitled, field::USERNAME).as_deref(), Some("someone"));
    assert_eq!(value(untitled, field::PASSWORD).as_deref(), Some("secret-from-note"));
    assert_eq!(value(untitled, field::NOTES), None);
    let empty = titled(&parsed, "Empty password");
    assert_eq!(value(empty, field::PASSWORD), None);
    let quoted = titled(&parsed, "Quoted \"site\"");
    assert_eq!(value(quoted, field::PASSWORD).as_deref(), Some("pa\"ss"));
    assert_eq!(value(quoted, field::NOTES).as_deref(), Some("note with \"quotes\" too"));
    let keys: std::collections::BTreeSet<&str> = parsed.drafts.iter().map(|draft| draft.key.as_str()).collect();
    assert_eq!(keys.len(), parsed.drafts.len());
}

#[test]
fn firefox_csv_maps_origins_credentials_and_quoted_fields() {
    let parsed = import::read(Format::FirefoxCsv, FIREFOX_CSV, None).unwrap();
    assert_eq!(parsed.format, Format::FirefoxCsv);
    assert_eq!(parsed.drafts.len(), 5);
    assert_eq!(parsed.warnings, []);
    let github = titled(&parsed, "github.com");
    assert_eq!(value(github, field::USERNAME).as_deref(), Some("octocat"));
    assert_eq!(value(github, field::PASSWORD).as_deref(), Some("correct-horse-battery"));
    assert_eq!(value(github, field::URLS).as_deref(), Some("https://github.com"));
    assert_eq!(github.key, "firefox:{8c3f2a71-5d4e-4b9a-a0c6-2e7f19b4d8a3}");
    let router = titled(&parsed, "router.local");
    assert_eq!(value(router, field::URLS).as_deref(), Some("http://router.local"));
    let bank = titled(&parsed, "bank.example.ru");
    assert_eq!(value(bank, field::USERNAME).as_deref(), Some("Иван Петров"));
    assert_eq!(value(bank, field::PASSWORD).as_deref(), Some("пароль \"с кавычками\""));
    let empty_user = titled(&parsed, "empty-user.example");
    assert_eq!(value(empty_user, field::USERNAME), None);
    assert_eq!(value(empty_user, field::PASSWORD).as_deref(), Some("secret-empty-user"));
    let no_password = titled(&parsed, "no-password.example");
    assert_eq!(value(no_password, field::USERNAME).as_deref(), Some("user-without-password"));
    assert_eq!(value(no_password, field::PASSWORD), None);
    let keys: std::collections::BTreeSet<&str> = parsed.drafts.iter().map(|draft| draft.key.as_str()).collect();
    assert_eq!(keys.len(), parsed.drafts.len());
}

#[test]
fn apple_csv_legacy_and_safari_zip_keep_notes_and_totp() {
    let parsed = import::read(Format::AppleCsv, APPLE_CSV, None).unwrap();
    assert_eq!(parsed.format, Format::AppleCsv);
    assert_eq!(parsed.drafts.len(), 6);
    let github = titled(&parsed, "GitHub");
    assert_eq!(value(github, field::USERNAME).as_deref(), Some("octocat"));
    assert_eq!(value(github, field::PASSWORD).as_deref(), Some("correct-horse-battery"));
    assert_eq!(value(github, field::NOTES).as_deref(), Some("Personal account"));
    let totp = value(github, field::TOTP).unwrap();
    assert!(totp.starts_with("otpauth://totp/") && totp.contains("JBSWY3DPEHPK3PXP"), "{totp}");
    let unicode = titled(&parsed, "Почта");
    assert_eq!(value(unicode, field::NOTES).as_deref(), Some("заметка\nвторая строка"));
    let bank = titled(&parsed, "Bank");
    let bank_totp = value(bank, field::TOTP).unwrap();
    assert!(bank_totp.contains("GEZDGNBVGY3TQOJQ") && bank_totp.contains("SHA256") && bank_totp.contains("digits=8") && bank_totp.contains("period=60"), "{bank_totp}");
    let broken = titled(&parsed, "Broken code");
    assert_eq!(value(broken, field::TOTP), None);
    assert_eq!(value(broken, "custom.TOTP").as_deref(), Some("otpauth://hotp/Example:user?secret=JBSWY3DPEHPK3PXP&counter=1"));
    assert_eq!(protected(broken, "custom.TOTP"), Some(true));
    assert!(parsed.warnings.iter().any(|warning| matches!(warning, Warning::Totp(title) if title == "Broken code")));
    let no_site = titled(&parsed, "No website");
    assert_eq!(value(no_site, field::URLS), None);
    assert_eq!(value(no_site, field::USERNAME).as_deref(), Some("phone-user"));
    let no_password = titled(&parsed, "No password");
    assert_eq!(value(no_password, field::PASSWORD), None);

    let legacy = import::read(Format::AppleCsv, APPLE_LEGACY, None).unwrap();
    assert_eq!(legacy.drafts.len(), 2);
    assert_eq!(value(titled(&legacy, "Zürich"), field::PASSWORD).as_deref(), Some("pässwörd"));
    assert_eq!(value(titled(&legacy, "Zürich"), field::URLS).as_deref(), Some("https://zuerich.example/"));

    let zipped = import::read(Format::AppleCsv, APPLE_ZIP, None).unwrap();
    assert_eq!(zipped.drafts.len(), 2);
    assert_eq!(value(titled(&zipped, "GitHub"), field::PASSWORD).as_deref(), Some("correct-horse-battery"));
    assert!(import::read(Format::AppleCsv, b"PK\x03\x04broken", None).is_err());
}

#[test]
fn firefox_profile_decrypts_aes_and_3des_logins_and_reports_a_primary_password() {
    let fixture = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let parsed = import::read_firefox_profile(&fixture.join("firefox-profile"), None).unwrap();
    assert_eq!(parsed.format, Format::FirefoxCsv);
    assert_eq!(parsed.drafts.len(), 5);
    let github = titled(&parsed, "github.com");
    assert_eq!(value(github, field::USERNAME).as_deref(), Some("octocat"));
    assert_eq!(value(github, field::PASSWORD).as_deref(), Some("correct-horse-battery"));
    assert_eq!(github.key, "firefox:{8c3f2a71-5d4e-4b9a-a0c6-2e7f19b4d8a3}");
    let router = titled(&parsed, "router.local");
    assert_eq!(value(router, field::URLS).as_deref(), Some("http://router.local"));
    let bank = titled(&parsed, "bank.example.ru");
    assert_eq!(value(bank, field::USERNAME).as_deref(), Some("Иван Петров"));
    assert_eq!(value(bank, field::PASSWORD).as_deref(), Some("пароль \"с кавычками\""));
    assert_eq!(value(titled(&parsed, "empty-user.example"), field::USERNAME), None);
    assert_eq!(value(titled(&parsed, "no-password.example"), field::PASSWORD), None);

    let locked = fixture.join("firefox-profile-locked");
    let refused = import::read_firefox_profile(&locked, None).err().unwrap();
    assert!(refused.to_string().contains("primary password"), "{refused}");
    assert!(matches!(import::read_firefox_profile(&locked, Some(b"wrong")), Err(Error::WrongPassword)));
    let opened = import::read_firefox_profile(&locked, Some(b"primary-secret")).unwrap();
    assert_eq!(opened.drafts.len(), 5);
    assert_eq!(value(titled(&opened, "github.com"), field::PASSWORD).as_deref(), Some("correct-horse-battery"));
}

fn firefox_profile_fixture(directory: &std::path::Path) {
    std::fs::create_dir_all(directory).unwrap();
    let fixture = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/firefox-profile");
    for name in ["key4.db", "logins.json"] {
        std::fs::copy(fixture.join(name), directory.join(name)).unwrap();
    }
}

fn chrome_profile_fixture(directory: &std::path::Path) {
    std::fs::create_dir_all(directory).unwrap();
    std::fs::write(directory.join("Login Data"), b"").unwrap();
}

#[test]
fn folders_inside_folders_become_one_group_that_can_be_deleted_and_brought_back() {
    let bitwarden = r#"{"encrypted":false,"folders":[{"id":"1","name":"Work/Servers/Berlin"},{"id":"2","name":"Work"}],"items":[
        {"id":"a","folderId":"1","type":1,"name":"Rack","login":{"username":"root","password":"deep-secret-1"}},
        {"id":"b","folderId":"2","type":1,"name":"Desk","login":{"username":"me","password":"deep-secret-2"}}]}"#;
    let cases: [(Format, &[u8], Option<&[u8]>, &str, &str); 2] =
        [(Format::BitwardenJson, bitwarden.as_bytes(), None, "Rack", "Work / Servers / Berlin"), (Format::Kdbx, KDBX, Some(WORD), "Server", "Work / Servers")];
    for (format, bytes, password, title, expected) in cases {
        let parsed = import::read(format, bytes, Some(&unlock(password, None))).unwrap();
        let (_dir, mut vault) = new_vault();
        vault.import_drafts(&parsed, &Placement::KeepFolders, "desk", NOW).unwrap();
        let group = vault.groups().unwrap().into_iter().find(|group| group.name == expected).unwrap_or_else(|| panic!("{expected}"));
        let entry = vault.entries().unwrap().into_iter().find(|item| item.value(field::TITLE) == Some(title)).unwrap().id;
        vault.update(entry, &[Change::set(field::USERNAME, "edited")]).unwrap();
        vault.move_to(entry, None).unwrap();
        vault.move_to(entry, Some(group.id)).unwrap();
        assert_eq!(vault.delete_group(group.id, GroupTarget::Trash).unwrap(), 1);
        vault.restore_group(expected, &[entry]).unwrap();
        assert!(vault.groups().unwrap().iter().any(|group| group.name == expected), "{expected}");
        assert!(vault.create_group("New/Folder").is_err(), "a typed name stays without /");
    }
}

#[cfg(not(windows))]
#[test]
fn a_new_firefox_is_found_and_folders_without_a_browser_are_not_offered() {
    let home = TempDir::new().unwrap();
    let root = home.path();
    for leftover in [
        ".var/app/org.mozilla.firefox/.mozilla/native-messaging-hosts",
        ".var/app/io.gitlab.librewolf-community/.librewolf/native-messaging-hosts",
        ".var/app/com.google.Chrome/config/google-chrome/NativeMessagingHosts",
        ".var/app/org.chromium.Chromium/config/chromium/NativeMessagingHosts",
        ".var/app/com.microsoft.Edge/config/microsoft-edge/NativeMessagingHosts",
    ] {
        std::fs::create_dir_all(root.join(leftover)).unwrap();
    }
    assert!(import::desktop_browsers_in(root).is_empty(), "KDE leaves such folders for browsers that were never installed");
    let profile = root.join(".config/mozilla/firefox/abc.default-release");
    firefox_profile_fixture(&profile);
    std::fs::create_dir_all(root.join(".config/chromium")).unwrap();
    std::fs::write(root.join(".config/chromium/Local State"), b"{}").unwrap();
    let found = import::desktop_browsers_in(root);
    assert_eq!(found.iter().map(|browser| browser.profile.is_some()).collect::<Vec<_>>(), [true, true]);
    assert_eq!(found[0].profile.as_deref().map(std::path::Path::new), Some(profile.as_path()));
}

#[cfg(not(windows))]
#[test]
fn desktop_detection_finds_profiles_in_standard_flatpak_snap_and_nix_locations() {
    let home = TempDir::new().unwrap();
    let root = home.path();
    let firefox = root.join(".mozilla/firefox");
    let first = firefox.join("aaa.default-release");
    let second = firefox.join("zzz.default");
    firefox_profile_fixture(&first);
    firefox_profile_fixture(&second);
    std::fs::write(
        firefox.join("profiles.ini"),
        format!("[Profile0]\nName=Other\nIsRelative=1\nPath={}\n\n[Profile1]\nName=Default\nIsRelative=1\nPath={}\nDefault=1\n", second.file_name().unwrap().to_string_lossy(), first.file_name().unwrap().to_string_lossy()),
    )
    .unwrap();
    let librewolf = root.join(".var/app/io.gitlab.librewolf-community/.librewolf/abc.default-release");
    firefox_profile_fixture(&librewolf);
    let chromium = root.join("snap/chromium/common/chromium/Default");
    chrome_profile_fixture(&chromium);
    let brave = root.join(".var/app/com.brave.Browser/config/BraveSoftware/Brave-Browser/Default");
    chrome_profile_fixture(&brave);
    let edge = root.join(".config/microsoft-edge/Default");
    chrome_profile_fixture(&edge);
    let vivaldi = root.join(".config/vivaldi/Default");
    chrome_profile_fixture(&vivaldi);
    let opera = root.join(".var/app/com.opera.Opera/config/opera/Default");
    chrome_profile_fixture(&opera);
    std::fs::create_dir_all(root.join(".nix-profile/bin")).unwrap();
    std::fs::write(root.join(".nix-profile/bin/google-chrome"), b"").unwrap();

    let found = import::desktop_browsers_in(root);
    let order: Vec<import::Browser> = found.iter().map(|entry| entry.browser).collect();
    assert_eq!(
        order,
        [
            import::Browser::Firefox,
            import::Browser::LibreWolf,
            import::Browser::Chrome,
            import::Browser::Chromium,
            import::Browser::Brave,
            import::Browser::Vivaldi,
            import::Browser::Edge,
            import::Browser::Opera,
        ]
    );
    assert_eq!(found[0].profile.as_deref().map(std::path::Path::new), Some(first.as_path()));
    assert_eq!(found[0].profiles.len(), 2);
    assert_eq!(found[0].profiles[0].name, "Default");
    assert_eq!(std::path::Path::new(&found[0].profiles[0].path), first.as_path());
    assert_eq!(found[0].profiles[1].name, "Other");
    assert_eq!(found[1].profile.as_deref().map(std::path::Path::new), Some(librewolf.as_path()));
    assert_eq!(found[2].profile, None);
    assert_eq!(found[3].profile.as_deref().map(std::path::Path::new), Some(chromium.as_path()));
    assert_eq!(found[4].profile.as_deref().map(std::path::Path::new), Some(brave.as_path()));
    assert_eq!(found[5].profile.as_deref().map(std::path::Path::new), Some(vivaldi.as_path()));
    assert_eq!(found[6].profile.as_deref().map(std::path::Path::new), Some(edge.as_path()));
    assert_eq!(found[7].profile.as_deref().map(std::path::Path::new), Some(opera.as_path()));

    let entries = import::available_sources(import::Platform::Desktop, &found);
    let ids: Vec<&str> = entries.iter().map(|entry| entry.id).collect();
    assert_eq!(
        &ids[..8],
        ["firefox-device", "librewolf-device", "chrome-device", "chromium-device", "brave-device", "vivaldi-device", "edge-device", "opera-device"]
    );
    assert_eq!(entries[0].origin, import::SourceOrigin::FoundOnDevice);
    assert_eq!(entries[0].path, first.to_string_lossy());
    assert_eq!(entries[0].profiles.len(), 2);
    assert_eq!(entries[1].origin, import::SourceOrigin::FoundOnDevice);
    assert_eq!(entries[2].origin, import::SourceOrigin::File);
    assert!(entries[..8].iter().all(|entry| entry.installed));
    assert_eq!(entries[0].title_key, "import_source_firefox");
    assert_eq!(entries[2].title_key, "import_source_chrome");
    assert_eq!(entries[3].title_key, "import_source_chromium");
    assert!(entries[8..].iter().all(|entry| !entry.installed));
    assert_eq!(ids[8], "tessera");
    assert!(!ids.contains(&"firefox"));
    assert!(!ids.contains(&"chrome"));
    assert!(ids.contains(&"apple"));
    let unique: std::collections::BTreeSet<&str> = ids.iter().copied().collect();
    assert_eq!(unique.len(), entries.len());
    assert!(entries.iter().all(|entry| !entry.logo.is_empty()));
    assert_eq!(entries[8].logo, "tessera");
    assert_eq!(entries.last().unwrap().logo, "apple");
    assert!(import::desktop_browsers_in(&TempDir::new().unwrap().path().join("empty")).is_empty());
}

#[cfg(windows)]
#[test]
fn desktop_detection_finds_profiles_in_the_folders_of_windows() {
    let home = TempDir::new().unwrap();
    let root = home.path();
    let firefox = root.join("AppData/Roaming/Mozilla/Firefox");
    let first = firefox.join("Profiles/aaa.default-release");
    let second = firefox.join("Profiles/zzz.work");
    firefox_profile_fixture(&first);
    firefox_profile_fixture(&second);
    std::fs::write(firefox.join("profiles.ini"), "[Profile0]\r\nName=Default\r\nIsRelative=1\r\nPath=Profiles/aaa.default-release\r\nDefault=1\r\n").unwrap();
    let librewolf = root.join("AppData/Roaming/librewolf/Profiles/abc.default-release");
    firefox_profile_fixture(&librewolf);
    let chromium = [
        "Local/Google/Chrome/User Data/Default",
        "Local/Chromium/User Data/Default",
        "Local/BraveSoftware/Brave-Browser/User Data/Default",
        "Local/Vivaldi/User Data/Default",
        "Local/Microsoft/Edge/User Data/Default",
        "Roaming/Opera Software/Opera Stable/Default",
    ]
    .map(|path| root.join("AppData").join(path));
    for profile in &chromium {
        chrome_profile_fixture(profile);
    }

    let found = import::desktop_browsers_in(root);
    let order: Vec<&str> = found.iter().map(|entry| entry.browser.key()).collect();
    assert_eq!(order, ["firefox", "librewolf", "chrome", "chromium", "brave", "vivaldi", "edge", "opera"]);
    let names: Vec<&str> = found[0].profiles.iter().map(|profile| profile.name.as_str()).collect();
    assert_eq!(names, ["Default", "zzz.work"]);
    assert_eq!(found[1].profile.as_deref().map(std::path::Path::new), Some(librewolf.as_path()));
    for (entry, profile) in found[2..].iter().zip(&chromium) {
        assert_eq!(entry.profile.as_deref().map(std::path::Path::new), Some(profile.as_path()));
    }
    let entries = import::available_sources(import::Platform::Desktop, &found);
    assert_eq!(entries[0].origin, import::SourceOrigin::FoundOnDevice);
    assert_eq!(entries[2].origin, import::SourceOrigin::File, "Chrome's passwords come from its own export");
}

#[test]
fn installed_browser_sources_come_first_on_android_and_firefox_falls_back_to_file_without_a_profile() {
    let home = TempDir::new().unwrap();
    let base = home.path().join(if cfg!(windows) { "AppData/Roaming/Mozilla/Firefox/Profiles" } else { ".mozilla/firefox" });
    // A profile directory without key4.db/logins.json still marks Firefox installed, but it is guided to a file export.
    let profile = base.join("abc.default");
    firefox_profile_fixture(&profile);
    std::fs::remove_file(profile.join("key4.db")).unwrap();
    let found = import::desktop_browsers_in(home.path());
    assert_eq!(found.len(), 1);
    let entries = import::available_sources(import::Platform::Desktop, &found);
    assert_eq!(entries[0].id, "firefox");
    assert!(entries[0].installed);
    assert_eq!(entries[0].origin, import::SourceOrigin::File);
    assert_eq!(entries[0].help_key, "import_source_firefox_subtitle");

    let detected = [
        import::DetectedBrowser { browser: import::Browser::Vanadium, profile: None, profiles: Vec::new(), icon: None },
        import::DetectedBrowser { browser: import::Browser::Firefox, profile: None, profiles: Vec::new(), icon: None },
        import::DetectedBrowser { browser: import::Browser::Chrome, profile: None, profiles: Vec::new(), icon: None },
        import::DetectedBrowser { browser: import::Browser::Brave, profile: None, profiles: Vec::new(), icon: None },
    ];
    let android = import::available_sources(import::Platform::Android, &detected);
    let ids: Vec<&str> = android.iter().map(|entry| entry.id).collect();
    assert_eq!(
        ids,
        [
            "chrome",
            "firefox",
            "brave",
            "vanadium",
            "tessera",
            "bitwarden",
            "1password",
            "keepassxc",
            "apple",
            "samsung-internet",
            "edge",
            "opera",
            "vivaldi",
            "duckduckgo"
        ]
    );
    assert!(android[..4].iter().all(|entry| entry.installed));
    assert!(android[4..].iter().all(|entry| !entry.installed));
    assert_eq!(android[0].title_key, "import_source_chrome");
    assert_eq!(android[0].help_key, "import_source_chrome_subtitle");
    assert_eq!(android[2].title_key, "import_source_brave");
    assert_eq!(android[2].help_key, "import_source_brave_subtitle");
    assert!(android.iter().all(|entry| !entry.logo.is_empty()));
    let unique: std::collections::BTreeSet<&str> = ids.iter().copied().collect();
    assert_eq!(unique.len(), android.len());
}

#[cfg(not(windows))]
#[test]
fn desktop_detection_keeps_one_row_per_browser_with_compact_profile_choices_and_icons() {
    let home = TempDir::new().unwrap();
    let root = home.path();
    let native = root.join(".mozilla/firefox");
    let default = native.join("aaa.default-release");
    let work = native.join("bbb.work");
    firefox_profile_fixture(&default);
    firefox_profile_fixture(&work);
    let flatpak = root.join(".var/app/org.mozilla.firefox/.mozilla/firefox/ccc.default-release");
    firefox_profile_fixture(&flatpak);
    std::fs::write(
        native.join("profiles.ini"),
        format!(
            "[Profile0]\nName=Work\nIsRelative=1\nPath={}\n\n[Profile1]\nName=Default\nIsRelative=1\nPath={}\nDefault=1\n",
            work.file_name().unwrap().to_string_lossy(),
            default.file_name().unwrap().to_string_lossy()
        ),
    )
    .unwrap();
    // Native and Flatpak installs of Brave are one product with one top-level source.
    chrome_profile_fixture(&root.join(".config/BraveSoftware/Brave-Browser/Default"));
    chrome_profile_fixture(&root.join(".var/app/com.brave.Browser/config/BraveSoftware/Brave-Browser/Default"));
    // The installed icon theme is preferred over the bundled fallback.
    let applications = root.join(".local/share/applications");
    std::fs::create_dir_all(&applications).unwrap();
    std::fs::write(applications.join("brave-browser.desktop"), "[Desktop Entry]\nName=Brave\nIcon=brave-browser\n").unwrap();
    let icons = root.join(".local/share/icons/hicolor/scalable/apps");
    std::fs::create_dir_all(&icons).unwrap();
    let icon_path = icons.join("brave-browser.svg");
    std::fs::write(&icon_path, "<svg xmlns=\"http://www.w3.org/2000/svg\"/>").unwrap();

    let found = import::desktop_browsers_in(root);
    let firefox: Vec<&import::DetectedBrowser> = found.iter().filter(|entry| entry.browser == import::Browser::Firefox).collect();
    assert_eq!(firefox.len(), 1);
    assert_eq!(firefox[0].profiles.len(), 3);
    assert_eq!(firefox[0].profiles[0].name, "Default");
    assert_eq!(std::path::Path::new(&firefox[0].profiles[0].path), default.as_path());
    let names: std::collections::BTreeSet<&str> = firefox[0].profiles.iter().map(|profile| profile.name.as_str()).collect();
    assert_eq!(names, ["Default", "Work", "ccc.default-release"].into_iter().collect());
    let brave: Vec<&import::DetectedBrowser> = found.iter().filter(|entry| entry.browser == import::Browser::Brave).collect();
    assert_eq!(brave.len(), 1);
    assert_eq!(brave[0].icon.as_deref().map(std::path::Path::new), Some(icon_path.as_path()));

    let entries = import::available_sources(import::Platform::Desktop, &found);
    let ids: Vec<&str> = entries.iter().map(|entry| entry.id).collect();
    assert_eq!(ids.iter().filter(|id| **id == "firefox-device").count(), 1);
    assert_eq!(ids.iter().filter(|id| **id == "brave-device").count(), 1);
    assert!(!ids.iter().any(|id| *id == "firefox" || *id == "brave"));
    let unique: std::collections::BTreeSet<&str> = ids.iter().copied().collect();
    assert_eq!(unique.len(), entries.len());
    assert!(entries[..found.len()].iter().all(|entry| entry.installed));
    assert_eq!(entries[0].profiles.len(), 3);
    let brave_entry = entries.iter().find(|entry| entry.id == "brave-device").unwrap();
    assert_eq!(brave_entry.icon.as_deref().map(std::path::Path::new), Some(icon_path.as_path()));

    // Without a Default flag, the most recently used login database is chosen first.
    let recent = TempDir::new().unwrap();
    let base = recent.path().join(".mozilla/firefox");
    let older = base.join("older.default-release");
    let newer = base.join("newer.work");
    firefox_profile_fixture(&older);
    firefox_profile_fixture(&newer);
    let old_time = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
    std::fs::OpenOptions::new().write(true).open(older.join("logins.json")).unwrap().set_modified(old_time).unwrap();
    let detected = import::desktop_browsers_in(recent.path());
    assert_eq!(detected.len(), 1);
    assert_eq!(std::path::Path::new(&detected[0].profiles[0].path), newer.as_path());
}

#[cfg(windows)]
fn thread_cpu_time() -> std::time::Duration {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentThread, GetThreadTimes};
    let mut times = [FILETIME::default(); 4];
    let [created, exited, kernel, user] = &mut times;
    assert_ne!(unsafe { GetThreadTimes(GetCurrentThread(), created, exited, kernel, user) }, 0);
    let ticks = |time: FILETIME| u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime);
    std::time::Duration::from_nanos((ticks(times[2]) + ticks(times[3])) * 100)
}

#[cfg(unix)]
fn thread_cpu_time() -> std::time::Duration {
    let mut now = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    assert_eq!(unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut now) }, 0);
    std::time::Duration::new(now.tv_sec as u64, now.tv_nsec as u32)
}

#[test]
fn chrome_large_export_is_fast_and_keeps_all_entries() {
    let (_dir, mut vault) = new_vault();
    let started = thread_cpu_time();
    let large = import::read(Format::ChromeCsv, CHROME_LARGE, None).unwrap();
    assert_eq!(large.drafts.len(), import::MAX_ENTRIES);
    let keys: std::collections::BTreeSet<&str> = large.drafts.iter().map(|draft| draft.key.as_str()).collect();
    assert_eq!(keys.len(), import::MAX_ENTRIES);
    let preview = vault.import_preview(&large).unwrap();
    assert_eq!(preview.rows.len(), import::MAX_ENTRIES);
    assert!(preview.rows.iter().all(|row| row.status == RowStatus::New && row.checked_by_default));
    let spent = thread_cpu_time() - started;
    assert!(spent.as_secs() < 10, "reading and previewing the Chrome large export took {spent:?} of processor time");
}

#[test]
fn ssh_keys_that_are_hidden_are_reported_as_skipped_in_the_preview_and_the_result() {
    let parsed = import::read(Format::BitwardenJson, BW_JSON, None).unwrap();
    let (_dir, mut vault) = new_vault();
    let preview = vault.import_preview(&parsed).unwrap();
    let report = vault.import_drafts(&parsed, &Placement::KeepFolders, "phone", NOW).unwrap();
    assert_eq!(report.added + report.skipped_recycle, parsed.drafts.len());
    if tessera_core::SSH_KEYS {
        assert!(report.skipped.is_empty());
        assert!(vault.entries().unwrap().iter().any(|item| item.kind == Kind::Ssh));
    } else {
        assert!(report.skipped.iter().any(|skipped| skipped.title == "My ssh key" && skipped.reason == import::SkipReason::Ssh));
        assert!(preview.rows.iter().all(|row| row.kind != Kind::Ssh));
        assert!(vault.entries().unwrap().iter().all(|item| item.kind != Kind::Ssh));
    }
}

#[test]
fn undoing_an_import_hides_the_groups_it_created_and_restoring_brings_them_back() {
    let (_dir, mut vault) = new_vault();
    let existing = vault.create_group("Personal").unwrap();
    let drafts = vec![
        draft(Kind::Login, Some("Projects"), "Git", "me", "secret-1"),
        draft(Kind::Login, Some("Personal"), "Mail", "me", "secret-2"),
    ];
    let report = vault.import_drafts(&parsed(Format::KeePassXml, drafts), &Placement::KeepFolders, "phone", NOW).unwrap();
    assert_eq!(report.added, 2);
    let projects = vault.groups().unwrap().into_iter().find(|group| group.name == "Projects").unwrap();
    let git = vault.entries().unwrap().into_iter().find(|item| item.value(field::TITLE) == Some("Git")).unwrap().id;
    let mail = vault.entries().unwrap().into_iter().find(|item| item.value(field::TITLE) == Some("Mail")).unwrap().id;

    assert_eq!(vault.undo_import(report.activity).unwrap(), 2);
    let names: Vec<String> = vault.groups().unwrap().into_iter().map(|group| group.name).collect();
    assert_eq!(names, ["Personal"], "the import-created group is gone from the group list");
    assert_eq!(vault.trashed().unwrap().len(), 2);
    assert!(vault.item(projects.id).is_err(), "the import-created group is removed, not left as a trashed record older clients would show");
    assert!(vault.trashed().unwrap().iter().all(|item| item.kind != Kind::Group), "older clients never see a trashed group row");

    assert_eq!(vault.restore_many(&[git, mail]).unwrap(), 2);
    let group = vault.group_of(git).unwrap().unwrap();
    assert_eq!(group.name, "Projects", "the entry comes back with its group");
    assert_eq!(vault.item(git).unwrap().group(), Some(group.id));
    assert_eq!(vault.item(mail).unwrap().group(), Some(existing));
    let names: Vec<String> = vault.groups().unwrap().into_iter().map(|group| group.name).collect();
    assert!(names.contains(&"Projects".to_owned()));
}

#[test]
fn restored_groups_keep_names_with_line_breaks_and_reuse_a_group_that_differs_only_in_case() {
    let (_dir, mut vault) = new_vault();
    let drafts = vec![
        draft(Kind::Login, Some("Family"), "Router", "admin", "secret-1"),
        draft(Kind::Login, Some("Projects"), "Git", "me", "secret-2"),
    ];
    let report = vault.import_drafts(&parsed(Format::KeePassXml, drafts), &Placement::KeepFolders, "phone", NOW).unwrap();
    let family = vault.groups().unwrap().into_iter().find(|group| group.name == "Family").unwrap();
    vault.rename_group(family.id, "Family\nHome").unwrap();
    let router = vault.entries().unwrap().into_iter().find(|item| item.value(field::TITLE) == Some("Router")).unwrap().id;
    let git = vault.entries().unwrap().into_iter().find(|item| item.value(field::TITLE) == Some("Git")).unwrap().id;
    let mut named = vault.undo_preview(report.activity).unwrap().groups;
    named.sort();
    assert_eq!(named, ["Family\nHome", "Projects"], "the confirmation can name the groups that go");

    assert_eq!(vault.undo_import(report.activity).unwrap(), 2);
    let own = vault.create_group("projects").unwrap();
    assert_eq!(vault.restore_many(&[router, git]).unwrap(), 2);
    assert_eq!(vault.group_of(router).unwrap().unwrap().name, "Family\nHome", "a line break does not cut the journal record");
    assert_eq!(vault.item(git).unwrap().group(), Some(own), "an existing group is reused whatever its case, like the import does");
    let names: Vec<String> = vault.groups().unwrap().into_iter().map(|group| group.name).collect();
    assert_eq!(names.iter().filter(|name| name.eq_ignore_ascii_case("projects")).count(), 1, "{names:?}");
}

#[test]
fn wrong_master_passwords_are_throttled_with_a_growing_wait() {
    let directory = TempDir::new().unwrap();
    let path = directory.path().join("replica.db");
    drop(Vault::create(&path, VAULT_WORD, kdf()).unwrap());
    assert!(matches!(Vault::unlock(&path, b"wrong"), Err(Error::WrongPassword)));
    assert!(matches!(Vault::unlock(&path, b"wrong"), Err(Error::WrongPassword)));
    let throttled = Vault::unlock(&path, b"wrong").err().unwrap();
    assert!(matches!(throttled, Error::Throttled { seconds: 5 }), "{throttled}");
    assert!(throttled.to_string().contains("Try again in 5 s"), "{throttled}");
    assert!(matches!(Vault::unlock(&path, VAULT_WORD), Err(Error::Throttled { .. })), "a correct password still waits out the throttle");
    assert!(matches!(Vault::unlock(&path, b"wrong"), Err(Error::Throttled { .. })));
}

#[test]
fn the_throttle_is_kept_next_to_the_vault_and_covers_every_password_check() {
    let directory = TempDir::new().unwrap();
    let path = directory.path().join("replica.db");
    let mut vault = Vault::create(&path, VAULT_WORD, kdf()).unwrap();
    let keys = vault.keys().clone();
    assert!(vault.entries().unwrap().is_empty());
    assert!(matches!(Vault::unlock(&path, b"wrong"), Err(Error::WrongPassword)));
    assert!(matches!(Vault::unlock(&path, b"wrong"), Err(Error::WrongPassword)));
    assert!(matches!(Vault::unlock(&path, b"wrong"), Err(Error::Throttled { seconds: 5 })));
    let state = directory.path().join("replica.db.attempts");
    assert!(state.is_file(), "the attempt state is a small file next to the vault");
    let mut fresh = Vault::with_keys(&path, keys).unwrap();
    assert!(matches!(fresh.export(VAULT_WORD, kdf(), "desk", NOW), Err(Error::Throttled { .. })), "export waits too");
    assert!(matches!(fresh.backup(VAULT_WORD, kdf(), NOW), Err(Error::Throttled { .. })), "making a backup waits too");
    assert!(matches!(fresh.verify_password(b"wrong"), Err(Error::Throttled { .. })), "the password check waits too");
    assert!(matches!(fresh.create_hidden_space(VAULT_WORD, b"hidden password"), Err(Error::Throttled { .. })), "the hidden space waits too");
    tessera_core::attempts::succeed(&path);
    assert!(fresh.verify_password(VAULT_WORD).is_ok());
    assert!(fresh.backup(VAULT_WORD, kdf(), NOW).is_ok());
}

#[test]
fn a_new_vault_does_not_inherit_the_old_attempt_state() {
    let directory = TempDir::new().unwrap();
    let path = directory.path().join("replica.db");
    std::fs::write(directory.path().join("replica.db.attempts"), r#"{"failures":9,"until":9999999999999,"seconds":5}"#).unwrap();
    let vault = Vault::create(&path, VAULT_WORD, kdf()).unwrap();
    assert!(!directory.path().join("replica.db.attempts").exists(), "the stale attempt state goes with the old vault");
    assert!(vault.verify_password(VAULT_WORD).is_ok());
}
