use std::net::IpAddr;

use aws_lc_rs::hmac;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use tessera_core::members::{DeviceKind, device_name, is_fingerprint};
use tessera_core::{Error, Result};
use zeroize::Zeroizing;

pub const SCHEME: &str = "tessera://pair?";
pub const JOIN_SCHEME: &str = "tessera://join?";
pub const TOKEN_LEN: usize = 32;
pub const MAX_ADDRESSES: usize = 4;
const JOIN_VERSION: &str = "1";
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
    if text.starts_with(JOIN_SCHEME) { JoinCode::parse(text).map(Scanned::Join) } else { Invite::parse(text).map(Scanned::Pair) }
}

#[derive(Clone, PartialEq, Eq)]
pub struct JoinCode {
    pub peer: String,
    pub token: Zeroizing<Vec<u8>>,
    pub port: u16,
    pub addresses: Vec<IpAddr>,
    pub name: String,
    pub kind: DeviceKind,
}

impl std::fmt::Debug for JoinCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("JoinCode").field("peer", &self.peer).field("addresses", &self.addresses).field("port", &self.port).finish_non_exhaustive()
    }
}

impl JoinCode {
    pub fn uri(&self) -> String {
        let addresses: Vec<String> = self.addresses.iter().map(ToString::to_string).collect();
        format!(
            "{JOIN_SCHEME}v={JOIN_VERSION}&peer={}&token={}&port={}&at={}&kind={}&name={}",
            self.peer,
            URL_SAFE_NO_PAD.encode(&self.token),
            self.port,
            addresses.join(","),
            kind_text(self.kind),
            escape(&self.name),
        )
    }

    fn parse(text: &str) -> Result<Self> {
        let malformed = || Error::Invalid("this is not a Tessera pairing link".into());
        let query = text.strip_prefix(JOIN_SCHEME).ok_or_else(malformed)?;
        let mut values = std::collections::BTreeMap::new();
        for pair in query.split('&') {
            let (key, value) = pair.split_once('=').ok_or_else(malformed)?;
            values.insert(key, value);
        }
        let value = |key: &str| values.get(key).copied().ok_or_else(malformed);
        if value("v")? != JOIN_VERSION {
            return Err(Error::Invalid("this code comes from a newer Tessera, update Tessera on this device".into()));
        }
        let addresses: Vec<IpAddr> = value("at")?.split(',').map(str::parse).collect::<std::result::Result<_, _>>().map_err(|_| malformed())?;
        let code = Self {
            peer: value("peer")?.to_owned(),
            token: Zeroizing::new(URL_SAFE_NO_PAD.decode(value("token")?).map_err(|_| malformed())?),
            port: value("port")?.parse().map_err(|_| malformed())?,
            addresses,
            name: device_name(&unescape(value("name")?).ok_or_else(malformed)?).map_err(|_| malformed())?,
            kind: kind_from(value("kind")?).ok_or_else(malformed)?,
        };
        if !is_fingerprint(&code.peer) || code.token.len() != TOKEN_LEN || code.port == 0 || code.addresses.len() > MAX_ADDRESSES {
            return Err(malformed());
        }
        Ok(code)
    }

    pub fn tag(&self) -> String {
        tag(&self.token)
    }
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

fn escape(text: &str) -> String {
    text.bytes()
        .map(|byte| if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) { char::from(byte).to_string() } else { format!("%{byte:02X}") })
        .collect()
}

fn unescape(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let digits = std::str::from_utf8(bytes.get(index + 1..index + 3)?).ok()?;
            out.push(u8::from_str_radix(digits, 16).ok()?);
            index += 3;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn join_code() -> JoinCode {
        JoinCode {
            peer: "b".repeat(43),
            token: Zeroizing::new(vec![9; TOKEN_LEN]),
            port: 7700,
            addresses: vec!["192.168.1.20".parse().unwrap(), "fd00::7".parse().unwrap()],
            name: "Анин ноутбук & co".into(),
            kind: DeviceKind::Desktop,
        }
    }

    #[test]
    fn the_code_of_a_new_device_round_trips_and_is_told_from_an_invite() {
        let code = join_code();
        assert!(matches!(read(&format!(" {} \n", code.uri())).unwrap(), Scanned::Join(read) if read == code));
        assert!(matches!(read(&format!("tessera pair '{}'", invite().uri())).unwrap(), Scanned::Pair(read) if read == invite()));
        assert!(Invite::parse(&code.uri()).unwrap_err().to_string().contains("not a Tessera pairing link"), "1.3.1 refuses the new code in words");
        assert!(read(&code.uri().replace("v=1", "v=2")).err().unwrap().to_string().contains("newer Tessera"));
    }

    #[test]
    fn a_damaged_code_of_a_new_device_is_refused() {
        let good = join_code().uri();
        for bad in [
            good.replace("port=7700", "port=0"),
            good.replace("192.168.1.20", "evil.example.com"),
            good.replace("192.168.1.20", "1.1.1.1,1.1.1.2,1.1.1.3,1.1.1.4"),
            good.replace("kind=desktop", "kind=server"),
            good.replace("name=", "name=%"),
            good.replace("name=", "name=%07"),
            good.replace(&"b".repeat(43), "short"),
            good.replace("&token=", "&token=A"),
        ] {
            assert!(read(&bad).is_err(), "{bad}");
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
