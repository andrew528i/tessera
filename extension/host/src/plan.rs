use tessera_core::browser::{self, Role};
use tessera_core::checkout::{self, Around, Card, Filled, Part, Phone};
use tessera_core::form;

use crate::message::Page;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct LoginTargets {
    pub username: Option<usize>,
    pub password: Option<usize>,
    pub codes: Vec<usize>,
    pub reason: Option<&'static str>,
}

pub fn roles(page: &Page) -> Vec<Option<Role>> {
    browser::judge(&page.input, &page.groups, &page.buttons, &page.sections)
}

fn group(page: &Page, roles: &[Option<Role>], anchor: Option<usize>, wanted: fn(Role) -> bool, order: &[Role]) -> Option<i32> {
    anchor
        .filter(|index| roles[*index].is_some_and(wanted))
        .or_else(|| order.iter().find_map(|role| roles.iter().position(|found| *found == Some(*role))))
        .or_else(|| roles.iter().position(|found| found.is_some_and(wanted)))
        .map(|index| page.groups[index])
}

pub fn login_targets(page: &Page, roles: &[Option<Role>], anchor: Option<usize>) -> LoginTargets {
    let Some(group) = group(page, roles, anchor, Role::login, &[Role::Password, Role::Username, Role::Code]) else {
        let reason = if roles.contains(&Some(Role::NewPassword)) { "signup" } else { "no_form" };
        return LoginTargets { reason: Some(reason), ..LoginTargets::default() };
    };
    let all = |role: Role| (0..roles.len()).filter(|index| page.groups[*index] == group && roles[*index] == Some(role)).collect::<Vec<_>>();
    LoginTargets { username: all(Role::Username).first().copied(), password: all(Role::Password).first().copied(), codes: all(Role::Code), reason: None }
}

pub fn sure_code(page: &Page, roles: &[Option<Role>]) -> bool {
    let codes: Vec<usize> = (0..roles.len()).filter(|index| roles[*index] == Some(Role::Code)).collect();
    !codes.is_empty() && roles.iter().flatten().all(|role| *role == Role::Code) && form::classify(&page.input).certain_codes() == codes
}

pub struct CardValue {
    pub index: usize,
    pub role: &'static str,
    pub kind: &'static str,
    pub value: String,
    pub prefix: Option<String>,
    pub first: bool,
    pub code: Option<String>,
    pub national: Option<String>,
}

