use std::path::Path;
use std::sync::Arc;

use aws_lc_rs::signature::{ML_DSA_87_SIGNING, PqdsaKeyPair};
use rustls::SignatureScheme;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use rustls::sign::{CertifiedKey, SigningKey};
use tessera_core::{Error, Result, files};
use zeroize::Zeroizing;

use crate::tls;

pub struct Identity {
    pkcs8: Zeroizing<Vec<u8>>,
    spki: Vec<u8>,
    key: Arc<dyn SigningKey>,
    pair: PqdsaKeyPair,
}

impl Identity {
    pub fn generate() -> Result<Self> {
        let pair = PqdsaKeyPair::generate(&ML_DSA_87_SIGNING).map_err(|_| Error::Crypto)?;
        let document = pair.to_pkcs8v1().map_err(|_| Error::Crypto)?;
        Self::from_pkcs8(document.as_ref())
    }

    pub fn from_pkcs8(bytes: &[u8]) -> Result<Self> {
        let der = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(bytes.to_vec()));
        let key = tls::provider().key_provider.load_private_key(der).map_err(|_| Error::Corrupt)?;
        if key.choose_scheme(&[SignatureScheme::ML_DSA_87]).is_none() {
            return Err(Error::Invalid("the device key is not ML-DSA-87".into()));
        }
        let spki = key.public_key().ok_or(Error::Corrupt)?.to_vec();
        let pair = PqdsaKeyPair::from_pkcs8(&ML_DSA_87_SIGNING, bytes).map_err(|_| Error::Corrupt)?;
        Ok(Self { pkcs8: Zeroizing::new(bytes.to_vec()), spki, key, pair })
    }

    pub fn load_or_create(path: &Path) -> Result<Self> {
        match files::read_optional(path)? {
            Some(bytes) => Self::from_pkcs8(&Zeroizing::new(bytes)),
            None => {
                let identity = Self::generate()?;
                files::write_private(path, &identity.pkcs8)?;
                Ok(identity)
            }
        }
    }

    pub fn pkcs8(&self) -> &[u8] {
        &self.pkcs8
    }

    pub fn spki(&self) -> &[u8] {
        &self.spki
    }

    pub fn fingerprint(&self) -> String {
        fingerprint(&self.spki)
    }

    pub fn sign(&self, message: &[u8]) -> Result<Vec<u8>> {
        let mut signature = vec![0u8; ML_DSA_87_SIGNING.signature_len()];
        let length = self.pair.sign(message, &mut signature).map_err(|_| Error::Crypto)?;
        signature.truncate(length);
        Ok(signature)
    }

    pub(crate) fn certified(&self) -> Arc<CertifiedKey> {
        Arc::new(CertifiedKey::new(vec![CertificateDer::from(self.spki.clone())], self.key.clone()))
    }
}

pub use tessera_core::members::fingerprint;

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    #[test]
    fn keys_survive_a_round_trip_through_disk() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("identity.pk8");
        let first = Identity::load_or_create(&path).unwrap();
        let second = Identity::load_or_create(&path).unwrap();
        assert_eq!(first.spki(), second.spki());
        assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(first.fingerprint().len(), 43);
        let signature = first.sign(b"profile").unwrap();
        assert!(tessera_core::keys::verify(first.spki(), b"profile", &signature));
    }

    #[test]
    fn foreign_keys_are_refused() {
        assert!(Identity::from_pkcs8(b"garbage").is_err());
        let ed25519 = aws_lc_rs::signature::Ed25519KeyPair::generate().unwrap().to_pkcs8().unwrap();
        assert!(Identity::from_pkcs8(ed25519.as_ref()).is_err());
    }
}
