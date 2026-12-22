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
    Email,
    Phone,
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

static NUMBER: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"\bcard ?(number|num|no|nr)\b|\bcc ?(number|num|no)\b|\b(credit|debit) ?card\b|kartennummer|num[eé]ro de (la )?carte|n[uú]mero de (la )?tarjeta|n[uú]mero do cart[aã]o|numero (della |di )?carta|numer karty|номер (банковской )?карты|カード番号")
});
static HOLDER: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"card ?holder|holder ?name|name ?on ?(the ?)?card|\bcc ?name\b|karteninhaber|titular de (la )?tarjeta|titular do cart[aã]o|titulaire de (la )?carte|titolare (della )?carta|posiadacz karty|владел[еь]ц карты|имя (на|владельца) карты|カード名義")
});
static CODE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"\b(cvc|cvv|cvn|csc|cvc2|cvv2)\b|security ?code|card ?code|card ?verification|kartenprüfnummer|prüfnummer|sicherheitscode|c[oó]digo de seguridad|cryptogramme|c[oó]digo de seguran[cç]a|codice di sicurezza|kod zabezpieczaj|код безопасности|セキュリティコード")
});
static EXPIRY: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"expir|\bexp\b|valid ?(thru|through|until|till)|ablauf|gültig|caducidad|vencimiento|validade|scadenza|ważn|срок действия|действует до|有効期限")
});
static CARD_CONTEXT: LazyLock<Regex> = LazyLock::new(|| pattern(r"\bcc\b|card|karte|tarjeta|cart[aãe]|karty|карт|カード"));
static MONTH: LazyLock<Regex> = LazyLock::new(|| pattern(r"\b(month|mm|monat|mes|mois|mese|miesi[aą]c)\b|месяц|\bмм\b|月"));
static YEAR: LazyLock<Regex> = LazyLock::new(|| pattern(r"\b(year|yy|yyyy|jahr|jj|jjjj|a[nñ]o|aa|aaaa|ann[eé]e|anno|rok|rr|rrrr)\b|год|\bгг(гг)?\b|年"));
static FULL_YEAR: LazyLock<Regex> = LazyLock::new(|| pattern(r"yyyy|jjjj|aaaa|rrrr|гггг"));
static SHORT_YEAR: LazyLock<Regex> = LazyLock::new(|| pattern(r"\b(yy|jj|aa|rr|гг)\b"));
static POSTAL: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"\bzip\b|zip ?code|postal|post ?code|postleitzahl|\bplz\b|code postal|c[oó]digo postal|\bcep\b|\bcap\b|kod pocztowy|почтовый индекс|\bиндекс\b|郵便番号")
});
static CITY: LazyLock<Regex> = LazyLock::new(|| pattern(r"\bcity\b|\btown\b|\bstadt\b|\bort\b|\bville\b|ciudad|città|citta|miasto|cidade|город|населённый пункт|市区町村"));
static REGION: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"\bstate\b|province|\bregion\b|county|bundesland|provincia|\bestado\b|województwo|regione|область|регион|край|都道府県")
});
static COUNTRY: LazyLock<Regex> = LazyLock::new(|| pattern(r"country|\bland\b|\bpays\b|pa[ií]s|paese|\bkraj\b|страна|国"));
static LINE2: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"address ?(line)? ?2|\baddr2\b|\bapt\b|apartment|\bsuite\b|\bunit\b|adresszusatz|compl[eé]ment|piso|interno|mieszkani|квартир|офис|建物名")
});
static LINE1: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"address|street|\baddr1?\b|stra(ß|ss)e|adresse|direcci[oó]n|indirizzo|\badres\b|\bulica\b|endere[cç]o|улица|адрес|住所|番地")
});
static PHONE: LazyLock<Regex> = LazyLock::new(|| pattern(r"phone|\btel\b|telefon|téléphone|tel[eé]fono|telefone|mobile|\bmobil\b|celular|cellulare|телефон|電話"));
static EMAIL: LazyLock<Regex> = LazyLock::new(|| pattern(r"e ?mail|correo|courriel|почта|メール"));
static NAME: LazyLock<Regex> = LazyLock::new(|| pattern(r"full ?name|\bname\b|\bnom\b|nombre|\bnome\b|imi[eę]|имя|фио|氏名|名前"));
static MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];

