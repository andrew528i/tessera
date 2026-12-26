use std::sync::LazyLock;

use regex::Regex;
use zeroize::Zeroize;

use crate::form::{Field, FieldKind};
use crate::format::{Expiry, ExpiryLayout};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Number,
    Holder,
    Code,
    Expiry,
    Month,
    Year,
    Name,
    GivenName,
    FamilyName,
    Email,
    Phone,
    PhoneCode,
    Line1,
    Line2,
    City,
    Region,
    Postal,
    Country,
}

impl Part {
    pub fn card(self) -> bool {
        matches!(self, Self::Number | Self::Holder | Self::Code | Self::Expiry | Self::Month | Self::Year)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Zeroize)]
pub struct Card {
    pub number: Option<String>,
    pub holder: Option<String>,
    pub expiry: Option<String>,
    pub code: Option<String>,
    pub name: Option<String>,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub line1: Option<String>,
    pub line2: Option<String>,
    pub city: Option<String>,
    pub region: Option<String>,
    pub postal: Option<String>,
    pub country: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Choice {
    pub value: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Filled {
    Text(String),
    Option(usize),
}

fn pattern(text: &str) -> Regex {
    Regex::new(text).expect("a valid pattern")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Shipping,
    Billing,
}

const SECTION_TEXT: usize = 40;

static NUMBER: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"card.?(number|num|no)(?:[^a-z]|$)|(?:^|[^a-z])cc.?(number|num|no)(?:[^a-z]|$)|(credit|debit).?card|kartennummer|num[eé]ro de (la )?carte|n[uú]mero de (la )?tarjeta|n[uú]mero do cart[aã]o|numero (della |di )?carta|numer karty|номер карты|номер банковской карты|カード番号|(?:^|\D)\d{4}[ -]\d{4}[ -]\d{4}[ -]\d{4}(?:\D|$)|[x•*_]{4}[ -][x•*_]{4}[ -][x•*_]{4}[ -][x•*_]{4}")
});
static BANK_CARD: LazyLock<Regex> = LazyLock::new(|| pattern(r"(credit|debit|bank|payment|visa|mastercard).{0,12}card|kreditkarte|carte (bancaire|de cr[eé]dit)|tarjeta de (cr[eé]dito|d[eé]bito)|cart[aã]o de (cr[eé]dito|d[eé]bito)|carta di (credito|debito)|karty (kredytowej|płatniczej)|банковск|クレジットカード"));
static OTHER_CARD: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"gift|voucher|coupon|loyalty|reward|bonus|member|club|library|discount|store.?credit|sim.?card|id.?card|insurance|geschenk|gutschein|kundenkarte|cadeau|fid[eé]lit[eé]|regalo|fidelidad|fedelt[aà]|presente|podarunk|lojalno|подароч|бонус|скидочн|читательск|полис|ギフト|ポイント|recipient|payee|b[eé]n[eé]fici|empfänger|destinat|odbiorc|получател|受取")
});
static HOLDER: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"card.?holder|holder.?name|name.?on.?(the.?)?card|(?:^|[^a-z])cc.?name(?:[^a-z]|$)|karteninhaber|titular de (la )?tarjeta|titular do cart[aã]o|titulaire de (la )?carte|titolare (della )?carta|posiadacz karty|владел[еь]ц карты|имя (на|владельца) карты|カード名義")
});
static CODE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"(?:^|[^a-z])(cvc|cvv|cvn|csc|cvc2|cvv2)(?:[^a-z]|$)|security.?code|card.?code|card.?verification|kartenprüfnummer|prüfnummer|sicherheitscode|c[oó]digo de seguridad|cryptogramme|c[oó]digo de seguran[cç]a|codice di sicurezza|kod zabezpieczaj|код безопасности|セキュリティコード")
});
static EXPIRY: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"expir|(?:^|[^a-z])exp(?:[^a-z]|$)|valid.?(thru|through|until|till)|ablauf|gültig|caducidad|vencimiento|validade|scadenza|ważn|срок действия|действует до|有効期限")
});
static CARD_CONTEXT: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?:^|[^a-z])cc(?:[^a-z]|$)|card|karte|tarjeta|cart[aãe]|karty|карт|カード"));
static MONTH: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?:^|[^a-z])(month|mm|monat|mes|mois|mese|miesi[aą]c)(?:[^a-z]|$)|месяц|(?:^|[^a-zа-я])мм(?:[^a-zа-я]|$)|月"));
static YEAR: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"(?:^|[^a-z])(year|yy|yyyy|jahr|jj|jjjj|a[nñ]o|aa|aaaa|ann[eé]e|anno|rok|rr|rrrr)(?:[^a-z]|$)|год|(?:^|[^a-zа-я])гг(гг)?(?:[^a-zа-я]|$)|年")
});
static FULL_YEAR: LazyLock<Regex> = LazyLock::new(|| pattern(r"yyyy|jjjj|aaaa|rrrr|гггг"));
static SHORT_YEAR: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?:^|[^a-zа-я])(yy|jj|aa|rr|гг)(?:[^a-zа-я]|$)"));
static POSTAL: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"zip|post.?code|postal.?code|(?:^|[^a-z])plz(?:[^a-z]|$)|postleitzahl|c[oó]digo postal|code postal|(?:^|[^a-z])cap(?:[^a-z]|$)|(?:^|[^a-z])cep(?:[^a-z]|$)|kod pocztowy|индекс|郵便番号")
});
static EMAIL: LazyLock<Regex> = LazyLock::new(|| pattern(r"e.?mail|correo|courriel|электронн|эл\. ?почт|メール"));
static PHONE: LazyLock<Regex> = LazyLock::new(|| pattern(r"phone|mobile|(?:^|[^a-z])tel(?:[^a-z]|$)|telefon|tel[eé]fono|t[eé]l[eé]phone|telefone|телефон|電話"));
static LINE2: LazyLock<Regex> = LazyLock::new(|| pattern(r"address.?(line)?.?2|(?:^|[^a-z])apt(?:[^a-z]|$)|apartment|suite|adresszusatz|адрес.?2|строка.?2"));
static LINE1: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"address|street|adresse|stra(ß|ss)e|direcci[oó]n|endere[cç]o|indirizzo|(?:^|[^a-z])adres(?:[^a-z]|$)|ulica|адрес|улица|住所")
});
static CITY: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"city|town|(?:^|[^a-z])(stadt|ort|ciudad|ville|cidade|citt[aà]|miasto|localit[yàé]|locality)(?:[^a-z]|$)|город|市区町村")
});
static REGION: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"(?:^|[^a-z])(state|province|region|county|bundesland|provincia|estado|r[eé]gion|regione|wojew[oó]dztwo)(?:[^a-z]|$)|област|регион|都道府県")
});
static COUNTRY: LazyLock<Regex> = LazyLock::new(|| pattern(r"country|(?:^|[^a-z])(land|pa[ií]s|pays|paese|kraj)(?:[^a-z]|$)|страна|国"));
static COUNTRY_CODE: LazyLock<Regex> = LazyLock::new(|| pattern(r"(country|calling|dial|phone).?(code|prefix)|vorwahl|indicatif|prefijo|prefisso|код страны"));
static PHONE_KIND: LazyLock<Regex> = LazyLock::new(|| pattern(r"(phone|tel).?type|type.?of.?(phone|number)|telefontyp|tipo de tel[eé]fono|type de t[eé]l[eé]phone|тип телефона"));
static GIVEN: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"first.?name|given.?name|fore.?name|(?:^|[^a-z])fname(?:[^a-z]|$)|vorname|pr[eé]nom|primer nombre|nome pr[oó]prio|^\s*名\s*$|(?:^|[^a-z])first(?:[^a-z]|$)|(?:^|[^a-z])given(?:[^a-z]|$)")
});
static FAMILY: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"last.?name|family.?name|sur.?name|(?:^|[^a-z])lname(?:[^a-z]|$)|nachname|familienname|nom de famille|apellido|cognome|sobrenome|nazwisko|фамили|姓|(?:^|[^a-z])last(?:[^a-z]|$)|(?:^|[^a-z])family(?:[^a-z]|$)")
});
static BARE_NAME: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?:^|[^a-z])(name|nom|nombre|nome)(?:[^a-z]|$)|имя|imi[eę]|名前"));
static ENGLISH_NAME: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?:^|[^a-z])name(?:[^a-z]|$)"));
static FULL_NAME: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"full.?name|your.?name|vollst[aä]ndiger name|nombre completo|nom complet|nome completo|imi[eę] i nazwisko|имя и фамилия|фамилия.?имя|фио|氏名|姓名")
});
static PARTIAL_NAME: LazyLock<Regex> = LazyLock::new(|| pattern(r"first|last|given|family|middle|user|company|vorname|nachname|firma|nombre de usuario|pr[eé]nom"));
static SHIPPING: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"shipping|ship.?to|deliver|recipient|liefer|livraison|env[ií]o|entrega|spedizione|consegna|dostaw|доставк|получател|配送|お届け")
});
static BILLING: LazyLock<Regex> = LazyLock::new(|| pattern(r"billing|bill.?to|invoice|rechnung|factura|fatturazione|cobran[cç]a|rozliczen|płatnik|плат[её]ж|請求"));
static MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];

