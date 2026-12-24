use std::net::IpAddr;

use aws_lc_rs::hmac;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use tessera_core::members::{DeviceKind, is_fingerprint};
use tessera_core::{Error, Result};
use zeroize::Zeroizing;

pub const SCHEME: &str = "tessera://pair?";
pub const JOIN_SCHEME: &str = "TESSERA://JOIN/";
pub const TOKEN_LEN: usize = 32;
pub const MAX_ADDRESSES: usize = 3;
const JOIN_VERSION: u8 = 1;
const FINGERPRINT_LEN: usize = 32;
const ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
const COMMAND: &str = "tessera pair ";
const TAG_LEN: usize = 16;

#[derive(Clone, PartialEq, Eq)]
pub struct Invite {
    pub host: String,
    pub port: u16,
    pub peer: String,
    pub token: Zeroizing<Vec<u8>>,
}

impl std::fmt::Debug for Invite {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Invite").field("host", &self.host).field("port", &self.port).field("peer", &self.peer).finish_non_exhaustive()
    }
}

impl Invite {
    pub fn address(&self) -> String {
        if self.host.contains(':') { format!("[{}]:{}", self.host, self.port) } else { format!("{}:{}", self.host, self.port) }
    }

    pub fn uri(&self) -> String {
        format!(
            "{SCHEME}host={}&port={}&peer={}&token={}",
            self.host,
            self.port,
            self.peer,
            URL_SAFE_NO_PAD.encode(&self.token)
        )
    }

    pub fn parse(text: &str) -> Result<Self> {
        let malformed = || Error::Invalid("this is not a Tessera pairing link".into());
        let query = text.trim().strip_prefix(SCHEME).ok_or_else(malformed)?;
        let (mut host, mut port, mut peer, mut token) = (None, None, None, None);
        for pair in query.split('&') {
            let (key, value) = pair.split_once('=').ok_or_else(malformed)?;
            match key {
                "host" => host = Some(value.to_owned()),
                "port" => port = Some(value.parse().map_err(|_| malformed())?),
                "peer" => peer = Some(value.to_owned()),
                "token" => token = Some(Zeroizing::new(URL_SAFE_NO_PAD.decode(value).map_err(|_| malformed())?)),
                _ => {}
            }
        }
        let invite = Self {
            host: host.ok_or_else(malformed)?,
            port: port.ok_or_else(malformed)?,
            peer: peer.ok_or_else(malformed)?,
            token: token.ok_or_else(malformed)?,
        };
        let valid_host = !invite.host.is_empty()
            && invite.host.chars().all(|character| character.is_ascii_alphanumeric() || ".-:".contains(character));
        if !valid_host || !tessera_core::members::is_fingerprint(&invite.peer) || invite.token.len() != TOKEN_LEN || invite.port == 0 {
            return Err(malformed());
        }
        Ok(invite)
    }
}

pub enum Scanned {
    Pair(Invite),
    Join(JoinCode),
}

pub fn read(text: &str) -> Result<Scanned> {
    let text = text.trim();
    let text = text.strip_prefix(COMMAND).unwrap_or(text).trim().trim_matches('\'');
    if text.get(..JOIN_SCHEME.len()).is_some_and(|start| start.eq_ignore_ascii_case(JOIN_SCHEME)) { JoinCode::parse(text).map(Scanned::Join) } else { Invite::parse(text).map(Scanned::Pair) }
}

#[derive(Clone, PartialEq, Eq)]
pub struct JoinCode {
    pub peer: String,
    pub token: Zeroizing<Vec<u8>>,
    pub port: u16,
    pub addresses: Vec<IpAddr>,
}

impl std::fmt::Debug for JoinCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("JoinCode").field("peer", &self.peer).field("addresses", &self.addresses).field("port", &self.port).finish_non_exhaustive()
    }
}

impl JoinCode {
    pub fn uri(&self) -> String {
        let mut old = Vec::new();
        let mut new = Vec::new();
        for ip in &self.addresses {
            match ip {
                IpAddr::V4(ip) => old.push(ip.octets()),
                IpAddr::V6(ip) => new.push(ip.octets()),
            }
        }
        let mut packed = Zeroizing::new(vec![JOIN_VERSION]);
        packed.extend(URL_SAFE_NO_PAD.decode(&self.peer).unwrap_or_default());
        packed.extend_from_slice(&self.token);
        packed.extend(self.port.to_be_bytes());
        packed.push((new.len() << 4 | old.len()) as u8);
        packed.extend(old.concat());
        packed.extend(new.concat());
        format!("{JOIN_SCHEME}{}", base32(&packed))
    }

