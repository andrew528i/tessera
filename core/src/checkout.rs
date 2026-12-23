use std::sync::LazyLock;

use regex::Regex;
use zeroize::Zeroize;

use crate::form::Field;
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Shipping,
    Billing,
}

const SECTION_TEXT: usize = 40;

static NUMBER: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"card.?(number|num|no)(?:[^a-z]|$)|(?:^|[^a-z])cc.?(number|num|no)(?:[^a-z]|$)|(credit|debit).?card|kartennummer|num[eé]ro de (la )?carte|n[uú]mero de (la )?tarjeta|n[uú]mero do cart[aã]o|numero (della |di )?carta|numer karty|номер карты|номер банковской карты|カード番号")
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
static NAME: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"(?:^|[^a-z])name(?:[^a-z]|$)|vollst[aä]ndiger name|nombre completo|nom complet|nome completo|imi[eę] i nazwisko|имя и фамилия|фио|氏名")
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
    } else if NAME.is_match(words) && !PARTIAL_NAME.is_match(words) {
        Some(Part::Name)
    } else {
        None
    }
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

fn card_form(hinted: &[Part], worded: &[Part]) -> bool {
    !hinted.is_empty() || (worded.contains(&Part::Number) && worded.iter().any(|part| matches!(part, Part::Code | Part::Expiry | Part::Month | Part::Year)))
}

pub fn classify(fields: &[Field], sections: &[Option<Section>]) -> Vec<Option<Part>> {
    let mut hinted = Vec::new();
    let mut worded = Vec::new();
    let mut found: Vec<(Option<Part>, Option<Part>, bool)> = Vec::with_capacity(fields.len());
    for (index, field) in fields.iter().enumerate() {
        if !field.visible {
            found.push((None, None, false));
            continue;
        }
        let tokens = tokens(field);
        let words = field.words();
        let card = hinted_card(&tokens).inspect(|part| hinted.push(*part)).or_else(|| worded_card(&words).inspect(|part| worded.push(*part)));
        let section = sections.get(index).copied().flatten();
        let billing = if card.is_none() && !shipping(&tokens, &words, section) {
            hinted_billing(&tokens).or_else(|| worded_billing(&words)).or_else(|| typed_billing(field))
        } else {
            None
        };
        let marked = billing.is_some() && hinted_billing(&tokens).is_some() && tokens.iter().any(|token| token == "billing");
        found.push((card, billing, marked));
    }
    let card_form = card_form(&hinted, &worded);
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
            let rendered = expiry()?.render(layout(part, field)?);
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
            ("name", Part::Name),
            ("postal address", Part::Line1),
            ("adresse postale", Part::Line1),
            ("dirección postal", Part::Line1),
            ("postal code", Part::Postal),
            ("nom complet", Part::Name),
        ] {
            assert_eq!(worded_billing(words), Some(part), "{words}");
        }
        for words in ["first name", "username", "port", "shortcut", "message", "country code", "phone prefix", "nom", "nombre", "prénom"] {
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
}
