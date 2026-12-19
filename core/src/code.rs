use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

const NEAR: usize = 48;
const MIXED_NEAR: usize = 16;
const MAX_LABEL: usize = 64;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Notice {
    pub code: Option<String>,
    pub link: Option<String>,
    pub sender: Option<String>,
    pub service: Option<String>,
}

static KEYWORD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)код|парол|подтвер|одноразов|смс|вход|code|passcode|password|otp|verif|confirm|authenticat|login|log in|sign.?in|\bpin\b|\bsms\b").unwrap()
});
static CANDIDATE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[0-9]{3}[ -][0-9]{3}|[0-9]{4,8}").unwrap());
static PHONE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\+[0-9][0-9 ()-]{9,}[0-9]|8[ (]?[0-9]{3}[) ]?[0-9]{3}[ -]?[0-9]{2}[ -]?[0-9]{2}").unwrap());
static MIXED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[A-Z0-9]{4,8}").unwrap());
static LINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"https?://[^\s"'<>)\]]+"#).unwrap());
static EMAIL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[A-Za-z0-9._%+\-]+@[A-Za-z0-9.\-]+\.[A-Za-z]{2,}").unwrap());
static LINK_HINT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)verif|confirm|activat|token|magic|login|signin|sign-in|reset|validate|auth").unwrap());
const WORD_CODE: [&str; 19] = [
    "CODE", "VERIFY", "VERIFICATION", "ENTER", "YOUR", "LOGIN", "SIGN", "SIGNIN", "PASSWORD", "PASSCODE", "OTP", "PIN", "SMS", "EMAIL",
    "ACCOUNT", "CLICK", "HERE", "LINK", "CONFIRM",
];

pub fn extract_code(body: &str) -> Option<String> {
    let masked = masked(body);
    let body = masked.as_str();
    let keywords: Vec<Range<usize>> = KEYWORD.find_iter(body).map(|found| found.start()..found.end()).collect();
    if keywords.is_empty() {
        return None;
    }
    let phones: Vec<Range<usize>> = PHONE
        .find_iter(body)
        .filter(|found| boundary_wide(body, found.start(), found.end()))
        .map(|found| found.start()..found.end())
        .collect();
    let mut best: Option<(usize, String)> = None;
    for found in CANDIDATE.find_iter(body) {
        let range = found.start()..found.end();
        if !candidate_boundary(body, range.start, range.end) {
            continue;
        }
        if phones.iter().any(|phone| phone.contains(&range.start)) {
            continue;
        }
        if part_of_number(body, range.start, range.end)
            || starts_money(&body[range.end..])
            || ends_money(&body[..range.start])
            || looks_like_postal(body, range.start)
        {
            continue;
        }
        let Some(distance) = nearest_keyword(&keywords, body, &range) else {
            continue;
        };
        if distance > NEAR {
            continue;
        }
        if best.as_ref().is_none_or(|(known, _)| distance < *known) {
            let digits: String = found.as_str().chars().filter(char::is_ascii_digit).collect();
            best = Some((distance, digits));
        }
    }
    if let Some((_, digits)) = best {
        return Some(digits);
    }
    for found in MIXED.find_iter(body) {
        let value = found.as_str();
        if !boundary_wide(body, found.start(), found.end()) {
            continue;
        }
        if !value.bytes().any(|byte| byte.is_ascii_uppercase()) {
            continue;
        }
        if !value.bytes().any(|byte| byte.is_ascii_digit()) && WORD_CODE.contains(&value) {
            continue;
        }
        let near = if value.bytes().any(|byte| byte.is_ascii_digit()) { NEAR } else { MIXED_NEAR };
        let Some(distance) = nearest_keyword(&keywords, body, &(found.start()..found.end())) else {
            continue;
        };
        if distance <= near {
            return Some(value.to_owned());
        }
    }
    None
}

pub fn extract_link(text: &str) -> Option<String> {
    LINK.find_iter(text)
        .map(|found| {
            found
                .as_str()
                .trim_end_matches(|character: char| matches!(character, '.' | ',' | ';' | ':' | '!' | '?' | ')' | ']' | '}' | '>' | '"' | '\''))
                .to_owned()
        })
        .find(|link| LINK_HINT.is_match(link))
}

