#![no_main]

use arbitrary::{Result as ArbitraryResult, Unstructured};
use libfuzzer_sys::fuzz_target;
use std::sync::OnceLock;
use tessera_core::form::{self, Field, FieldKind, Input, Role, Screen, Verdict};

fn install_hook() {
    static ONCE: OnceLock<()> = OnceLock::new();
    ONCE.get_or_init(|| {
        std::panic::set_hook(Box::new(|info| {
            let message = info
                .payload()
                .downcast_ref::<String>()
                .map(String::as_str)
                .or_else(|| info.payload().downcast_ref::<&str>().copied())
                .unwrap_or("");
            let file = info.location().map(|location| location.file()).unwrap_or("");
            if fuzz_support::known("F-02") && message.contains("char boundary") && file.ends_with("core/src/form.rs") {
                return;
            }
            eprintln!("{info}");
            std::process::abort();
        }));
    });
}

const LABELS: &[&str] = &[
    "",
    "Email",
    "Phone number",
    "Phone or email",
    "Email or phone",
    "Username",
    "Password",
    "Current password",
    "New password",
    "Confirm password",
    "Code",
    "Verification code",
    "SMS code",
    "One-time code",
    "Enter code",
    "Login",
    "Sign in",
    "Search",
    "First name",
    "Last name",
    "Card number",
    "CVV",
    "Birthday",
    "Country code",
    "Promo code",
    "Invite code",
    "Account ID",
    "Account number",
    "Zip code",
    "Postal code",
    "Ваш логин",
    "Пароль",
    "Код из СМС",
    "Почта",
    "Benutzername",
    "Passwort",
    "Correo",
    "Contraseña",
    "Nom d'utilisateur",
    "Mot de passe",
    "ユーザー名",
    "パスワード",
    "код подтверждения",
    "Поле для ввода очень длинной подписи с эмодзи 😀😀😀",
];

const SCREENS: &[&str] = &[
    "",
    "Sign in",
    "Log in to your account",
    "Create account",
    "Sign up",
    "Reset your password",
    "Welcome back",
    "Verify email enter code from email",
    "Verify phone we sent an sms code",
    "Enter verification code",
    "Войти",
    "Создать аккаунт",
    "Сброс пароля",
    "Введите пароль",
    "Ваш код подтверждения отправлен на email: user@example.com",
    "Ваш логин: alex_org",
    "Log in with tigardrew+trello@gmail.com",
    "Create proton account username proton.me",
    "Password reset for your account: very.long.address+tag@example.com",
    "Уважаемый пользователь, ваш логин для входа в систему: test@example.com",
    "se connecter",
    "anmelden",
    "パスワードを変更",
];

const AUTOCOMPLETE: &[&str] = &[
    "",
    "username",
    "email",
    "current-password",
    "new-password",
    "one-time-code",
    "tel",
    "name",
    "given-name",
    "cc-number",
    "bday-month",
    "search",
    "off",
];

const HINTS: &[&str] = &[
    "",
    "username",
    "email",
    "password",
    "current-password",
    "new-password",
    "one-time-code",
    "tel",
    "phoneNumber",
    "smsOtpCode",
    "cc-number",
    "creditCardNumber",
    "personGivenName",
    "passwordAuto",
    "name",
    "off",
    "none",
];

const HTML_TYPES: &[&str] = &["", "text", "password", "email", "tel", "number", "date", "search", "hidden", "month", "checkbox"];

const INPUT_MODES: &[&str] = &["", "numeric", "tel", "email", "text"];

struct FuzzField {
    id_entry: Option<String>,
    hint: Option<String>,
    label: Option<String>,
    name: Option<String>,
    html_id: Option<String>,
    placeholder: Option<String>,
    aria_label: Option<String>,
    html_label: Option<String>,
    title: Option<String>,
    hints: Vec<String>,
    autocomplete: String,
    html_type: String,
    inputmode: String,
    kind: FieldKind,
    masked: bool,
    number_password: bool,
    person_name_input: bool,
    max_length: i32,
    visible: bool,
    web: bool,
    multiline: bool,
    decimal: bool,
    focused: bool,
}

fn text(u: &mut Unstructured<'_>, pool: &[&str]) -> ArbitraryResult<String> {
    if !pool.is_empty() && u.ratio(2, 3)? {
        return Ok((*u.choose(pool)?).to_owned());
    }
    let len = u.int_in_range(0..=80)?;
    let bytes = u.bytes(len)?;
    Ok(String::from_utf8_lossy(bytes).into_owned())
}

fn maybe(u: &mut Unstructured<'_>, pool: &[&str]) -> ArbitraryResult<Option<String>> {
    if u.ratio(1, 2)? { Ok(None) } else { Ok(Some(text(u, pool)?)) }
}

