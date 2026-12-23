use aws_lc_rs::hmac;
use zeroize::Zeroizing;

use crate::error::{Result, invalid};
use crate::id::Id;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Algorithm {
    Sha1,
    Sha256,
    Sha512,
}

impl Algorithm {
    fn name(self) -> &'static str {
        match self {
            Self::Sha1 => "SHA1",
            Self::Sha256 => "SHA256",
            Self::Sha512 => "SHA512",
        }
    }

    fn hmac(self) -> hmac::Algorithm {
        match self {
            Self::Sha1 => hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY,
            Self::Sha256 => hmac::HMAC_SHA256,
            Self::Sha512 => hmac::HMAC_SHA512,
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Totp {
    secret: Zeroizing<Vec<u8>>,
    pub algorithm: Algorithm,
    pub digits: u32,
    pub period: u64,
    pub steam: bool,
    pub issuer: Option<String>,
    pub account: Option<String>,
}

impl std::fmt::Debug for Totp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Totp")
            .field("algorithm", &self.algorithm)
            .field("digits", &self.digits)
            .field("period", &self.period)
            .field("steam", &self.steam)
            .finish_non_exhaustive()
    }
}

#[derive(Default)]
struct Options {
    secret: Option<String>,
    algorithm: Option<String>,
    digits: Option<String>,
    period: Option<String>,
    issuer: Option<String>,
    steam: bool,
}

impl Totp {
    pub fn new(secret: &str) -> Result<Self> {
        Ok(Self::from_secret(decode_secret(secret)?))
    }

    fn from_secret(secret: Zeroizing<Vec<u8>>) -> Self {
        Self { secret, algorithm: Algorithm::Sha1, digits: 6, period: 30, steam: false, issuer: None, account: None }
    }

    pub fn parse(text: &str) -> Result<Self> {
        let text = text.trim().trim_matches(|character| character == '"' || character == '\'');
        if let Some(rest) = strip_prefix_ignore_case(text, "otpauth://totp")
            && (rest.is_empty() || rest.starts_with(['/', '?']))
        {
            return Self::otpauth(rest.strip_prefix('/').unwrap_or(rest));
        }
        if strip_prefix_ignore_case(text, "otpauth://hotp").is_some() {
            return Err(invalid("counter-based HOTP codes are not supported, only time-based TOTP"));
        }
        if let Some(data) = strip_prefix_ignore_case(text, "otpauth-migration://offline?") {
            return Self::migration(data);
        }
        if let Some(secret) = strip_prefix_ignore_case(text, "steam://") {
            let mut totp = Self::new(secret)?;
            totp.make_steam();
            return Ok(totp);
        }
        if looks_like_query(text) {
            let options = Self::options(text, &[("key", "secret"), ("step", "period"), ("size", "digits"), ("otphashmode", "algorithm")])?;
            return Self::build(options, None, None);
        }
        Self::new(text)
    }

    fn otpauth(rest: &str) -> Result<Self> {
        let (label, query) = rest.split_once('?').unwrap_or((rest, ""));
        let (issuer, account) = match label.split_once(':') {
            Some((issuer, account)) => (Some(percent_decode(issuer)?.trim().to_owned()), percent_decode(account)?.trim().to_owned()),
            None => {
                let label = percent_decode(label)?;
                match label.split_once(':') {
                    Some((issuer, account)) => (Some(issuer.trim().to_owned()), account.trim().to_owned()),
                    None => (None, label.trim().to_owned()),
                }
            }
        };
        let options = Self::options(query, &[])?;
        Self::build(options, issuer, Some(account))
    }

    fn options(query: &str, aliases: &[(&str, &str)]) -> Result<Options> {
        let mut options = Options::default();
        for pair in query.split('&').filter(|pair| !pair.trim().is_empty()) {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            let value = percent_decode(value.trim())?;
            let key = key.trim().to_ascii_lowercase();
            let key = aliases.iter().find(|(alias, _)| *alias == key).map_or(key.as_str(), |(_, name)| *name).to_owned();
            match key.as_str() {
                "secret" => options.secret = Some(value),
                "algorithm" => options.algorithm = Some(value),
                "digits" => options.digits = Some(value),
                "period" => options.period = Some(value),
                "issuer" => options.issuer = Some(value),
                "encoder" => options.steam = value.eq_ignore_ascii_case("steam"),
                "type" if !value.eq_ignore_ascii_case("totp") => {
                    return Err(invalid("only time-based TOTP codes are supported"));
                }
                _ => {}
            }
        }
        Ok(options)
    }

