use std::fmt;

use aws_lc_rs::{aead, hkdf, rand};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::error::{Error, Result, invalid};

pub const KEY_LEN: usize = 32;
pub const SALT_LEN: usize = 16;
const NONCE_LEN: usize = aead::NONCE_LEN;
const TAG_LEN: usize = 16;
pub const SEAL_OVERHEAD: usize = NONCE_LEN + TAG_LEN;

pub fn fill_random(out: &mut [u8]) -> Result<()> {
    rand::fill(out).map_err(|_| Error::Crypto)
}

#[derive(Clone)]
pub struct Key(Zeroizing<[u8; KEY_LEN]>);

impl Key {
    pub fn random() -> Result<Self> {
        let mut bytes = Zeroizing::new([0u8; KEY_LEN]);
        fill_random(bytes.as_mut())?;
        Ok(Self(bytes))
    }

    pub fn from_slice(bytes: &[u8]) -> Result<Self> {
        let mut key = Zeroizing::new([0u8; KEY_LEN]);
        if bytes.len() != KEY_LEN {
            return Err(Error::Corrupt);
        }
        key.copy_from_slice(bytes);
        Ok(Self(key))
    }

    pub fn as_bytes(&self) -> &[u8; KEY_LEN] {
        &self.0
    }

    pub fn derive(&self, purpose: &[u8]) -> Result<Self> {
        let prk = hkdf::Salt::new(hkdf::HKDF_SHA512, &[]).extract(self.0.as_ref());
        let info = [purpose];
        let okm = prk.expand(&info, Length(KEY_LEN)).map_err(|_| Error::Crypto)?;
        let mut key = Zeroizing::new([0u8; KEY_LEN]);
        okm.fill(key.as_mut()).map_err(|_| Error::Crypto)?;
        Ok(Self(key))
    }

    pub fn seal(&self, aad: &[u8], plain: &[u8]) -> Result<Vec<u8>> {
        let key = self.aead()?;
        let mut nonce = [0u8; NONCE_LEN];
        fill_random(&mut nonce)?;
        let mut out = Vec::with_capacity(SEAL_OVERHEAD + plain.len());
        out.extend_from_slice(&nonce);
        out.extend_from_slice(plain);
        match key.seal_in_place_separate_tag(
            aead::Nonce::assume_unique_for_key(nonce),
            aead::Aad::from(aad),
            &mut out[NONCE_LEN..],
        ) {
            Ok(tag) => {
                out.extend_from_slice(tag.as_ref());
                Ok(out)
            }
            Err(_) => {
                zeroize::Zeroize::zeroize(&mut out);
                Err(Error::Crypto)
            }
        }
    }

    pub fn open(&self, aad: &[u8], sealed: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
        if sealed.len() < SEAL_OVERHEAD {
            return Err(Error::Corrupt);
        }
        let key = self.aead()?;
        let nonce: [u8; NONCE_LEN] = sealed[..NONCE_LEN].try_into().map_err(|_| Error::Corrupt)?;
        let mut body = Zeroizing::new(sealed[NONCE_LEN..].to_vec());
        let length = key
            .open_in_place(aead::Nonce::assume_unique_for_key(nonce), aead::Aad::from(aad), &mut body)
            .map_err(|_| Error::Corrupt)?
            .len();
        body.truncate(length);
        Ok(body)
    }

    fn aead(&self) -> Result<aead::LessSafeKey> {
        let unbound = aead::UnboundKey::new(&aead::AES_256_GCM, self.0.as_ref()).map_err(|_| Error::Crypto)?;
        Ok(aead::LessSafeKey::new(unbound))
    }
}

impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Key(..)")
    }
}

struct Length(usize);