fn arbitrary_field(u: &mut Unstructured<'_>) -> ArbitraryResult<FuzzField> {
    let kinds = [
        FieldKind::Empty,
        FieldKind::Text,
        FieldKind::Number,
        FieldKind::Phone,
        FieldKind::DateTime,
        FieldKind::Other,
    ];
    let kind = *u.choose(&kinds)?;
    let hint_pool = if u.ratio(1, 2)? { LABELS } else { HINTS };
    let hint_count = u.int_in_range(0..=3)?;
    let mut hints = Vec::with_capacity(hint_count);
    for _ in 0..hint_count {
        hints.push(text(u, HINTS)?);
    }
    let max_lengths = [-1, 0, 1, 4, 5, 6, 7, 8, 9, 20, 1000];
    Ok(FuzzField {
        id_entry: maybe(u, LABELS)?,
        hint: maybe(u, hint_pool)?,
        label: maybe(u, LABELS)?,
        name: maybe(u, LABELS)?,
        html_id: maybe(u, LABELS)?,
        placeholder: maybe(u, LABELS)?,
        aria_label: maybe(u, LABELS)?,
        html_label: maybe(u, LABELS)?,
        title: maybe(u, LABELS)?,
        hints,
        autocomplete: text(u, AUTOCOMPLETE)?,
        html_type: text(u, HTML_TYPES)?,
        inputmode: text(u, INPUT_MODES)?,
        kind,
        masked: u.arbitrary()?,
        number_password: u.arbitrary()?,
        person_name_input: u.arbitrary()?,
        max_length: *u.choose(&max_lengths)?,
        visible: u.ratio(4, 5)?,
        web: u.arbitrary()?,
        multiline: u.arbitrary()?,
        decimal: u.arbitrary()?,
        focused: u.arbitrary()?,
    })
}

impl FuzzField {
    fn into_field(self) -> Field {
        Field {
            key: self.hint.clone().or_else(|| self.name.clone()).unwrap_or_default(),
            id_entry: self.id_entry,
            hint: self.hint,
            label: self.label,
            name: self.name,
            html_id: self.html_id,
            placeholder: self.placeholder,
            aria_label: self.aria_label,
            html_label: self.html_label,
            title: self.title,
            hints: self.hints,
            autocomplete: self.autocomplete,
            html_type: self.html_type,
            inputmode: self.inputmode,
            kind: self.kind,
            masked: self.masked,
            number_password: self.number_password,
            person_name_input: self.person_name_input,
            max_length: self.max_length,
            visible: self.visible,
            web: self.web,
            multiline: self.multiline,
            decimal: self.decimal,
            focused: self.focused,
        }
    }
}

fn field_texts(field: &Field) -> Vec<String> {
    let mut out = vec![
        field.autocomplete.to_lowercase(),
        field.html_type.to_lowercase(),
        field.inputmode.to_lowercase(),
    ];
    let options = [
        field.id_entry.as_ref(),
        field.hint.as_ref(),
        field.label.as_ref(),
        field.name.as_ref(),
        field.html_id.as_ref(),
        field.placeholder.as_ref(),
        field.aria_label.as_ref(),
        field.html_label.as_ref(),
        field.title.as_ref(),
    ];
    for value in options.into_iter().flatten() {
        out.push(value.to_lowercase());
    }
    for hint in &field.hints {
        out.push(hint.to_lowercase());
    }
    out
}

fn mentions(field: &Field, terms: &[&str]) -> bool {
    field_texts(field).iter().any(|text| terms.iter().any(|term| text.contains(term)))
}

fn password_signal(field: &Field) -> bool {
    if !field.visible {
        return false;
    }
    if field.masked || field.number_password || field.html_type.eq_ignore_ascii_case("password") {
        return true;
    }
    form::password_words(&field_texts(field).join(" "))
}

