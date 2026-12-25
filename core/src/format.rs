use std::collections::HashSet;

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use serde::{Deserialize, Deserializer};
use zeroize::Zeroizing;

use crate::error::{Error, Result, invalid};
use crate::item::{Item, field, passkey_field_name};
use crate::protocol::{MAX_ENTRY, MAX_FIELD};

pub const CURRENT: u32 = 1;
pub const BILLING: u32 = 2;
pub const NEWEST_ITEM: u32 = BILLING;

pub fn default_version() -> u32 {
    CURRENT
}

#[derive(Deserialize)]
struct Versioned {
    #[serde(default = "default_version")]
    format: u32,
}

pub fn version_of(bytes: &[u8]) -> Option<u32> {
    serde_json::from_slice::<Versioned>(bytes).ok().map(|versioned| present(versioned.format))
}

fn present(version: u32) -> u32 {
    if version == 0 { default_version() } else { version }
}

pub fn item_version<'de, D: Deserializer<'de>>(deserializer: D) -> std::result::Result<u32, D::Error> {
    Ok(present(u32::deserialize(deserializer)?))
}

pub fn check_item(item: &Item) -> Result<()> {
    if item.format == 0 {
        return Err(invalid("an entry has no format version"));
    }
    let too_long = item
        .fields
        .values()
        .filter_map(|field| field.value.as_ref())
        .chain(item.history.iter().flat_map(|version| version.fields.values().map(|value| &value.value)))
        .any(|value| value.len() > MAX_FIELD);
    if too_long {
        return Err(invalid("fields are limited to 64 KB"));
    }
    let plain = serde_json::to_vec(item).map_err(|_| Error::Corrupt)?;
    if plain.len() > MAX_ENTRY {
        return Err(invalid("entries are limited to 1 MiB"));
    }
    Ok(())
}