    fn build(options: Options, issuer: Option<String>, account: Option<String>) -> Result<Self> {
        let mut totp = Self::new(&options.secret.ok_or_else(|| invalid("the TOTP has no secret"))?)?;
        if let Some(algorithm) = &options.algorithm {
            totp.algorithm = match algorithm.to_ascii_uppercase().replace('-', "").as_str() {
                "SHA1" => Algorithm::Sha1,
                "SHA256" => Algorithm::Sha256,
                "SHA512" => Algorithm::Sha512,
                other => return Err(invalid(format!("unsupported TOTP algorithm {other}"))),
            };
        }
        if let Some(digits) = &options.digits {
            totp.digits = digits.parse().map_err(|_| invalid("TOTP digits must be a number"))?;
        }
        if let Some(period) = &options.period {
            totp.period = period.parse().map_err(|_| invalid("the TOTP period must be a number"))?;
        }
        if !(1..=300).contains(&totp.period) {
            return Err(invalid("the TOTP period must be 1 to 300 seconds"));
        }
        let steam_label = issuer.as_deref().is_some_and(|issuer| issuer.eq_ignore_ascii_case("steam")) && totp.digits == 5;
        if options.steam || steam_label {
            totp.make_steam();
        } else if !(6..=8).contains(&totp.digits) {
            return Err(invalid("TOTP codes have 6 to 8 digits"));
        }
        totp.issuer = options.issuer.or(issuer).filter(|issuer| !issuer.is_empty());
        totp.account = account.filter(|account| !account.is_empty());
        Ok(totp)
    }

    fn make_steam(&mut self) {
        self.steam = true;
        self.digits = 5;
        self.algorithm = Algorithm::Sha1;
        self.period = 30;
    }

    fn migration(query: &str) -> Result<Self> {
        let data = query
            .split('&')
            .find_map(|pair| pair.strip_prefix("data="))
            .ok_or_else(|| invalid("the Google Authenticator export has no data"))?;
        let data = percent_decode(data)?;
        let bytes = decode_base64(&data)?;
        let accounts: Vec<&[u8]> = protobuf_fields(&bytes)?
            .into_iter()
            .filter(|(field, _)| *field == 1)
            .filter_map(|(_, value)| match value {
                Field::Bytes(bytes) => Some(bytes),
                Field::Number(_) => None,
            })
            .collect();
        let [account] = accounts.as_slice() else {
            return Err(invalid(format!(
                "the Google Authenticator export holds {} accounts, export them one by one",
                accounts.len()
            )));
        };
        let mut totp: Option<Self> = None;
        let (mut name, mut issuer, mut algorithm, mut digits, mut kind) = (String::new(), String::new(), 1, 1, 2);
        for (field, value) in protobuf_fields(account)? {
            match (field, value) {
                (1, Field::Bytes(secret)) => totp = Some(Self::from_secret(Zeroizing::new(secret.to_vec()))),
                (2, Field::Bytes(text)) => name = String::from_utf8_lossy(text).into_owned(),
                (3, Field::Bytes(text)) => issuer = String::from_utf8_lossy(text).into_owned(),
                (4, Field::Number(number)) => algorithm = number,
                (5, Field::Number(number)) => digits = number,
                (6, Field::Number(number)) => kind = number,
                _ => {}
            }
        }
        if kind != 2 {
            return Err(invalid("only time-based TOTP codes are supported"));
        }
        let mut totp = totp.ok_or_else(|| invalid("the export has no secret"))?;
        if totp.secret.is_empty() {
            return Err(invalid("the export has no secret"));
        }
        if totp.secret.len() < MIN_SECRET {
            return Err(invalid("the TOTP secret is too short"));
        }
        totp.algorithm = match algorithm {
            0 | 1 => Algorithm::Sha1,
            2 => Algorithm::Sha256,
            3 => Algorithm::Sha512,
            _ => return Err(invalid("unsupported TOTP algorithm")),
        };
        totp.digits = if digits == 2 { 8 } else { 6 };
        let (label_issuer, account) = match name.split_once(':') {
            Some((issuer, account)) => (issuer.trim().to_owned(), account.trim().to_owned()),
            None => (String::new(), name.trim().to_owned()),
        };
        totp.issuer = Some(issuer).filter(|issuer| !issuer.is_empty()).or(Some(label_issuer).filter(|issuer| !issuer.is_empty()));
        totp.account = Some(account).filter(|account| !account.is_empty());
        Ok(totp)
    }

