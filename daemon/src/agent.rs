use std::io::{Read, Write};
use std::path::Path;
use std::sync::Arc;

use signature::Signer;
use ssh_key::PrivateKey;
use ssh_key::encoding::Encode;
use tessera_api::local::{Stream, User};
use tessera_core::item::field;
use tessera_core::{Kind, Vault};
use zeroize::Zeroizing;

use crate::local;
use crate::state::Shared;

const FAILURE: u8 = 5;
const REQUEST_IDENTITIES: u8 = 11;
const IDENTITIES_ANSWER: u8 = 12;
const SIGN_REQUEST: u8 = 13;
const SIGN_RESPONSE: u8 = 14;
const MAX_MESSAGE: usize = 256 * 1024;

pub struct Identity {
    key: PrivateKey,
    blob: Vec<u8>,
    comment: String,
}

pub fn listen(shared: Arc<Shared>, path: &Path, owner: User) -> std::io::Result<()> {
    local::accept(path, owner, "agent", move |stream| serve(&shared, stream))
}

fn serve(shared: &Shared, mut stream: Stream) {
    while let Some(message) = read_message(&mut stream) {
        let reply = respond(&message, || identities(shared)).unwrap_or_else(|| vec![FAILURE]);
        let mut framed = Zeroizing::new(Vec::with_capacity(reply.len() + 4));
        framed.extend_from_slice(&(reply.len() as u32).to_be_bytes());
        framed.extend_from_slice(&reply);
        if stream.write_all(&framed).is_err() {
            break;
        }
    }
}

fn read_message(stream: &mut impl Read) -> Option<Zeroizing<Vec<u8>>> {
    let mut length = [0u8; 4];
    stream.read_exact(&mut length).ok()?;
    let length = u32::from_be_bytes(length) as usize;
    if length == 0 || length > MAX_MESSAGE {
        return None;
    }
    let mut message = Zeroizing::new(vec![0u8; length]);
    stream.read_exact(&mut message).ok()?;
    Some(message)
}

pub fn respond(message: &[u8], identities: impl FnOnce() -> Vec<Identity>) -> Option<Vec<u8>> {
    let (&kind, mut body) = message.split_first()?;
    match kind {
        REQUEST_IDENTITIES => {
            let identities = identities();
            let mut reply = vec![IDENTITIES_ANSWER];
            reply.extend_from_slice(&(identities.len() as u32).to_be_bytes());
            for identity in &identities {
                put_string(&mut reply, &identity.blob);
                put_string(&mut reply, identity.comment.as_bytes());
            }
            Some(reply)
        }
        SIGN_REQUEST => {
            let blob = take_string(&mut body)?;
            let data = take_string(&mut body)?;
            let identity = identities().into_iter().find(|identity| identity.blob == blob)?;
            let signature = identity.key.try_sign(data).ok()?;
            let mut reply = vec![SIGN_RESPONSE];
            put_string(&mut reply, &signature.encode_vec().ok()?);
            Some(reply)
        }
        _ => None,
    }
}

fn identities(shared: &Shared) -> Vec<Identity> {
    let Some(keys) = shared.keys() else {
        return Vec::new();
    };
    let Ok(mut vault) = Vault::with_keys(&shared.replica, keys) else {
        return Vec::new();
    };
    let Ok(entries) = vault.entries() else {
        return Vec::new();
    };
    entries
        .into_iter()
        .filter(|item| item.kind == Kind::Ssh)
        .filter_map(|item| {
            identity(
                item.value(field::SSH_PRIVATE)?,
                item.value(field::SSH_PASSPHRASE),
                item.value(field::TITLE).unwrap_or_default(),
            )
        })
        .collect()
}

pub fn identity(pem: &str, passphrase: Option<&str>, title: &str) -> Option<Identity> {
    let mut key = PrivateKey::from_openssh(pem.trim()).ok()?;
    if key.is_encrypted() {
        key = key.decrypt(passphrase?).ok()?;
    }
    let blob = key.public_key().to_bytes().ok()?;
    let comment = if title.trim().is_empty() { key.comment().as_str_lossy().to_owned() } else { title.trim().to_owned() };
    Some(Identity { key, blob, comment })
}

