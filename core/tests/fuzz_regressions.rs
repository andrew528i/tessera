use std::path::Path;

use pollster::block_on;
use tessera_core::crypto::KdfParams;
use tessera_core::form::{self, Field, FieldKind, Input};
use tessera_core::import::{self, Format, Unlock};
use tessera_core::item::field;
use tessera_core::members::{self, Claim, DeviceKind, Members};
use tessera_core::protocol::{Blob, Hello, Page, Welcome};
use tessera_core::sync::{self, Applied, Remote, Replica};
use tessera_core::totp::Totp;
use tessera_core::{Error, Header, Id, Item, Keys, Result, site};

fn fake_header() -> Header {
    Header {
        format: tessera_core::keys::FORMAT,
        vault: Id([1; 16]),
        epoch: 1,
        kdf: KdfParams { memory_kib: KdfParams::MIN_MEMORY_KIB, iterations: KdfParams::MIN_ITERATIONS, parallelism: 1, salt: vec![0; 16] },
        wrapped: vec![0; 32],
        signer: Some(vec![0; 2592]),
        lineage: Vec::new(),
        seal: Some(vec![0; 64]),
    }
}

fn item_keys() -> Keys {
    let mut secret = b"TS2".to_vec();
    secret.extend_from_slice(&1u32.to_be_bytes());
    secret.extend_from_slice(&1u32.to_be_bytes());
    secret.extend_from_slice(&1u32.to_be_bytes());
    secret.extend_from_slice(&[0x42; 32]);
    Keys::from_secret(&secret).unwrap()
}

struct Stuck {
    page: Page,
    calls: usize,
}

impl Remote for Stuck {
    async fn hello(&mut self, _hello: Hello) -> Result<Welcome> {
        Ok(Welcome {
            hello: Hello { header: Some(fake_header()), statements: members::digest_of(&[]), log: Id([7; 16]), seq: 0 },
            statements: None,
            cursor: 0,
        })
    }

    async fn statements(&mut self, _header: Option<Header>, _statements: Vec<Vec<u8>>) -> Result<()> {
        Ok(())
    }

    async fn pull(&mut self, _since: u64) -> Result<Page> {
        self.calls += 1;
        if self.calls > 64 {
            return Err(Error::Network("gave up".into()));
        }
        Ok(self.page.clone())
    }

    async fn push(&mut self, _log: Id, _page: Page) -> Result<Applied> {
        Ok(Applied::default())
    }

    async fn blob(&mut self, _id: Id) -> Result<Option<Blob>> {
        Ok(None)
    }

    async fn put_blob(&mut self, _blob: Blob) -> Result<()> {
        Ok(())
    }

    async fn missing(&mut self) -> Result<Vec<Id>> {
        Ok(Vec::new())
    }
}

#[test]
#[ignore = "F-01"]
fn f01_sync_stops_when_the_peer_page_does_not_advance() {
    let mut replica = Replica::open_with_logs(Path::new(":memory:"), Some(Path::new("/dev/null/never-created"))).unwrap();
    replica.adopt(Some(&fake_header()), &[]).unwrap();
    let mut remote = Stuck { page: Page { versions: Vec::new(), blobs: Vec::new(), next: 0, more: true }, calls: 0 };
    let _ = block_on(sync::sync(&mut replica, "peer", &mut remote));
    assert!(remote.calls <= 64, "sync kept pulling pages without making progress");
}

#[test]
#[ignore = "F-02"]
fn f02_label_login_survives_a_cyrillic_email_line() {
    let text = std::str::from_utf8(include_bytes!("fuzz-regressions/F-02.bin")).unwrap();
    let _ = form::label_login(text);
}

#[test]
#[ignore = "F-03"]
fn f03_a_backslash_authority_is_not_bank_dot_com() {
    let text = std::str::from_utf8(include_bytes!("fuzz-regressions/F-03.bin")).unwrap();
    let url = format!("https://{text}@bank.com");
    assert_ne!(site::site(&url).as_deref(), Some("bank.com"), "{url}");
}

#[test]
#[ignore = "F-04"]
fn f04_an_item_that_seals_opens_again() {
    let data = include_bytes!("fuzz-regressions/F-04.bin");
    assert_eq!(data[0], 0);
    let item: Item = serde_json::from_slice(&data[1..]).unwrap();
    assert_eq!(item.value(field::TITLE), None);
    let keys = item_keys();
    let sealed = keys.seal_item(&item).unwrap();
    assert!(keys.open_item(item.id, 1, &sealed).is_ok());
}

