#![no_main]

use std::path::Path;
use std::sync::{Mutex, OnceLock};

use arbitrary::Unstructured;
use libfuzzer_sys::fuzz_target;
use prost::Message;
use tessera_core::crypto::KdfParams;
use tessera_core::inbox;
use tessera_core::members::{self, Claim, DeviceKind, Members};
use tessera_core::protocol::{Blob, Hello, Page, Welcome};
use tessera_core::sync::{self, Applied, Remote, Replica};
use tessera_core::{Error, Header, Id, Keys, Result};
use tessera_net::pb;
use tessera_net::{Codes, Invite, convert, invites::LegacyDevice};

fn fake_header() -> &'static Header {
    static HEADER: OnceLock<Header> = OnceLock::new();
    HEADER.get_or_init(|| Header {
        format: tessera_core::keys::FORMAT,
        vault: Id([1; 16]),
        epoch: 1,
        kdf: KdfParams { memory_kib: KdfParams::MIN_MEMORY_KIB, iterations: KdfParams::MIN_ITERATIONS, parallelism: 1, salt: vec![0; 16] },
        wrapped: vec![0; 32],
        signer: Some(vec![0; 2592]),
        lineage: Vec::new(),
        seal: Some(vec![0; 64]),
    })
}

fn real_vault() -> &'static (Header, Keys) {
    static VAULT: OnceLock<(Header, Keys)> = OnceLock::new();
    VAULT.get_or_init(|| {
        let kdf = KdfParams::with_cost(KdfParams::MIN_MEMORY_KIB, KdfParams::MIN_ITERATIONS, 1).unwrap();
        Header::create(b"fuzz", kdf).unwrap()
    })
}

static DEVICE: Mutex<Option<(aws_lc_rs::signature::PqdsaKeyPair, Vec<u8>)>> = Mutex::new(None);

fn fresh_replica(header: Option<&Header>) -> Replica {
    let logs = Path::new("/dev/null/never-created");
    let mut replica = Replica::open_with_logs(Path::new(":memory:"), Some(logs)).unwrap();
    if let Some(header) = header {
        replica.adopt(Some(header), &[]).unwrap();
    }
    replica
}

fn clean<'a>(u: &mut Unstructured<'a>, min: usize, max: usize) -> String {
    let len = u.int_in_range(min..=max).unwrap_or(min);
    (0..len).map(|index| char::from(b'a' + ((index as u8).wrapping_mul(7) % 26))).collect()
}

fn fingerprintish(u: &mut Unstructured<'_>) -> String {
    let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    (0..43).map(|_| alphabet[uint(u, alphabet.len() - 1)] as char).collect()
}

fn uint(u: &mut Unstructured<'_>, max: usize) -> usize {
    if max == 0 { return 0; }
    u.int_in_range(0..=max).unwrap_or(0)
}

fn page_case(rest: &[u8]) {
    let Ok(message) = pb::Page::decode(rest) else {
        return;
    };
    let Ok(page) = convert::page_from(message) else {
        return;
    };
    let encoded = convert::page_to(&page).encode_to_vec();
    let decoded = pb::Page::decode(encoded.as_slice()).unwrap();
    assert_eq!(convert::page_from(decoded).unwrap(), page, "a page changed on the wire");
    let mut replica = fresh_replica(Some(fake_header()));
    let before = replica.version_count().unwrap();
    let before_statements = replica.statements().unwrap().len();
    match replica.accept_push("peer", Id([3; 16]), &page) {
        Err(_) => {
            assert_eq!(replica.version_count().unwrap(), before, "a rejected page changed the vault");
            assert_eq!(replica.statements().unwrap().len(), before_statements);
            let pulled = replica.serve_pull("other", 0).unwrap();
            assert!(pulled.versions.is_empty() && pulled.blobs.is_empty(), "a rejected page left versions behind");
        }
        Ok(applied) => {
            let after = replica.version_count().unwrap();
            assert!(after <= before + applied.versions);
            let _ = replica.serve_pull("other", 0).unwrap();
            let _ = replica.missing().unwrap();
        }
    }
}

fn hello_case(rest: &[u8]) {
    let Ok(message) = pb::HelloRequest::decode(rest) else {
        return;
    };
    let Ok(hello) = convert::hello_from(message) else {
        return;
    };
    let encoded = convert::hello_to(&hello).encode_to_vec();
    let decoded = pb::HelloRequest::decode(encoded.as_slice()).unwrap();
    assert_eq!(convert::hello_from(decoded).unwrap(), hello, "a hello changed on the wire");
    let mut replica = fresh_replica(Some(fake_header()));
    if let Ok(welcome) = replica.welcome("peer", hello.clone()) {
        let encoded = convert::welcome_to(&welcome).encode_to_vec();
        let decoded = pb::Welcome::decode(encoded.as_slice()).unwrap();
        assert_eq!(convert::welcome_from(decoded).unwrap(), welcome, "a welcome changed on the wire");
    }
}