fn tokens(field: &Field) -> Vec<String> {
    let mut tokens = field.hints();
    tokens.extend(field.autocomplete());
    tokens
}

fn hinted_card(tokens: &[String]) -> Option<Part> {
    tokens.iter().find_map(|token| match token.as_str() {
        "creditcardnumber" | "cc-number" => Some(Part::Number),
        "creditcardsecuritycode" | "cc-csc" => Some(Part::Code),
        "creditcardexpirationdate" | "cc-exp" => Some(Part::Expiry),
        "creditcardexpirationmonth" | "cc-exp-month" => Some(Part::Month),
        "creditcardexpirationyear" | "cc-exp-year" => Some(Part::Year),
        "creditcardholdername" | "cc-name" => Some(Part::Holder),
        _ => None,
    })
}

fn hinted_billing(tokens: &[String]) -> Option<Part> {
    tokens.iter().find_map(|token| match token.as_str() {
        "name" | "personname" => Some(Part::Name),
        "given-name" | "persongivenname" => Some(Part::GivenName),
        "family-name" | "personfamilyname" => Some(Part::FamilyName),
        "tel-country-code" | "phonecountrycode" => Some(Part::PhoneCode),
        "emailaddress" | "email" => Some(Part::Email),
        "phone" | "phonenumber" | "phonenational" | "tel" | "tel-national" => Some(Part::Phone),
        "postaladdress" | "postaladdressstreetaddress" | "street-address" | "address-line1" => Some(Part::Line1),
        "postaladdressextendedaddress" | "postaladdressapt" | "address-line2" => Some(Part::Line2),
        "postaladdresslocality" | "address-level2" => Some(Part::City),
        "postaladdressregion" | "address-level1" => Some(Part::Region),
        "postalcode" | "postal-code" => Some(Part::Postal),
        "postaladdresscountry" | "country" | "country-name" => Some(Part::Country),
        _ => None,
    })
}

fn worded_card(words: &str) -> Option<Part> {
    let month = MONTH.is_match(words);
    let year = YEAR.is_match(words);
    if CODE.is_match(words) {
        Some(Part::Code)
    } else if EXPIRY.is_match(words) || (CARD_CONTEXT.is_match(words) && (month || year)) {
        Some(match (month, year) {
            (true, false) => Part::Month,
            (false, true) => Part::Year,
            _ => Part::Expiry,
        })
    } else if HOLDER.is_match(words) {
        Some(Part::Holder)
    } else if NUMBER.is_match(words) {
        Some(Part::Number)
    } else {
        None
    }
}

fn worded_billing(words: &str) -> Option<Part> {
    if COUNTRY_CODE.is_match(words) {
        Some(Part::PhoneCode)
    } else if PHONE_KIND.is_match(words) {
        None
    } else if POSTAL.is_match(words) {
        Some(Part::Postal)
    } else if EMAIL.is_match(words) {
        Some(Part::Email)
    } else if PHONE.is_match(words) {
        Some(Part::Phone)
    } else if LINE2.is_match(words) {
        Some(Part::Line2)
    } else if LINE1.is_match(words) {
        Some(Part::Line1)
    } else if CITY.is_match(words) {
        Some(Part::City)
    } else if REGION.is_match(words) {
        Some(Part::Region)
    } else if COUNTRY.is_match(words) {
        Some(Part::Country)
    } else if FULL_NAME.is_match(words) {
        Some(Part::Name)
    } else if GIVEN.is_match(words) {
        Some(Part::GivenName)
    } else if FAMILY.is_match(words) {
        Some(Part::FamilyName)
    } else {
        None
    }
}

fn bare_name(words: &str) -> bool {
    BARE_NAME.is_match(words) && !PARTIAL_NAME.is_match(words)
}

fn typed_billing(field: &Field) -> Option<Part> {
    match field.html_type().as_str() {
        "email" => Some(Part::Email),
        "tel" => Some(Part::Phone),
        _ => None,
    }
}

pub fn section(text: &str) -> Option<Section> {
    let lower = text.to_lowercase();
    if lower.chars().count() > SECTION_TEXT {
        return None;
    }
    match (SHIPPING.is_match(&lower), BILLING.is_match(&lower)) {
        (true, false) => Some(Section::Shipping),
        (false, true) => Some(Section::Billing),
        _ => None,
    }
}

fn shipping(tokens: &[String], words: &str, section: Option<Section>) -> bool {
    if tokens.iter().any(|token| token == "billing") || BILLING.is_match(words) {
        return false;
    }
    tokens.iter().any(|token| token == "shipping") || SHIPPING.is_match(words) || section == Some(Section::Shipping)
}

fn lone_number(field: &Field) -> bool {
    let words = field.words();
    let digits = matches!(field.kind, FieldKind::Number | FieldKind::Phone) || matches!(field.html_type().as_str(), "tel" | "number") || matches!(field.inputmode.as_str(), "numeric" | "tel" | "decimal") || (16..=24).contains(&field.max_length);
    !OTHER_CARD.is_match(&words) && (digits || BANK_CARD.is_match(&words))
}

fn signs_in(field: &Field) -> bool {
    field.masked || field.number_password || field.html_type() == "password"
}

fn card_form(hinted: &[Part], worded: &[Part]) -> bool {
    !hinted.is_empty() || (worded.contains(&Part::Number) && worded.iter().any(|part| matches!(part, Part::Code | Part::Expiry | Part::Month | Part::Year)))
}