#[test]
#[ignore = "F-05"]
fn f05_a_totp_issuer_with_a_colon_round_trips() {
    let text = std::str::from_utf8(include_bytes!("fuzz-regressions/F-05.bin")).unwrap();
    let parsed = Totp::parse(text).unwrap();
    assert_eq!(Totp::parse(&parsed.uri()).unwrap(), parsed);
}

#[test]
#[ignore = "F-06"]
fn f06_a_totp_query_issuer_round_trips() {
    let text = std::str::from_utf8(include_bytes!("fuzz-regressions/F-06.bin")).unwrap();
    let parsed = Totp::parse(text).unwrap();
    assert_eq!(Totp::parse(&parsed.uri()).unwrap(), parsed);
}

#[test]
#[ignore = "F-07"]
fn f07_item_merge_does_not_depend_on_order_for_format() {
    let data = include_bytes!("fuzz-regressions/F-07.bin");
    let split = data.iter().position(|byte| *byte == 0).unwrap();
    let first: Item = serde_json::from_slice(&data[..split]).unwrap();
    let second: Item = serde_json::from_slice(&data[split + 1..]).unwrap();
    let mut left = first.clone();
    left.merge(&second).unwrap();
    let mut right = second.clone();
    right.merge(&first).unwrap();
    assert_eq!(left, right);
}

#[test]
#[ignore = "F-08"]
fn f08_a_malformed_kdbx_is_an_error_not_a_panic() {
    let secret = Unlock { password: Some(b"probe-pass"), key_file: None };
    let data = include_bytes!("fuzz-regressions/F-08.bin");
    let _ = import::detect("file.bin", data);
    let _ = import::read(Format::Kdbx, data, Some(&secret));
}

#[test]
#[ignore = "F-09"]
fn f09_a_rename_at_the_same_time_as_add_survives() {
    let kdf = KdfParams::with_cost(KdfParams::MIN_MEMORY_KIB, KdfParams::MIN_ITERATIONS, 1).unwrap();
    let (header, keys) = Header::create(b"fuzz", kdf).unwrap();
    let fingerprint = "a".repeat(43);
    let mut found = false;
    for index in 0..200u32 {
        let name = format!("old{index}");
        let renamed = format!("new{index}");
        let add = members::sign_vault(Claim::Add { fingerprint: fingerprint.clone(), name, kind: DeviceKind::Mobile }, 5, &header, &keys).unwrap();
        let rename = members::sign_vault(Claim::Rename { fingerprint: fingerprint.clone(), name: renamed.clone() }, 5, &header, &keys).unwrap();
        if members::read(&rename, &header).unwrap().digest < members::read(&add, &header).unwrap().digest {
            let members = Members::compute(Some(&header), &[add, rename]);
            assert_eq!(members.get(&fingerprint).unwrap().name, renamed);
            found = true;
            break;
        }
    }
    assert!(found, "no rename sorted before its add");
}

#[test]
#[ignore = "F-10"]
fn f10_a_focused_phone_field_is_not_a_manual_username() {
    let mut field = Field::default();
    field.key = "phone".into();
    field.label = Some("Phone number".into());
    field.kind = FieldKind::Phone;
    field.visible = true;
    field.focused = true;
    field.max_length = -1;
    let input = Input { fields: vec![field], manual: true, ..Input::default() };
    let verdict = form::classify(&input);
    assert!(!verdict.usernames.contains(&0), "a phone field became a username on a manual request");
}

#[test]
#[ignore = "F-11"]
fn f11_a_migration_secret_survives_the_rendered_link() {
    let text = std::str::from_utf8(include_bytes!("fuzz-regressions/F-11.bin")).unwrap();
    let parsed = Totp::parse(text).unwrap();
    assert_eq!(Totp::parse(&parsed.uri()).unwrap(), parsed);
}

#[test]
#[ignore = "F-12"]
fn f12_a_phone_field_with_number_is_not_a_username() {
    let mut masked = Field::default();
    masked.key = "card".into();
    masked.label = Some("Card number".into());
    masked.kind = FieldKind::Phone;
    masked.masked = true;
    masked.visible = true;
    masked.max_length = -1;
    let verdict = form::classify(&Input { fields: vec![masked], ..Input::default() });
    assert!(!verdict.usernames.contains(&0), "a masked card-number field became a username");

    let mut phone = Field::default();
    phone.key = "phone".into();
    phone.label = Some("Last name".into());
    phone.hint = Some("phoneNumber".into());
    phone.autocomplete = "current-password".into();
    phone.kind = FieldKind::Phone;
    phone.visible = true;
    phone.max_length = -1;
    let verdict = form::classify(&Input { fields: vec![phone], ..Input::default() });
    assert!(!verdict.usernames.contains(&0), "a phoneNumber field with a password hint became a username");
}