    fn parse(text: &str) -> Result<Self> {
        let malformed = || Error::Invalid("this is not a Tessera pairing link".into());
        let packed = Zeroizing::new(text.get(JOIN_SCHEME.len()..).and_then(unbase32).ok_or_else(malformed)?);
        if packed.first().is_some_and(|version| *version > JOIN_VERSION) {
            return Err(Error::Invalid("this code comes from a newer Tessera, update Tessera on this device".into()));
        }
        let mut rest = packed.strip_prefix(&[JOIN_VERSION]).ok_or_else(malformed)?;
        let mut take = |length: usize| {
            let (taken, left) = rest.split_at_checked(length).ok_or_else(malformed)?;
            rest = left;
            Ok::<&[u8], Error>(taken)
        };
        let peer = URL_SAFE_NO_PAD.encode(take(FINGERPRINT_LEN)?);
        let token = Zeroizing::new(take(TOKEN_LEN)?.to_vec());
        let port = take(2)?;
        let port = u16::from_be_bytes([port[0], port[1]]);
        let counts = take(1)?[0];
        let mut addresses = Vec::new();
        for _ in 0..counts & 0xf {
            addresses.push(IpAddr::from(<[u8; 4]>::try_from(take(4)?).map_err(|_| malformed())?));
        }
        for _ in 0..counts >> 4 {
            addresses.push(IpAddr::from(<[u8; 16]>::try_from(take(16)?).map_err(|_| malformed())?));
        }
        if !rest.is_empty() || port == 0 || addresses.is_empty() || addresses.len() > MAX_ADDRESSES || !is_fingerprint(&peer) {
            return Err(malformed());
        }
        Ok(Self { peer, token, port, addresses })
    }

    pub fn tag(&self) -> String {
        tag(&self.token)
    }
}

fn base32(bytes: &[u8]) -> String {
    bytes
        .chunks(5)
        .flat_map(|chunk| {
            let group = chunk.iter().fold(0u64, |group, byte| group << 8 | u64::from(*byte)) << (8 * (5 - chunk.len()));
            (0..(chunk.len() * 8).div_ceil(5)).map(move |index| char::from(ALPHABET[(group >> (35 - 5 * index) & 31) as usize]))
        })
        .collect()
}

fn unbase32(text: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::with_capacity(text.len() * 5 / 8);
    let (mut group, mut bits) = (0u32, 0);
    for character in text.bytes() {
        let value = ALPHABET.iter().position(|known| *known == character.to_ascii_uppercase())? as u32;
        group = group << 5 | value;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            bytes.push((group >> bits) as u8);
            group &= (1 << bits) - 1;
        }
    }
    (bits < 5 && group == 0).then_some(bytes)
}

#[derive(Clone, Copy)]
pub(crate) enum Side {
    Host,
    Guest,
}

fn statement(side: Side, host: &str, guest: &str) -> String {
    let side = match side {
        Side::Host => "host",
        Side::Guest => "guest",
    };
    format!("tessera join v1 {side} {host} {guest}")
}

pub(crate) fn proof(token: &[u8], side: Side, host: &str, guest: &str) -> Vec<u8> {
    hmac::sign(&hmac::Key::new(hmac::HMAC_SHA512, token), statement(side, host, guest).as_bytes()).as_ref().to_vec()
}

pub(crate) fn proven(token: &[u8], side: Side, host: &str, guest: &str, proof: &[u8]) -> bool {
    hmac::verify(&hmac::Key::new(hmac::HMAC_SHA512, token), statement(side, host, guest).as_bytes(), proof).is_ok()
}

pub(crate) fn tag(token: &[u8]) -> String {
    let full = hmac::sign(&hmac::Key::new(hmac::HMAC_SHA512, token), b"tessera join v1 nearby");
    full.as_ref().iter().take(TAG_LEN).map(|byte| format!("{byte:02x}")).collect()
}

pub fn kind_text(kind: DeviceKind) -> &'static str {
    match kind {
        DeviceKind::Desktop => "desktop",
        DeviceKind::Mobile => "mobile",
    }
}

