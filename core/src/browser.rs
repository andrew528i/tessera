use std::sync::LazyLock;

use regex::Regex;

use crate::checkout::{self, Part, Section};
use crate::form::{self, Input, Screen};

static ONWARD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(next|continue|sign in|log in|login|log on|weiter|anmelden|suivant|continuer|connexion|siguiente|continuar|avanti|continua|accedi|dalej|zaloguj|pr[oó]ximo|entrar)\b|далее|продолжить|войти|iniciar sesi[oó]n|次へ|続行|ログイン")
        .expect("a valid pattern")
});

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Username,
    Password,
    NewPassword,
    Code,
    Card(Part),
}

impl Role {
    pub fn name(self) -> &'static str {
        match self {
            Self::Username => "username",
            Self::Password => "password",
            Self::NewPassword => "new_password",
            Self::Code => "code",
            Self::Card(Part::Number) => "card_number",
            Self::Card(Part::Holder) => "card_holder",
            Self::Card(Part::Code) => "card_code",
            Self::Card(Part::Expiry) => "card_expiry",
            Self::Card(Part::Month) => "card_month",
            Self::Card(Part::Year) => "card_year",
            Self::Card(Part::Name) => "billing_name",
            Self::Card(Part::GivenName) => "billing_given_name",
            Self::Card(Part::FamilyName) => "billing_family_name",
            Self::Card(Part::Email) => "billing_email",
            Self::Card(Part::Phone) => "billing_phone",
            Self::Card(Part::PhoneCode) => "billing_phone_code",
            Self::Card(Part::Line1) => "billing_line1",
            Self::Card(Part::Line2) => "billing_line2",
            Self::Card(Part::City) => "billing_city",
            Self::Card(Part::Region) => "billing_region",
            Self::Card(Part::Postal) => "billing_postal",
            Self::Card(Part::Country) => "billing_country",
        }
    }

    pub fn login(self) -> bool {
        matches!(self, Self::Username | Self::Password | Self::Code)
    }
}

pub fn judge(input: &Input, groups: &[i32], buttons: &[(i32, String)], sections: &[Option<Section>]) -> Vec<Option<Role>> {
    judge_with_sign_ups(input, groups, buttons, sections).0
}

pub fn judge_with_sign_ups(input: &Input, groups: &[i32], buttons: &[(i32, String)], sections: &[Option<Section>]) -> (Vec<Option<Role>>, Vec<usize>) {
    let mut roles = vec![None; input.fields.len()];
    let mut sign_ups = Vec::new();
    let mut seen: Vec<i32> = Vec::new();
    for group in groups.iter().copied() {
        if seen.contains(&group) {
            continue;
        }
        seen.push(group);
        let members: Vec<usize> = (0..input.fields.len()).filter(|index| groups.get(*index) == Some(&group)).collect();
        let own = buttons.iter().find(|(owner, _)| *owner == group).map(|(_, text)| text.as_str());
        let (judged, sign_up) = judge_group(input, &members, own, sections);
        for (index, role) in members.iter().copied().zip(judged) {
            roles[index] = role;
        }
        sign_ups.extend(sign_up.map(|index| members[index]));
    }
    (roles, sign_ups)
}

