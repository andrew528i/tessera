#![no_main]

use arbitrary::{Result as ArbitraryResult, Unstructured};
use libfuzzer_sys::fuzz_target;
use tessera_core::browser;
use tessera_core::checkout::{self, Card, Choice, Filled};
use tessera_core::form::{Field, FieldKind, Input};

const WORDS: &[&str] = &[
    "", "Email", "Email or phone", "Username", "Password", "Card number", "Kartennummer", "Номер карты", "MM / YY", "MM/YYYY", "Gültig bis Monat",
    "Jahr", "CVC", "Prüfnummer", "Name on card", "ZIP", "PLZ", "Country", "Страна", "City", "Street address", "Apt", "State", "Phone", "One-time code",
    "account_name_text_field", "loginfmt", "identifier", "Search", "Subscribe", "Gift card number", "😀😀😀", "ﬁ", "İ",
];
const TOKENS: &[&str] = &[
    "", "username", "webauthn", "current-password", "new-password", "one-time-code", "email", "tel", "name", "cc-number", "cc-exp", "cc-exp-month",
    "cc-exp-year", "cc-csc", "cc-name", "billing postal-code", "billing country", "shipping address-line1", "address-level1", "address-level2", "off",
];
const TYPES: &[&str] = &["", "text", "email", "password", "tel", "number", "select", "date", "search"];
const SCREENS: &[&str] = &["", "Sign in", "Create account", "Checkout", "Kasse", "Two-factor authentication", "Welcome", "Войти"];
const BUTTONS: &[&str] = &["", "Next", "Continue", "Sign in", "Pay", "Subscribe", "Search", "Weiter", "Далее"];

fn text(u: &mut Unstructured<'_>, pool: &[&str]) -> ArbitraryResult<String> {
    if u.ratio(3, 4)? {
        return Ok((*u.choose(pool)?).to_owned());
    }
    let length = u.int_in_range(0..=64)?;
    Ok(String::from_utf8_lossy(u.bytes(length)?).into_owned())
}

fn maybe(u: &mut Unstructured<'_>, pool: &[&str]) -> ArbitraryResult<Option<String>> {
    if u.ratio(1, 3)? { Ok(None) } else { Ok(Some(text(u, pool)?)) }
}

fn field(u: &mut Unstructured<'_>, index: usize) -> ArbitraryResult<Field> {
    let html_type = text(u, TYPES)?;
    Ok(Field {
        key: index.to_string(),
        name: maybe(u, WORDS)?,
        html_id: maybe(u, WORDS)?,
        placeholder: maybe(u, WORDS)?,
        aria_label: maybe(u, WORDS)?,
        html_label: maybe(u, WORDS)?,
        title: maybe(u, WORDS)?,
        autocomplete: text(u, TOKENS)?,
        masked: html_type == "password",
        kind: *u.choose(&[FieldKind::Text, FieldKind::Number, FieldKind::Phone, FieldKind::DateTime])?,
        html_type,
        inputmode: text(u, &["", "numeric", "email"])?,
        max_length: *u.choose(&[-1, 1, 2, 4, 5, 6, 7, 19, 1000])?,
        visible: u.ratio(9, 10)?,
        web: true,
        focused: u.ratio(1, 8)?,
        ..Field::default()
    })
}

fn choices(u: &mut Unstructured<'_>) -> ArbitraryResult<Vec<Choice>> {
    let count = u.int_in_range(0..=20)?;
    (0..count)
        .map(|_| Ok(Choice { value: text(u, &["", "1", "08", "8", "29", "2029", "DE", "Germany", "aug"])?, text: text(u, &["", "August", "08 - August", "2029", "Germany", "Deutschland"])? }))
        .collect()
}

fn run(u: &mut Unstructured<'_>) -> ArbitraryResult<()> {
    let count = u.int_in_range(0..=24)?;
    let fields = (0..count).map(|index| field(u, index)).collect::<ArbitraryResult<Vec<_>>>()?;
    let groups = (0..count).map(|_| u.int_in_range(-1..=3)).collect::<ArbitraryResult<Vec<i32>>>()?;
    let buttons = (0..u.int_in_range(0..=3)?).map(|group| Ok((group, text(u, BUTTONS)?))).collect::<ArbitraryResult<Vec<_>>>()?;
    let input = Input { fields, screen: text(u, SCREENS)?, buttons: text(u, BUTTONS)?, manual: true, ..Input::default() };
    let roles = browser::judge(&input, &groups, &buttons, &[]);
    assert_eq!(roles.len(), count);
    let card = Card {
        number: maybe(u, &["4111 1111 1111 1111", "4111-1111", ""])?,
        holder: maybe(u, &["Alex Doe", ""])?,
        expiry: maybe(u, &["08/29", "8/2029", "0829", "13/99", "00/00", "", "ab/cd"])?,
        code: maybe(u, &["123", ""])?,
        country: maybe(u, &["DE", "Germany", ""])?,
        region: maybe(u, &["Berlin", ""])?,
        ..Card::default()
    };
    for (index, part) in checkout::classify(&input.fields, &[]).into_iter().enumerate() {
        if let Some(part) = part {
            let offered = choices(u)?;
            if let Some(Filled::Option(chosen)) = checkout::value(part, &input.fields[index], &offered, &card) {
                assert!(chosen < offered.len());
            }
        }
    }
    Ok(())
}

fuzz_target!(|data: &[u8]| {
    let mut u = Unstructured::new(data);
    let _ = run(&mut u);
});
