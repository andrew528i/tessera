use std::path::{Path, PathBuf};
use std::sync::Mutex;

use aws_lc_rs::{constant_time, digest};
use serde::{Deserialize, Serialize};
use tessera_core::clock::now_millis;
use tessera_core::crypto::fill_random;
use tessera_core::{Error, Id, Result, files};
use zeroize::Zeroizing;

use crate::identity::fingerprint;
use crate::pairing::TOKEN_LEN;

pub const INVITE_MILLIS: u64 = 5 * 60 * 1000;
const MAX_INVITES: usize = 4;
pub use tessera_core::protocol::MAX_DEVICE_NAME as MAX_NAME;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    pub id: Id,
    pub name: String,
    pub fingerprint: String,
    pub added: u64,
    #[serde(default)]
    pub seen: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub push: Option<String>,
}

struct Pending {
    digest: Vec<u8>,
    expires: u64,
    name: Option<String>,
}

#[derive(Default)]
struct State {
    devices: Vec<Device>,
    pending: Vec<Pending>,
}

pub struct Devices {
    path: PathBuf,
    state: Mutex<State>,
}

impl Devices {
    pub fn open(path: &Path) -> Result<Self> {
        let devices = match files::read_optional(path)? {
            Some(bytes) => serde_json::from_slice(&bytes).map_err(|_| Error::Corrupt)?,
            None => Vec::new(),
        };
        Ok(Self { path: path.to_owned(), state: Mutex::new(State { devices, pending: Vec::new() }) })
    }

    pub fn invite(&self, name: Option<&str>) -> Result<Zeroizing<Vec<u8>>> {
        let name = name.map(device_name).transpose()?;
        let mut token = Zeroizing::new(vec![0u8; TOKEN_LEN]);
        fill_random(&mut token)?;
        let now = now_millis();
        let mut state = self.lock();
        state.pending.retain(|pending| pending.expires > now);
        if state.pending.len() >= MAX_INVITES {
            state.pending.remove(0);
        }
        state.pending.push(Pending { digest: digest(&token), expires: now + INVITE_MILLIS, name });
        Ok(token)
    }

    pub fn enroll(&self, token: &[u8], name: &str, key: &[u8]) -> Result<Device> {
        let now = now_millis();
        let presented = digest(token);
        let mut state = self.lock();
        state.pending.retain(|pending| pending.expires > now);
        let index = state
            .pending
            .iter()
            .position(|pending| constant_time::verify_slices_are_equal(&pending.digest, &presented).is_ok())
            .ok_or_else(|| Error::Invalid("the pairing code is wrong or expired".into()))?;
        let name = match &state.pending[index].name {
            Some(chosen) => chosen.clone(),
            None => device_name(name)?,
        };
        state.pending.remove(index);
        let fingerprint = fingerprint(key);
        state.devices.retain(|device| device.fingerprint != fingerprint);
        let device = Device { id: Id::random()?, name, fingerprint, added: now, seen: now, push: None };
        state.devices.push(device.clone());
        self.save(&state)?;
        Ok(device)
    }

    pub fn authorize(&self, key: &[u8]) -> Option<Device> {
        let fingerprint = fingerprint(key);
        let mut state = self.lock();
        let device = state.devices.iter_mut().find(|device| device.fingerprint == fingerprint)?;
        device.seen = now_millis();
        Some(device.clone())
    }

    pub fn list(&self) -> Vec<Device> {
        self.lock().devices.clone()
    }

    pub fn remove(&self, id: Id) -> Result<()> {
        let mut state = self.lock();
        let before = state.devices.len();
        state.devices.retain(|device| device.id != id);
        if state.devices.len() == before {
            return Err(Error::NotFound);
        }
        self.save(&state)
    }

    pub fn rename(&self, id: Id, name: &str) -> Result<Device> {
        let name = device_name(name)?;
        let mut state = self.lock();
        if state.devices.iter().any(|device| device.id != id && device.name.eq_ignore_ascii_case(&name)) {
            return Err(Error::Invalid(format!("another device is already called {name}")));
        }
        let device = state.devices.iter_mut().find(|device| device.id == id).ok_or(Error::NotFound)?;
        device.name = name;
        let renamed = device.clone();
        self.save(&state)?;
        Ok(renamed)
    }