pub fn classify(fields: &[Field], sections: &[Option<Section>]) -> Vec<Option<Part>> {
    let mut hinted = Vec::new();
    let mut worded = Vec::new();
    let mut found: Vec<(Option<Part>, Option<Part>, bool)> = Vec::with_capacity(fields.len());
    let mut bare = Vec::new();
    let mut lone = false;
    let mut login = false;
    for (index, field) in fields.iter().enumerate() {
        if !field.visible {
            found.push((None, None, false));
            continue;
        }
        let tokens = tokens(field);
        let words = field.words();
        let card = hinted_card(&tokens).inspect(|part| hinted.push(*part)).or_else(|| worded_card(&words).inspect(|part| worded.push(*part)));
        lone |= card == Some(Part::Number) && lone_number(field);
        login |= card.is_none() && signs_in(field);
        let section = sections.get(index).copied().flatten();
        let billing = if card.is_none() && !shipping(&tokens, &words, section) {
            hinted_billing(&tokens).or_else(|| worded_billing(&words)).or_else(|| typed_billing(field))
        } else {
            None
        };
        let marked = billing.is_some() && hinted_billing(&tokens).is_some() && tokens.iter().any(|token| token == "billing");
        if card.is_none() && billing.is_none() && !shipping(&tokens, &words, section) && bare_name(&words) {
            bare.push((index, ENGLISH_NAME.is_match(&words)));
        }
        found.push((card, billing, marked));
    }
    let named = |wanted: Part| found.iter().any(|(_, billing, _)| *billing == Some(wanted));
    let (given, family) = (named(Part::GivenName), named(Part::FamilyName));
    for (index, english) in bare {
        found[index].1 = match (given, family) {
            (false, true) => Some(Part::GivenName),
            (true, false) => Some(Part::FamilyName),
            (false, false) if english => Some(Part::Name),
            _ => None,
        };
    }
    let card_form = (lone && !login) || card_form(&hinted, &worded);
    found.into_iter().map(|(card, billing, marked)| if card_form { card.or(billing) } else if marked { billing } else { None }).collect()
}

pub fn layout(part: Part, field: &Field) -> Option<ExpiryLayout> {
    let words = field.words();
    Some(match part {
        Part::Month => ExpiryLayout::Month,
        Part::Year if field.max_length == 2 || (SHORT_YEAR.is_match(&words) && !FULL_YEAR.is_match(&words)) => ExpiryLayout::Year,
        Part::Year => ExpiryLayout::FullYear,
        Part::Expiry if field.max_length != 4 && FULL_YEAR.is_match(&words) => ExpiryLayout::MonthFullYear,
        Part::Expiry => ExpiryLayout::MonthYear,
        _ => return None,
    })
}

fn present(value: &Option<String>) -> Option<&str> {
    value.as_deref().map(str::trim).filter(|value| !value.is_empty())
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Around<'a> {
    pub dial: Option<&'a str>,
    pub keep_dial: bool,
    pub code_field: bool,
    pub phone: Phone<'a>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Phone<'a> {
    pub autocomplete: &'a str,
    pub hints: &'a [String],
    pub max_length: i32,
    pub country: Option<&'a str>,
}

static COUNTRIES: LazyLock<Vec<(&'static str, &'static str, String)>> = LazyLock::new(|| {
    include_str!("countries.txt")
        .lines()
        .filter_map(|line| {
            let mut parts = line.splitn(3, ' ');
            Some((parts.next()?, parts.next()?, parts.next()?.trim().to_lowercase()))
        })
        .collect()
});
static PLUS_CODE: LazyLock<Regex> = LazyLock::new(|| pattern(r"\+\s?\(?\s?(\d[\d\s().-]{0,18})"));
static NAMED_CODE: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)(?:dial|calling|country|phone|tel).?code\W{0,3}\+?(\d{1,4})(?:\D|$)"));
static MASK: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"iti__|(?:^|[^a-z])iti(?:[^a-z]|$)|intl.?tel|phone.?input|tel.?input|react.?tel|vue.?tel|inputmask|imask|cleave|mask")
});

static DIGIT_RUN: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\^?(?:\\d|\[0-9\])\{(\d+)(?:,(\d+))?\}\$?$"));

fn digit_limit(pattern: &str) -> Option<usize> {
    let found = DIGIT_RUN.captures(pattern.trim())?;
    found.get(2).or(found.get(1))?.as_str().parse().ok()
}

pub fn country_dial(country: &str) -> Option<String> {
    if let Some(code) = codes_in(country).into_iter().next() {
        return Some(code);
    }
    let wanted = country.trim().to_lowercase();
    if wanted.is_empty() {
        return None;
    }
    COUNTRIES
        .iter()
        .find(|(iso, _, name)| iso.eq_ignore_ascii_case(&wanted) || *name == wanted || wanted.starts_with(&format!("{name} ")))
        .map(|(_, code, _)| (*code).to_owned())
}

fn codes_in(text: &str) -> Vec<String> {
    PLUS_CODE
        .captures_iter(text)
        .filter_map(|found| {
            let run = found.get(1)?.as_str();
            let digits: String = run.chars().filter(char::is_ascii_digit).collect();
            let first: String = run.chars().take_while(char::is_ascii_digit).collect();
            if digits.len() <= 4 {
                Some(digits)
            } else if first.len() <= 4 && first.len() < digits.len() {
                Some(first)
            } else {
                calling_code(&digits).map(|length| digits[..length].to_owned())
            }
        })
        .chain(NAMED_CODE.captures_iter(text).map(|found| found[1].to_owned()))
        .collect()
}

const SHORT_CODES: [&str; 44] = [
    "20", "27", "30", "31", "32", "33", "34", "36", "39", "40", "41", "43", "44", "45", "46", "47", "48", "49", "51", "52", "53", "54", "55", "56", "57", "58",
    "60", "61", "62", "63", "64", "65", "66", "81", "82", "84", "86", "90", "91", "92", "93", "94", "95", "98",
];

static DIAL: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\s*\(?\s*\+\s?(\d{1,4})\s*\)?[\s-]*$"));

pub fn dial_code(text: &str) -> Option<String> {
    DIAL.captures(text).map(|found| found[1].to_owned())
}

struct Number {
    code: Option<String>,
    national: String,
}

fn calling_code(digits: &str) -> Option<usize> {
    match digits.as_bytes() {
        [b'1' | b'7', ..] => Some(1),
        [_, _, _, ..] if SHORT_CODES.contains(&&digits[..2]) => Some(2),
        [_, _, _, _, ..] => Some(3),
        _ => None,
    }
}

fn split_phone(stored: &str, hint: Option<&str>) -> Number {
    let text = stored.trim();
    let rest = text.strip_prefix('+').or_else(|| text.strip_prefix("00"));
    let Some(rest) = rest else {
        return Number { code: None, national: text.to_owned() };
    };
    let digits: String = rest.chars().filter(char::is_ascii_digit).collect();
    let Some(length) = hint.filter(|code| digits.starts_with(*code)).map(str::len).or_else(|| calling_code(&digits)) else {
        return Number { code: None, national: text.to_owned() };
    };
    let mut seen = 0;
    let cut = rest
        .char_indices()
        .find_map(|(at, character)| {
            if character.is_ascii_digit() {
                seen += 1;
            }
            (seen == length).then(|| at + character.len_utf8())
        })
        .unwrap_or(rest.len());
    let national = rest[cut..].trim_start_matches([' ', '-', '.', '/', ')', '\u{a0}']).trim_end().to_owned();
    Number { code: Some(digits[..length].to_owned()), national }
}

fn phone_text(card: &Card, around: &Around) -> Option<String> {
    Some(phone_number(present(&card.phone)?, present(&card.country), around))
}

