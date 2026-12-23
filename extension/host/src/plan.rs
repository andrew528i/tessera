use tessera_core::browser::{self, Role};
use tessera_core::checkout::{self, Card, Filled};

use crate::message::Page;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct LoginTargets {
    pub username: Option<usize>,
    pub password: Option<usize>,
    pub code: Option<usize>,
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
    let first = |role: Role| (0..roles.len()).find(|index| page.groups[*index] == group && roles[*index] == Some(role));
    LoginTargets { username: first(Role::Username), password: first(Role::Password), code: first(Role::Code), reason: None }
}

pub fn card_values(page: &Page, roles: &[Option<Role>], anchor: Option<usize>, card: &Card) -> Vec<(usize, &'static str, String)> {
    let paying = |role: Role| matches!(role, Role::Card(_));
    let Some(group) = group(page, roles, anchor, paying, &[]) else {
        return Vec::new();
    };
    (0..roles.len())
        .filter(|index| page.groups[*index] == group)
        .filter_map(|index| match roles[index] {
            Some(Role::Card(part)) => match checkout::value(part, &page.input.fields[index], &page.choices[index], card)? {
                Filled::Text(text) => Some((index, "text", text)),
                Filled::Option(option) => Some((index, "select", option.to_string())),
            },
            _ => None,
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
        assert_eq!(targets, LoginTargets { username: Some(1), password: Some(2), code: None, reason: None });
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
        assert_eq!(login_targets(&code, &roles_of, Some(0)), LoginTargets { code: Some(0), ..LoginTargets::default() });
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
        let shown: Vec<(usize, &str, &str)> = values.iter().map(|(index, kind, value)| (*index, *kind, value.as_str())).collect();
        assert_eq!(shown, [(1, "text", "4111111111111111"), (2, "select", "2"), (3, "select", "0"), (4, "text", "123"), (5, "text", "10115"), (6, "select", "1")]);
        assert!(card_values(&checkout, &roles_of, Some(0), &card).len() == values.len(), "a click in the search box still finds the payment form");
    }
}