    pub fn set_push(&self, id: Id, token: Option<String>) -> Result<()> {
        let mut state = self.lock();
        let device = state.devices.iter_mut().find(|device| device.id == id).ok_or(Error::NotFound)?;
        if device.push == token {
            return Ok(());
        }
        device.push = token;
        self.save(&state)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn save(&self, state: &State) -> Result<()> {
        files::write_private(&self.path, &serde_json::to_vec_pretty(&state.devices).map_err(|_| Error::Corrupt)?)
    }
}

fn device_name(name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > MAX_NAME {
        return Err(Error::Invalid(format!("device names have 1 to {MAX_NAME} characters")));
    }
    Ok(name.to_owned())
}

fn digest(token: &[u8]) -> Vec<u8> {
    digest::digest(&digest::SHA256, token).as_ref().to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invites_work_once() {
        let dir = tempfile::TempDir::new().unwrap();
        let devices = Devices::open(&dir.path().join("devices.json")).unwrap();
        let token = devices.invite(None).unwrap();
        let device = devices.enroll(&token, "Pixel", b"key").unwrap();
        assert!(devices.enroll(&token, "Again", b"other").is_err());
        assert_eq!(devices.authorize(b"key").unwrap().id, device.id);
        assert!(devices.authorize(b"other").is_none());
        let reopened = Devices::open(&dir.path().join("devices.json")).unwrap();
        assert_eq!(reopened.list().len(), 1);
        reopened.remove(device.id).unwrap();
        assert!(reopened.authorize(b"key").is_none());
        assert!(matches!(reopened.remove(device.id), Err(Error::NotFound)));
    }

    #[test]
    fn wrong_tokens_and_names_are_refused() {
        let dir = tempfile::TempDir::new().unwrap();
        let devices = Devices::open(&dir.path().join("devices.json")).unwrap();
        let token = devices.invite(None).unwrap();
        assert!(devices.enroll(&[0; TOKEN_LEN], "Pixel", b"key").is_err());
        assert!(devices.enroll(&token, " ", b"key").is_err());
        assert!(devices.enroll(&token, &"x".repeat(MAX_NAME + 1), b"key").is_err());
        assert!(devices.enroll(&token, "Pixel", b"key").is_ok());
    }

    #[test]
    fn invites_can_name_the_device_and_devices_can_be_renamed() {
        let dir = tempfile::TempDir::new().unwrap();
        let devices = Devices::open(&dir.path().join("devices.json")).unwrap();
        assert!(devices.invite(Some(" ")).is_err());
        let token = devices.invite(Some(" Pixel, work profile ")).unwrap();
        let work = devices.enroll(&token, "Pixel 11 Pro XL", b"work").unwrap();
        assert_eq!(work.name, "Pixel, work profile");
        let token = devices.invite(None).unwrap();
        let owner = devices.enroll(&token, "Pixel 11 Pro XL", b"owner").unwrap();
        assert_eq!(owner.name, "Pixel 11 Pro XL");

        assert!(matches!(devices.rename(owner.id, "pixel, WORK profile"), Err(Error::Invalid(_))));
        assert_eq!(devices.rename(owner.id, "Pixel, owner").unwrap().name, "Pixel, owner");
        assert_eq!(devices.rename(work.id, "Pixel, work profile").unwrap().name, "Pixel, work profile");
        assert!(matches!(devices.rename(Id::random().unwrap(), "Other"), Err(Error::NotFound)));
        let reopened = Devices::open(&dir.path().join("devices.json")).unwrap();
        let names: Vec<String> = reopened.list().into_iter().map(|device| device.name).collect();
        assert_eq!(names, ["Pixel, work profile", "Pixel, owner"]);
    }

    #[test]
    fn only_a_few_invites_stay_open() {
        let dir = tempfile::TempDir::new().unwrap();
        let devices = Devices::open(&dir.path().join("devices.json")).unwrap();
        let first = devices.invite(None).unwrap();
        for _ in 0..MAX_INVITES {
            devices.invite(None).unwrap();
        }
        assert!(devices.enroll(&first, "Late", b"key").is_err());
    }
}