pub fn split_code(code: &str, boxes: usize) -> Vec<String> {
    let characters: Vec<char> = code.chars().collect();
    if boxes == 0 || characters.len() != boxes {
        return Vec::new();
    }
    characters.into_iter().map(|character| character.to_string()).collect()
}

pub fn notification(app: &str, title: &str, text: &str) -> Notice {
    let service = clean_label(app);
    let sender = clean_label(title);
    let mut combined = String::with_capacity(title.len() + text.len() + 1);
    combined.push_str(title.trim());
    combined.push('\n');
    combined.push_str(text.trim());
    Notice {
        code: extract_code(&combined),
        link: extract_link(&combined),
        sender,
        service,
    }
}

fn masked(text: &str) -> String {
    let mut bytes = text.as_bytes().to_vec();
    for found in LINK.find_iter(text).chain(EMAIL.find_iter(text)) {
        for byte in &mut bytes[found.start()..found.end()] {
            *byte = b' ';
        }
    }
    String::from_utf8(bytes).unwrap_or_else(|_| text.to_owned())
}

fn clean_label(raw: &str) -> Option<String> {
    let line = raw.lines().map(str::trim).find(|line| !line.is_empty())?;
    let cleaned: String = line.chars().filter(|character| !character.is_control()).collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.chars().take(MAX_LABEL).collect())
    }
}

fn nearest_keyword(keywords: &[Range<usize>], body: &str, target: &Range<usize>) -> Option<usize> {
    keywords
        .iter()
        .map(|keyword| range_distance(body, keyword, target))
        .min()
}

fn range_distance(body: &str, keyword: &Range<usize>, target: &Range<usize>) -> usize {
    if target.start >= keyword.end {
        body[keyword.end..target.start].chars().count() + 1
    } else if keyword.start >= target.end {
        body[target.end..keyword.start].chars().count() + 1
    } else {
        0
    }
}

fn boundary_wide(body: &str, start: usize, end: usize) -> bool {
    let before = body[..start].chars().next_back();
    let after = body[end..].chars().next();
    !before.is_some_and(|character| character.is_ascii_digit()) && !after.is_some_and(|character| character.is_ascii_digit())
}

fn candidate_boundary(body: &str, start: usize, end: usize) -> bool {
    let before = body[..start].chars().next_back();
    let after = body[end..].chars().next();
    let blocked = before.is_some_and(|character| {
        character.is_alphanumeric() || matches!(character, '*' | '•' | '#' | '+' | '@')
    });
    !blocked && !after.is_some_and(|character| character.is_ascii_digit())
}

fn part_of_number(body: &str, start: usize, end: usize) -> bool {
    let before: Vec<char> = body[..start].chars().rev().take(2).collect();
    let after: Vec<char> = body[end..].chars().take(2).collect();
    let joined = ['.', ',', ':', '/', '-'];
    let before_joined = before.first().is_some_and(|character| joined.contains(character))
        && before.get(1).is_some_and(|character| character.is_ascii_digit());
    let after_joined = after.first().is_some_and(|character| joined.contains(character))
        && after.get(1).is_some_and(|character| character.is_ascii_digit());
    before_joined || after_joined
}

fn looks_like_postal(body: &str, start: usize) -> bool {
    let before = &body[..start];
    let tail: String = before.chars().rev().take(32).collect::<Vec<_>>().into_iter().rev().collect();
    let lower = tail.to_lowercase();
    if ["zip", "postal", "postcode", "post code", "индекс", "почтов"].iter().any(|marker| lower.contains(marker)) {
        return true;
    }
    let trimmed = before.trim_end();
    if let Some((_, suffix)) = trimmed.rsplit_once(',') {
        let suffix = suffix.trim();
        if suffix.len() == 2 && suffix.chars().all(|character| character.is_ascii_uppercase()) {
            return true;
        }
    }
    false
}

fn starts_money(after: &str) -> bool {
    let trimmed = after.strip_prefix(char::is_whitespace).unwrap_or(after);
    let lower = trimmed.to_lowercase();
    if ["₽", "руб", "rub", "usd", "eur", "$", "€", "%", "р."].iter().any(|sign| lower.starts_with(sign)) {
        return true;
    }
    lower.strip_prefix('р').is_some_and(|rest| !rest.chars().next().is_some_and(|character| character.is_alphabetic()))
}