fn phone_number(stored: &str, billing: Option<&str>, around: &Around) -> String {
    let shown = around.dial.and_then(dial_code);
    let hinted: Vec<String> = around.phone.hints.iter().flat_map(|hint| codes_in(hint)).collect();
    let chosen = around.phone.country.and_then(country_dial);
    let hint = shown.clone().or_else(|| hinted.first().cloned()).or_else(|| chosen.clone());
    let number = split_phone(stored, hint.as_deref());
    let Some(code) = number.code.as_deref().filter(|_| !number.national.is_empty()) else {
        return stored.to_owned();
    };
    let autocomplete = around.phone.autocomplete.to_lowercase();
    let asked_national = autocomplete.split_whitespace().any(|token| token == "tel-national" || token == "tel-local");
    let other = shown.as_deref().is_some_and(|shown| shown != code)
        || (!hinted.is_empty() && !hinted.iter().any(|found| found == code))
        || chosen.as_deref().is_some_and(|chosen| chosen != code);
    if other && !asked_national {
        return stored.to_owned();
    }
    let masked = around.phone.hints.iter().any(|hint| MASK.is_match(&hint.to_lowercase()));
    let billing = billing.and_then(country_dial);
    let national_digits = number.national.chars().filter(char::is_ascii_digit).count();
    let all_digits = national_digits + code.len();
    let limit = usize::try_from(around.phone.max_length).ok().filter(|limit| *limit > 0);
    let too_long = limit.is_some_and(|limit| stored.chars().count() > limit && number.national.chars().count() <= limit)
        || around.phone.hints.iter().filter_map(|hint| digit_limit(hint)).any(|most| national_digits <= most && all_digits > most);
    let national = asked_national
        || shown.as_deref() == Some(code)
        || hinted.iter().any(|found| found == code)
        || chosen.as_deref() == Some(code)
        || around.code_field
        || too_long
        || (masked && billing.as_deref() == Some(code));
    if !national {
        return stored.to_owned();
    }
    match (around.keep_dial, around.dial) {
        (true, Some(dial)) if shown.as_deref() == Some(code) => format!("{} {}", dial.trim(), number.national),
        _ => number.national,
    }
}

pub fn phone_parts(card: &Card) -> Option<(String, String)> {
    let number = split_phone(present(&card.phone)?, None);
    number.code.filter(|_| !number.national.is_empty()).map(|code| (code, number.national))
}

pub fn phone_for_field(stored: &str, dial: Option<&str>) -> Option<String> {
    let around = Around { dial, ..Around::default() };
    Some(phone_number(stored, None, &around)).filter(|number| number != stored)
}

fn names(card: &Card) -> Option<(String, Option<String>)> {
    let full = present(&card.name).or(present(&card.holder))?;
    let words: Vec<&str> = full.split_whitespace().collect();
    match words.split_last() {
        Some((last, rest)) if !rest.is_empty() => Some((rest.join(" "), Some((*last).to_owned()))),
        _ => Some((full.to_owned(), None)),
    }
}

pub fn joined(part: Part, field: &Field) -> bool {
    part == Part::Expiry && field.max_length == 4
}

fn card_number(number: &str) -> String {
    if number.chars().all(|character| character.is_ascii_digit() || character == ' ' || character == '-') {
        number.chars().filter(char::is_ascii_digit).collect()
    } else {
        number.to_owned()
    }
}

pub fn text(part: Part, layout: Option<ExpiryLayout>, joined: bool, card: &Card, around: &Around) -> Option<String> {
    match part {
        Part::Number => present(&card.number).map(card_number),
        Part::Holder => present(&card.holder).map(str::to_owned),
        Part::Code => present(&card.code).map(str::to_owned),
        Part::Expiry | Part::Month | Part::Year => {
            let rendered = Expiry::parse(present(&card.expiry)?)?.render(layout?);
            Some(if joined { rendered.chars().filter(char::is_ascii_digit).collect() } else { rendered })
        }
        Part::Name => present(&card.name).or(present(&card.holder)).map(str::to_owned),
        Part::GivenName => names(card).map(|(given, _)| given),
        Part::FamilyName => names(card).and_then(|(_, family)| family),
        Part::Email => present(&card.email).map(str::to_owned),
        Part::Phone => phone_text(card, around),
        Part::PhoneCode => split_phone(present(&card.phone)?, None).code.map(|code| format!("+{code}")),
        Part::Line1 => present(&card.line1).map(str::to_owned),
        Part::Line2 => present(&card.line2).map(str::to_owned),
        Part::City => present(&card.city).map(str::to_owned),
        Part::Region => present(&card.region).map(str::to_owned),
        Part::Postal => present(&card.postal).map(str::to_owned),
        Part::Country => present(&card.country).map(str::to_owned),
    }
}

pub fn value(part: Part, field: &Field, choices: &[Choice], card: &Card, around: &Around) -> Option<Filled> {
    if field.html_type() == "select" {
        return option(part, choices, card).map(Filled::Option);
    }
    text(part, layout(part, field), joined(part, field), card, around).map(Filled::Text)
}

fn digits(text: &str) -> Option<u16> {
    let digits: String = text.chars().filter(char::is_ascii_digit).collect();
    if digits.is_empty() || digits.len() > 4 { None } else { digits.parse().ok() }
}