impl hkdf::KeyType for Length {
    fn len(&self) -> usize {
        self.0
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KdfParams {
    pub memory_kib: u32,
    pub iterations: u32,
    pub parallelism: u32,
    #[serde(with = "crate::encoding::base64")]
    pub salt: Vec<u8>,
}

impl KdfParams {
    pub const MIN_MEMORY_KIB: u32 = 64 * 1024;
    pub const MAX_MEMORY_KIB: u32 = 4 * 1024 * 1024;
    pub const MIN_ITERATIONS: u32 = 2;
    pub const MAX_ITERATIONS: u32 = 64;
    pub const MAX_PARALLELISM: u32 = 16;

    pub fn recommended() -> Result<Self> {
        Self::with_cost(256 * 1024, 3, 4)
    }

    pub fn with_cost(memory_kib: u32, iterations: u32, parallelism: u32) -> Result<Self> {
        let mut salt = vec![0u8; SALT_LEN];
        fill_random(&mut salt)?;
        let params = Self { memory_kib, iterations, parallelism, salt };
        params.check()?;
        Ok(params)
    }

    pub fn check(&self) -> Result<()> {
        if !(Self::MIN_MEMORY_KIB..=Self::MAX_MEMORY_KIB).contains(&self.memory_kib) {
            return Err(invalid(format!("Argon2 memory {} KiB is out of range", self.memory_kib)));
        }
        if !(Self::MIN_ITERATIONS..=Self::MAX_ITERATIONS).contains(&self.iterations) {
            return Err(invalid(format!("Argon2 iterations {} are out of range", self.iterations)));
        }
        if !(1..=Self::MAX_PARALLELISM).contains(&self.parallelism) {
            return Err(invalid(format!("Argon2 parallelism {} is out of range", self.parallelism)));
        }
        if self.salt.len() != SALT_LEN {
            return Err(invalid("Argon2 salt has a wrong length"));
        }
        Ok(())
    }

    pub fn stretch(&self, password: &[u8]) -> Result<Key> {
        self.check()?;
        let params = argon2::Params::new(self.memory_kib, self.iterations, self.parallelism, Some(KEY_LEN))
            .map_err(|_| Error::Crypto)?;
        let argon = argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params);
        let mut key = Zeroizing::new([0u8; KEY_LEN]);
        argon
            .hash_password_into(password, &self.salt, key.as_mut())
            .map_err(|_| Error::Crypto)?;
        Ok(Key(key))
    }

    pub(crate) fn canonical(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(12 + self.salt.len());
        out.extend_from_slice(&self.memory_kib.to_be_bytes());
        out.extend_from_slice(&self.iterations.to_be_bytes());
        out.extend_from_slice(&self.parallelism.to_be_bytes());
        out.extend_from_slice(&self.salt);
        out
    }
}

#[cfg(test)]
pub(crate) fn test_kdf() -> KdfParams {
    KdfParams::with_cost(KdfParams::MIN_MEMORY_KIB, KdfParams::MIN_ITERATIONS, 1).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seal_round_trip() {
        let key = Key::random().unwrap();
        let sealed = key.seal(b"aad", b"secret").unwrap();
        assert_eq!(sealed.len(), b"secret".len() + SEAL_OVERHEAD);
        assert_eq!(key.open(b"aad", &sealed).unwrap().as_slice(), b"secret");
    }

    #[test]
    fn seal_uses_fresh_nonces() {
        let key = Key::random().unwrap();
        assert_ne!(key.seal(b"", b"same").unwrap(), key.seal(b"", b"same").unwrap());
    }

    #[test]
    fn open_rejects_tampering() {
        let key = Key::random().unwrap();
        let sealed = key.seal(b"aad", b"secret").unwrap();
        for index in 0..sealed.len() {
            let mut damaged = sealed.clone();
            damaged[index] ^= 1;
            assert!(matches!(key.open(b"aad", &damaged), Err(Error::Corrupt)));
        }
        assert!(matches!(key.open(b"other", &sealed), Err(Error::Corrupt)));
        assert!(matches!(Key::random().unwrap().open(b"aad", &sealed), Err(Error::Corrupt)));
        assert!(matches!(key.open(b"aad", &sealed[..SEAL_OVERHEAD - 1]), Err(Error::Corrupt)));
    }

    #[test]
    fn derive_separates_purposes() {
        let key = Key::random().unwrap();
        let first = key.derive(b"one").unwrap();
        assert_eq!(first.as_bytes(), key.derive(b"one").unwrap().as_bytes());
        assert_ne!(first.as_bytes(), key.derive(b"two").unwrap().as_bytes());
        assert_ne!(first.as_bytes(), key.as_bytes());
    }

    #[test]
    fn stretch_depends_on_password_and_salt() {
        let params = test_kdf();
        let key = params.stretch(b"password").unwrap();
        assert_eq!(key.as_bytes(), params.stretch(b"password").unwrap().as_bytes());
        assert_ne!(key.as_bytes(), params.stretch(b"passwore").unwrap().as_bytes());
        let other = KdfParams { salt: vec![0; SALT_LEN], ..params };
        assert_ne!(key.as_bytes(), other.stretch(b"password").unwrap().as_bytes());
    }

    #[test]
    fn weak_parameters_are_refused() {
        let base = test_kdf();
        for params in [
            KdfParams { memory_kib: KdfParams::MIN_MEMORY_KIB - 1, ..base.clone() },
            KdfParams { iterations: 1, ..base.clone() },
            KdfParams { parallelism: 0, ..base.clone() },
            KdfParams { salt: vec![0; 8], ..base.clone() },
            KdfParams { memory_kib: KdfParams::MAX_MEMORY_KIB + 1, ..base },
        ] {
            assert!(matches!(params.stretch(b"password"), Err(Error::Invalid(_))));
        }
    }
}