    pub fn uri(&self) -> String {
        let label = match (&self.issuer, &self.account) {
            (Some(issuer), Some(account)) => format!("{}:{}", percent_encode(issuer), percent_encode(account)),
            (Some(issuer), None) => format!("{}:", percent_encode(issuer)),
            (None, Some(account)) if account.contains(':') => format!(":{}", percent_encode(account)),
            (None, Some(account)) => percent_encode(account),
            (None, None) => String::new(),
        };
        let mut uri = format!(
            "otpauth://totp/{label}?secret={}&algorithm={}&digits={}&period={}",
            encode_base32(&self.secret),
            self.algorithm.name(),
            self.digits,
            self.period
        );
        if let Some(issuer) = &self.issuer {
            uri.push_str("&issuer=");
            uri.push_str(&percent_encode(issuer));
        }
        if self.steam {
            uri.push_str("&encoder=steam");
        }
        uri
    }

    pub fn code(&self, unix_seconds: u64) -> String {
        let counter = unix_seconds / self.period;
        let key = hmac::Key::new(self.algorithm.hmac(), &self.secret);
        let tag = hmac::sign(&key, &counter.to_be_bytes());
        let digest = tag.as_ref();
        let offset = (digest[digest.len() - 1] & 0x0f) as usize;
        let binary = u32::from_be_bytes([digest[offset] & 0x7f, digest[offset + 1], digest[offset + 2], digest[offset + 3]]);
        if self.steam {
            let mut value = binary;
            return (0..self.digits)
                .map(|_| {
                    let character = STEAM[(value % STEAM.len() as u32) as usize] as char;
                    value /= STEAM.len() as u32;
                    character
                })
                .collect();
        }
        let code = binary % 10u32.pow(self.digits);
        format!("{code:0width$}", width = self.digits as usize)
    }

    pub fn remaining(&self, unix_seconds: u64) -> u64 {
        self.period - unix_seconds % self.period
    }
}

