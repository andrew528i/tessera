#![no_main]

use std::sync::OnceLock;

use arbitrary::{Result as ArbitraryResult, Unstructured};
use libfuzzer_sys::fuzz_target;
use tessera_core::crypto::KdfParams;
use tessera_core::import::{self, Format, Unlock};
use tessera_core::inbox::{self, LockedLogin};
use tessera_core::{Id, backup};

fn kdf() -> KdfParams {
    KdfParams::with_cost(KdfParams::MIN_MEMORY_KIB, KdfParams::MIN_ITERATIONS, 1).unwrap()
}

fn backup_raw(data: &[u8]) {
    let Ok(info) = backup::info(data) else {
        return;
    };
    let _ = info.created;
    let _ = backup::open(data, b"fuzz");
    let _ = backup::open(data, b"");
}

fn backup_structured(data: &[u8]) {
    let Ok(backup) = serde_json::from_slice::<backup::Backup>(data) else {
        return;
    };
    let before = serde_json::to_vec(&backup).unwrap();
    let sealed = match backup::seal(&backup, b"fuzz", kdf(), 42) {
        Ok(sealed) => sealed,
        Err(_) => return,
    };
    let (info, opened) = backup::open(&sealed, b"fuzz").expect("a sealed backup opens with its own password");
    assert_eq!(info.created, 42);
    let after = serde_json::to_vec(&opened).unwrap();
    assert_eq!(after, before, "a backup that was written and read back changed");
    assert!(backup::open(&sealed, b"wrong").is_err());
    let secret = Unlock { password: Some(b"fuzz"), key_file: None };
    let _ = import::detect("backup.tessera", &sealed);
    if let Ok(parsed) = import::read(Format::TesseraBackup, &sealed, Some(&secret)) {
        assert_eq!(parsed.format, Format::TesseraBackup, "the tessera backup import reported another format");
    }
}

struct Clean(u8);

impl Clean {
    fn text(&self, min: usize, max: usize) -> String {
        let len = min + usize::from(self.0) % (max - min + 1);
        (0..len).map(|index| char::from(b'a' + (self.0.wrapping_add(index as u8) % 26))).collect()
    }
}

fn clean(u: &mut Unstructured<'_>, min: usize, max: usize) -> ArbitraryResult<Clean> {
    let _ = (min, max);
    let byte = u.arbitrary::<u8>()?;
    Ok(Clean(byte))
}

fn inbox_structured(data: &[u8]) {
    let mut u = Unstructured::new(data);
    let Ok(title) = clean(&mut u, 1, 32) else {
        return;
    };
    let Ok(password) = clean(&mut u, 1, 32) else {
        return;
    };
    let username = if u.arbitrary::<bool>().unwrap_or(false) { Some(clean(&mut u, 1, 32).map(|c| c.text(1, 32))) } else { None };
    let (domain, package) = if u.arbitrary::<bool>().unwrap_or(true) {
        (Some(clean(&mut u, 1, 16).map(|c| c.text(1, 16))), None)
    } else {
        (None, Some(clean(&mut u, 1, 16).map(|c| c.text(1, 16))))
    };
    let username = match username {
        Some(Ok(value)) => Some(value),
        Some(Err(_)) => return,
        None => None,
    };
    let domain = match domain {
        Some(Ok(value)) => Some(value),
        Some(Err(_)) => return,
        None => None,
    };
    let package = match package {
        Some(Ok(value)) => Some(value),
        Some(Err(_)) => return,
        None => None,
    };
    let payload = LockedLogin {
        title: title.text(1, 32),
        username,
        password: password.text(1, 32),
        domain,
        package,
        origin: None,
        created: u.arbitrary().unwrap_or(0),
        device: Id([1; 16]),
        update: None,
        group: None,
        as_new: false,
        via_app: u.arbitrary().unwrap_or(false),
    };
    static KEYS: OnceLock<(Vec<u8>, Vec<u8>)> = OnceLock::new();
    let (public, secret) = KEYS.get_or_init(|| {
        let pair = inbox::generate().unwrap();
        (pair.public, pair.secret.to_vec())
    });
    let record = Id([7; 16]);
    let vault = Id([9; 16]);
    let blob = match inbox::seal(public, vault, record, &payload, vec![1, 2, 3], |_| Ok(vec![0u8; 64])) {
        Ok(blob) => blob,
        Err(_) => return,
    };
    assert!(inbox::looks_like(&blob));
    let envelope = inbox::parse(&blob).expect("a sealed inbox record parses");
    envelope.check_field(vault, record).expect("a sealed inbox record is well formed");
    let opened = envelope.open(secret).expect("a sealed inbox record opens with its secret");
    assert_eq!(opened, payload);
}

fn inbox_raw(data: &[u8]) {
    let _ = inbox::looks_like(data);
    let _ = inbox::newer(data);
    let Ok(envelope) = inbox::parse(data) else {
        return;
    };
    let _ = envelope.check_field(envelope.vault(), envelope.id());
    let _ = envelope.verify();
    let _ = envelope.open(&[0u8; inbox::SECRET_KEY_LEN]);
    let bytes = serde_json::to_vec(&envelope).unwrap();
    let again = inbox::parse(&bytes).expect("a parsed inbox envelope serializes and parses back");
    assert_eq!(again.id(), envelope.id());
    assert_eq!(again.vault(), envelope.vault());
    assert_eq!(again.signer(), envelope.signer());
    assert_eq!(again.verify(), envelope.verify());
}

fuzz_target!(|data: &[u8]| {
    let Some(first) = data.first().copied() else {
        return;
    };
    let rest = &data[1..];
    match first {
        0 => backup_structured(rest),
        1 => inbox_structured(rest),
        2 => inbox_raw(rest),
        _ => backup_raw(data),
    }
});