fn welcome_case(rest: &[u8]) {
    let Ok(message) = pb::Welcome::decode(rest) else {
        return;
    };
    let Ok(welcome) = convert::welcome_from(message) else {
        return;
    };
    let encoded = convert::welcome_to(&welcome).encode_to_vec();
    let decoded = pb::Welcome::decode(encoded.as_slice()).unwrap();
    assert_eq!(convert::welcome_from(decoded).unwrap(), welcome, "a welcome changed on the wire");
    let mut replica = fresh_replica(None);
    let before_header = replica.header().unwrap().is_some();
    let before_versions = replica.version_count().unwrap();
    let before_statements = replica.statements().unwrap().len();
    let statements = welcome.statements.clone().unwrap_or_default();
    if replica.adopt(welcome.hello.header.as_ref(), &statements).is_err() {
        assert_eq!(replica.header().unwrap().is_some(), before_header, "a rejected welcome changed the header");
        assert_eq!(replica.version_count().unwrap(), before_versions);
        assert_eq!(replica.statements().unwrap().len(), before_statements);
    }
}

fn statements_case(rest: &[u8]) {
    let Ok(message) = pb::StatementList::decode(rest) else {
        return;
    };
    let mut replica = fresh_replica(Some(fake_header()));
    let before = replica.statements().unwrap().len();
    for statement in &message.statements {
        let _ = members::version(statement);
        let _ = members::read(statement, fake_header());
    }
    match replica.accept_statements("peer", None, &message.statements) {
        Ok(added) => assert_eq!(replica.statements().unwrap().len(), before + added, "accepted statements were not stored"),
        Err(_) => assert_eq!(replica.statements().unwrap().len(), before, "a rejected device list changed the vault"),
    }
}

fn raw_statement_case(rest: &[u8]) {
    let _ = members::version(rest);
    let _ = members::read(rest, fake_header());
    let owned = rest.to_vec();
    let _ = Members::compute(Some(fake_header()), std::slice::from_ref(&owned));
    let mut replica = fresh_replica(Some(fake_header()));
    let before = replica.statements().unwrap().len();
    match replica.accept_statements("peer", None, std::slice::from_ref(&owned)) {
        Ok(added) => assert_eq!(replica.statements().unwrap().len(), before + added),
        Err(_) => assert_eq!(replica.statements().unwrap().len(), before),
    }
    let _ = replica.add_statement(rest);
}

fn signed_cases(rest: &[u8]) {
    let mut u = Unstructured::new(rest);
    let (header, keys) = real_vault();
    let at = u.arbitrary::<u64>().unwrap_or(0);
    let kind = uint(&mut u, 4);
    match kind {
        0 => {
            let fingerprint = fingerprintish(&mut u);
            let name = clean(&mut u, 1, 20);
            let device_kind = if u.arbitrary::<bool>().unwrap_or(false) { DeviceKind::Mobile } else { DeviceKind::Desktop };
            let claim = Claim::Add { fingerprint: fingerprint.clone(), name: name.clone(), kind: device_kind };
            let signed = members::sign_vault(claim.clone(), at, header, keys).expect("a valid add is signed");
            let read = members::read(&signed, header).expect("a signed add reads back");
            assert_eq!(read.claim, claim);
            assert_eq!(read.at, at);
            let members = Members::compute(Some(header), &[signed]);
            let member = members.get(&fingerprint).expect("an added device is a member");
            assert_eq!(member.name, name);
        }
        1 => {
            let fingerprint = fingerprintish(&mut u);
            let name = clean(&mut u, 1, 20);
            let renamed = clean(&mut u, 1, 20);
            let add = members::sign_vault(Claim::Add { fingerprint: fingerprint.clone(), name, kind: DeviceKind::Mobile }, at, header, keys).unwrap();
            let rename = members::sign_vault(Claim::Rename { fingerprint: fingerprint.clone(), name: renamed.clone() }, at.saturating_add(1), header, keys).unwrap();
            let members = Members::compute(Some(header), &[add, rename]);
            if !(fuzz_support::known("F-09") && at == u64::MAX) {
                assert_eq!(members.get(&fingerprint).unwrap().name, renamed);
            }
        }
        2 => {
            let fingerprint = fingerprintish(&mut u);
            let add = members::sign_vault(Claim::Add { fingerprint: fingerprint.clone(), name: "Phone".into(), kind: DeviceKind::Mobile }, at, header, keys).unwrap();
            let remove = members::sign_vault(Claim::Remove { fingerprint: fingerprint.clone() }, at, header, keys).unwrap();
            let members = Members::compute(Some(header), &[add, remove]);
            assert!(!members.contains(&fingerprint));
            assert!(members.removed.contains(&fingerprint));
        }
        3 => {
            let claim = Claim::Inbox { key: vec![u.arbitrary::<u8>().unwrap_or(0); inbox::PUBLIC_KEY_LEN] };
            let signed = members::sign_vault(claim.clone(), at, header, keys).expect("an inbox key is signed");
            let read = members::read(&signed, header).expect("a signed inbox key reads back");
            assert_eq!(read.claim, claim);
            let members = Members::compute(Some(header), &[signed]);
            assert_eq!(members.inbox.as_deref(), Some(claim_key(&claim).as_slice()));
        }
        _ => {
            use aws_lc_rs::encoding::AsDer;
            use aws_lc_rs::signature::{KeyPair, ML_DSA_87_SIGNING, PqdsaKeyPair};
            let (key, fingerprint) = {
                let mut guard = DEVICE.lock().unwrap();
                if guard.is_none() {
                    let pair = PqdsaKeyPair::generate(&ML_DSA_87_SIGNING).unwrap();
                    let key = pair.public_key().as_der().unwrap().as_ref().to_vec();
                    *guard = Some((pair, key));
                }
                let (_, key) = guard.as_ref().unwrap();
                (key.clone(), members::fingerprint(key))
            };
            let address = format!("10.0.0.{}:7700", uint(&mut u, 255));
            let claim = Claim::Profile { fingerprint: fingerprint.clone(), kind: DeviceKind::Mobile, addresses: vec![address.clone()], push: None };
            let signed = members::sign_device(claim.clone(), at, &key, |message| {
                let guard = DEVICE.lock().unwrap();
                let (pair, _) = guard.as_ref().unwrap();
                let mut signature = vec![0u8; 4627];
                let length = pair.sign(message, &mut signature).map_err(|_| Error::Crypto)?;
                signature.truncate(length);
                Ok(signature)
            })
            .expect("a device signs its own profile");
            let read = members::read(&signed, header).expect("a signed profile reads back");
            assert_eq!(read.claim, claim);
            let add = members::sign_vault(Claim::Add { fingerprint: fingerprint.clone(), name: "Phone".into(), kind: DeviceKind::Mobile }, 0, header, keys).unwrap();
            let members = Members::compute(Some(header), &[add, signed]);
            let member = members.get(&fingerprint).expect("a profiled device is a member");
            assert_eq!(member.addresses, [address]);
        }
    }
}