pub fn normalize(text: &str) -> Result<String> {
    Ok(Totp::parse(text)?.uri())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: Id,
    pub title: String,
    pub username: Option<String>,
    pub urls: Vec<String>,
    pub has_totp: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Destination {
    Existing { id: Id, title: String, username: Option<String>, replace: bool },
    New { title: String, username: Option<String> },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Replacement {
    pub old_account: String,
    pub new_account: String,
}

impl Totp {
    pub fn account_name(&self, fallback: &str) -> String {
        self.account
            .as_deref()
            .map(str::trim)
            .filter(|account| !account.is_empty())
            .or_else(|| self.issuer.as_deref().map(str::trim).filter(|issuer| !issuer.is_empty()))
            .unwrap_or(fallback)
            .to_owned()
    }
}

pub fn replacement(old: &str, new: &str, site: &str) -> Option<Replacement> {
    if old.trim().is_empty() {
        return None;
    }
    let old = Totp::parse(old).ok()?;
    let new = Totp::parse(new).ok()?;
    if old == new {
        return None;
    }
    Some(Replacement { old_account: old.account_name(site), new_account: new.account_name(site) })
}

impl Destination {
    pub fn title(&self) -> &str {
        match self {
            Self::Existing { title, .. } | Self::New { title, .. } => title,
        }
    }
}

fn folded(text: &str) -> String {
    text.chars().filter(|character| character.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

fn issuer_matches(issuer: &str, entry: &Entry) -> bool {
    let wanted = folded(issuer);
    if wanted.is_empty() {
        return false;
    }
    if folded(&entry.title) == wanted {
        return true;
    }
    entry.urls.iter().any(|url| {
        let host = crate::site::host(url);
        if host.is_empty() {
            return false;
        }
        let base = crate::site::base(&host);
        folded(&host) == wanted || folded(&base) == wanted || folded(base.split('.').next().unwrap_or("")) == wanted
    })
}

fn account_matches(account: Option<&str>, username: Option<&str>) -> bool {
    let account = account.map(str::trim).filter(|account| !account.is_empty());
    let username = username.map(str::trim).filter(|username| !username.is_empty());
    match (account, username) {
        (Some(account), Some(username)) => account.eq_ignore_ascii_case(username),
        (None, None) => true,
        _ => false,
    }
}

pub fn destination(totp: &Totp, entries: &[Entry]) -> Destination {
    let issuer = totp.issuer.as_deref().map(str::trim).filter(|issuer| !issuer.is_empty());
    let account = totp.account.as_deref().map(str::trim).filter(|account| !account.is_empty());
    let mut matched: Vec<&Entry> = entries
        .iter()
        .filter(|entry| account_matches(account, entry.username.as_deref()))
        .filter(|entry| issuer.is_none_or(|issuer| issuer_matches(issuer, entry)))
        .collect();
    if issuer.is_none() && matched.len() > 1 {
        matched.clear();
    }
    matched.sort_by_key(|entry| {
        let exact = issuer.is_some_and(|issuer| folded(&entry.title) == folded(issuer));
        (u8::from(!exact), entry.title.to_lowercase(), entry.id.to_string())
    });
    if let Some(entry) = matched.first() {
        return Destination::Existing {
            id: entry.id,
            title: entry.title.clone(),
            username: entry.username.clone(),
            replace: entry.has_totp,
        };
    }
    let title = issuer.or(account).unwrap_or("TOTP");
    Destination::New { title: title.to_owned(), username: account.map(str::to_owned) }
}

const ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
const STEAM: &[u8; 26] = b"23456789BCDFGHJKMNPQRTVWXY";
const MIN_SECRET: usize = 8;

fn looks_like_query(text: &str) -> bool {
    text.contains('=') && text.split('&').any(|pair| {
        pair.split_once('=').is_some_and(|(key, _)| {
            matches!(key.trim().to_ascii_lowercase().as_str(), "key" | "secret")
        })
    })
}

fn decode_secret(text: &str) -> Result<Zeroizing<Vec<u8>>> {
    let compact: Zeroizing<String> =
        Zeroizing::new(text.chars().filter(|character| !matches!(character, ' ' | '-' | '_' | '\t' | '\n' | '\r')).collect());
    if let Ok(secret) = decode_base32(&compact) {
        return Ok(secret);
    }
    let hex = compact.strip_prefix("0x").unwrap_or(&compact);
    if hex.len() >= MIN_SECRET * 2 && hex.len().is_multiple_of(2) && hex.chars().all(|character| character.is_ascii_hexdigit()) {
        let bytes: Zeroizing<Vec<u8>> = Zeroizing::new(
            (0..hex.len()).step_by(2).filter_map(|index| u8::from_str_radix(&hex[index..index + 2], 16).ok()).collect(),
        );
        return Ok(bytes);
    }
    decode_base32(&compact)
}

fn decode_base64(text: &str) -> Result<Zeroizing<Vec<u8>>> {
    use base64::Engine;
    use base64::engine::general_purpose::{STANDARD, URL_SAFE};
    let cleaned: String = text.chars().filter(|character| !character.is_whitespace()).collect();
    let padded = format!("{cleaned}{}", "=".repeat((4 - cleaned.len() % 4) % 4));
    STANDARD
        .decode(padded.as_bytes())
        .or_else(|_| URL_SAFE.decode(padded.as_bytes()))
        .map(Zeroizing::new)
        .map_err(|_| invalid("the Google Authenticator export is damaged"))
}

enum Field<'a> {
    Number(u64),
    Bytes(&'a [u8]),
}

fn varint(bytes: &[u8], index: &mut usize) -> Result<u64> {
    let mut value = 0u64;
    for shift in (0..64).step_by(7) {
        let byte = *bytes.get(*index).ok_or_else(|| invalid("the Google Authenticator export is damaged"))?;
        *index += 1;
        value |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Ok(value);
        }
    }
    Err(invalid("the Google Authenticator export is damaged"))
}

fn protobuf_fields(bytes: &[u8]) -> Result<Vec<(u64, Field<'_>)>> {
    let damaged = || invalid("the Google Authenticator export is damaged");
    let mut fields = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        let key = varint(bytes, &mut index)?;
        let field = key >> 3;
        match key & 7 {
            0 => fields.push((field, Field::Number(varint(bytes, &mut index)?))),
            2 => {
                let length = usize::try_from(varint(bytes, &mut index)?).map_err(|_| damaged())?;
                let end = index.checked_add(length).filter(|end| *end <= bytes.len()).ok_or_else(damaged)?;
                fields.push((field, Field::Bytes(&bytes[index..end])));
                index = end;
            }
            1 => index = index.checked_add(8).filter(|end| *end <= bytes.len()).ok_or_else(damaged)?,
            5 => index = index.checked_add(4).filter(|end| *end <= bytes.len()).ok_or_else(damaged)?,
            _ => return Err(damaged()),
        }
    }
    Ok(fields)
}

fn not_a_key() -> crate::Error {
    invalid("This doesn't look like a 2FA key. Copy the setup key from the website, or scan its QR code.")
}

fn decode_base32(text: &str) -> Result<Zeroizing<Vec<u8>>> {
    let mut out = Zeroizing::new(Vec::with_capacity(text.len() * 5 / 8));
    let mut buffer: u64 = 0;
    let mut bits = 0;
    for character in text.chars().filter(|character| !matches!(character, ' ' | '-' | '=')) {
        let value = character
            .is_ascii()
            .then(|| ALPHABET.iter().position(|candidate| *candidate == character.to_ascii_uppercase() as u8))
            .flatten()
            .ok_or_else(not_a_key)?;
        buffer = (buffer << 5) | value as u64;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
        }
    }
    zeroize::Zeroize::zeroize(&mut buffer);
    if out.len() < MIN_SECRET {
        return Err(not_a_key());
    }
    Ok(out)
}

fn encode_base32(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(5) * 8);
    let mut buffer: u64 = 0;
    let mut bits = 0;
    for byte in bytes {
        buffer = (buffer << 8) | *byte as u64;
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(ALPHABET[((buffer >> bits) & 31) as usize] as char);
        }
    }
    if bits > 0 {
        out.push(ALPHABET[((buffer << (5 - bits)) & 31) as usize] as char);
    }
    out
}

