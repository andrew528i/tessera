use crate::client::Failure;

const ALGORITHMS: [&str; 3] = ["SHA1", "SHA256", "SHA512"];
const SETTINGS: [&str; 4] = ["secret", "period", "digits", "algorithm"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub period: u32,
    pub digits: u32,
    pub algorithm: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self { period: 30, digits: 6, algorithm: "SHA1".into() }
    }
}

pub fn settings(value: &str) -> Settings {
    let mut found = Settings::default();
    let query = split(value).query;
    let first = |name: &str| url::form_urlencoded::parse(query.as_bytes()).find(|(key, _)| key == name).map(|(_, value)| value.into_owned());
    let (Ok(period), Ok(digits)) =
        (first("period").map_or(Ok(30), |period| period.trim().parse::<i64>()), first("digits").map_or(Ok(6), |digits| digits.trim().parse::<i64>()))
    else {
        return found;
    };
    let algorithm = first("algorithm").unwrap_or_else(|| "SHA1".into()).to_uppercase();
    if (1..=300).contains(&period) {
        found.period = period as u32;
    }
    if (6..=8).contains(&digits) {
        found.digits = digits as u32;
    }
    if ALGORITHMS.contains(&algorithm.as_str()) {
        found.algorithm = algorithm;
    }
    found
}

pub fn normalize(value: &str, title: &str, period: i64, digits: i64, algorithm: &str) -> Result<String, Failure> {
    let value = value.trim();
    if value.is_empty() {
        return Ok(String::new());
    }
    let algorithm = algorithm.to_uppercase();
    if !(1..=300).contains(&period) {
        return Err(Failure::from("TOTP period must be between 1 and 300 seconds"));
    }
    if !(6..=8).contains(&digits) {
        return Err(Failure::from("TOTP digits must be 6, 7 or 8"));
    }
    if !ALGORITHMS.contains(&algorithm.as_str()) {
        return Err(Failure::from("TOTP algorithm must be SHA1, SHA256 or SHA512"));
    }
    let uri = value.to_lowercase().starts_with("otpauth:");
    let (secret, label, retained) = if uri {
        let parts = split(value);
        if parts.scheme.to_lowercase() != "otpauth" || parts.host.to_lowercase() != "totp" {
            return Err(Failure::from("Only otpauth://totp URIs are supported"));
        }
        let parameters: Vec<(String, String)> = url::form_urlencoded::parse(parts.query.as_bytes()).into_owned().collect();
        let secrets: Vec<&String> = parameters.iter().filter(|(key, _)| key.to_lowercase() == "secret").map(|(_, secret)| secret).collect();
        let [secret] = secrets[..] else {
            return Err(Failure::from("The otpauth URI must contain exactly one secret"));
        };
        if secret.trim().is_empty() {
            return Err(Failure::from("The otpauth URI must contain exactly one secret"));
        }
        let label = decode(parts.path).trim_start_matches('/').to_owned();
        let retained: Vec<(String, String)> =
            parameters.iter().filter(|(key, _)| !SETTINGS.contains(&key.to_lowercase().as_str())).cloned().collect();
        (secret.clone(), if label.is_empty() { title.to_owned() } else { label }, retained)
    } else {
        (value.to_owned(), title.to_owned(), Vec::new())
    };
    let secret: String = secret.split_whitespace().collect::<String>().to_uppercase();
    if !base32(&secret) {
        if !retained.is_empty() || uri {
            return Err(Failure::from("This doesn't look like a 2FA key. Copy the setup key from the website, or scan its QR code."));
        }
        return Ok(value.to_owned());
    }
    if secret.is_empty() {
        return Err(Failure::from("The TOTP secret is required"));
    }
    let mut query = vec![("secret".to_owned(), secret)];
    query.extend(retained);
    if period != 30 {
        query.push(("period".into(), period.to_string()));
    }
    if digits != 6 {
        query.push(("digits".into(), digits.to_string()));
    }
    if algorithm != "SHA1" {
        query.push(("algorithm".into(), algorithm));
    }
    let query: Vec<String> = query.iter().map(|(key, value)| format!("{}={}", escape(key, true), escape(value, true))).collect();
    Ok(format!("otpauth://totp/{}?{}", escape(&label, false), query.join("&")))
}

struct Parts<'a> {
    scheme: &'a str,
    host: &'a str,
    path: &'a str,
    query: &'a str,
}

fn split(value: &str) -> Parts<'_> {
    let value = value.split_once('#').map_or(value, |(before, _)| before);
    let (scheme, rest) = match value.split_once(':') {
        Some((scheme, rest))
            if !scheme.is_empty() && scheme.chars().all(|character| character.is_ascii_alphanumeric() || "+-.".contains(character)) =>
        {
            (scheme, rest)
        }
        _ => ("", value),
    };
    let (rest, query) = rest.split_once('?').unwrap_or((rest, ""));
    let (host, path) = match rest.strip_prefix("//") {
        Some(authority) => authority.find('/').map_or((authority, ""), |slash| authority.split_at(slash)),
        None => ("", rest),
    };
    Parts { scheme, host, path, query }
}