pub fn option(part: Part, choices: &[Choice], card: &Card) -> Option<usize> {
    let same = |left: &str, right: &str| !left.trim().is_empty() && left.trim().to_lowercase() == right.trim().to_lowercase();
    match part {
        Part::Month => {
            let month = Expiry::parse(present(&card.expiry)?)?.month;
            choices.iter().position(|choice| digits(&choice.value).or_else(|| digits(&choice.text)) == Some(u16::from(month))).or_else(|| {
                let name = MONTHS[usize::from(month) - 1];
                choices.iter().position(|choice| choice.text.trim().to_lowercase().starts_with(name))
            })
        }
        Part::Year => {
            let year = Expiry::parse(present(&card.expiry)?)?.year;
            choices.iter().position(|choice| {
                let found = digits(&choice.value).or_else(|| digits(&choice.text));
                found == Some(year) || found == Some(year % 100)
            })
        }
        Part::PhoneCode => {
            let code = split_phone(present(&card.phone)?, None).code;
            let coded = code.as_ref().and_then(|code| {
                let marked = Regex::new(&format!(r"\+\s?{code}(?:\D|$)")).ok()?;
                choices.iter().position(|choice| marked.is_match(&choice.text) || marked.is_match(&choice.value) || choice.value.trim() == code.as_str())
            });
            coded.or_else(|| {
                let country = present(&card.country)?.to_lowercase();
                choices.iter().position(|choice| choice.text.to_lowercase().contains(&country))
            })
        }
        Part::Country | Part::Region => {
            let wanted = present(if part == Part::Country { &card.country } else { &card.region })?;
            choices.iter().position(|choice| same(&choice.value, wanted) || same(&choice.text, wanted))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(html_type: &str, name: &str, label: &str, autocomplete: &str) -> Field {
        Field {
            html_type: html_type.into(),
            name: Some(name.into()).filter(|name: &String| !name.is_empty()),
            html_label: Some(label.into()).filter(|label: &String| !label.is_empty()),
            autocomplete: autocomplete.into(),
            visible: true,
            web: true,
            max_length: -1,
            ..Field::default()
        }
    }

    fn card() -> Card {
        Card {
            number: Some("4111 1111 1111 1111".into()),
            holder: Some("Alex Doe".into()),
            expiry: Some("08/29".into()),
            code: Some("123".into()),
            email: Some("alex@example.com".into()),
            postal: Some("10115".into()),
            country: Some("DE".into()),
            city: Some("Berlin".into()),
            ..Card::default()
        }
    }

    #[test]
    fn a_checkout_with_autocomplete_tokens_is_read_from_the_tokens() {
        let fields = [
            field("text", "cardnumber", "", "cc-number"),
            field("text", "exp", "", "cc-exp"),
            field("text", "cvc", "", "cc-csc"),
            field("text", "name", "Name on card", "cc-name"),
            field("text", "zip", "", "billing postal-code"),
            field("select", "country", "", "billing country"),
        ];
        let parts = classify(&fields, &[]);
        assert_eq!(parts, [Some(Part::Number), Some(Part::Expiry), Some(Part::Code), Some(Part::Holder), Some(Part::Postal), Some(Part::Country)]);
    }

    #[test]
    fn a_checkout_without_tokens_is_read_from_its_words_in_several_languages() {
        let fields = [
            field("text", "kartennummer", "Kartennummer", ""),
            field("select", "exp_month", "Monat", ""),
            field("select", "exp_year", "Jahr", ""),
            field("text", "pruefnummer", "Prüfnummer", ""),
            field("text", "plz", "PLZ", ""),
            field("text", "city", "Stadt", ""),
        ];
        assert_eq!(classify(&fields, &[]), [Some(Part::Number), Some(Part::Month), Some(Part::Year), Some(Part::Code), Some(Part::Postal), Some(Part::City)]);
        let russian = [field("text", "", "Номер карты", ""), field("text", "", "Срок действия", ""), field("text", "", "CVV", "")];
        assert_eq!(classify(&russian, &[]), [Some(Part::Number), Some(Part::Expiry), Some(Part::Code)]);
    }

    #[test]
    fn an_address_form_without_a_card_is_left_alone() {
        let shipping = [field("text", "name", "Full name", "name"), field("text", "address", "Street address", "address-line1"), field("text", "zip", "ZIP code", "postal-code")];
        assert_eq!(classify(&shipping, &[]), [None, None, None]);
        let newsletter = [field("email", "email", "Your email", "email")];
        assert_eq!(classify(&newsletter, &[]), [None]);
        let gift = [field("text", "code", "Gift card number", "")];
        assert_eq!(classify(&gift, &[]), [None], "a card number without an expiry or a code is not a payment form");
        let billing_step = [field("text", "zip", "ZIP", "billing postal-code"), field("text", "city", "City", "billing address-level2")];
        assert_eq!(classify(&billing_step, &[]), [Some(Part::Postal), Some(Part::City)], "a billing section is filled from a card");
    }

    #[test]
    fn a_card_number_alone_is_enough_when_it_can_only_be_a_bank_card() {
        let numeric = |label: &str| Field { inputmode: "numeric".into(), ..field("text", "", label, "") };
        assert_eq!(classify(&[numeric("Card number")], &[]), [Some(Part::Number)]);
        assert_eq!(classify(&[numeric("Номер карты")], &[]), [Some(Part::Number)]);
        assert_eq!(classify(&[field("tel", "card-number", "", "")], &[]), [Some(Part::Number)]);
        assert_eq!(classify(&[field("text", "", "Credit card number", "")], &[]), [Some(Part::Number)]);
        assert_eq!(classify(&[Field { max_length: 19, ..field("text", "", "Kartennummer", "") }], &[]), [Some(Part::Number)]);
        assert_eq!(classify(&[Field { placeholder: Some("0000 0000 0000 0000".into()), ..field("tel", "number", "", "") }], &[]), [Some(Part::Number)]);
        assert_eq!(classify(&[field("text", "cardnumber", "", "cc-number")], &[]), [Some(Part::Number)]);
        for other in ["Gift card number", "Loyalty card number", "Library card number", "Номер бонусной карты", "Номер подарочной карты", "Geschenkkarte Kartennummer"] {
            assert_eq!(classify(&[numeric(other)], &[]), [None], "{other}");
        }
        assert_eq!(classify(&[field("text", "", "Card number", "")], &[]), [None], "nothing says these are digits of a bank card");
        assert_eq!(classify(&[field("tel", "phone", "Phone", "tel")], &[]), [None]);
    }

    #[test]
    fn a_card_number_alone_is_read_in_apps_too() {
        let native = |hint: &str, kind: FieldKind| Field { hint: Some(hint.into()), kind, visible: true, max_length: -1, ..Field::default() };
        assert_eq!(classify(&[native("Card number", FieldKind::Number)], &[]), [Some(Part::Number)]);
        assert_eq!(classify(&[native("Номер карты", FieldKind::Phone)], &[]), [Some(Part::Number)]);
        assert_eq!(classify(&[native("Debit card number", FieldKind::Text)], &[]), [Some(Part::Number)]);
        assert_eq!(classify(&[native("Card number", FieldKind::Text)], &[]), [None]);
        for other in ["Loyalty card number", "Recipient's card number", "Номер карты получателя", "Kartennummer des Empfängers"] {
            assert_eq!(classify(&[native(other, FieldKind::Number)], &[]), [None], "{other}");
        }
    }

    #[test]
    fn a_card_number_that_signs_in_to_a_bank_is_a_login() {
        let number = Field { inputmode: "numeric".into(), ..field("text", "", "Номер карты", "") };
        let password = Field { masked: true, ..field("password", "password", "Пароль", "") };
        assert_eq!(classify(&[number.clone(), password], &[]), [None, None]);
        let pin = Field { number_password: true, hint: Some("PIN".into()), visible: true, max_length: -1, ..Field::default() };
        let native = Field { hint: Some("Kartennummer".into()), kind: FieldKind::Number, visible: true, max_length: 16, ..Field::default() };
        assert_eq!(classify(&[native, pin], &[]), [None, None]);
        let hidden = Field { masked: true, visible: false, ..field("password", "password", "Password", "") };
        assert_eq!(classify(&[number.clone(), hidden], &[]), [Some(Part::Number), None]);
        let code = Field { masked: true, ..field("password", "cvc", "CVC", "") };
        assert_eq!(classify(&[number, code], &[]), [Some(Part::Number), Some(Part::Code)], "a masked security code still belongs to a payment form");
    }

    #[test]
    fn values_take_the_shape_of_their_field() {
        let card = card();
        let text = |part, field: Field| value(part, &field, &[], &card, &Around::default());
        assert_eq!(text(Part::Number, field("text", "cc", "", "cc-number")), Some(Filled::Text("4111111111111111".into())));
        let odd = Card { number: Some("not a number".into()), ..card.clone() };
        assert_eq!(value(Part::Number, &field("text", "cc", "", "cc-number"), &[], &odd, &Around::default()), Some(Filled::Text("not a number".into())), "only a number made of digits loses its spaces");
        assert_eq!(text(Part::Expiry, field("text", "exp", "MM/YY", "cc-exp")), Some(Filled::Text("08/29".into())));
        assert_eq!(text(Part::Expiry, field("text", "exp", "MM/YYYY", "cc-exp")), Some(Filled::Text("08/2029".into())));
        let mut joined = field("text", "exp", "MMYY", "cc-exp");
        joined.max_length = 4;
        assert_eq!(text(Part::Expiry, joined), Some(Filled::Text("0829".into())));
        assert_eq!(text(Part::Month, field("text", "month", "MM", "cc-exp-month")), Some(Filled::Text("08".into())));
        assert_eq!(text(Part::Year, field("text", "year", "YYYY", "cc-exp-year")), Some(Filled::Text("2029".into())));
        assert_eq!(text(Part::Year, field("text", "year", "YY", "cc-exp-year")), Some(Filled::Text("29".into())));
        assert_eq!(text(Part::Name, field("text", "name", "", "name")), Some(Filled::Text("Alex Doe".into())), "the holder signs the bill unless another name is saved");
        assert_eq!(text(Part::Phone, field("tel", "phone", "", "tel")), None, "nothing saved, nothing filled");
    }

    #[test]
    fn select_options_are_picked_by_value_or_text() {
        let card = card();
        let choices = |pairs: &[(&str, &str)]| pairs.iter().map(|(value, text)| Choice { value: (*value).into(), text: (*text).into() }).collect::<Vec<_>>();
        let select = field("select", "x", "", "");
        let months = choices(&[("", "Month"), ("1", "01 - January"), ("8", "08 - August")]);
        assert_eq!(value(Part::Month, &select, &months, &card, &Around::default()), Some(Filled::Option(2)));
        let named = choices(&[("", "Month"), ("jan", "January"), ("aug", "August")]);
        assert_eq!(value(Part::Month, &select, &named, &card, &Around::default()), Some(Filled::Option(2)));
        let years = choices(&[("", "Year"), ("28", "2028"), ("29", "2029")]);
        assert_eq!(value(Part::Year, &select, &years, &card, &Around::default()), Some(Filled::Option(2)));
        let countries = choices(&[("", "Country"), ("FR", "France"), ("DE", "Germany")]);
        assert_eq!(value(Part::Country, &select, &countries, &card, &Around::default()), Some(Filled::Option(2)));
        let by_name = Card { country: Some("germany".into()), ..card.clone() };
        assert_eq!(value(Part::Country, &select, &countries, &by_name, &Around::default()), Some(Filled::Option(2)));
        assert_eq!(value(Part::Country, &select, &choices(&[("US", "United States")]), &card, &Around::default()), None);
    }

    fn tokens_of(hints: &[&str], autocomplete: &str) -> Vec<String> {
        tokens(&Field { hints: hints.iter().map(|hint| (*hint).to_owned()).collect(), autocomplete: autocomplete.into(), ..Field::default() })
    }

    #[test]
    fn android_hints_and_autocomplete_tokens_name_the_card_parts() {
        let card = |hints: &[&str], autocomplete: &str| hinted_card(&tokens_of(hints, autocomplete));
        assert_eq!(card(&["creditCardNumber"], ""), Some(Part::Number));
        assert_eq!(card(&["creditCardSecurityCode"], ""), Some(Part::Code));
        assert_eq!(card(&["creditCardExpirationDate"], ""), Some(Part::Expiry));
        assert_eq!(card(&["creditCardExpirationMonth"], ""), Some(Part::Month));
        assert_eq!(card(&["creditCardExpirationYear"], ""), Some(Part::Year));
        assert_eq!(card(&[], "billing cc-number"), Some(Part::Number));
        assert_eq!(card(&[], "section-pay cc-exp-year"), Some(Part::Year));
        assert_eq!(card(&[], "cc-name"), Some(Part::Holder));
        assert_eq!(card(&["password"], "current-password"), None);
        assert_eq!(card(&[], "one-time-code"), None);
    }

    #[test]
    fn card_words_name_the_card_parts() {
        for (words, part) in [
            ("card number", Part::Number),
            ("cc_number", Part::Number),
            ("номер карты", Part::Number),
            ("kartennummer", Part::Number),
            ("número de tarjeta", Part::Number),
            ("cvc", Part::Code),
            ("cvv2", Part::Code),
            ("card security code", Part::Code),
            ("expiry date mm/yy", Part::Expiry),
            ("срок действия мм/гг", Part::Expiry),
            ("exp month", Part::Month),
            ("cc-exp-year yyyy", Part::Year),
            ("card month", Part::Month),
            ("name on card", Part::Holder),
            ("cardholder", Part::Holder),
        ] {
            assert_eq!(worded_card(words), Some(part), "{words}");
        }
        for words in ["username", "verification code", "birth month", "year"] {
            assert_eq!(worded_card(words), None, "{words}");
        }
    }

    #[test]
    fn only_a_card_number_with_an_expiry_or_code_makes_a_form_of_labels_a_card_form() {
        assert!(card_form(&[Part::Number], &[]));
        assert!(card_form(&[], &[Part::Number, Part::Expiry]));
        assert!(card_form(&[], &[Part::Number, Part::Code]));
        assert!(!card_form(&[], &[Part::Number]), "a library card number with a PIN is a login");
        assert!(!card_form(&[], &[Part::Code]), "a security code alone is a sign-in code");
        assert!(!card_form(&[], &[Part::Expiry, Part::Code]));
    }

    #[test]
    fn the_expiry_shape_follows_the_field() {
        let shaped = |part, max_length, label: &str| layout(part, &Field { label: Some(label.into()), max_length, ..Field::default() });
        assert_eq!(shaped(Part::Expiry, -1, "expiry"), Some(ExpiryLayout::MonthYear));
        assert_eq!(shaped(Part::Expiry, 7, "mm / yy"), Some(ExpiryLayout::MonthYear));
        assert_eq!(shaped(Part::Expiry, 4, "mm/yyyy"), Some(ExpiryLayout::MonthYear));
        assert_eq!(shaped(Part::Expiry, -1, "mm/yyyy"), Some(ExpiryLayout::MonthFullYear));
        assert_eq!(shaped(Part::Expiry, -1, "мм/гггг"), Some(ExpiryLayout::MonthFullYear));
        assert_eq!(shaped(Part::Month, 2, "exp month"), Some(ExpiryLayout::Month));
        assert_eq!(shaped(Part::Year, 2, "exp year"), Some(ExpiryLayout::Year));
        assert_eq!(shaped(Part::Year, -1, "exp year yy"), Some(ExpiryLayout::Year));
        assert_eq!(shaped(Part::Year, -1, "exp year"), Some(ExpiryLayout::FullYear));
        assert_eq!(shaped(Part::Year, 4, "jjjj"), Some(ExpiryLayout::FullYear));
        assert_eq!(shaped(Part::Number, 19, "card number"), None);
    }

    #[test]
    fn checkout_hints_and_labels_name_the_billing_address_fields() {
        let billing = |hints: &[&str], autocomplete: &str| hinted_billing(&tokens_of(hints, autocomplete));
        assert_eq!(billing(&["postalCode"], ""), Some(Part::Postal));
        assert_eq!(billing(&["emailAddress"], ""), Some(Part::Email));
        assert_eq!(billing(&["phone"], ""), Some(Part::Phone));
        assert_eq!(billing(&["postalAddress"], ""), Some(Part::Line1));
        assert_eq!(billing(&["postalAddressLocality"], ""), Some(Part::City));
        assert_eq!(billing(&["postalAddressCountry"], ""), Some(Part::Country));
        assert_eq!(billing(&[], "billing address-line1"), Some(Part::Line1));
        assert_eq!(billing(&[], "billing address-line2"), Some(Part::Line2));
        assert_eq!(billing(&[], "billing address-level2"), Some(Part::City));
        assert_eq!(billing(&[], "billing address-level1"), Some(Part::Region));
        assert_eq!(billing(&[], "section-pay billing postal-code"), Some(Part::Postal));
        assert_eq!(billing(&[], "country-name"), Some(Part::Country));
        assert_eq!(billing(&[], "billing name"), Some(Part::Name));
        assert_eq!(billing(&[], "tel"), Some(Part::Phone));
        assert_eq!(billing(&["password"], "current-password"), None);
        let ships = |autocomplete: &str, words: &str, section| shipping(&tokens_of(&[], autocomplete), words, section);
        assert!(ships("shipping postal-code", "", None), "a shipping address is not the billing address");
        assert!(ships("", "shipping zip code", None));
        assert!(ships("", "lieferadresse straße", None));
        assert!(ships("", "адрес доставки", None));
        assert!(ships("", "street address", Some(Section::Shipping)), "a field under a delivery heading belongs to it");
        assert!(!ships("billing address-line1", "street address", Some(Section::Shipping)), "a billing field stays billing under any heading");
        assert!(!ships("", "billing street address", Some(Section::Shipping)));
        assert!(!ships("", "street address", Some(Section::Billing)));
        assert!(!ships("", "street address", None));
        assert_eq!(section("Delivery address"), Some(Section::Shipping));
        assert_eq!(section("Adresse de livraison"), Some(Section::Shipping));
        assert_eq!(section("Billing address"), Some(Section::Billing));
        assert_eq!(section("Rechnungsadresse"), Some(Section::Billing));
        assert_eq!(section("Billing address same as shipping"), None, "a choice that names both is no heading");
        assert_eq!(section("We ship to most countries; delivery takes three to five working days"), None, "a long text is no heading");
        assert_eq!(section("Payment"), None);
        for (words, part) in [
            ("zip code", Part::Postal),
            ("plz", Part::Postal),
            ("почтовый индекс", Part::Postal),
            ("e-mail for the receipt", Part::Email),
            ("электронная почта", Part::Email),
            ("почтовый адрес", Part::Line1),
            ("mobile phone", Part::Phone),
            ("телефон", Part::Phone),
            ("street address", Part::Line1),
            ("straße und hausnummer", Part::Line1),
            ("address line 2", Part::Line2),
            ("apartment, suite", Part::Line2),
            ("city", Part::City),
            ("ort", Part::City),
            ("state", Part::Region),
            ("область", Part::Region),
            ("country", Part::Country),
            ("land", Part::Country),
            ("full name", Part::Name),
            ("postal address", Part::Line1),
            ("adresse postale", Part::Line1),
            ("dirección postal", Part::Line1),
            ("postal code", Part::Postal),
            ("nom complet", Part::Name),
        ] {
            assert_eq!(worded_billing(words), Some(part), "{words}");
        }
        for (words, part) in [("first name", Part::GivenName), ("prénom", Part::GivenName), ("country code", Part::PhoneCode), ("phone prefix", Part::PhoneCode)] {
            assert_eq!(worded_billing(words), Some(part), "{words}");
        }
        for words in ["username", "port", "shortcut", "message", "nom", "nombre", "name", "phone type"] {
            assert_eq!(worded_billing(words), None, "{words}");
        }
    }

    #[test]
    fn a_delivery_heading_keeps_its_address_out_of_the_card_fill() {
        let fields = [
            field("text", "street", "Street address", ""),
            field("text", "zip", "ZIP code", ""),
            field("text", "number", "Card number", "cc-number"),
            field("text", "street2", "Street address", ""),
            field("text", "zip2", "ZIP code", ""),
        ];
        let sections = [Some(Section::Shipping), Some(Section::Shipping), Some(Section::Billing), Some(Section::Billing), Some(Section::Billing)];
        assert_eq!(classify(&fields, &sections), [None, None, Some(Part::Number), Some(Part::Line1), Some(Part::Postal)]);
    }

    fn card_fields() -> Vec<Field> {
        vec![field("text", "cc", "", "cc-number"), field("text", "exp", "", "cc-exp"), field("text", "cvc", "", "cc-csc")]
    }

    fn placeholder(text: &str) -> Field {
        Field { placeholder: Some(text.into()), html_type: "text".into(), visible: true, web: true, max_length: -1, ..Field::default() }
    }

    #[test]
    fn separate_first_and_last_name_fields_are_found_in_every_language() {
        let names = |labels: [&str; 2]| {
            let mut fields = card_fields();
            fields.extend(labels.iter().map(|label| field("text", "", label, "")));
            classify(&fields, &[])[3..].to_vec()
        };
        let split = [Some(Part::GivenName), Some(Part::FamilyName)];
        for labels in [
            ["First name", "Last name"],
            ["Given name", "Family name"],
            ["Vorname", "Nachname"],
            ["Prénom", "Nom"],
            ["Nombre", "Apellidos"],
            ["Nome", "Cognome"],
            ["Nome", "Sobrenome"],
            ["Imię", "Nazwisko"],
            ["Имя", "Фамилия"],
            ["名", "姓"],
        ] {
            assert_eq!(names(labels), split, "{labels:?}");
        }
        assert_eq!(names(["Nom", "Prénom"]), [Some(Part::FamilyName), Some(Part::GivenName)], "a bare Nom next to a first-name field is the family name");
        let mut hinted = card_fields();
        hinted.push(field("text", "x", "", "billing given-name"));
        hinted.push(Field { hints: vec!["personFamilyName".into()], visible: true, max_length: -1, ..Field::default() });
        assert_eq!(classify(&hinted, &[])[3..], [Some(Part::GivenName), Some(Part::FamilyName)]);
        let mut placeheld = card_fields();
        placeheld.extend([placeholder("First name"), placeholder("Last name")]);
        assert_eq!(classify(&placeheld, &[])[3..], [Some(Part::GivenName), Some(Part::FamilyName)], "a WebView field with only a placeholder");
        let mut alone = card_fields();
        alone.push(field("text", "", "Name", ""));
        alone.push(field("text", "", "Nom", ""));
        assert_eq!(classify(&alone[..4], &[])[3], Some(Part::Name), "a bare Name alone is the full name");
        assert_eq!(classify(&[card_fields(), vec![field("text", "", "Nom", "")]].concat(), &[])[3], None, "a bare Nom alone is not the full name");
    }

    #[test]
    fn the_full_name_splits_into_given_and_family_names() {
        let card = Card { name: Some("Anna Maria Petrosyan".into()), holder: Some("A M PETROSYAN".into()), ..Card::default() };
        let text = |part, card: &Card| value(part, &field("text", "", "", ""), &[], card, &Around::default());
        assert_eq!(text(Part::GivenName, &card), Some(Filled::Text("Anna Maria".into())));
        assert_eq!(text(Part::FamilyName, &card), Some(Filled::Text("Petrosyan".into())));
        let holder = Card { holder: Some("Alex Doe".into()), ..Card::default() };
        assert_eq!(text(Part::GivenName, &holder), Some(Filled::Text("Alex".into())), "the holder signs the bill when no name is saved");
        let single = Card { name: Some("Cher".into()), ..Card::default() };
        assert_eq!(text(Part::GivenName, &single), Some(Filled::Text("Cher".into())));
        assert_eq!(text(Part::FamilyName, &single), None);
    }

    #[test]
    fn a_phone_field_with_its_dialling_code_gets_the_national_number_once() {
        let phone = |stored: &str, around: Around| {
            let card = Card { phone: Some(stored.into()), ..Card::default() };
            value(Part::Phone, &field("tel", "phone", "Phone number", ""), &[], &card, &around)
        };
        let text = |value: &str| Some(Filled::Text(value.into()));
        let prefilled = Around { dial: Some("+374 "), ..Around::default() };
        assert_eq!(phone("+374 91 482 827", prefilled), text("91 482 827"));
        assert_eq!(phone("+37491482827", prefilled), text("91482827"));
        assert_eq!(phone("0037491482827", prefilled), text("91482827"));
        assert_eq!(phone("091 482 827", prefilled), text("091 482 827"), "a national number is filled as it is");
        assert_eq!(phone("+49 30 1234567", prefilled), text("+49 30 1234567"), "another country keeps its own code");
        assert_eq!(phone("+374 91 482 827", Around { keep_dial: true, ..prefilled }), text("+374 91 482 827"), "a native field without a mask keeps the code it shows");
        let coded = Around { code_field: true, ..Around::default() };
        assert_eq!(phone("+374 91 482 827", coded), text("91 482 827"), "a separate dialling code field takes the code");
        assert_eq!(phone("+1 (415) 555-0100", coded), text("(415) 555-0100"));
        assert_eq!(phone("+374 91 482 827", Around::default()), text("+374 91 482 827"));
        assert_eq!(phone("91 482 827", Around::default()), text("91 482 827"), "no code is made up");
        assert_eq!(dial_code(" +374 "), Some("374".into()));
        assert_eq!(dial_code("(+44)"), Some("44".into()));
        assert_eq!(dial_code("+374 91"), None);
    }

    #[test]
    fn every_page_signal_decides_between_the_national_and_the_full_number() {
        let card = |stored: &str| Card { phone: Some(stored.into()), ..Card::default() };
        let armenian = card("+374 91 482 827");
        let fill = |card: &Card, phone: Phone| value(Part::Phone, &field("tel", "phone", "Phone number", ""), &[], card, &Around { phone, ..Around::default() });
        let national = Some(Filled::Text("91 482 827".into()));
        let full = Some(Filled::Text("+374 91 482 827".into()));
        let hints = |texts: &[&str]| texts.iter().map(|text| (*text).to_owned()).collect::<Vec<_>>();
        assert_eq!(fill(&armenian, Phone::default()), full, "with nothing to go on the whole number is safe");
        assert_eq!(fill(&armenian, Phone { autocomplete: "billing tel-national", ..Phone::default() }), national);
        assert_eq!(fill(&armenian, Phone { autocomplete: "tel-local", ..Phone::default() }), national);
        let placeholder = hints(&["+374 __ ___ ___"]);
        assert_eq!(fill(&armenian, Phone { hints: &placeholder, ..Phone::default() }), national, "a placeholder showing the code");
        let pattern = hints(&[r"\+374 \d{2} \d{6}"]);
        assert_eq!(fill(&armenian, Phone { hints: &pattern, ..Phone::default() }), national, "a pattern carrying the code");
        let flag = hints(&["iti iti--allow-dropdown", "Armenia (Հայաստան): +374"]);
        assert_eq!(fill(&armenian, Phone { hints: &flag, ..Phone::default() }), national, "an intl-tel-input flag button next to the field");
        let data = hints(&["data-dial-code=374", "data-country=am"]);
        assert_eq!(fill(&armenian, Phone { hints: &hints(&["data-dial-code=374"]), ..Phone::default() }), national, "a data attribute with the code");
        assert_eq!(fill(&armenian, Phone { hints: &hints(&["dialCode=374 hidden"]), ..Phone::default() }), national, "a hidden input that keeps the code");
        assert_eq!(fill(&armenian, Phone { hints: &data, country: Some("am"), ..Phone::default() }), national, "the form's chosen country by its code");
        assert_eq!(fill(&armenian, Phone { country: Some("Armenia"), ..Phone::default() }), national, "the form's chosen country by its name");
        assert_eq!(fill(&armenian, Phone { country: Some("Armenia (+374)"), ..Phone::default() }), national);
        assert_eq!(fill(&armenian, Phone { country: Some("United States"), ..Phone::default() }), full, "another country keeps the whole number");
        let american = hints(&["United States: +1"]);
        assert_eq!(fill(&armenian, Phone { hints: &american, ..Phone::default() }), full, "a flag showing another country keeps the whole number");
        assert_eq!(fill(&armenian, Phone { max_length: 10, ..Phone::default() }), national, "the whole number does not fit, the national one does");
        assert_eq!(fill(&armenian, Phone { max_length: 20, ..Phone::default() }), full);
        let only_national = hints(&[r"\d{8}"]);
        assert_eq!(fill(&armenian, Phone { hints: &only_national, ..Phone::default() }), national, "a pattern that fits only the national digits");
        assert_eq!(fill(&armenian, Phone { hints: &hints(&["^[0-9]{6,11}$"]), ..Phone::default() }), full, "a pattern that fits the whole number keeps it");
        let addon = hints(&["+374"]);
        assert_eq!(fill(&armenian, Phone { hints: &addon, ..Phone::default() }), national, "a fixed prefix shown next to the field");
        let masked = hints(&["phone-input form-control", "data-inputmask"]);
        assert_eq!(fill(&armenian, Phone { hints: &masked, ..Phone::default() }), full, "a mask alone does not say which country it expects");
        let billed = Card { country: Some("Armenia".into()), ..armenian.clone() };
        assert_eq!(fill(&billed, Phone { hints: &masked, ..Phone::default() }), national, "a mask on a form for the billing country takes the national number");
        assert_eq!(fill(&card("091 482 827"), Phone { country: Some("Armenia"), ..Phone::default() }), Some(Filled::Text("091 482 827".into())), "no code is ever made up");
        assert_eq!(fill(&card("+7 999 123-45-67"), Phone { country: Some("RU"), ..Phone::default() }), Some(Filled::Text("999 123-45-67".into())));
        assert_eq!(country_dial("de"), Some("49".into()));
        assert_eq!(country_dial("Kosovo"), Some("383".into()));
        assert_eq!(country_dial("Narnia"), None);
        assert_eq!(codes_in("+1 (555) 123-4567"), ["1"]);
        assert_eq!(codes_in("+37491482827"), ["374"]);
        assert_eq!(codes_in("(+44)"), ["44"]);
    }

    #[test]
    fn a_stored_phone_splits_into_its_code_and_national_number() {
        let parts = |stored: &str| phone_parts(&Card { phone: Some(stored.into()), ..Card::default() });
        assert_eq!(parts("+374 91 482 827"), Some(("374".into(), "91 482 827".into())));
        assert_eq!(parts("0037491482827"), Some(("374".into(), "91482827".into())));
        assert_eq!(parts("091 482 827"), None, "a national number has no code to repair");
        assert_eq!(parts("+374"), None);
    }

    #[test]
    fn a_dialling_code_select_gets_the_phones_country() {
        let choices = |pairs: &[(&str, &str)]| pairs.iter().map(|(value, text)| Choice { value: (*value).into(), text: (*text).into() }).collect::<Vec<_>>();
        let select = field("select", "code", "Country code", "");
        let card = Card { phone: Some("+374 91 482 827".into()), country: Some("Armenia".into()), ..Card::default() };
        let codes = choices(&[("", "Code"), ("+37", "Ex (+37)"), ("+374", "Armenia (+374)"), ("+3741", "Other (+3741)")]);
        assert_eq!(value(Part::PhoneCode, &select, &codes, &card, &Around::default()), Some(Filled::Option(2)));
        let plain = choices(&[("1", "United States"), ("374", "Armenia")]);
        assert_eq!(value(Part::PhoneCode, &select, &plain, &card, &Around::default()), Some(Filled::Option(1)));
        let national = Card { phone: Some("091 482 827".into()), ..card.clone() };
        assert_eq!(value(Part::PhoneCode, &select, &plain, &national, &Around::default()), Some(Filled::Option(1)), "without a code the billing country decides");
        assert_eq!(value(Part::PhoneCode, &field("text", "cc", "Country code", ""), &[], &card, &Around::default()), Some(Filled::Text("+374".into())));
        let mut form = card_fields();
        form.extend([field("select", "type", "Phone type", ""), field("select", "code", "Country code", ""), field("tel", "phone", "Phone number", "")]);
        assert_eq!(classify(&form, &[])[3..], [None, Some(Part::PhoneCode), Some(Part::Phone)]);
    }

    #[test]
    fn a_phone_login_loses_the_code_the_field_already_shows() {
        assert_eq!(phone_for_field("+7 900 000-00-01", Some("+7")), Some("900 000-00-01".into()));
        assert_eq!(phone_for_field("+7 900 000-00-01", Some("+374")), None, "another country keeps the whole number");
        assert_eq!(phone_for_field("+7 900 000-00-01", None), None);
        assert_eq!(phone_for_field("alex@example.com", Some("+7")), None);
        assert_eq!(phone_for_field(" +374 91 482 827", Some("(+374)")), Some("91 482 827".into()), "a sign-in phone follows the checkout rule");
        let card = Card { phone: Some("+374 91 482 827".into()), ..Card::default() };
        let field = field("tel", "phone", "Phone number", "");
        let checkout = |around: &Around| value(Part::Phone, &field, &[], &card, around);
        let flag = vec!["United States: +1".to_owned()];
        let mixed = Around { dial: Some("+374"), phone: Phone { hints: &flag, ..Phone::default() }, ..Around::default() };
        assert_eq!(checkout(&mixed), Some(Filled::Text("+374 91 482 827".into())), "a code beside the field and a flag for another country keep the whole number");
        assert_eq!(checkout(&Around { dial: Some("+374"), ..Around::default() }), Some(Filled::Text("91 482 827".into())));
    }
}