const HIDDEN: &str = "••••••••••";
const WIFI_SPECIAL: [char; 5] = ['\\', ';', ',', ':', '"'];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Expiry {
    pub month: u8,
    pub year: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExpiryLayout {
    MonthYear,
    MonthFullYear,
    Month,
    Year,
    FullYear,
}

impl Expiry {
    pub fn parse(text: &str) -> Option<Self> {
        if text.chars().any(|character| character.is_alphanumeric() && !character.is_ascii_digit()) {
            return None;
        }
        let runs: Vec<&str> = text.split(|character: char| !character.is_ascii_digit()).filter(|run| !run.is_empty()).collect();
        let (month, year) = match runs.as_slice() {
            [month, year] if month.len() <= 2 => (*month, *year),
            [joined] if joined.len() == 4 || joined.len() == 6 => joined.split_at(2),
            _ => return None,
        };
        let month: u8 = month.parse().ok().filter(|month| (1..=12).contains(month))?;
        let year: u16 = match year.len() {
            2 => 2000 + year.parse::<u16>().ok()?,
            4 => year.parse().ok()?,
            _ => return None,
        };
        Some(Self { month, year })
    }

    pub fn render(self, layout: ExpiryLayout) -> String {
        match layout {
            ExpiryLayout::MonthYear => format!("{:02}/{:02}", self.month, self.year % 100),
            ExpiryLayout::MonthFullYear => format!("{:02}/{}", self.month, self.year),
            ExpiryLayout::Month => format!("{:02}", self.month),
            ExpiryLayout::Year => format!("{:02}", self.year % 100),
            ExpiryLayout::FullYear => self.year.to_string(),
        }
    }
}

pub fn shown_value(name: &str, value: &str) -> String {
    let digits: String = value.chars().filter(char::is_ascii_digit).collect();
    let plain = digits.len() == value.chars().filter(|character| !character.is_whitespace()).count();
    match name {
        field::CARD_NUMBER if plain && (12..=19).contains(&digits.len()) => grouped(&digits, CardNetwork::of(&digits)),
        field::CARD_EXPIRY if plain && (digits.len() == 4 || digits.len() == 6) => format!("{}/{}", &digits[..2], &digits[2..]),
        _ => value.to_owned(),
    }
}

pub fn masked_value(name: &str, value: &str) -> String {
    let digits: String = value.chars().filter(char::is_ascii_digit).collect();
    match name {
        field::CARD_NUMBER if digits.len() > 4 => grouped(&("•".repeat(digits.len() - 4) + &digits[digits.len() - 4..]), CardNetwork::of(&digits)),
        field::CARD_CVV | field::CARD_PIN => "•".repeat(value.chars().count().clamp(3, 8)),
        _ => HIDDEN.to_owned(),
    }
}

pub fn wifi_payload(ssid: &str, password: &str) -> Zeroizing<String> {
    let mut payload = Zeroizing::new(String::with_capacity(24 + 2 * (ssid.len() + password.len())));
    payload.push_str(if password.is_empty() { "WIFI:T:nopass;S:" } else { "WIFI:T:WPA;S:" });
    escape(&mut payload, ssid);
    if !password.is_empty() {
        payload.push_str(";P:");
        escape(&mut payload, password);
    }
    payload.push_str(";;");
    payload
}

fn escape(out: &mut String, text: &str) {
    for character in text.chars() {
        if WIFI_SPECIAL.contains(&character) {
            out.push('\\');
        }
        out.push(character);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardNetwork {
    Visa,
    Mastercard,
    Amex,
    Mir,
    UnionPay,
    Jcb,
    Discover,
    Diners,
    Maestro,
}

impl CardNetwork {
    pub fn of(number: &str) -> Option<Self> {
        let digits: String = number.chars().filter(char::is_ascii_digit).collect();
        let starts = |low: u32, high: u32| {
            let width = low.to_string().len();
            digits.get(..width).and_then(|prefix| prefix.parse::<u32>().ok()).is_some_and(|prefix| (low..=high).contains(&prefix))
        };
        let network = if starts(2200, 2204) {
            Self::Mir
        } else if starts(34, 34) || starts(37, 37) {
            Self::Amex
        } else if starts(3528, 3589) {
            Self::Jcb
        } else if starts(300, 305) || starts(36, 36) || starts(38, 39) {
            Self::Diners
        } else if starts(6011, 6011) || starts(644, 649) || starts(65, 65) {
            Self::Discover
        } else if starts(62, 62) {
            Self::UnionPay
        } else if starts(51, 55) || starts(2221, 2720) {
            Self::Mastercard
        } else if starts(50, 50) || starts(56, 58) || starts(63, 63) || starts(67, 67) {
            Self::Maestro
        } else if starts(4, 4) {
            Self::Visa
        } else {
            return None;
        };
        Some(network)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Visa => "VISA",
            Self::Mastercard => "Mastercard",
            Self::Amex => "AMEX",
            Self::Mir => "МИР",
            Self::UnionPay => "UnionPay",
            Self::Jcb => "JCB",
            Self::Discover => "DISCOVER",
            Self::Diners => "Diners Club",
            Self::Maestro => "Maestro",
        }
    }

    pub fn colors(self) -> [u32; 2] {
        match self {
            Self::Visa => [0x1A2A6C, 0x2F55C4],
            Self::Mastercard => [0x2A1A12, 0xB4501E],
            Self::Amex => [0x0E4F5E, 0x2B8DA3],
            Self::Mir => [0x0E4A30, 0x2E8B57],
            Self::UnionPay => [0x4F0E19, 0xB02A37],
            Self::Jcb => [0x0B3A2C, 0x1F7A5C],
            Self::Discover => [0x3F230A, 0xCF7A28],
            Self::Diners => [0x1B232C, 0x52606D],
            Self::Maestro => [0x1C2850, 0x7B2752],
        }
    }

    fn groups(self, length: usize) -> &'static [usize] {
        match (self, length) {
            (Self::Amex, ..=15) => &[4, 6, 5],
            (Self::Diners, ..=14) => &[4, 6, 4],
            _ => &[],
        }
    }
}

fn grouped(text: &str, network: Option<CardNetwork>) -> String {
    let characters: Vec<char> = text.chars().collect();
    let groups = network.map_or(&[][..], |network| network.groups(characters.len()));
    if groups.is_empty() {
        return characters.chunks(4).map(|group| group.iter().collect::<String>()).collect::<Vec<_>>().join(" ");
    }
    let mut parts = Vec::new();
    let mut start = 0;
    for size in groups {
        if start >= characters.len() {
            break;
        }
        let end = (start + size).min(characters.len());
        parts.push(characters[start..end].iter().collect::<String>());
        start = end;
    }
    parts.join(" ")
}

pub fn card_colors(network: Option<CardNetwork>, icon: Option<&[u8]>, tile: u32) -> [u32; 2] {
    if let Some((hue, saturation)) = icon.and_then(dominant) {
        return muted(hue, saturation);
    }
    if let Some(network) = network {
        return network.colors();
    }
    let (hue, saturation, _) = hsv(tile);
    muted(hue, saturation)
}

fn dominant(rgba: &[u8]) -> Option<(f32, f32)> {
    let (mut x, mut y, mut weight, mut saturation) = (0f32, 0f32, 0f32, 0f32);
    for pixel in rgba.as_chunks::<4>().0 {
        if pixel[3] < 200 {
            continue;
        }
        let (hue, pure, value) = hsv(u32::from(pixel[0]) << 16 | u32::from(pixel[1]) << 8 | u32::from(pixel[2]));
        if pure < 0.2 || value < 0.15 {
            continue;
        }
        let strength = pure * value;
        x += hue.to_radians().cos() * strength;
        y += hue.to_radians().sin() * strength;
        saturation += pure * strength;
        weight += strength;
    }
    (weight > 0.0).then(|| ((y.atan2(x).to_degrees() + 360.0) % 360.0, saturation / weight))
}

fn muted(hue: f32, saturation: f32) -> [u32; 2] {
    let saturation = saturation.min(0.55);
    [rgb(hue, saturation, 0.26), rgb(hue, saturation * 0.85, 0.44)]
}

fn hsv(color: u32) -> (f32, f32, f32) {
    let [red, green, blue] = [(color >> 16) & 0xFF, (color >> 8) & 0xFF, color & 0xFF].map(|channel| channel as f32 / 255.0);
    let high = red.max(green).max(blue);
    let spread = high - red.min(green).min(blue);
    let hue = if spread == 0.0 {
        0.0
    } else if high == red {
        60.0 * ((green - blue) / spread).rem_euclid(6.0)
    } else if high == green {
        60.0 * ((blue - red) / spread + 2.0)
    } else {
        60.0 * ((red - green) / spread + 4.0)
    };
    (hue, if high == 0.0 { 0.0 } else { spread / high }, high)
}

fn rgb(hue: f32, saturation: f32, value: f32) -> u32 {
    let chroma = value * saturation;
    let side = chroma * (1.0 - ((hue / 60.0).rem_euclid(2.0) - 1.0).abs());
    let (red, green, blue) = match (hue / 60.0) as u32 % 6 {
        0 => (chroma, side, 0.0),
        1 => (side, chroma, 0.0),
        2 => (0.0, chroma, side),
        3 => (0.0, side, chroma),
        4 => (side, 0.0, chroma),
        _ => (chroma, 0.0, side),
    };
    let channel = |part: f32| ((part + value - chroma) * 255.0).round().clamp(0.0, 255.0) as u32;
    channel(red) << 16 | channel(green) << 8 | channel(blue)
}

const TYPED_NUMBER: usize = 24;
const TYPED_EXPIRY: usize = 7;

pub fn typed_value(name: &str, text: &str) -> Option<String> {
    let digits: String = text.chars().filter(char::is_ascii_digit).collect();
    let limited = |limit: usize| digits.chars().take(limit).collect::<String>();
    let stray = |separators: &str| {
        text.chars().any(|character| !character.is_ascii_digit() && !character.is_whitespace() && !separators.contains(character))
    };
    match name {
        field::CARD_NUMBER if stray("-") => Some(text.chars().take(TYPED_NUMBER).collect()),
        field::CARD_NUMBER => Some(limited(TYPED_NUMBER)),
        field::CARD_EXPIRY if stray("/-.") => Some(text.chars().take(TYPED_EXPIRY).collect()),
        field::CARD_EXPIRY => {
            let month_first = digits.chars().next().is_some_and(|first| first > '1');
            Some(if month_first { format!("0{}", digits).chars().take(4).collect() } else { limited(4) })
        }
        field::CARD_CVV => Some(limited(4)),
        field::CARD_PIN => Some(limited(12)),
        _ => None,
    }
}

pub fn typed_shown(name: &str, value: &str) -> String {
    if !value.chars().all(|character| character.is_ascii_digit()) {
        return value.to_owned();
    }
    match name {
        field::CARD_NUMBER => grouped(value, CardNetwork::of(value)),
        field::CARD_EXPIRY if value.chars().count() > 2 => format!("{}/{}", &value[..2], &value[2..]),
        _ => value.to_owned(),
    }
}

pub fn passkey_file(item: &Item, credential_id: Option<&[u8]>) -> Option<Zeroizing<String>> {
    let slot = credential_id.map(crate::webauthn::encode).filter(|slot| item.value(&passkey_field_name(Some(slot), "key")).is_some());
    let value = |part: &str| item.value(&passkey_field_name(slot.as_deref(), part));
    let rp = value("rp")?;
    let credential = value("id")?;
    if credential_id.is_some_and(|wanted| crate::webauthn::decode(credential).as_deref() != Some(wanted)) {
        return None;
    }
    let key = Zeroizing::new(URL_SAFE_NO_PAD.decode(value("key")?.trim_end_matches('=')).ok()?);
    let encoded = Zeroizing::new(STANDARD.encode(&*key));
    let url = item
        .value(field::URLS)
        .and_then(|urls| urls.lines().map(str::trim).find(|url| url.starts_with("https://")))
        .map_or_else(|| format!("https://{rp}"), str::to_owned);
    let quoted = |text: &str| serde_json::to_string(text).unwrap_or_default();
    let mut file = Zeroizing::new(String::new());
    file.push_str("{\n  \"relyingParty\": ");
    file.push_str(&quoted(rp));
    file.push_str(",\n  \"url\": ");
    file.push_str(&quoted(&url));
    file.push_str(",\n  \"username\": ");
    file.push_str(&quoted(value("name").unwrap_or_default()));
    file.push_str(",\n  \"credentialId\": ");
    file.push_str(&quoted(credential));
    file.push_str(",\n  \"userHandle\": ");
    file.push_str(&quoted(value("user").unwrap_or_default()));
    file.push_str(",\n  \"privateKey\": \"-----BEGIN PRIVATE KEY-----\\n");
    for line in encoded.as_bytes().chunks(64) {
        file.push_str(std::str::from_utf8(line).ok()?);
        file.push_str("\\n");
    }
    file.push_str("-----END PRIVATE KEY-----\\n\"\n}\n");
    Some(file)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    CardNumber,
    CardNumberCharacters,
    Expiry,
    WebsiteSpaces,
    WebsiteAddress,
    WebsiteDomain,
}

pub fn field_problem(name: &str, value: &str) -> Option<Problem> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    let digits = value.chars().filter(char::is_ascii_digit).count();
    match name {
        field::CARD_NUMBER => {
            let stray = value.chars().any(|character| !character.is_ascii_digit() && !character.is_whitespace() && character != '-');
            if stray {
                Some(Problem::CardNumberCharacters)
            } else {
                (!(12..=19).contains(&digits)).then_some(Problem::CardNumber)
            }
        }
        field::CARD_EXPIRY => Expiry::parse(value).is_none().then_some(Problem::Expiry),
        field::URLS => {
            let lines: Vec<&str> = value.lines().map(str::trim).filter(|line| !line.is_empty()).collect();
            if lines.iter().any(|line| line.contains(char::is_whitespace)) {
                Some(Problem::WebsiteSpaces)
            } else if lines.iter().any(|line| line.split_once("://").is_some_and(|(_, rest)| rest.trim_matches('/').is_empty())) {
                Some(Problem::WebsiteAddress)
            } else if lines.iter().any(|line| !line.contains("://") && !line.to_lowercase().starts_with("androidapp:") && !domain_like(line)) {
                Some(Problem::WebsiteDomain)
            } else {
                None
            }
        }
        _ => None,
    }
}