fn words(field: &Field) -> String {
    let raw = field.words();
    raw.chars().map(|character| if character.is_alphanumeric() { character } else { ' ' }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

fn tokens(field: &Field) -> Vec<String> {
    field.autocomplete()
}

fn hinted(tokens: &[String]) -> Option<Part> {
    tokens.iter().find_map(|token| match token.as_str() {
        "cc-number" => Some(Part::Number),
        "cc-csc" => Some(Part::Code),
        "cc-exp" => Some(Part::Expiry),
        "cc-exp-month" => Some(Part::Month),
        "cc-exp-year" => Some(Part::Year),
        "cc-name" | "cc-given-name" => Some(Part::Holder),
        "name" => Some(Part::Name),
        "email" => Some(Part::Email),
        "tel" | "tel-national" => Some(Part::Phone),
        "address-line1" | "street-address" => Some(Part::Line1),
        "address-line2" => Some(Part::Line2),
        "address-level2" => Some(Part::City),
        "address-level1" => Some(Part::Region),
        "postal-code" => Some(Part::Postal),
        "country" | "country-name" => Some(Part::Country),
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

fn worded_billing(field: &Field, words: &str) -> Option<Part> {
    let html_type = field.html_type();
    if html_type == "email" || EMAIL.is_match(words) {
        Some(Part::Email)
    } else if html_type == "tel" || field.kind == FieldKind::Phone || PHONE.is_match(words) {
        Some(Part::Phone)
    } else if POSTAL.is_match(words) {
        Some(Part::Postal)
    } else if COUNTRY.is_match(words) {
        Some(Part::Country)
    } else if REGION.is_match(words) {
        Some(Part::Region)
    } else if CITY.is_match(words) {
        Some(Part::City)
    } else if LINE2.is_match(words) {
        Some(Part::Line2)
    } else if LINE1.is_match(words) {
        Some(Part::Line1)
    } else if NAME.is_match(words) {
        Some(Part::Name)
    } else {
        None
    }
}

pub fn classify(fields: &[Field]) -> Vec<Option<Part>> {
    let hinted: Vec<Option<Part>> = fields.iter().map(|field| hinted(&tokens(field))).collect();
    let worded: Vec<Option<Part>> = fields.iter().map(|field| worded_card(&words(field))).collect();
    let hinted_card = hinted.iter().flatten().any(|part| part.card());
    let worded_card = worded.contains(&Some(Part::Number))
        && worded.iter().flatten().any(|part| matches!(part, Part::Code | Part::Expiry | Part::Month | Part::Year));
    let card_form = hinted_card || worded_card;
    fields
        .iter()
        .enumerate()
        .map(|(index, field)| {
            if !field.visible {
                return None;
            }
            let billing = tokens(field).iter().any(|token| token == "billing");
            let card = hinted[index].filter(|part| part.card()).or(worded[index].filter(|_| card_form));
            if card.is_some() {
                return card;
            }
            if !card_form && !billing {
                return None;
            }
            hinted[index].or_else(|| worded_billing(field, &words(field)))
        })
        .collect()
}

fn layout(part: Part, field: &Field) -> ExpiryLayout {
    let words = words(field);
    match part {
        Part::Month => ExpiryLayout::Month,
        Part::Year if field.max_length == 2 || (SHORT_YEAR.is_match(&words) && !FULL_YEAR.is_match(&words)) => ExpiryLayout::Year,
        Part::Year => ExpiryLayout::FullYear,
        _ if field.max_length != 4 && FULL_YEAR.is_match(&words) => ExpiryLayout::MonthFullYear,
        _ => ExpiryLayout::MonthYear,
    }
}

fn present(value: &Option<String>) -> Option<&str> {
    value.as_deref().map(str::trim).filter(|value| !value.is_empty())
}

pub fn value(part: Part, field: &Field, choices: &[Choice], card: &Card) -> Option<Filled> {
    if field.html_type() == "select" {
        return option(part, choices, card).map(Filled::Option);
    }
    let expiry = || present(&card.expiry).and_then(Expiry::parse);
    let text = match part {
        Part::Number => present(&card.number).map(|number| number.chars().filter(char::is_ascii_digit).collect()),
        Part::Holder => present(&card.holder).map(str::to_owned),
        Part::Code => present(&card.code).map(str::to_owned),
        Part::Expiry | Part::Month | Part::Year => {
            let rendered = expiry()?.render(layout(part, field));
            Some(if part == Part::Expiry && field.max_length == 4 { rendered.replace('/', "") } else { rendered })
        }
        Part::Name => present(&card.name).or(present(&card.holder)).map(str::to_owned),
        Part::Email => present(&card.email).map(str::to_owned),
        Part::Phone => present(&card.phone).map(str::to_owned),
        Part::Line1 => present(&card.line1).map(str::to_owned),
        Part::Line2 => present(&card.line2).map(str::to_owned),
        Part::City => present(&card.city).map(str::to_owned),
        Part::Region => present(&card.region).map(str::to_owned),
        Part::Postal => present(&card.postal).map(str::to_owned),
        Part::Country => present(&card.country).map(str::to_owned),
    };
    text.map(Filled::Text)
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
        let parts = classify(&fields);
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
        assert_eq!(classify(&fields), [Some(Part::Number), Some(Part::Month), Some(Part::Year), Some(Part::Code), Some(Part::Postal), Some(Part::City)]);
        let russian = [field("text", "", "Номер карты", ""), field("text", "", "Срок действия", ""), field("text", "", "CVV", "")];
        assert_eq!(classify(&russian), [Some(Part::Number), Some(Part::Expiry), Some(Part::Code)]);
    }

    #[test]
    fn an_address_form_without_a_card_is_left_alone() {
        let shipping = [field("text", "name", "Full name", "name"), field("text", "address", "Street address", "address-line1"), field("text", "zip", "ZIP code", "postal-code")];
        assert_eq!(classify(&shipping), [None, None, None]);
        let newsletter = [field("email", "email", "Your email", "email")];
        assert_eq!(classify(&newsletter), [None]);
        let gift = [field("text", "code", "Gift card number", "")];
        assert_eq!(classify(&gift), [None], "a card number without an expiry or a code is not a payment form");
        let billing_step = [field("text", "zip", "ZIP", "billing postal-code"), field("text", "city", "City", "billing address-level2")];
        assert_eq!(classify(&billing_step), [Some(Part::Postal), Some(Part::City)], "a billing section is filled from a card");
    }

    #[test]
    fn values_take_the_shape_of_their_field() {
        let card = card();
        let text = |part, field: Field| value(part, &field, &[], &card);
        assert_eq!(text(Part::Number, field("text", "cc", "", "cc-number")), Some(Filled::Text("4111111111111111".into())));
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
        assert_eq!(value(Part::Month, &select, &months, &card), Some(Filled::Option(2)));
        let named = choices(&[("", "Month"), ("jan", "January"), ("aug", "August")]);
        assert_eq!(value(Part::Month, &select, &named, &card), Some(Filled::Option(2)));
        let years = choices(&[("", "Year"), ("28", "2028"), ("29", "2029")]);
        assert_eq!(value(Part::Year, &select, &years, &card), Some(Filled::Option(2)));
        let countries = choices(&[("", "Country"), ("FR", "France"), ("DE", "Germany")]);
        assert_eq!(value(Part::Country, &select, &countries, &card), Some(Filled::Option(2)));
        let by_name = Card { country: Some("germany".into()), ..card.clone() };
        assert_eq!(value(Part::Country, &select, &countries, &by_name), Some(Filled::Option(2)));
        assert_eq!(value(Part::Country, &select, &choices(&[("US", "United States")]), &card), None);
    }
}