fn check_verdict(input: &Input, verdict: &Verdict) {
    let count = input.fields.len();
    assert_eq!(verdict.roles.len(), count);
    assert_eq!(verdict.reasons.len(), count);
    for (index, field) in input.fields.iter().enumerate() {
        if !field.visible {
            assert_eq!(verdict.roles[index], Role::Other);
            assert_eq!(verdict.reasons[index], "hidden");
        }
    }
    let lists = [
        ("usernames", &verdict.usernames, Role::Username),
        ("passwords", &verdict.passwords, Role::Password),
        ("codes", &verdict.codes, Role::Code),
    ];
    for (name, list, role) in &lists {
        assert!(list.windows(2).all(|pair| pair[0] < pair[1]), "{name} are not strictly ordered");
        for index in list.iter().copied() {
            assert!(index < count, "{name} holds out of range index {index}");
            assert_eq!(&verdict.roles[index], role, "{name} disagrees with the role list");
            assert!(input.fields[index].visible, "{name} holds a hidden field");
        }
    }
    for index in verdict.fresh.iter().copied() {
        assert!(verdict.passwords.contains(&index), "a fresh password is not a password field");
    }
    if let Some(index) = verdict.login {
        assert!(verdict.usernames.contains(&index), "the login is not a username field");
    }
    if let Some(index) = verdict.focused_other {
        assert!(index < count);
        assert_eq!(verdict.roles[index], Role::Other);
        assert_ne!(verdict.login, Some(index));
    }
    assert_eq!(verdict.signup, !verdict.fresh.is_empty());
    if verdict.unknown {
        assert!(!verdict.passwords.is_empty());
        assert!(verdict.fresh.is_empty());
    }
    if verdict.email_code {
        assert!(!verdict.codes.is_empty());
    }
    assert!(verdict.steps as usize <= input.previous.len());
    for (index, field) in input.fields.iter().enumerate() {
        if field.kind == FieldKind::Phone
            && !mentions(
                field,
                &[
                    "user", "login", "email", "почт", "account", "identifier", "ник", "username", "e-mail", "логин",
                    "имя пользователя", "аккаунт", "идентификатор", "счет", "счёт", "benutzer", "konto", "usuario", "cuenta",
                    "correo", "utilisateur", "compte", "courriel", "utente", "posta elettronica", "użytkownik", "uzytkownik",
                    "poczta", "usuário", "conta", "correio", "ユーザー", "アカウント", "メール",
                ],
            )
        {
            assert!(!verdict.usernames.contains(&index), "a phone field without a login word became a username");
        }
    }
    if input.fields.iter().all(|field| !password_signal(field)) {
        assert!(verdict.passwords.is_empty(), "a form without a password signal got a password offer");
        assert!(verdict.fresh.is_empty(), "a form without a password signal got a new-password offer");
        assert!(!verdict.signup);
    }
}

fn quiet_known<T>(result: std::thread::Result<T>) -> Option<T> {
    match result {
        Ok(value) => Some(value),
        Err(payload) => {
            let message = payload
                .downcast_ref::<String>()
                .map(String::as_str)
                .or_else(|| payload.downcast_ref::<&str>().copied())
                .unwrap_or("");
            if fuzz_support::known("F-02") && message.contains("char boundary") {
                None
            } else {
                std::panic::resume_unwind(payload);
            }
        }
    }
}

fn structured(data: &[u8]) {
    let mut u = Unstructured::new(data);
    let field_count = match u.int_in_range(0..=8) {
        Ok(count) => count,
        Err(_) => return,
    };
    let mut fields = Vec::with_capacity(field_count);
    for _ in 0..field_count {
        let Ok(field) = arbitrary_field(&mut u) else {
            break;
        };
        fields.push(field.into_field());
    }
    let screen = text(&mut u, SCREENS).unwrap_or_default();
    let buttons = text(&mut u, SCREENS).unwrap_or_default();
    let manual = u.arbitrary().unwrap_or(false);
    let previous_count = u.int_in_range(0..=3).unwrap_or(0);
    let mut previous = Vec::with_capacity(previous_count);
    for _ in 0..previous_count {
        let length = u.int_in_range(0..=5).unwrap_or(0);
        let mut entry = Vec::with_capacity(length);
        for _ in 0..length {
            entry.push(text(&mut u, HINTS).unwrap_or_default());
        }
        previous.push(entry);
    }
    let mode_count = u.int_in_range(0..=3).unwrap_or(0);
    let modes = [Screen::Signup, Screen::Signin, Screen::Unknown];
    let mut previous_modes = Vec::with_capacity(mode_count);
    for _ in 0..mode_count {
        previous_modes.push(*u.choose(&modes).unwrap_or(&Screen::Unknown));
    }
    let input = Input { fields, screen, buttons, manual, previous, previous_modes, place: String::new() };
    let Some(verdict) = quiet_known(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| form::classify(&input)))) else {
        return;
    };
    check_verdict(&input, &verdict);
}

fuzz_target!(|data: &[u8]| {
    install_hook();
    if data.first() == Some(&0) {
        structured(&data[1..]);
        return;
    }
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    if quiet_known(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| form::label_login(text)))).is_none() {
        return;
    }
    let mut field = Field::default();
    field.key = "f".into();
    field.hint = Some(text.to_owned());
    field.visible = true;
    field.max_length = -1;
    let input = Input { fields: vec![field], screen: text.to_owned(), ..Input::default() };
    let Some(verdict) = quiet_known(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| form::classify(&input)))) else {
        return;
    };
    check_verdict(&input, &verdict);
});