fn domain_like(line: &str) -> bool {
    let host = line.split(['/', '?', '#']).next().unwrap_or_default();
    let host = host.rsplit_once(':').filter(|(_, port)| port.chars().all(|character| character.is_ascii_digit())).map_or(host, |(name, _)| name);
    host.starts_with('[') || host.eq_ignore_ascii_case("localhost") || host.split('.').filter(|label| !label.is_empty()).count() >= 2
}

pub fn websites(text: &str) -> String {
    let mut websites: Vec<String> = Vec::new();
    let mut known = HashSet::new();
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        let website = if line.contains("://") || line.to_lowercase().starts_with("androidapp:") || line.contains(char::is_whitespace) {
            line.to_owned()
        } else {
            format!("https://{line}")
        };
        let rest = website.split_once("://").map_or(website.as_str(), |(_, rest)| rest);
        if !rest.trim_matches('/').is_empty() && known.insert(website.to_lowercase()) {
            websites.push(website);
        }
    }
    websites.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tens_of_thousands_of_websites_in_one_entry_are_read_at_once() {
        let typed: String = (0..60_000).map(|index| format!("Site{}.example\n", index % 50_000)).collect();
        let read = websites(&typed);
        assert_eq!(read.lines().count(), 50_000);
        assert!(read.starts_with("https://Site0.example\nhttps://Site1.example\n"), "the first spelling and the order stay");
    }

    #[test]
    fn typed_card_numbers_expiry_dates_and_websites_are_checked() {
        assert_eq!(field_problem(field::CARD_NUMBER, "4111 1111 1111 1111"), None);
        assert_eq!(field_problem(field::CARD_NUMBER, "4111-1111-1111-1111"), None);
        assert_eq!(field_problem(field::CARD_NUMBER, "12ab34"), Some(Problem::CardNumberCharacters));
        assert_eq!(field_problem(field::CARD_NUMBER, "1234"), Some(Problem::CardNumber));
        assert_eq!(field_problem(field::CARD_NUMBER, "12345678901234567890"), Some(Problem::CardNumber));
        assert_eq!(field_problem(field::CARD_EXPIRY, "08/29"), None);
        assert_eq!(field_problem(field::CARD_EXPIRY, "0829"), None);
        assert_eq!(field_problem(field::CARD_EXPIRY, "13/99"), Some(Problem::Expiry));
        assert_eq!(field_problem(field::CARD_EXPIRY, "1399"), Some(Problem::Expiry));
        assert_eq!(field_problem(field::CARD_EXPIRY, "8"), Some(Problem::Expiry));
        assert_eq!(field_problem(field::URLS, "github.com\nhttps://mail.example.com/login\nandroidapp://com.example"), None);
        assert_eq!(field_problem(field::URLS, "not a url at all"), Some(Problem::WebsiteSpaces));
        assert_eq!(field_problem(field::URLS, "https://"), Some(Problem::WebsiteAddress));
        assert_eq!(field_problem(field::URLS, "my bank"), Some(Problem::WebsiteSpaces));
        assert_eq!(field_problem(field::URLS, "mybank"), Some(Problem::WebsiteDomain));
        assert_eq!(field_problem(field::URLS, "github.com\nhello"), Some(Problem::WebsiteDomain));
        assert_eq!(field_problem(field::URLS, "github."), Some(Problem::WebsiteDomain));
        assert_eq!(field_problem(field::URLS, "localhost:8080/admin\n192.168.1.1\n[::1]:443\nrouter.local:80\nhttp://router"), None);
        assert_eq!(field_problem(field::URLS, "androidapp:com.example"), None);
        assert_eq!(field_problem(field::USERNAME, "any thing at all"), None);
        assert_eq!(field_problem(field::CARD_NUMBER, "  "), None);
    }

    #[test]
    fn bare_domains_get_https_and_explicit_schemes_stay() {
        let typed = " github.com \n\nhttp://router.local\nGITHUB.COM\nhttps://mail.example.com/login\nandroidapp://com.example\nhttps://\n   \nmy bank";
        assert_eq!(
            websites(typed),
            "https://github.com\nhttp://router.local\nhttps://mail.example.com/login\nandroidapp://com.example\nmy bank"
        );
        assert_eq!(websites(""), "");
    }

    #[test]
    fn a_passkey_file_carries_what_keepassxc_imports() {
        let stamp = crate::clock::Stamp { millis: 1, counter: 0, device: crate::Id([1; 16]) };
        let mut item = Item::new(crate::Id([2; 16]), crate::Kind::Login, stamp);
        assert!(passkey_file(&item, None).is_none(), "no passkey, no file");
        item.set(field::URLS, Some("https://accounts.example.com/login".into()), false, stamp);
        item.set(field::PASSKEY_RP, Some("example.com".into()), false, stamp);
        item.set(field::PASSKEY_ID, Some("yrzFJ5lw".into()), false, stamp);
        item.set(field::PASSKEY_USER, Some("dXNlcg".into()), false, stamp);
        item.set(field::PASSKEY_NAME, Some("me \"work\"@example.com".into()), false, stamp);
        item.set(field::PASSKEY_KEY, Some(URL_SAFE_NO_PAD.encode([7u8; 100])), true, stamp);
        let file: serde_json::Value = serde_json::from_str(&passkey_file(&item, None).unwrap()).unwrap();
        assert_eq!(file["relyingParty"], "example.com");
        assert_eq!(file["url"], "https://accounts.example.com/login");
        assert_eq!(file["username"], "me \"work\"@example.com");
        assert_eq!(file["credentialId"], "yrzFJ5lw");
        assert_eq!(file["userHandle"], "dXNlcg");
        let pem = file["privateKey"].as_str().unwrap();
        let body: String = pem.lines().filter(|line| !line.starts_with("-----")).collect();
        assert!(pem.starts_with("-----BEGIN PRIVATE KEY-----\n") && pem.ends_with("-----END PRIVATE KEY-----\n"));
        assert!(pem.lines().all(|line| line.len() <= 64));
        assert_eq!(STANDARD.decode(body).unwrap(), [7u8; 100]);
    }

    #[test]
    fn card_input_keeps_digits_and_shows_them_like_the_card() {
        assert_eq!(typed_value(field::CARD_NUMBER, "4111 1111-1111 1111 2222 9"), Some("411111111111111122229".into()), "no digit is cut off");
        assert_eq!(field_problem(field::CARD_NUMBER, "411111111111111122229"), Some(Problem::CardNumber));
        assert_eq!(typed_value(field::CARD_NUMBER, "abcd 1234"), Some("abcd 1234".into()), "letters are kept for the warning, never dropped");
        assert_eq!(field_problem(field::CARD_NUMBER, "abcd 1234"), Some(Problem::CardNumberCharacters));
        assert_eq!(typed_shown(field::CARD_NUMBER, "abcd 1234"), "abcd 1234");
        assert_eq!(typed_value(field::CARD_EXPIRY, "13/99"), Some("1399".into()));
        assert_eq!(field_problem(field::CARD_EXPIRY, &typed_shown(field::CARD_EXPIRY, "1399")), Some(Problem::Expiry));
        assert_eq!(typed_value(field::CARD_EXPIRY, "ab/cd"), Some("ab/cd".into()));
        assert_eq!(typed_value(field::CARD_NUMBER, &"4".repeat(40)), Some("4".repeat(24)), "a pasted blob stops at a sane length, still flagged");
        assert_eq!(field_problem(field::CARD_NUMBER, &"4".repeat(24)), Some(Problem::CardNumber));
        assert_eq!(typed_value(field::CARD_NUMBER, &"x".repeat(5000)).map(|value| value.len()), Some(24));
        assert_eq!(typed_value(field::CARD_EXPIRY, "12/2029 and more"), Some("12/2029".into()));
        assert_eq!(typed_shown(field::CARD_EXPIRY, "ab/cd"), "ab/cd");
        assert_eq!(field_problem(field::CARD_EXPIRY, "ab/cd"), Some(Problem::Expiry));
        assert_eq!(typed_shown(field::CARD_NUMBER, "41111"), "4111 1");
        assert_eq!(typed_shown(field::CARD_NUMBER, "3782822"), "3782 822", "Amex groups show while typing");
        assert_eq!(typed_shown(field::CARD_NUMBER, "37828224631"), "3782 822463 1");
        assert_eq!(typed_value(field::CARD_EXPIRY, "4"), Some("04".into()), "a month from 2 to 9 gets its zero");
        assert_eq!(typed_value(field::CARD_EXPIRY, "1"), Some("1".into()));
        assert_eq!(typed_value(field::CARD_EXPIRY, "04/2931"), Some("0429".into()));
        assert_eq!(typed_shown(field::CARD_EXPIRY, "04"), "04");
        assert_eq!(typed_shown(field::CARD_EXPIRY, "042"), "04/2");
        assert_eq!(typed_shown(field::CARD_EXPIRY, "0429"), "04/29");
        assert_eq!(typed_value(field::CARD_CVV, "12a345"), Some("1234".into()));
        assert_eq!(typed_value(field::TITLE, "anything"), None, "other fields are typed freely");
    }

    #[test]
    fn a_card_takes_a_calm_color_from_the_bank_icon_then_the_network_then_the_tile() {
        let red_logo: Vec<u8> = (0..64).flat_map(|index| if index % 2 == 0 { [220, 30, 40, 255] } else { [255, 255, 255, 255] }).collect();
        let [start, end] = card_colors(Some(CardNetwork::Visa), Some(&red_logo), 0x445566);
        let (hue, saturation, value) = hsv(start);
        assert!(!(10.0..=350.0).contains(&hue), "the red of the logo, got {hue}");
        assert!(saturation <= 0.56 && (value - 0.26).abs() < 0.01, "calm and dark enough for white text");
        assert!(hsv(end).2 > value, "the gradient brightens");
        let blank = vec![255u8; 64 * 4];
        assert_eq!(card_colors(Some(CardNetwork::Visa), Some(&blank), 0x445566), CardNetwork::Visa.colors(), "a white icon leaves the network colors");
        assert_eq!(card_colors(Some(CardNetwork::Mir), None, 0x445566), CardNetwork::Mir.colors());
        let [tile_start, _] = card_colors(None, None, 0x7A5C45);
        assert!((hsv(tile_start).0 - hsv(0x7A5C45).0).abs() < 2.0, "the tile hue without a network");
        assert_eq!(rgb(120.0, 1.0, 1.0), 0x00FF00);
        assert_eq!(hsv(0xFF0000), (0.0, 1.0, 1.0));
    }

    #[test]
    fn card_networks_come_from_the_first_digits() {
        let cases = [
            ("4111 1111 1111 1111", Some(CardNetwork::Visa)),
            ("5555555555554444", Some(CardNetwork::Mastercard)),
            ("2223003122003222", Some(CardNetwork::Mastercard)),
            ("2200 1234 5678 9010", Some(CardNetwork::Mir)),
            ("378282246310005", Some(CardNetwork::Amex)),
            ("6200000000000005", Some(CardNetwork::UnionPay)),
            ("3530111333300000", Some(CardNetwork::Jcb)),
            ("6011111111111117", Some(CardNetwork::Discover)),
            ("30569309025904", Some(CardNetwork::Diners)),
            ("6759649826438453", Some(CardNetwork::Maestro)),
            ("9999 0000", None),
            ("", None),
        ];
        for (number, network) in cases {
            assert_eq!(CardNetwork::of(number), network, "{number}");
        }
    }

    #[test]
    fn card_values_are_grouped_and_masked() {
        assert_eq!(shown_value(field::CARD_NUMBER, "4111111111111111"), "4111 1111 1111 1111");
        assert_eq!(shown_value(field::CARD_NUMBER, "4111 1111 1111 1111"), "4111 1111 1111 1111");
        assert_eq!(shown_value(field::CARD_NUMBER, "4111-1111"), "4111-1111");
        assert_eq!(shown_value(field::CARD_EXPIRY, "0429"), "04/29");
        assert_eq!(shown_value(field::CARD_EXPIRY, "042029"), "04/2029");
        assert_eq!(shown_value(field::CARD_EXPIRY, "04/29"), "04/29");
        assert_eq!(shown_value(field::USERNAME, "0429"), "0429");
        assert_eq!(masked_value(field::CARD_NUMBER, "4111 1111 1111 1111"), "•••• •••• •••• 1111");
        assert_eq!(masked_value(field::CARD_NUMBER, "378282246310005"), "•••• •••••• •0005");
        assert_eq!(shown_value(field::CARD_NUMBER, "378282246310005"), "3782 822463 10005");
        assert_eq!(shown_value(field::CARD_NUMBER, "30569309025904"), "3056 930902 5904");
        assert_eq!(masked_value(field::CARD_CVV, "12"), "•••");
        assert_eq!(masked_value(field::CARD_PIN, "1234567890"), "••••••••");
        assert_eq!(masked_value(field::PASSWORD, "secret"), "••••••••••");
    }

    #[test]
    fn expiry_dates_are_read_in_common_spellings() {
        let expiry = Expiry { month: 8, year: 2029 };
        for text in ["08/29", "0829", "08/2029", "082029", " 8 / 29 ", "08-2029", "08.29"] {
            assert_eq!(Expiry::parse(text), Some(expiry), "{text}");
        }
        for text in ["", "13/29", "00/29", "8/295", "829", "08/29/30", "Aug 29", "123/29"] {
            assert_eq!(Expiry::parse(text), None, "{text}");
        }
        assert_eq!(expiry.render(ExpiryLayout::MonthYear), "08/29");
        assert_eq!(expiry.render(ExpiryLayout::MonthFullYear), "08/2029");
        assert_eq!(expiry.render(ExpiryLayout::Month), "08");
        assert_eq!(expiry.render(ExpiryLayout::Year), "29");
        assert_eq!(expiry.render(ExpiryLayout::FullYear), "2029");
    }

    #[test]
    fn wifi_payloads_escape_special_characters() {
        assert_eq!(wifi_payload("Home", "secret").as_str(), "WIFI:T:WPA;S:Home;P:secret;;");
        assert_eq!(wifi_payload(r#"My "Cafe"; 2,4:GHz"#, r"a\b;c").as_str(), r#"WIFI:T:WPA;S:My \"Cafe\"\; 2\,4\:GHz;P:a\\b\;c;;"#);
        assert_eq!(wifi_payload("Guest", "").as_str(), "WIFI:T:nopass;S:Guest;;");
    }

    #[test]
    fn format_versions_default_for_older_data_and_size_limits_fit_whole_entries() {
        assert_eq!(version_of(br#"{"format":1,"id":"x"}"#), Some(1));
        assert_eq!(version_of(br#"{"id":"x"}"#), Some(1), "older rows have no format field");
        assert_eq!(version_of(br#"{"format":0,"id":"x"}"#), Some(1), "a zero marker counts as no marker");
        assert_eq!(version_of(br#"{"format":2}"#), Some(2));
        assert_eq!(version_of(b"not json"), None);
        let stamp = crate::clock::Stamp { millis: 1, counter: 0, device: crate::Id([1; 16]) };
        let mut item = Item::new(crate::Id([2; 16]), crate::item::Kind::Note, stamp);
        item.set(field::NOTES, Some("x".repeat(MAX_FIELD)), false, stamp);
        assert!(super::check_item(&item).is_ok(), "a field at the limit fits");
        let mut unversioned = item.clone();
        unversioned.format = 0;
        assert!(matches!(super::check_item(&unversioned), Err(Error::Invalid(message)) if message == "an entry has no format version"));
        let later = crate::clock::Stamp { millis: 2, counter: 0, device: crate::Id([1; 16]) };
        item.set(field::NOTES, Some("x".repeat(MAX_FIELD + 1)), false, later);
        assert!(matches!(super::check_item(&item), Err(Error::Invalid(message)) if message == "fields are limited to 64 KB"));
        let mut crowded = Item::new(crate::Id([3; 16]), crate::item::Kind::Note, stamp);
        for index in 0..20 {
            crowded.set(&format!("custom.field{index}"), Some("x".repeat(MAX_FIELD - 1024)), false, stamp);
        }
        assert!(matches!(super::check_item(&crowded), Err(Error::Invalid(message)) if message == "entries are limited to 1 MiB"));
    }
}
