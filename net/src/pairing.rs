use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use tessera_core::{Error, Result};
use zeroize::Zeroizing;

pub const SCHEME: &str = "tessera://pair?";
pub const TOKEN_LEN: usize = 32;

#[derive(Clone, PartialEq, Eq)]
pub struct Invite {
    pub host: String,
    pub port: u16,
    pub hub: String,
    pub token: Zeroizing<Vec<u8>>,
}

impl std::fmt::Debug for Invite {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Invite").field("host", &self.host).field("port", &self.port).field("hub", &self.hub).finish_non_exhaustive()
    }
}

impl Invite {
    pub fn address(&self) -> String {
        if self.host.contains(':') { format!("[{}]:{}", self.host, self.port) } else { format!("{}:{}", self.host, self.port) }
    }

    pub fn uri(&self) -> String {
        format!(
            "{SCHEME}host={}&port={}&hub={}&token={}",
            self.host,
            self.port,
            self.hub,
            URL_SAFE_NO_PAD.encode(&self.token)
        )
    }

    pub fn parse(text: &str) -> Result<Self> {
        let malformed = || Error::Invalid("this is not a Tessera pairing link".into());
        let query = text.trim().strip_prefix(SCHEME).ok_or_else(malformed)?;
        let (mut host, mut port, mut hub, mut token) = (None, None, None, None);
        for pair in query.split('&') {
            let (key, value) = pair.split_once('=').ok_or_else(malformed)?;
            match key {
                "host" => host = Some(value.to_owned()),
                "port" => port = Some(value.parse().map_err(|_| malformed())?),
                "hub" => hub = Some(value.to_owned()),
                "token" => token = Some(Zeroizing::new(URL_SAFE_NO_PAD.decode(value).map_err(|_| malformed())?)),
                _ => {}
            }
        }
        let invite = Self {
            host: host.ok_or_else(malformed)?,
            port: port.ok_or_else(malformed)?,
            hub: hub.ok_or_else(malformed)?,
            token: token.ok_or_else(malformed)?,
        };
        let valid_host = !invite.host.is_empty()
            && invite.host.chars().all(|character| character.is_ascii_alphanumeric() || ".-:".contains(character));
        let valid_hub = invite.hub.len() == 43
            && invite.hub.chars().all(|character| character.is_ascii_alphanumeric() || "-_".contains(character));
        if !valid_host || !valid_hub || invite.token.len() != TOKEN_LEN || invite.port == 0 {
            return Err(malformed());
        }
        Ok(invite)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn invite() -> Invite {
        Invite { host: "panzer.local".into(), port: 7700, hub: "a".repeat(43), token: Zeroizing::new(vec![7; TOKEN_LEN]) }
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