fn base32(secret: &str) -> bool {
    secret.chars().all(|character| character.is_ascii_uppercase() || ('2'..='7').contains(&character))
        && [0, 2, 4, 5, 7].contains(&(secret.len() % 8))
}

fn decode(text: &str) -> String {
    url::form_urlencoded::parse(format!("x={}", text.replace('+', "%2B")).as_bytes()).next().map(|(_, value)| value.into_owned()).unwrap_or_default()
}

fn escape(text: &str, query: bool) -> String {
    let mut escaped = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'_' | b'.' | b'-' | b'~' => escaped.push(byte as char),
            b' ' if query => escaped.push('+'),
            _ => escaped.push_str(&format!("%{byte:02X}")),
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;

    fn normalized(value: &str) -> String {
        normalize(value, "Example", 30, 6, "SHA1").unwrap()
    }

    #[test]
    fn the_period_digits_and_algorithm_come_from_the_uri_and_fall_back_to_defaults() {
        assert_eq!(settings("JBSWY3DPEHPK3PXP"), Settings::default());
        assert_eq!(settings("otpauth://totp/test?secret=ABC&period=60").period, 60);
        assert_eq!(settings("otpauth://totp/test?secret=ABC&period=invalid").period, 30);
        assert_eq!(
            settings("otpauth://totp/Example?secret=JBSWY3DPEHPK3PXP&period=60&digits=8&algorithm=sha256"),
            Settings { period: 60, digits: 8, algorithm: "SHA256".into() }
        );
        assert_eq!(settings("otpauth://totp/Example?secret=JBSWY3DPEHPK3PXP&period=0&digits=5&algorithm=MD5"), Settings::default());
        assert_eq!(settings("otpauth://totp/Example?period=soon&digits=8"), Settings::default());
    }

    #[test]
    fn secrets_and_otpauth_uris_become_one_canonical_uri() {
        assert_eq!(normalized(""), "");
        assert_eq!(
            normalize("jbsw y3dp ehpk 3pxp", "Example Login", 30, 6, "SHA1").unwrap(),
            "otpauth://totp/Example%20Login?secret=JBSWY3DPEHPK3PXP"
        );
        let uri = normalize("otpauth://totp/Label?secret=KRSXG5DSMRVXIZLT&issuer=Example", "Ignored", 45, 7, "sha512").unwrap();
        assert_eq!(uri, "otpauth://totp/Label?secret=KRSXG5DSMRVXIZLT&issuer=Example&period=45&digits=7&algorithm=SHA512");
        assert_eq!(settings(&uri), Settings { period: 45, digits: 7, algorithm: "SHA512".into() });
        assert_eq!(
            normalized("otpauth://totp/GitHub:me%40example.com?secret=jbswy3dpehpk3pxp&issuer=Git+Hub&period=30"),
            "otpauth://totp/GitHub%3Ame%40example.com?secret=JBSWY3DPEHPK3PXP&issuer=Git+Hub"
        );
        assert_eq!(
            normalize("JBSWY3DPEHPK3PXP", "My Mail", 60, 8, "sha512").unwrap(),
            "otpauth://totp/My%20Mail?secret=JBSWY3DPEHPK3PXP&period=60&digits=8&algorithm=SHA512"
        );
        assert_eq!(normalized("otpauth://totp/?secret=JBSWY3DPEHPK3PXP"), "otpauth://totp/Example?secret=JBSWY3DPEHPK3PXP");
        assert_eq!(normalized("steam://ABCDEFGH1"), "steam://ABCDEFGH1");
    }

    #[test]
    fn malformed_configuration_is_refused() {
        for (value, period, digits, algorithm) in [
            ("otpauth://hotp/Label?secret=JBSWY3DPEHPK3PXP", 30, 6, "SHA1"),
            ("otpauth://totp/Label?secret=JBSWY3DPEHPK3PXP&secret=GEZDGNBV", 30, 6, "SHA1"),
            ("otpauth://totp/Label?issuer=Mail", 30, 6, "SHA1"),
            ("otpauth://totp/Label?secret=not-base32!", 30, 6, "SHA1"),
            ("JBSWY3DPEHPK3PXP", 0, 6, "SHA1"),
            ("JBSWY3DPEHPK3PXP", 30, 5, "SHA1"),
            ("JBSWY3DPEHPK3PXP", 30, 6, "MD5"),
        ] {
            assert!(normalize(value, "Example", period, digits, algorithm).is_err(), "{value} {period} {digits} {algorithm}");
        }
    }
}