fn put_string(buffer: &mut Vec<u8>, value: &[u8]) {
    buffer.extend_from_slice(&(value.len() as u32).to_be_bytes());
    buffer.extend_from_slice(value);
}

fn take_string<'a>(body: &mut &'a [u8]) -> Option<&'a [u8]> {
    let (length, rest) = body.split_first_chunk::<4>()?;
    let length = u32::from_be_bytes(*length) as usize;
    if rest.len() < length {
        return None;
    }
    let (value, rest) = rest.split_at(length);
    *body = rest;
    Some(value)
}

#[cfg(test)]
mod tests {
    use signature::Verifier;
    use ssh_key::{PublicKey, Signature};

    use super::*;

    fn pem() -> String {
        let mut random = ssh_key::getrandom::rand_core::UnwrapErr(ssh_key::getrandom::SysRng);
        let mut key = PrivateKey::random(&mut random, ssh_key::Algorithm::Ed25519).expect("a key");
        key.set_comment("user@example.com");
        key.to_openssh(ssh_key::LineEnding::LF).expect("a pem").to_string()
    }

    fn request(kind: u8, strings: &[&[u8]]) -> Vec<u8> {
        let mut message = vec![kind];
        for value in strings {
            put_string(&mut message, value);
        }
        message.extend_from_slice(&0u32.to_be_bytes());
        message
    }

    #[test]
    #[ignore = "files and SSH keys are hidden for now"]
    fn lists_and_signs_with_stored_keys_and_fails_for_unknown_ones() {
        let pem = pem();
        let keys = || vec![identity(&pem, None, "GitHub").expect("a key")];
        let answer = respond(&[REQUEST_IDENTITIES], keys).expect("an answer");
        let mut body = &answer[1..];
        assert_eq!(answer[0], IDENTITIES_ANSWER);
        assert_eq!(body.split_first_chunk::<4>().map(|(count, _)| u32::from_be_bytes(*count)), Some(1));
        body = &body[4..];
        let blob = take_string(&mut body).expect("a key blob").to_vec();
        assert_eq!(take_string(&mut body), Some(&b"GitHub"[..]));
        let public = PublicKey::from_bytes(&blob).expect("a public key");
        assert!(public.comment().is_empty());

        let signed = respond(&request(SIGN_REQUEST, &[&blob, b"session data"]), keys).expect("a signature");
        assert_eq!(signed[0], SIGN_RESPONSE);
        let mut body = &signed[1..];
        let signature = Signature::try_from(take_string(&mut body).expect("a signature blob")).expect("a signature");
        public.key_data().verify(b"session data", &signature).expect("a valid signature");

        let other = PublicKey::from_openssh("ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIKJ4wViXgtFUA3vvnBsDsxUophTpskIykpNumF3It/Rg")
            .expect("a public key")
            .to_bytes()
            .expect("a blob");
        assert!(respond(&request(SIGN_REQUEST, &[&other, b"data"]), keys).is_none());
        assert!(respond(&[SIGN_REQUEST, 0, 0], keys).is_none());
        assert!(respond(&[27], keys).is_none());
    }

    #[test]
    #[ignore = "files and SSH keys are hidden for now"]
    fn encrypted_keys_need_their_passphrase() {
        let plain = PrivateKey::from_openssh(pem()).expect("a key");
        let encrypted = plain.encrypt(&mut ssh_key::getrandom::SysRng, "hunter2").expect("an encrypted key");
        let pem = encrypted.to_openssh(ssh_key::LineEnding::LF).expect("a pem");
        assert!(identity(&pem, None, "Work").is_none());
        assert!(identity(&pem, Some("wrong"), "Work").is_none());
        assert!(identity("not a key", None, "x").is_none());
        let decrypted = identity(&pem, Some("hunter2"), "").expect("a decrypted key");
        assert_eq!(decrypted.comment, "user@example.com");
    }
}