pub fn card_values(page: &Page, roles: &[Option<Role>], anchor: Option<usize>, card: &Card) -> Vec<CardValue> {
    let paying = |role: Role| matches!(role, Role::Card(_));
    let Some(group) = group(page, roles, anchor, paying, &[]) else {
        return Vec::new();
    };
    let members: Vec<usize> = (0..roles.len()).filter(|index| page.groups[*index] == group).collect();
    let code_field = members.iter().any(|index| roles[*index] == Some(Role::Card(Part::PhoneCode)));
    let country = members.iter().find_map(|index| {
        let chosen = page.choices[*index].get(page.selected[*index]?).filter(|_| roles[*index] == Some(Role::Card(Part::Country)))?;
        Some(if checkout::country_dial(&chosen.value).is_some() { chosen.value.clone() } else { chosen.text.clone() })
    });
    let parts = checkout::phone_parts(card);
    members
        .into_iter()
        .filter_map(|index| {
            let Some(Role::Card(part)) = roles[index] else {
                return None;
            };
            let (dial, beside) = page.dials[index].as_ref().map_or((None, false), |(dial, beside)| (Some(dial.as_str()), *beside));
            let described = &page.input.fields[index];
            let hints: Vec<String> = page.hints[index]
                .iter()
                .cloned()
                .chain([&described.placeholder, &described.title, &described.aria_label, &described.html_label].into_iter().flatten().cloned())
                .collect();
            let phone = Phone { autocomplete: &described.autocomplete, hints: &hints, max_length: described.max_length, country: country.as_deref() };
            let around = Around { dial, keep_dial: false, code_field, phone };
            let (kind, value) = match checkout::value(part, &page.input.fields[index], &page.choices[index], card, &around)? {
                Filled::Text(text) => ("text", text),
                Filled::Option(option) => ("select", option.to_string()),
            };
            let prefix = dial.filter(|_| !beside && part == Part::Phone && kind == "text" && !value.trim_start().starts_with('+')).map(str::to_owned);
            let first = kind == "select" && matches!(part, Part::Country | Part::Region | Part::PhoneCode);
            let (code, national) = match (&parts, part == Part::Phone && kind == "text") {
                (Some((code, national)), true) => (Some(code.clone()), Some(national.clone())),
                _ => (None, None),
            };
            Some(CardValue { index, role: Role::Card(part).name(), kind, value, prefix, first, code, national })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{Command, parse};

    fn page(fields: &str, screen: &str, buttons: &str) -> Page {
        page_with(fields, screen, buttons, "[]")
    }

    fn page_with(fields: &str, screen: &str, buttons: &str, forms: &str) -> Page {
        let body = format!(
            r#"{{"op":"judge","origin":"https://example.com","form":{{"fields":{fields},"screen":"{screen}","buttons":"{buttons}","forms":{forms}}}}}"#
        );
        match parse(body.as_bytes()) {
            Ok(Command::Judge { page, .. }) => page,
            other => panic!("not a page: {other:?}"),
        }
    }

    #[test]
    fn a_login_fills_only_the_form_it_was_asked_for() {
        let page = page_with(
            r#"[{"type":"email","name":"newsletter","autocomplete":"email","group":0},{"type":"text","name":"login","autocomplete":"username","group":1},{"type":"password","name":"password","autocomplete":"current-password","group":1}]"#,
            "Sign in",
            "Subscribe Sign in",
            r#"[{"group":0,"buttons":"Subscribe"},{"group":1,"buttons":"Sign in"}]"#,
        );
        assert_eq!(roles(&page)[0], None, "the newsletter box next to the login form is not a login field");
        let roles = roles(&page);
        let targets = login_targets(&page, &roles, Some(2));
        assert_eq!(targets, LoginTargets { username: Some(1), password: Some(2), codes: Vec::new(), reason: None });
        assert_eq!(login_targets(&page, &roles, None), targets, "the popup picks the form with the password");
        assert_eq!(login_targets(&page, &roles, Some(0)), targets, "an anchor outside a login form falls back to the login form");
    }

    #[test]
    fn a_password_step_and_a_code_step_are_filled_on_their_own() {
        let password = page(r#"[{"type":"password","name":"Passwd","autocomplete":"current-password"}]"#, "Welcome", "Next");
        let roles_of = roles(&password);
        assert_eq!(login_targets(&password, &roles_of, Some(0)), LoginTargets { password: Some(0), ..LoginTargets::default() });
        let code = page(r#"[{"type":"text","name":"otp","autocomplete":"one-time-code","max_length":6}]"#, "Two-step verification", "Verify");
        let roles_of = roles(&code);
        assert_eq!(login_targets(&code, &roles_of, Some(0)), LoginTargets { codes: vec![0], ..LoginTargets::default() });
    }

    #[test]
    fn only_a_certain_code_step_is_filled_without_asking() {
        let code = page(r#"[{"type":"text","name":"otp","autocomplete":"one-time-code","max_length":6}]"#, "Two-step verification", "Verify");
        assert!(sure_code(&code, &roles(&code)));
        let boxes = page(&format!("[{}]", (0..6).map(|index| format!(r#"{{"type":"text","name":"digit{index}","aria_label":"Digit {}","inputmode":"numeric","max_length":1,"group":0,"focused":{}}}"#, index + 1, index == 0)).collect::<Vec<_>>().join(",")), "Two-step verification Two-step verification", "Verify");
        let roles_of = roles(&boxes);
        assert!(sure_code(&boxes, &roles_of));
        assert_eq!(login_targets(&boxes, &roles_of, Some(2)).codes, (0..6).collect::<Vec<_>>());
        let bare = page(r#"[{"type":"number","name":"field8","max_length":6}]"#, "Two-step verification", "Verify");
        assert!(roles(&bare).contains(&Some(Role::Code)) && !sure_code(&bare, &roles(&bare)), "a bare number is offered in the menu, never filled by itself");
        let mixed = page(r#"[{"type":"text","autocomplete":"username"},{"type":"text","name":"otp","autocomplete":"one-time-code","max_length":6}]"#, "Sign in", "Sign in");
        assert!(!sure_code(&mixed, &roles(&mixed)), "a page that still asks for the login is not a code step");
    }

    #[test]
    fn a_sign_up_form_says_so() {
        let signup = page(r#"[{"type":"password","autocomplete":"new-password","label":"New password"},{"type":"password","autocomplete":"new-password","label":"Confirm password"}]"#, "Create account", "Sign up");
        let roles_of = roles(&signup);
        assert_eq!(login_targets(&signup, &roles_of, None).reason, Some("signup"));
        let search = page(r#"[{"type":"text","name":"q","placeholder":"Search"}]"#, "", "Search");
        let roles_of = roles(&search);
        assert_eq!(login_targets(&search, &roles_of, None).reason, Some("no_form"));
    }

    #[test]
    fn a_card_fills_every_part_of_its_checkout_form_and_nothing_else() {
        let checkout = page(
            r#"[{"type":"text","name":"q","placeholder":"Search","group":0},
                {"type":"text","name":"number","autocomplete":"cc-number","group":1},
                {"type":"select","name":"month","autocomplete":"cc-exp-month","group":1,"options":[{"value":"","text":"Month"},{"value":"1","text":"01"},{"value":"8","text":"08"}]},
                {"type":"select","name":"year","autocomplete":"cc-exp-year","group":1,"options":[{"value":"2029","text":"2029"}]},
                {"type":"text","name":"cvc","autocomplete":"cc-csc","group":1},
                {"type":"text","name":"zip","autocomplete":"billing postal-code","group":1},
                {"type":"select","name":"country","autocomplete":"billing country","group":1,"options":[{"value":"FR","text":"France"},{"value":"DE","text":"Germany"}]}]"#,
            "Checkout",
            "Pay",
        );
        let card = Card {
            number: Some("4111 1111 1111 1111".into()),
            expiry: Some("08/29".into()),
            code: Some("123".into()),
            postal: Some("10115".into()),
            country: Some("Germany".into()),
            ..Card::default()
        };
        let roles_of = roles(&checkout);
        let values = card_values(&checkout, &roles_of, Some(1), &card);
        let shown: Vec<(usize, &str, &str, bool)> = values.iter().map(|found| (found.index, found.kind, found.value.as_str(), found.first)).collect();
        assert_eq!(
            shown,
            [(1, "text", "4111111111111111", false), (2, "select", "2", false), (3, "select", "0", false), (4, "text", "123", false), (5, "text", "10115", false), (6, "select", "1", true)],
            "the country list goes first because changing it can rebuild the form"
        );
        let named: Vec<&str> = values.iter().map(|found| found.role).collect();
        assert_eq!(named, ["card_number", "card_month", "card_year", "card_code", "billing_postal", "billing_country"]);
        assert!(card_values(&checkout, &roles_of, Some(0), &card).len() == values.len(), "a click in the search box still finds the payment form");
    }

    #[test]
    fn split_names_and_a_prefilled_dialling_code_are_filled_once() {
        let checkout = page(
            r#"[{"type":"text","name":"number","autocomplete":"cc-number"},
                {"type":"text","name":"exp","autocomplete":"cc-exp"},
                {"type":"text","name":"cvc","autocomplete":"cc-csc"},
                {"type":"text","label":"First name"},
                {"type":"text","label":"Last name"},
                {"type":"tel","label":"Phone number","dial":"+374 "}]"#,
            "Checkout",
            "Pay",
        );
        let card = Card { name: Some("Anna Petrosyan".into()), phone: Some("+374 91 482 827".into()), ..Card::default() };
        let values = card_values(&checkout, &roles(&checkout), Some(0), &card);
        let shown: Vec<(usize, &str, Option<&str>)> = values.iter().map(|found| (found.index, found.value.as_str(), found.prefix.as_deref())).collect();
        assert_eq!(shown, [(3, "Anna", None), (4, "Petrosyan", None), (5, "91 482 827", Some("+374 "))]);
        let coded = page(
            r#"[{"type":"text","name":"number","autocomplete":"cc-number"},
                {"type":"text","name":"exp","autocomplete":"cc-exp"},
                {"type":"select","label":"Country code","options":[{"value":"1","text":"+1"},{"value":"374","text":"+374"}]},
                {"type":"tel","label":"Phone number"}]"#,
            "Checkout",
            "Pay",
        );
        let values = card_values(&coded, &roles(&coded), Some(0), &card);
        let shown: Vec<(usize, &str, bool)> = values.iter().map(|found| (found.index, found.value.as_str(), found.first)).collect();
        assert_eq!(shown, [(2, "1", true), (3, "91 482 827", false)]);
        let beside = page(
            r#"[{"type":"text","name":"number","autocomplete":"cc-number"},
                {"type":"text","name":"exp","autocomplete":"cc-exp"},
                {"type":"tel","label":"Phone number","dial":"+374","dial_beside":true}]"#,
            "Checkout",
            "Pay",
        );
        let values = card_values(&beside, &roles(&beside), Some(0), &card);
        let shown: Vec<(usize, &str, Option<&str>)> = values.iter().map(|found| (found.index, found.value.as_str(), found.prefix.as_deref())).collect();
        assert_eq!(shown, [(2, "91 482 827", None)], "a code shown beside the field is never typed into it");
        let refused = r#"{"op":"judge","origin":"https://example.com","form":{"fields":[{"dial":"ring me"}]}}"#;
        assert!(parse(refused.as_bytes()).is_err(), "only a dialling code may travel as a field value");
    }

    #[test]
    fn the_page_around_an_empty_phone_field_decides_its_shape() {
        let card = Card { phone: Some("+374 91 482 827".into()), ..Card::default() };
        let phone_of = |extra: &str, country: &str| {
            let checkout = page(
                &format!(
                    r#"[{{"type":"text","name":"number","autocomplete":"cc-number"}},
                        {{"type":"text","name":"exp","autocomplete":"cc-exp"}},
                        {{"type":"select","label":"Country","options":[{{"value":"DE","text":"Germany"}},{{"value":"AM","text":"Armenia"}}],"selected":{country}}},
                        {{"type":"select","label":"Phone type","options":[{{"value":"m","text":"Mobile"}}],"selected":0}},
                        {{"type":"tel","label":"Phone number"{extra}}}]"#
                ),
                "Checkout",
                "Pay",
            );
            let values = card_values(&checkout, &roles(&checkout), Some(0), &card);
            let found = values.into_iter().find(|found| found.index == 4).expect("the phone is filled");
            (found.value, found.code, found.national)
        };
        assert_eq!(phone_of("", "1").0, "91 482 827", "the form's chosen country is the phone's country");
        assert_eq!(phone_of("", "0").0, "+374 91 482 827", "another chosen country keeps the whole number");
        assert_eq!(phone_of(r#","hints":["iti iti--allow-dropdown","+374"]"#, "-1").0, "91 482 827", "a flag next to the field shows the code");
        assert_eq!(phone_of(r#","placeholder":"+374 77 123456""#, "-1").0, "91 482 827", "a placeholder carries the code");
        let (_, code, national) = phone_of("", "-1");
        assert_eq!((code.as_deref(), national.as_deref()), (Some("374"), Some("91 482 827")), "the page can repair a code it doubled itself");
        let too_many = r#"{"op":"judge","origin":"https://example.com","form":{"fields":[{"hints":["1","2","3","4","5","6","7","8","9"]}]}}"#;
        assert!(parse(too_many.as_bytes()).is_err());
    }
}
