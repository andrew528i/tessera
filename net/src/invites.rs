use std::collections::BTreeSet;
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};

use aws_lc_rs::{constant_time, digest};
use serde::Deserialize;
use tessera_core::clock::now_millis;
use tessera_core::crypto::fill_random;
use tessera_core::members::{Claim, DeviceKind, device_name, sign_vault};
use tessera_core::{Error, Header, Keys, Result, files};
use zeroize::Zeroizing;

use crate::pairing::TOKEN_LEN;

pub const INVITE_MILLIS: u64 = 5 * 60 * 1000;
const MAX_INVITES: usize = 4;

struct Pending {
    digest: Vec<u8>,
    expires: u64,
    name: Option<String>,
    header: Header,
    keys: Keys,
}

#[derive(Default)]
pub struct Invites {
    pending: Mutex<Vec<Pending>>,
}

impl Invites {
    pub fn create(&self, name: Option<&str>, header: Header, keys: Keys) -> Result<Zeroizing<Vec<u8>>> {
        let name = name.map(device_name).transpose()?;
        if keys.signer_public() != header.signer.as_deref() {
            return Err(Error::Rekeyed);
        }
        let mut token = Zeroizing::new(vec![0u8; TOKEN_LEN]);
        fill_random(&mut token)?;
        let now = now_millis();
        let mut pending = self.lock();
        pending.retain(|invite| invite.expires > now);
        if pending.len() >= MAX_INVITES {
            pending.remove(0);
        }
        pending.push(Pending { digest: digest(&token), expires: now + INVITE_MILLIS, name, header, keys });
        Ok(token)
    }

    pub fn redeem(&self, token: &[u8], fingerprint: &str, offered: &str, kind: DeviceKind) -> Result<(Vec<u8>, Header)> {
        let now = now_millis();
        let presented = digest(token);
        let invite = {
            let mut pending = self.lock();
            pending.retain(|invite| invite.expires > now);
            let index = pending
                .iter()
                .position(|invite| constant_time::verify_slices_are_equal(&invite.digest, &presented).is_ok())
                .ok_or_else(|| Error::Invalid("the pairing code is wrong or expired".into()))?;
            if pending[index].name.is_none() {
                device_name(offered)?;
            }
            pending.remove(index)
        };
        let name = match invite.name {
            Some(chosen) => chosen,
            None => device_name(offered)?,
        };
        let claim = Claim::Add { fingerprint: fingerprint.to_owned(), name, kind };
        let statement = sign_vault(claim, now, &invite.header, &invite.keys)?;
        Ok((statement, invite.header))
    }

    pub fn prune(&self) {
        let now = now_millis();
        self.lock().retain(|invite| invite.expires > now);
    }

    fn lock(&self) -> MutexGuard<'_, Vec<Pending>> {
        self.pending.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn digest(token: &[u8]) -> Vec<u8> {
    digest::digest(&digest::SHA256, token).as_ref().to_vec()
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LegacyDevice {
    pub name: String,
    pub fingerprint: String,
}

pub fn legacy_devices(path: &Path) -> Result<Vec<LegacyDevice>> {
    match files::read_optional(path)? {
        Some(bytes) => serde_json::from_slice(&bytes).map_err(|_| Error::Corrupt),
        None => Ok(Vec::new()),
    }
}

pub fn legacy_fingerprints(devices: &[LegacyDevice]) -> BTreeSet<String> {
    devices.iter().map(|device| device.fingerprint.clone()).collect()
}

#[cfg(test)]
mod tests {
    use tessera_core::crypto::KdfParams;
    use tessera_core::members::{Members, fingerprint};

    use super::*;

    fn vault() -> (Header, Keys) {
        Header::create(b"pw", KdfParams::with_cost(KdfParams::MIN_MEMORY_KIB, KdfParams::MIN_ITERATIONS, 1).unwrap()).unwrap()
    }

    #[test]
    fn invites_work_once_and_sign_the_new_device_in() {
        let (header, keys) = vault();
        let invites = Invites::default();
        let token = invites.create(None, header.clone(), keys).unwrap();
        let device = fingerprint(b"phone key");
        let (statement, signed_for) = invites.redeem(&token, &device, "Pixel", DeviceKind::Mobile).unwrap();
        assert_eq!(signed_for, header);
        let members = Members::compute(Some(&header), &[statement]);
        assert_eq!(members.get(&device).unwrap().name, "Pixel");
        assert!(invites.redeem(&token, &device, "Pixel", DeviceKind::Mobile).is_err());
    }

    #[test]
    fn named_invites_wrong_tokens_and_overflow() {
        let (header, keys) = vault();
        let invites = Invites::default();
        assert!(invites.create(Some(" "), header.clone(), keys.clone()).is_err());
        let first = invites.create(Some("Pixel, work"), header.clone(), keys.clone()).unwrap();
        assert!(invites.redeem(&[0; TOKEN_LEN], &fingerprint(b"x"), "Pixel", DeviceKind::Mobile).is_err());
        let (statement, _) = invites.redeem(&first, &fingerprint(b"work"), "Pixel 11", DeviceKind::Mobile).unwrap();
        assert_eq!(Members::compute(Some(&header), &[statement]).get(&fingerprint(b"work")).unwrap().name, "Pixel, work");
        let oldest = invites.create(None, header.clone(), keys.clone()).unwrap();
        for _ in 0..MAX_INVITES {
            invites.create(None, header.clone(), keys.clone()).unwrap();
        }
        assert!(invites.redeem(&oldest, &fingerprint(b"late"), "Late", DeviceKind::Desktop).is_err());
        let spare = invites.create(None, header.clone(), keys.clone()).unwrap();
        assert!(invites.redeem(&spare, &fingerprint(b"bad"), " ", DeviceKind::Desktop).is_err());
        assert!(invites.redeem(&spare, &fingerprint(b"good"), "Laptop", DeviceKind::Desktop).is_ok(), "a bad name does not burn the code");
        let (other, _) = vault();
        assert!(invites.create(None, other, keys).is_err(), "an invite needs the signer of its own header");
    }

    #[test]
    fn legacy_device_lists_are_read() {
        let directory = tempfile::TempDir::new().unwrap();
        let path = directory.path().join("devices.json");
        assert!(legacy_devices(&path).unwrap().is_empty());
        std::fs::write(&path, r#"[{"id":"00000000000000000000000000000000","name":"Pixel","fingerprint":"abc","added":1,"seen":2,"push":"t"}]"#).unwrap();
        let devices = legacy_devices(&path).unwrap();
        assert_eq!(devices, [LegacyDevice { name: "Pixel".into(), fingerprint: "abc".into() }]);
        assert_eq!(legacy_fingerprints(&devices).len(), 1);
    }
}