fn strip_prefix_ignore_case<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let head = text.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix).then(|| &text[prefix.len()..])
}

fn percent_decode(text: &str) -> Result<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'%' => {
                let hex = text.get(index + 1..index + 3).ok_or_else(|| invalid("broken percent escape"))?;
                out.push(u8::from_str_radix(hex, 16).map_err(|_| invalid("broken percent escape"))?);
                index += 3;
            }
            b'+' => {
                out.push(b' ');
                index += 1;
            }
            byte => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8(out).map_err(|_| invalid("the TOTP link is not UTF-8"))
}

fn percent_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~@".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const RFC_SHA1: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
    const RFC_SHA256: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZA";
    const RFC_SHA512: &str =
        "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNA";

    #[test]
    fn matches_rfc_6238_vectors() {
        let cases = [
            (59, "94287082", "46119246", "90693936"),
            (1111111109, "07081804", "68084774", "25091201"),
            (1111111111, "14050471", "67062674", "99943326"),
            (1234567890, "89005924", "91819424", "93441116"),
            (2000000000, "69279037", "90698825", "38618901"),
            (20000000000, "65353130", "77737706", "47863826"),
        ];
        for (time, sha1, sha256, sha512) in cases {
            for (secret, algorithm, expected) in [
                (RFC_SHA1, "SHA1", sha1),
                (RFC_SHA256, "SHA256", sha256),
                (RFC_SHA512, "SHA512", sha512),
            ] {
                let totp = Totp::parse(&format!("otpauth://totp/x?secret={secret}&digits=8&algorithm={algorithm}")).unwrap();
                assert_eq!(totp.code(time), expected, "{algorithm} at {time}");
            }
        }
    }

    #[test]
    fn uri_round_trip_keeps_everything() {
        let totp = Totp::parse(
            "otpauth://totp/ACME%20Co:john.doe@email.com?secret=HXDMVJECJJWSRB3HWIZR4IFUGFTMXBOZ&issuer=ACME%20Co&algorithm=SHA256&digits=7&period=60",
        )
        .unwrap();
        assert_eq!(totp.issuer.as_deref(), Some("ACME Co"));
        assert_eq!(totp.account.as_deref(), Some("john.doe@email.com"));
        assert_eq!((totp.algorithm, totp.digits, totp.period), (Algorithm::Sha256, 7, 60));
        assert_eq!(Totp::parse(&totp.uri()).unwrap(), totp);
    }

    #[test]
    fn an_issuer_with_a_colon_round_trips() {
        let totp = Totp::parse("otpauth://totp/ACME:user?secret=JBSWY3DPEHPK3PXP&issuer=ACME:Corp").unwrap();
        assert_eq!(totp.issuer.as_deref(), Some("ACME:Corp"));
        assert_eq!(totp.account.as_deref(), Some("user"));
        let uri = totp.uri();
        assert!(uri.starts_with("otpauth://totp/ACME%3ACorp:user?secret=JBSWY3DPEHPK3PXP&"), "{uri}");
        assert_eq!(Totp::parse(&uri).unwrap(), totp);
        let encoded = Totp::parse("otpauth://totp/GitHub%3Ame%40example.com?secret=JBSWY3DPEHPK3PXP&issuer=GitHub").unwrap();
        assert_eq!(encoded.issuer.as_deref(), Some("GitHub"));
        assert_eq!(encoded.account.as_deref(), Some("me@example.com"));
        let account_only = Totp::parse("otpauth://totp/:user:name?secret=JBSWY3DPEHPK3PXP").unwrap();
        assert_eq!(account_only.issuer, None);
        assert_eq!(account_only.account.as_deref(), Some("user:name"));
        assert_eq!(Totp::parse(&account_only.uri()).unwrap(), account_only);
    }

    #[test]
    fn a_query_issuer_without_an_account_round_trips() {
        let totp = Totp::parse("key=JBSWY3DPEHPK3PXP&issuer=ACME").unwrap();
        assert_eq!(totp.issuer.as_deref(), Some("ACME"));
        assert_eq!(totp.account, None);
        let uri = totp.uri();
        assert!(uri.starts_with("otpauth://totp/ACME:?secret=JBSWY3DPEHPK3PXP&"), "{uri}");
        assert_eq!(Totp::parse(&uri).unwrap(), totp);
    }

    #[test]
    fn bare_secrets_are_accepted_in_any_case_with_spaces() {
        let totp = Totp::parse("hxdm vjec jjws rb3h wizr 4ifu gftm xboz").unwrap();
        assert_eq!(totp, Totp::new("HXDMVJECJJWSRB3HWIZR4IFUGFTMXBOZ").unwrap());
        assert_eq!(totp.remaining(61), 29);
    }

    const SECRET: &str = "HXDMVJECJJWSRB3HWIZR4IFUGFTMXBOZ";

    fn reference() -> Totp {
        Totp::new(SECRET).unwrap()
    }

    #[test]
    fn keeotp_and_keepass2android_fields_are_read() {
        let totp = Totp::parse(&format!("key={SECRET}&step=60&size=8&otpHashMode=Sha256&type=Totp")).unwrap();
        assert_eq!((totp.period, totp.digits, totp.algorithm), (60, 8, Algorithm::Sha256));
        assert_eq!(totp.secret, reference().secret);
        let plain = Totp::parse(&format!("key={}", SECRET.to_lowercase())).unwrap();
        assert_eq!(plain, reference());
        assert!(Totp::parse(&format!("key={SECRET}&type=Hotp")).is_err());
    }

    #[test]
    fn messy_links_and_secrets_are_cleaned_up() {
        let spaced = "hxdm vjec-jjws_rb3h wizr 4ifu gftm xboz====";
        assert_eq!(Totp::parse(spaced).unwrap(), reference());
        let link = format!("  \"OTPAUTH://TOTP/Example?SECRET={}%3D%3D&Algorithm=sha-256\"  ", SECRET.to_lowercase());
        let totp = Totp::parse(&link).unwrap();
        assert_eq!(totp.algorithm, Algorithm::Sha256);
        assert_eq!(totp.secret, reference().secret);
        let hex = "3132333435363738393031323334353637383930";
        assert_eq!(Totp::parse(hex).unwrap().code(59), Totp::parse(RFC_SHA1).unwrap().code(59));
        assert!(Totp::parse("otpauth://hotp/x?secret=JBSWY3DPEHPK3PXP&counter=1").is_err());
        let without_label = Totp::parse(&format!("otpauth://totp?secret={SECRET}&algorithm=SHA1&digits=6&period=30")).unwrap();
        assert_eq!(without_label, reference());
        assert!(Totp::parse("otpauth://totpx?secret=JBSWY3DPEHPK3PXP").is_err());
    }

    #[test]
    fn steam_guard_codes_use_the_steam_alphabet() {
        for text in [format!("steam://{SECRET}"), format!("otpauth://totp/Steam:me?secret={SECRET}&encoder=steam")] {
            let totp = Totp::parse(&text).unwrap();
            assert!(totp.steam);
            let code = totp.code(1_700_000_000);
            assert_eq!(code.len(), 5);
            assert!(code.bytes().all(|byte| STEAM.contains(&byte)), "{code}");
            assert_eq!(Totp::parse(&totp.uri()).unwrap(), totp);
        }
    }

    #[test]
    fn google_authenticator_exports_with_one_account_are_read() {
        fn bytes(field: u8, value: &[u8]) -> Vec<u8> {
            let mut out = vec![(field << 3) | 2, value.len() as u8];
            out.extend_from_slice(value);
            out
        }
        let secret = reference().secret.to_vec();
        let mut account = bytes(1, &secret);
        account.extend(bytes(2, b"ACME:john@example.com"));
        account.extend(bytes(3, b"ACME"));
        account.extend([4 << 3, 2, 5 << 3, 2, 6 << 3, 2]);
        let payload = bytes(1, &account);
        use base64::Engine;
        let data = base64::engine::general_purpose::STANDARD.encode(&payload);
        let link = format!("otpauth-migration://offline?data={}", percent_encode(&data));
        let totp = Totp::parse(&link).unwrap();
        assert_eq!((totp.algorithm, totp.digits, totp.period), (Algorithm::Sha256, 8, 30));
        assert_eq!(totp.issuer.as_deref(), Some("ACME"));
        assert_eq!(totp.account.as_deref(), Some("john@example.com"));
        assert_eq!(totp.secret.to_vec(), secret);
        let mut two = payload.clone();
        two.extend(bytes(1, &account));
        let link = format!("otpauth-migration://offline?data={}", percent_encode(&base64::engine::general_purpose::STANDARD.encode(&two)));
        assert!(Totp::parse(&link).unwrap_err().to_string().contains("2 accounts"));
        assert!(Totp::parse("otpauth-migration://offline?data=%%%").is_err());
    }

    #[test]
    fn a_migration_secret_shorter_than_a_link_accepts_is_refused() {
        fn bytes(field: u8, value: &[u8]) -> Vec<u8> {
            let mut out = vec![(field << 3) | 2, value.len() as u8];
            out.extend_from_slice(value);
            out
        }
        let mut account = bytes(1, &[0u8; MIN_SECRET - 1]);
        account.extend(bytes(2, b"ACME:john@example.com"));
        account.extend([4 << 3, 2, 5 << 3, 2, 6 << 3, 2]);
        let payload = bytes(1, &account);
        use base64::Engine;
        let data = base64::engine::general_purpose::STANDARD.encode(&payload);
        let link = format!("otpauth-migration://offline?data={}", percent_encode(&data));
        assert!(Totp::parse(&link).unwrap_err().to_string().contains("too short"));
    }

    #[test]
    fn a_scanned_code_goes_to_the_matching_login_or_a_named_new_entry() {
        let entry = |id: u8, title: &str, username: Option<&str>, urls: &[&str], has_totp: bool| Entry {
            id: Id([id; 16]),
            title: title.to_owned(),
            username: username.map(str::to_owned),
            urls: urls.iter().map(|url| url.to_string()).collect(),
            has_totp,
        };
        let entries = vec![
            entry(1, "Google", Some("work@example.com"), &["https://accounts.google.com"], true),
            entry(2, "Google", Some("home@example.com"), &["https://accounts.google.com"], false),
            entry(3, "GitHub", Some("octocat"), &["https://github.com"], false),
        ];
        let code = |issuer: Option<&str>, account: Option<&str>| {
            let mut totp = Totp::new(SECRET).unwrap();
            totp.issuer = issuer.map(str::to_owned);
            totp.account = account.map(str::to_owned);
            totp
        };
        assert_eq!(
            destination(&code(Some("Google"), Some("work@example.com")), &entries),
            Destination::Existing { id: Id([1; 16]), title: "Google".into(), username: Some("work@example.com".into()), replace: true }
        );
        assert_eq!(
            destination(&code(Some("github"), Some("OCTOCAT")), &entries),
            Destination::Existing { id: Id([3; 16]), title: "GitHub".into(), username: Some("octocat".into()), replace: false }
        );
        assert_eq!(
            destination(&code(Some("Google"), Some("other@example.com")), &entries),
            Destination::New { title: "Google".into(), username: Some("other@example.com".into()) }
        );
        assert_eq!(
            destination(&code(Some("ACME Co"), Some("alice")), &entries),
            Destination::New { title: "ACME Co".into(), username: Some("alice".into()) }
        );
        assert_eq!(destination(&code(None, Some("only@example.com")), &entries), Destination::New { title: "only@example.com".into(), username: Some("only@example.com".into()) });
        assert_eq!(destination(&code(None, None), &entries), Destination::New { title: "TOTP".into(), username: None });
        assert!(entries.iter().all(|entry| entry.title != "Imported TOTP"));
        let linked = vec![entry(4, "Google Cloud", Some("work@example.com"), &["https://cloud.google.com"], false)];
        assert_eq!(
            destination(&code(Some("Google"), Some("work@example.com")), &linked),
            Destination::Existing { id: Id([4; 16]), title: "Google Cloud".into(), username: Some("work@example.com".into()), replace: false }
        );
        let names = vec![entry(5, "Work Mail", Some("same@example.com"), &["https://mail.example.com"], false), entry(6, "Shop", Some("same@example.com"), &["https://shop.example.com"], false)];
        assert_eq!(
            destination(&code(None, Some("same@example.com")), &names),
            Destination::New { title: "same@example.com".into(), username: Some("same@example.com".into()) },
            "an issuer-less code is not guessed between two logins"
        );
    }

    #[test]
    fn replacing_a_saved_totp_names_both_accounts() {
        let old = "otpauth://totp/GitHub:octocat?secret=JBSWY3DPEHPK3PXP&issuer=GitHub";
        let new = "otpauth://totp/GitLab:other%40example.com?secret=KRSXG5CTMVRXEZLU&issuer=GitLab";
        assert_eq!(
            replacement(old, new, "GitHub"),
            Some(Replacement { old_account: "octocat".into(), new_account: "other@example.com".into() })
        );
        assert_eq!(replacement(old, old, "GitHub"), None);
        assert_eq!(replacement("", new, "GitHub"), None);
        let bare = "otpauth://totp?secret=JBSWY3DPEHPK3PXP";
        assert_eq!(replacement(bare, "otpauth://totp?secret=KRSXG5CTMVRXEZLU", "GitHub"), Some(Replacement { old_account: "GitHub".into(), new_account: "GitHub".into() }));
        assert_eq!(Totp::parse(old).unwrap().account_name("GitHub"), "octocat");
        assert_eq!(Totp::parse(bare).unwrap().account_name("GitHub"), "GitHub");
    }

    #[test]
    fn a_typed_key_that_is_not_a_key_gets_one_plain_message() {
        for text in ["not base32!", "AAAA", "hello world 1", "ÄÖÜ", "otpauth://totp/x?secret=AAAA"] {
            assert_eq!(
                Totp::parse(text).unwrap_err().to_string(),
                "This doesn't look like a 2FA key. Copy the setup key from the website, or scan its QR code.",
                "{text}"
            );
        }
    }

    #[test]
    fn bad_input_is_rejected() {
        for text in [
            "not base32!",
            "AAAA",
            "otpauth://totp/x",
            "otpauth://totp/x?secret=HXDMVJECJJWSRB3HWIZR4IFUGFTMXBOZ&digits=9",
            "otpauth://totp/x?secret=HXDMVJECJJWSRB3HWIZR4IFUGFTMXBOZ&algorithm=MD5",
            "otpauth://totp/x?secret=HXDMVJECJJWSRB3HWIZR4IFUGFTMXBOZ&period=0",
            "otpauth://totp/%E0%A4%A?secret=HXDMVJECJJWSRB3HWIZR4IFUGFTMXBOZ",
            "ÄÖÜ",
        ] {
            assert!(Totp::parse(text).is_err(), "{text}");
        }
    }
}