fn ends_money(before: &str) -> bool {
    let lower = before.trim_end().to_lowercase();
    ["₽", "$", "€", "руб.", "руб", "rub", "usd", "eur"].iter().any(|sign| lower.ends_with(sign))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_found_in_the_messages_services_actually_send() {
        let cases = [
            ("Код подтверждения: 482913. Никому не сообщайте его", "482913"),
            ("482913 — ваш код для входа в Госуслуги", "482913"),
            ("Ваш код 4829. Списание 2500 р. по карте *1234", "4829"),
            ("Списание 2 500,00 RUB. Карта *1234. Код: 9921", "9921"),
            ("G-551204 is your Google verification code.", "551204"),
            ("Your Uber code: 1234. Never share this code.", "1234"),
            ("Use 739 104 to confirm your sign in to Microsoft", "739104"),
            ("Telegram code: 72913\n\nYou can also tap on this link to log in", "72913"),
            ("Пароль для входа: 5521. Действует до 31.12.2026", "5521"),
            ("Каршеринг: код 3307 для подтверждения номера +791****4567", "3307"),
            ("PIN-код 8852 для подписи документа", "8852"),
            ("<#> Код 4721 для входа\nFA+9qCX9VSu", "4721"),
            ("Steam Guard code: 5K7QX", "5K7QX"),
            ("Your login code is AB12CD", "AB12CD"),
            ("Код для входа 6612. Не сообщайте его. Поддержка +7 916 123 45 67", "6612"),
            ("Ваш код подтверждения 552 019", "552019"),
            ("MGNWCQ is your verification code", "MGNWCQ"),
        ];
        for (message, code) in cases {
            assert_eq!(extract_code(message).as_deref(), Some(code), "{message}");
        }
    }

    #[test]
    fn messages_without_a_code_give_nothing() {
        let messages = [
            "Списание 1500 р. Баланс 23000 р.",
            "Ваш заказ 1234567 доставлен",
            "Перевод 15000 ₽ от Ивана, код операции не требуется",
            "Звоните 8 800 555 35 35",
            "Встреча 12.03.2026 в 15:30",
            "Код плательщика указан в договоре",
            "Your code is in the email we sent to you",
            "Подтвердите вход по звонку с номера +7 916 123 45 67",
            "Код из письма отправлен на почту, номер заявки 88 31",
        ];
        for message in messages {
            assert_eq!(extract_code(message), None, "{message}");
        }
    }

    #[test]
    fn confirmation_links_are_taken_from_the_notification() {
        assert_eq!(
            extract_link("Verify your email: https://example.com/verify?token=abc123. Thanks"),
            Some("https://example.com/verify?token=abc123".into())
        );
        assert_eq!(extract_link("Read more at https://example.com/news"), None);
        assert_eq!(extract_link("no links here"), None);
    }

    #[test]
    fn a_code_is_split_into_one_digit_per_box_or_not_at_all() {
        assert_eq!(split_code("482913", 6), vec!["4", "8", "2", "9", "1", "3"]);
        assert_eq!(split_code("D74U7X", 6), vec!["D", "7", "4", "U", "7", "X"]);
        assert!(split_code("482913", 4).is_empty());
        assert!(split_code("482913", 0).is_empty());
    }

    #[test]
    fn a_mail_notification_gives_the_code_the_sender_and_the_service() {
        let notice = notification("Gmail", "Zoom", "679497 is your Zoom verification code");
        assert_eq!(notice.code.as_deref(), Some("679497"));
        assert_eq!(notice.sender.as_deref(), Some("Zoom"));
        assert_eq!(notice.service.as_deref(), Some("Gmail"));
        let notice = notification("Proton Mail", "Docker", "Use code D74U7X to finish creating your account");
        assert_eq!(notice.code.as_deref(), Some("D74U7X"));
        assert_eq!(notice.sender.as_deref(), Some("Docker"));
        assert_eq!(notice.service.as_deref(), Some("Proton Mail"));
        let notice = notification("Gmail", "Docker", "0KQBE1 is your Docker verification code");
        assert_eq!(notice.code.as_deref(), Some("0KQBE1"));
        assert_eq!(notice.sender.as_deref(), Some("Docker"));
        assert_eq!(notice.service.as_deref(), Some("Gmail"));
    }
}