fn claim_key(claim: &Claim) -> Vec<u8> {
    match claim {
        Claim::Inbox { key } => key.clone(),
        _ => Vec::new(),
    }
}

fn net_case(rest: &[u8]) {
    let text = String::from_utf8_lossy(rest);
    if let Ok(invite) = Invite::parse(&text) {
        let uri = invite.uri();
        let again = Invite::parse(&uri).expect("a rendered pairing link parses again");
        assert_eq!(again, invite);
        let _ = invite.address();
    }
    if let Ok(devices) = serde_json::from_slice::<Vec<LegacyDevice>>(rest) {
        let fingerprints = tessera_net::legacy_fingerprints(&devices);
        assert!(fingerprints.len() <= devices.len());
    }
    let store = Codes::default();
    let text = String::from_utf8_lossy(rest);
    let mut parts = text.splitn(2, '\u{1}');
    let code = parts.next().unwrap_or("");
    let sender = parts.next().unwrap_or("SMS");
    let now = rest.first().copied().unwrap_or(0) as u64;
    if let Ok(added) = store.add(code, sender, "dev", now)
        && added
    {
        assert!(code.trim().len() >= 4 && code.trim().len() <= 10);
        assert!(code.trim().bytes().all(|byte| byte.is_ascii_digit()));
        assert_ne!(store.recent(now).len(), 0);
    }
}

struct Hostile {
    page: Page,
    calls: usize,
}

impl Remote for Hostile {
    async fn hello(&mut self, _hello: Hello) -> Result<Welcome> {
        Ok(Welcome {
            hello: Hello {
                header: Some(fake_header().clone()),
                statements: members::digest_of(&[]),
                log: Id([7; 16]),
                seq: 0,
            },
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

fn session_case(rest: &[u8]) {
    let page = match pb::Page::decode(rest).ok().and_then(|message| convert::page_from(message).ok()) {
        Some(page) => page,
        None => {
            let more = rest.first().is_some_and(|byte| byte & 1 != 0);
            Page { more, ..Page::default() }
        }
    };
    let mut replica = fresh_replica(Some(fake_header()));
    let mut remote = Hostile { page, calls: 0 };
    let result = pollster::block_on(sync::sync(&mut replica, "peer", &mut remote));
    if !fuzz_support::known("F-01") {
        assert!(remote.calls <= 64, "sync kept pulling pages without making progress: {result:?}");
    }
    if result.is_ok() {
        let _ = replica.version_count().unwrap();
    }
}

fuzz_target!(|data: &[u8]| {
    let Some(first) = data.first().copied() else {
        return;
    };
    let rest = &data[1..];
    match first {
        0 => page_case(rest),
        1 => hello_case(rest),
        2 => welcome_case(rest),
        3 => statements_case(rest),
        4 => raw_statement_case(rest),
        5 => signed_cases(rest),
        6 => net_case(rest),
        7 => session_case(rest),
        _ => page_case(data),
    }
});
