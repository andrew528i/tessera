use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use zeroize::Zeroizing;

use crate::item::{Item, field};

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

pub fn typed_value(name: &str, text: &str) -> Option<String> {
    let digits: String = text.chars().filter(char::is_ascii_digit).collect();
    let limited = |limit: usize| digits.chars().take(limit).collect::<String>();
    match name {
        field::CARD_NUMBER => Some(limited(19)),
        field::CARD_EXPIRY => {
            let month_first = digits.chars().next().is_some_and(|first| first > '1');
            Some(if month_first { format!("0{}", &digits).chars().take(4).collect() } else { limited(4) })
        }
        field::CARD_CVV => Some(limited(4)),
        field::CARD_PIN => Some(limited(12)),
        _ => None,
    }
}

pub fn typed_shown(name: &str, value: &str) -> String {
    match name {
        field::CARD_NUMBER => grouped(value, CardNetwork::of(value)),
        field::CARD_EXPIRY if value.chars().count() > 2 => format!("{}/{}", &value[..2], &value[2..]),
        _ => value.to_owned(),
    }
}

pub fn passkey_file(item: &Item) -> Option<Zeroizing<String>> {
    let rp = item.value(field::PASSKEY_RP)?;
    let credential = item.value(field::PASSKEY_ID)?;
    let key = Zeroizing::new(URL_SAFE_NO_PAD.decode(item.value(field::PASSKEY_KEY)?.trim_end_matches('=')).ok()?);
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
    file.push_str(&quoted(item.value(field::PASSKEY_NAME).unwrap_or_default()));
    file.push_str(",\n  \"credentialId\": ");
    file.push_str(&quoted(credential));
    file.push_str(",\n  \"userHandle\": ");
    file.push_str(&quoted(item.value(field::PASSKEY_USER).unwrap_or_default()));
    file.push_str(",\n  \"privateKey\": \"-----BEGIN PRIVATE KEY-----\\n");
    for line in encoded.as_bytes().chunks(64) {
        file.push_str(std::str::from_utf8(line).ok()?);
        file.push_str("\\n");
    }
    file.push_str("-----END PRIVATE KEY-----\\n\"\n}\n");
    Some(file)
}

pub fn websites(text: &str) -> String {
    let mut websites: Vec<String> = Vec::new();
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        let website = if line.contains("://") || line.to_lowercase().starts_with("androidapp:") || line.contains(char::is_whitespace) {
            line.to_owned()
        } else {
            format!("https://{line}")
        };
        let rest = website.split_once("://").map_or(website.as_str(), |(_, rest)| rest);
        if !rest.trim_matches('/').is_empty() && !websites.iter().any(|known| known.to_lowercase() == website.to_lowercase()) {
            websites.push(website);
        }
    }
    websites.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert!(passkey_file(&item).is_none(), "no passkey, no file");
        item.set(field::URLS, Some("https://accounts.example.com/login".into()), false, stamp);
        item.set(field::PASSKEY_RP, Some("example.com".into()), false, stamp);
        item.set(field::PASSKEY_ID, Some("yrzFJ5lw".into()), false, stamp);
        item.set(field::PASSKEY_USER, Some("dXNlcg".into()), false, stamp);
        item.set(field::PASSKEY_NAME, Some("me \"work\"@example.com".into()), false, stamp);
        item.set(field::PASSKEY_KEY, Some(URL_SAFE_NO_PAD.encode([7u8; 100])), true, stamp);
        let file: serde_json::Value = serde_json::from_str(&passkey_file(&item).unwrap()).unwrap();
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
        assert_eq!(typed_value(field::CARD_NUMBER, "4111 1111-1111 1111 2222 9"), Some("4111111111111111222".into()));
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
}