pub fn kind_from(text: &str) -> Option<DeviceKind> {
    match text {
        "desktop" => Some(DeviceKind::Desktop),
        "mobile" => Some(DeviceKind::Mobile),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn join_code() -> JoinCode {
        JoinCode {
            peer: URL_SAFE_NO_PAD.encode([0xb7; FINGERPRINT_LEN]),
            token: Zeroizing::new((0..32).collect()),
            port: 7700,
            addresses: vec!["192.168.1.20".parse().unwrap(), "10.0.0.7".parse().unwrap(), "fd00::7".parse().unwrap()],
        }
    }

    #[test]
    fn the_code_of_a_new_device_round_trips_and_is_told_from_an_invite() {
        let code = join_code();
        assert!(matches!(read(&format!(" {} \n", code.uri())).unwrap(), Scanned::Join(read) if read == code));
        assert!(matches!(read(&code.uri().to_lowercase()).unwrap(), Scanned::Join(read) if read == code), "a link survives a change of case");
        assert!(matches!(read(&format!("tessera pair '{}'", invite().uri())).unwrap(), Scanned::Pair(read) if read == invite()));
        assert!(Invite::parse(&code.uri()).unwrap_err().to_string().contains("not a Tessera pairing link"), "1.3.1 refuses the new code in words");
        let mut newer = unbase32(&code.uri()[JOIN_SCHEME.len()..]).unwrap();
        newer[0] = JOIN_VERSION + 1;
        assert!(read(&format!("{JOIN_SCHEME}{}", base32(&newer))).err().unwrap().to_string().contains("newer Tessera"));
    }

    #[test]
    fn the_code_stays_small_and_in_the_compact_qr_alphabet() {
        let one = JoinCode { addresses: vec!["192.168.1.20".parse().unwrap()], ..join_code() }.uri();
        assert!(one.bytes().all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || b":/".contains(&byte)), "{one}");
        assert!(one.len() <= 154, "version 6 at level M holds 154 characters, this has {}", one.len());
        assert!(join_code().uri().len() <= 178, "even three addresses fit version 7");
    }

    #[test]
    fn a_damaged_code_of_a_new_device_is_refused() {
        let good = join_code().uri();
        let packed = unbase32(&good[JOIN_SCHEME.len()..]).unwrap();
        let with = |change: &dyn Fn(&mut Vec<u8>)| {
            let mut bytes = packed.clone();
            change(&mut bytes);
            format!("{JOIN_SCHEME}{}", base32(&bytes))
        };
        for (what, bad) in [
            ("no version", with(&|bytes| bytes[0] = 0)),
            ("no port", with(&|bytes| bytes[65..67].fill(0))),
            ("no address", with(&|bytes| { bytes[67] = 0; bytes.truncate(68); })),
            ("too many addresses", with(&|bytes| { bytes[67] = 4; bytes.truncate(84); })),
            ("a cut end", with(&|bytes| { bytes.pop(); })),
            ("a longer end", with(&|bytes| bytes.push(1))),
            ("a wrong letter", good.replace("JOIN/A", "JOIN/1")),
            ("nothing", JOIN_SCHEME.to_owned()),
        ] {
            assert!(read(&bad).is_err(), "{what}");
        }
        for length in 0..80 {
            let bytes: Vec<u8> = (0..length).map(|index: u8| index.wrapping_mul(37)).collect();
            assert_eq!(unbase32(&base32(&bytes)).unwrap(), bytes);
        }
    }

    #[test]
    fn a_proof_holds_for_one_secret_one_side_and_one_pair_of_devices() {
        let proof = proof(&[1; 32], Side::Host, "desk", "phone");
        assert!(proven(&[1; 32], Side::Host, "desk", "phone", &proof));
        assert!(!proven(&[2; 32], Side::Host, "desk", "phone", &proof));
        assert!(!proven(&[1; 32], Side::Guest, "desk", "phone", &proof));
        assert!(!proven(&[1; 32], Side::Host, "thief", "phone", &proof));
        assert!(!proven(&[1; 32], Side::Host, "desk", "other", &proof));
        assert!(!proven(&[1; 32], Side::Host, "desk", "phone", &[]));
    }

    fn invite() -> Invite {
        Invite { host: "panzer.local".into(), port: 7700, peer: "a".repeat(43), token: Zeroizing::new(vec![7; TOKEN_LEN]) }
    }

    #[test]
    fn links_round_trip() {
        let invite = invite();
        assert_eq!(Invite::parse(&invite.uri()).unwrap(), invite);
        assert_eq!(invite.address(), "panzer.local:7700");
        let ipv6 = Invite { host: "fe80::1".into(), ..invite };
        assert_eq!(ipv6.address(), "[fe80::1]:7700");
    }

    #[test]
    fn malformed_links_are_refused() {
        let good = invite().uri();
        for bad in [
            "https://example.com".to_owned(),
            good.replace("port=7700", "port=0"),
            good.replace("host=panzer.local", "host=evil/host"),
            good.replace(&"a".repeat(43), "short"),
            good.replace("&token=", "&nothing="),
            format!("{good}x"),
        ] {
            assert!(Invite::parse(&bad).is_err(), "{bad}");
        }
    }
}