fn judge_group(input: &Input, members: &[usize], buttons: Option<&str>, sections: &[Option<Section>]) -> (Vec<Option<Role>>, Option<usize>) {
    let fields: Vec<form::Field> = members.iter().map(|index| input.fields[*index].clone()).collect();
    let placed: Vec<Option<Section>> = members.iter().map(|index| sections.get(*index).copied().flatten()).collect();
    let mut roles: Vec<Option<Role>> = checkout::classify(&fields, &placed).into_iter().map(|part| part.map(Role::Card)).collect();
    if roles.iter().flatten().any(|role| matches!(role, Role::Card(part) if part.card())) {
        return (roles, None);
    }
    let typed: Vec<usize> = (0..fields.len()).filter(|index| fields[*index].html_type() != "select").collect();
    let buttons = buttons.unwrap_or(&input.buttons).to_lowercase();
    let login_input = Input { fields: typed.iter().map(|index| fields[*index].clone()).collect(), buttons: buttons.clone(), ..input.clone() };
    let verdict = form::classify(&login_input);
    let current: Vec<usize> = verdict.passwords.iter().copied().filter(|index| !verdict.fresh.contains(index)).collect();
    for index in &verdict.passwords {
        roles[typed[*index]] = Some(if verdict.fresh.contains(index) { Role::NewPassword } else { Role::Password });
    }
    for index in &verdict.codes {
        roles[typed[*index]] = Some(Role::Code);
    }
    if let Some(index) = verdict.login {
        let field = &login_input.fields[index];
        let signs_in = !current.is_empty()
            || (verdict.screen == Screen::Signin && (ONWARD.is_match(&buttons) || input.phone_logins))
            || field.explicit_username()
            || field.autocomplete().iter().any(|token| token == "username" || token == "webauthn");
        let signs_up = !verdict.passwords.is_empty() && current.is_empty();
        if signs_in && !signs_up {
            roles[typed[index]] = Some(Role::Username);
        } else if signs_up {
            return (roles, Some(typed[index]));
        }
    }
    (roles, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::form::{Field, FieldKind};

    #[derive(Default)]
    struct Spec {
        html_type: &'static str,
        name: &'static str,
        id: &'static str,
        label: &'static str,
        placeholder: &'static str,
        autocomplete: &'static str,
        max_length: i32,
    }

    fn field(spec: Spec) -> Field {
        let present = |text: &str| Some(text.to_owned()).filter(|text| !text.is_empty());
        Field {
            html_type: spec.html_type.into(),
            name: present(spec.name),
            html_id: present(spec.id),
            html_label: present(spec.label),
            placeholder: present(spec.placeholder),
            autocomplete: spec.autocomplete.into(),
            kind: match spec.html_type {
                "tel" => FieldKind::Phone,
                "number" => FieldKind::Number,
                _ => FieldKind::Text,
            },
            masked: spec.html_type == "password",
            max_length: if spec.max_length == 0 { -1 } else { spec.max_length },
            visible: true,
            web: true,
            ..Field::default()
        }
    }

    fn page(screen: &str, buttons: &str, fields: Vec<Spec>) -> Vec<Option<&'static str>> {
        let count = fields.len();
        let input = Input { fields: fields.into_iter().map(field).collect(), screen: screen.into(), buttons: buttons.into(), manual: true, ..Input::default() };
        judge(&input, &vec![0; count], &[], &[]).into_iter().map(|role| role.map(Role::name)).collect()
    }

    fn spec(html_type: &'static str, name: &'static str, label: &'static str, autocomplete: &'static str) -> Spec {
        Spec { html_type, name, label, autocomplete, ..Spec::default() }
    }

    #[test]
    fn sign_in_forms_of_real_sites_get_their_roles() {
        let github = page("Sign in to GitHub", "Sign in", vec![spec("text", "login", "Username or email address", "username"), spec("password", "password", "Password", "current-password")]);
        assert_eq!(github, [Some("username"), Some("password")]);
        let google_first = page("Sign in Use your Google Account", "Next", vec![Spec { html_type: "email", name: "identifier", id: "identifierId", label: "Email or phone", autocomplete: "username webauthn", ..Spec::default() }]);
        assert_eq!(google_first, [Some("username")]);
        let google_second = page("Welcome", "Next", vec![spec("password", "Passwd", "Enter your password", "current-password")]);
        assert_eq!(google_second, [Some("password")]);
        let microsoft_first = page("Sign in", "Next", vec![Spec { html_type: "email", name: "loginfmt", label: "Email, phone, or Skype", ..Spec::default() }]);
        assert_eq!(microsoft_first, [Some("username")]);
        let apple = page("Sign in with Apple Account", "Continue", vec![Spec { html_type: "text", id: "account_name_text_field", label: "Email or Phone Number", autocomplete: "off", ..Spec::default() }, spec("password", "", "Password", "off")]);
        assert_eq!(apple, [Some("username"), Some("password")]);
        let bank = page("Online banking", "Log on", vec![Spec { html_type: "text", name: "userId", placeholder: "User ID", autocomplete: "off", ..Spec::default() }, Spec { html_type: "password", name: "pin", placeholder: "Password", autocomplete: "off", ..Spec::default() }]);
        assert_eq!(bank, [Some("username"), Some("password")]);
        let toggled = page("Log in", "Log in", vec![spec("email", "email", "Email", "email"), spec("text", "password", "Password", "current-password")]);
        assert_eq!(toggled[0], Some("username"), "a password shown in clear text still leaves the login field recognised");
    }

    #[test]
    fn two_factor_screens_ask_for_a_code() {
        let code = page("Two-factor authentication", "Verify", vec![Spec { html_type: "text", name: "app_otp", label: "Authentication code", autocomplete: "one-time-code", max_length: 6, ..Spec::default() }]);
        assert_eq!(code, [Some("code")]);
    }

    #[test]
    fn sign_up_and_change_forms_get_no_saved_password() {
        let signup = page("Create your account", "Sign up", vec![spec("email", "email", "Email", "email"), spec("password", "password", "Password", "new-password"), spec("password", "confirm", "Confirm password", "new-password")]);
        assert_eq!(signup, [None, Some("new_password"), Some("new_password")]);
        let fields = [spec("email", "email", "Email", "email"), spec("password", "password", "Password", "new-password"), spec("password", "confirm", "Confirm password", "new-password")];
        let input = Input { fields: fields.into_iter().map(field).collect(), screen: "Create your account".into(), buttons: "Sign up".into(), ..Input::default() };
        assert_eq!(judge_with_sign_ups(&input, &[0, 0, 0], &[], &[]).1, [0], "the sign-up names its new login so it can be saved, without offering saved ones");
        let change = page("Change password", "Update password", vec![spec("password", "old", "Current password", "current-password"), spec("password", "new", "New password", "new-password")]);
        assert_eq!(change, [Some("password"), Some("new_password")]);
    }

    #[test]
    fn search_comment_newsletter_and_chat_fields_get_nothing() {
        assert_eq!(page("Shop", "Search", vec![spec("text", "q", "Search products", "off")]), [None]);
        assert_eq!(page("Stay in touch", "Subscribe", vec![spec("email", "email", "Your email address", "email")]), [None]);
        assert_eq!(page("Contact us", "Send", vec![spec("text", "name", "Your name", "name"), spec("email", "email", "Email", "email"), spec("text", "subject", "Subject", "")]), [None, None, None]);
        assert_eq!(page("Messages", "Send", vec![spec("text", "message", "Write a message", "off")]), [None]);
        assert_eq!(page("Shipping address", "Continue", vec![spec("text", "name", "Full name", "shipping name"), spec("text", "address1", "Street address", "shipping address-line1"), spec("text", "zip", "ZIP code", "shipping postal-code")]), [None, None, None]);
        assert_eq!(page("", "", vec![spec("text", "coupon", "Gift card number", "")]), [None]);
    }

    #[test]
    fn payment_forms_get_card_and_billing_roles() {
        let stripe_like = page(
            "Pay with card",
            "Pay",
            vec![
                spec("email", "email", "Email", "email"),
                spec("text", "cardNumber", "Card information", "cc-number"),
                Spec { html_type: "text", name: "cardExpiry", placeholder: "MM / YY", autocomplete: "cc-exp", ..Spec::default() },
                spec("text", "cardCvc", "CVC", "cc-csc"),
                spec("text", "billingName", "Name on card", "cc-name"),
                spec("select", "billingCountry", "Country or region", "billing country"),
                spec("text", "billingPostalCode", "ZIP", "billing postal-code"),
            ],
        );
        assert_eq!(
            stripe_like,
            [Some("billing_email"), Some("card_number"), Some("card_expiry"), Some("card_code"), Some("card_holder"), Some("billing_country"), Some("billing_postal")]
        );
        let shop = page(
            "Kasse",
            "Jetzt kaufen",
            vec![
                spec("text", "kartennummer", "Kartennummer", ""),
                spec("select", "monat", "Gültig bis Monat", ""),
                spec("select", "jahr", "Gültig bis Jahr", ""),
                spec("text", "pruefnummer", "Prüfnummer", ""),
            ],
        );
        assert_eq!(shop, [Some("card_number"), Some("card_month"), Some("card_year"), Some("card_code")]);
    }

    #[test]
    fn each_form_on_a_page_is_judged_on_its_own() {
        let fields = vec![
            field(spec("email", "newsletter", "Your email", "email")),
            field(spec("text", "login", "Username", "username")),
            field(spec("password", "password", "Password", "current-password")),
        ];
        let input = Input { fields, screen: "Sign in".into(), buttons: "Subscribe Sign in".into(), manual: true, ..Input::default() };
        let buttons = [(1, "Subscribe".to_owned()), (2, "Sign in".to_owned())];
        let roles: Vec<Option<&str>> = judge(&input, &[1, 2, 2], &buttons, &[]).into_iter().map(|role| role.map(Role::name)).collect();
        assert_eq!(roles, [None, Some("username"), Some("password")], "a newsletter box next to a login form stays plain");
    }

    #[test]
    fn a_phone_sign_in_with_an_icon_button_offers_a_saved_phone_login() {
        let mut phone = field(Spec { html_type: "tel", label: "+7 (000) 000-00-00", ..Spec::default() });
        phone.inputmode = "tel".into();
        let input = |phone_logins| Input { fields: vec![phone.clone()], screen: "Log in Enter your phone number".into(), buttons: "QR code More".into(), manual: true, phone_logins, ..Input::default() };
        let named = |input: &Input| judge(input, &[0], &[], &[]).into_iter().map(|role| role.map(Role::name)).collect::<Vec<_>>();
        assert_eq!(named(&input(true)), [Some("username")]);
        assert_eq!(named(&input(false)), [None], "without a saved phone login a phone field stays silent");
    }
}
