use std::collections::HashSet;
use std::sync::LazyLock;

use regex::Regex;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Username,
    Password,
    Code,
    Other,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FieldKind {
    #[default]
    Empty,
    Text,
    Number,
    Phone,
    DateTime,
    Other,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Screen {
    Signup,
    Signin,
    #[default]
    Unknown,
}

#[derive(Clone, Debug, Default)]
pub struct Field {
    pub key: String,
    pub id_entry: Option<String>,
    pub hint: Option<String>,
    pub label: Option<String>,
    pub name: Option<String>,
    pub html_id: Option<String>,
    pub placeholder: Option<String>,
    pub aria_label: Option<String>,
    pub html_label: Option<String>,
    pub title: Option<String>,
    pub hints: Vec<String>,
    pub autocomplete: String,
    pub html_type: String,
    pub inputmode: String,
    pub kind: FieldKind,
    pub masked: bool,
    pub number_password: bool,
    pub person_name_input: bool,
    pub max_length: i32,
    pub visible: bool,
    pub web: bool,
    pub multiline: bool,
    pub decimal: bool,
    pub focused: bool,
}


#[derive(Clone, Debug, Default)]
pub struct Input {
    pub fields: Vec<Field>,
    pub screen: String,
    pub buttons: String,
    pub manual: bool,
    pub previous: Vec<Vec<String>>,
    pub previous_modes: Vec<Screen>,
    pub place: String,
    pub phone_logins: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Verdict {
    pub roles: Vec<Role>,
    pub reasons: Vec<String>,
    pub usernames: Vec<usize>,
    pub passwords: Vec<usize>,
    pub codes: Vec<usize>,
    pub fresh: Vec<usize>,
    pub login: Option<usize>,
    pub label_login: Option<String>,
    pub signup: bool,
    pub reset: bool,
    pub local_part: bool,
    pub email_code: bool,
    pub code_boxes: bool,
    pub screen: Screen,
    pub steps: u32,
    pub unknown: bool,
    pub notes: Vec<String>,
}

const WEAK_LOGIN: [&str; 3] = ["email input", "login word", "phone field named as login"];
const WEAK_CODE: [&str; 1] = ["numeric field with code length"];

const MIN_BOXES: usize = 4;
const MAX_BOXES: usize = 8;
const MIN_CODE: i32 = 4;
const MAX_CODE: i32 = 8;

const PERSON_NAMES: [&str; 6] = ["name", "given-name", "family-name", "additional-name", "honorific-prefix", "honorific-suffix"];

static NEGATED_CODE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(without|no)\s+(the\s+)?(country\s+)?code\b|\bcountry code\b|без\s+кода").unwrap());
static NEGATED_COUNTRY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(without|no)\s+(the\s+)?(country\s+)?code\b|без\s+кода").unwrap());
static ONE_TIME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"one.?time").unwrap());
static TWO_FACTOR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"two.?factor").unwrap());
static POST_CODE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"post.?code").unwrap());
static PASSWORD_FRAS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"фраз[ауы]").unwrap());
static LOGIN_PATTERN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"log.?in|sign.?in|e-?mail").unwrap());
static EMAIL_HYPHEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"e-?mail").unwrap());
static PERSON_PHRASES: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"first ?name|last ?name|middle ?name|full ?name|given ?name|family ?name|им[яе]").unwrap());
static BOX_POSITION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:digit|character|char|symbol|цифр|символ)\s*#?\s*[0-9]|(?:code|код)[\s._-]?[0-9]").unwrap()
});
static FIXED_DOMAIN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"@|\b[a-z0-9-]+\.(com|net|org|me|io|ru|app|co|de|fr|es|it|pl|jp|br|uk|example|test|dev)\b").unwrap());
static SIGNUP_BOUNDED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"sign up|signup|register|create (an? |your )?account|join|get started|new account|create (a )?password|set (a )?password").unwrap()
});
static SIGNUP_SUBSTR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"созда(ть|йте) (аккаунт|учётную|учетную|пароль|профиль)|придума(йте|ть) пароль|crear (una )?cuenta|crea (un )?account|crear (una )?contraseña|criar (uma )?conta|utwórz (konto|hasło)").unwrap()
});
static SIGNIN_BOUNDED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"sign in|log in|login|log on|welcome back|already have an account").unwrap());
static EMAIL_TOKEN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[A-Za-z0-9][A-Za-z0-9._%+\-]*@[A-Za-z0-9\-]+(?:\.[A-Za-z0-9\-]+)+").unwrap());
static LOGIN_IS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:your\s+|ваш\s+|dein\s+|tu\s+|su\s+|ton\s+|tuo\s+|twój\s+|seu\s+|あなたの\s*)?(?:username|user\s*name|user\s*id|login\s*name|login|логин|имя\s+пользователя|никнейм|логин\s+пользователя|benutzername|nombre\s+de\s+usuario|usuario|nom\s+d['’]utilisateur|utilisateur|nome\s+utente|nazwa\s+użytkownika|nome\s+de\s+usuário|ユーザー名|ログイン名)\s*(?:is|это|ist|es|est|è|jest|é|は|:|：|=|-|—|–)\s*([^\s,;<>()]{3,64})").unwrap()
});
static LOGIN_WITH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:log\s*in|sign\s*in|logged\s*in|signed\s*in)\s+(?:with|as)\s+([^\s,;<>()]{3,64})|(?:вошли|входите|вход|вход\s+как|вы\s+вошли)\s+как\s+([^\s,;<>()]{3,64})").unwrap()
});
static EMAIL_EXCLUDE: &[&str] = &["support", "help", "contact", "privacy", "legal", "noreply", "no-reply", "feedback", "customer", "sales", "abuse", "security", "hello", "info"];
static EMAIL_ACCOUNT_CONTEXT: &[&str] = &["your ", "your account", "account", "logged", "signed", "sent to", "sent an", "code", "verify", "recovery", "registered", "email", "аккаунт", "почт", "отправил", "код", "восстанов", "подтверд"];
static STOPWORDS: &[&str] = &["required", "required.", "empty", "invalid", "available", "taken", "optional", "here", "not", "your", "the", "a", "you", "will", "can", "must", "is", "are", "was", "were", "this", "that", "with", "for", "and", "or"];

fn login_token(raw: &str) -> Option<String> {
    let token = raw.trim().trim_matches(|character: char| matches!(character, '.' | ',' | ';' | ':' | '!' | '?' | ')' | '(' | ']' | '[' | '"' | '\'' | '`' | '»' | '«'));
    let lower = token.to_lowercase();
    if token.is_empty() || token.chars().count() < 2 || token.chars().count() > 64 {
        return None;
    }
    if STOPWORDS.contains(&lower.as_str()) {
        return None;
    }
    if token.contains('*') || token.contains('•') || token.contains('∙') || token.contains('·') || token.contains('…') || token.contains('/') || token.contains('\\') {
        return None;
    }
    if token.chars().all(|character| character.is_ascii_digit()) {
        return None;
    }
    if !token.chars().any(|character| character.is_alphanumeric()) {
        return None;
    }
    if token.contains('@') {
        let valid = EMAIL_TOKEN.find_iter(token).any(|found| found.as_str().eq_ignore_ascii_case(token));
        if !valid {
            return None;
        }
    }
    Some(token.to_owned())
}

fn tail(text: &str, limit: usize) -> &str {
    if text.len() <= limit {
        return text;
    }
    let mut start = text.len() - limit;
    while !text.is_char_boundary(start) {
        start += 1;
    }
    &text[start..]
}

pub fn label_login(text: &str) -> Option<String> {
    for pattern in [&*LOGIN_IS, &*LOGIN_WITH] {
        for captures in pattern.captures_iter(text) {
            let token = (1..captures.len()).find_map(|group| captures.get(group)).map(|found| found.as_str());
            if let Some(found) = token
                && let Some(valid) = login_token(found)
            {
                return Some(valid);
            }
        }
    }
    let mut emails: Vec<String> = Vec::new();
    let mut contextual_emails: Vec<String> = Vec::new();
    for line in text.lines() {
        for found in EMAIL_TOKEN.find_iter(line) {
            let email = found.as_str();
            let local = email.split('@').next().unwrap_or("").to_lowercase();
            let before = line[..found.start()].to_lowercase();
            let near_exclude = EMAIL_EXCLUDE.iter().any(|word| local.contains(word) || before.trim_end().ends_with(word));
            if near_exclude {
                continue;
            }
            let window = tail(&before, 48);
            if EMAIL_ACCOUNT_CONTEXT.iter().any(|word| window.contains(word)) && !contextual_emails.iter().any(|known| known.eq_ignore_ascii_case(email)) {
                contextual_emails.push(email.to_owned());
            }
            if !emails.iter().any(|known| known.eq_ignore_ascii_case(email)) {
                emails.push(email.to_owned());
            }
        }
    }
    if contextual_emails.len() == 1 {
        return Some(contextual_emails.remove(0));
    }
    if emails.len() == 1 {
        return Some(emails.remove(0));
    }
    None
}

fn camel(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 8);
    let mut previous = None;
    for ch in raw.chars() {
        if ch.is_uppercase() && previous.is_some_and(char::is_lowercase) {
            out.push(' ');
        }
        out.push(ch);
        previous = Some(ch);
    }
    out
}

fn boundary_bad(next: Option<char>, cyrillic: bool) -> bool {
    next.is_some_and(|ch| if cyrillic { matches!(ch, 'а'..='я' | 'ё') } else { ch.is_ascii_alphabetic() })
}

fn bounded(raw: &str, phrase: &str, cyrillic: bool) -> bool {
    let mut from = 0;
    while let Some(offset) = raw[from..].find(phrase) {
        let start = from + offset;
        let end = start + phrase.len();
        if !boundary_bad(raw[..start].chars().next_back(), cyrillic) && !boundary_bad(raw[end..].chars().next(), cyrillic) {
            return true;
        }
        from = end;
    }
    false
}

fn bounded_any(raw: &str, phrases: &[&str], cyrillic: bool) -> bool {
    phrases.iter().any(|phrase| bounded(raw, phrase, cyrillic))
}

fn bounded_regex(raw: &str, pattern: &Regex) -> bool {
    pattern.find_iter(raw).any(|found| {
        !boundary_bad(raw[..found.start()].chars().next_back(), false) && !boundary_bad(raw[found.end()..].chars().next(), false)
    })
}

fn contains_any(raw: &str, parts: &[&str]) -> bool {
    parts.iter().any(|part| raw.contains(part))
}

fn clean(raw: &str) -> String {
    NEGATED_CODE.replace_all(raw, " ").into_owned()
}

fn code_words(raw: &str) -> bool {
    bounded_any(raw, &["otp", "totp", "2fa", "mfa", "sms", "code"], false)
        || contains_any(raw, &["verification", "authenticator", "код", "смс", "одноразов", "двухфактор", "аутентификат"])
        || ONE_TIME.is_match(raw)
        || TWO_FACTOR.is_match(raw)
}

fn other_codes(raw: &str) -> bool {
    contains_any(
        raw,
        &[
            "passkey", "promo", "coupon", "voucher", "gift", "postal", "zip", "country", "area", "referr", "invite", "cvc", "cvv", "csc",
            "card", "cc-", "промо", "купон", "индекс", "подар", "приглаш", "карт",
        ],
    ) || POST_CODE.is_match(raw)
}

pub fn password_words(raw: &str) -> bool {
    contains_any(raw, &["passw", "passcode", "passphrase", "newpass", "пароль", "парол"]) || PASSWORD_FRAS.is_match(raw)
}

fn current_words(raw: &str) -> bool {
    bounded_any(raw, &["current", "old", "existing", "previous"], false) || contains_any(raw, &["текущ", "стар", "прежн"])
}

fn new_password_words(raw: &str) -> bool {
    bounded_any(raw, &["new", "create", "choose", "set", "register", "sign up", "signup", "confirm", "repeat", "retype", "again"], false)
        || contains_any(raw, &["нов", "придума", "созда", "выбер", "выбор", "регистр", "повтор", "подтверд", "ещё раз", "еще раз"])
}

fn login_words(raw: &str) -> bool {
    contains_any(
        raw,
        &[
            "user", "login", "identifier", "account", "логин", "почт", "имя пользователя", "benutzer", "konto", "usuario",
            "cuenta", "correo", "utilisateur", "compte", "courriel", "utente", "posta elettronica", "użytkownik", "uzytkownik",
            "poczta", "usuário", "correio", "ユーザー", "アカウント", "メール",
        ],
    ) || bounded(raw, "conta", false)
        || LOGIN_PATTERN.is_match(raw)
}

fn email_or_login(raw: &str) -> bool {
    contains_any(
        raw,
        &[
            "почт", "user", "login", "email", "benutzer", "konto", "usuario", "cuenta", "correo", "utilisateur", "compte",
            "courriel", "utente", "posta elettronica", "użytkownik", "uzytkownik", "poczta", "usuário", "correio", "ユーザー",
            "アカウント", "メール",
        ],
    ) || bounded(raw, "conta", false)
        || EMAIL_HYPHEN.is_match(raw)
}

fn person_name_words(raw: &str) -> bool {
    if local_words(raw) {
        return false;
    }
    let mut from = 0;
    while let Some(offset) = raw[from..].find("name") {
        let start = from + offset;
        let end = start + 4;
        let before = raw[..start].strip_suffix([' ', '_', '-']).unwrap_or("");
        let blocked = ["account", "user", "login", "benutzer"].iter().any(|word| before.ends_with(word));
        if !blocked && !boundary_bad(raw[..start].chars().next_back(), false) && !boundary_bad(raw[end..].chars().next(), false) {
            return true;
        }
        from = end;
    }
    PERSON_PHRASES.is_match(raw)
        || contains_any(
            raw,
            &[
                "surname", "display name", "фамили", "отчеств", "фио", "vorname", "nachname", "familienname", "geburtsname",
                "mädchenname", "maedchenname", "apellido", "nombres", "prénom", "prenom", "nom de famille", "patronyme",
                "cognome", "sobrenome", "imię", "imie", "nazwisko", "名前", "氏名", "姓名", "苗字",
            ],
        )
        || contains_any(raw, &["nombre", "nome"])
        || bounded(raw, "nom", false)
}

fn date_words(raw: &str) -> bool {
    contains_any(
        raw,
        &[
            "birth", "bday", "рождени", "дата", "возраст", "geburt", "datum", "nacimiento", "cumplea", "fecha", "naissance",
            "anniversaire", "nascita", "compleanno", "urodzeni", "urodzin", "nascimento", "anivers", "año", "día", "année",
            "miesiąc", "dzień", "età", "mês", "生年月日", "誕生日", "日付", "年齢", "年", "月", "日",
        ],
    ) || bounded_any(
        raw,
        &[
            "dob", "age", "year", "month", "day", "date", "datum", "jahr", "jahre", "monat", "monate", "tag", "tage", "alter",
            "edad", "edades", "año", "años", "ano", "anos", "mes", "meses", "dia", "dias", "día", "días", "année", "annee",
            "annees", "années", "mois", "jour", "jours", "data", "anno", "anni", "mese", "mesi", "giorno", "giorni", "eta",
            "età", "rok", "lata", "miesiąc", "miesiące", "miesiac", "miesiace", "dzień", "dni", "dzien", "mês", "idade",
            "idades", "wiek",
        ],
        false,
    ) || bounded_any(raw, &["год", "года", "месяц", "день"], true)
}

fn phone_words(raw: &str) -> bool {
    contains_any(
        raw,
        &[
            "phone", "mobile", "mobil", "телефон", "моб", "номер", "telefon", "teléfono", "telefono", "telephone", "téléphone",
            "telefone", "telemóvel", "telemovel", "celular", "cellulare", "móvil", "movil", "handy", "rufnummer", "komórka",
            "komorka", "携帯", "電話",
        ],
    ) || bounded(raw, "tel", false)
}

fn denied_words(raw: &str) -> bool {
    amount_words(raw)
        || message_words(raw)
        || search_words(raw)
        || contains_any(
            raw,
            &[
                "currency", "валют", "währung", "moneda", "devise", "valuta", "waluta", "moeda", "通貨",
                "iban", "swift", "routing", "sort code", "account number", "account no", "номер счёта", "номер счета", "счёт получателя",
                "счет получателя", "kontonummer", "número de cuenta", "numero de cuenta", "numéro de compte", "numero di conto", "numer konta",
                "número da conta", "numero da conta", "口座番号", "transfer", "перевод", "überweisung", "transferencia", "virement",
                "bonifico", "przelew", "transferência", "transferencia", "振込", "recipient", "payee", "beneficiar", "получател",
                "empfänger", "destinatari", "destinatário", "bénéficiaire", "odbiorc", "受取人", "purpose", "назначение", "verwendungszweck",
                "concepto", "motif", "causale", "tytuł przelewu", "finalidade", "reference", "референс", "referencia", "référence",
                "riferimento", "referência", "description", "описание", "beschreibung", "descripción", "descrizione", "opis", "descrição",
                "説明", "note", "заметк", "примечани", "notiz", "nota", "メモ", "coupon", "promo", "voucher", "gift card", "купон",
                "промокод", "gutschein", "cupón", "code promo", "codice sconto", "kupon", "cupom", "クーポン", "contact name",
                "имя контакта", "kontaktname", "nombre del contacto", "nom du contact", "nome del contatto", "nazwa kontaktu",
                "nome do contato", "連絡先",
            ],
        )
}

fn search_words(raw: &str) -> bool {
    contains_any(
        raw,
        &["search", "find", "filter", "query", "поиск", "найти", "фильтр", "suche", "buscar", "busca", "rechercher", "recherche", "cerca", "szukaj", "pesquisar", "検索"],
    )
}

fn message_words(raw: &str) -> bool {
    contains_any(
        raw,
        &[
            "message", "comment", "compose", "caption", "сообщени", "написать", "комментари", "nachricht",
            "antworten", "kommentar", "mensaje", "responder", "comentario", "répondre", "repondre", "commentaire",
            "messaggio", "rispondi", "commento", "wiadomoś", "wiadomos", "odpowiedz", "komentarz", "mensagem", "comentário",
            "メッセージ", "返信", "コメント",
        ],
    ) || bounded_any(raw, &["write", "send", "post", "chat", "reply"], false) || bounded(raw, "чат", true)
}

fn identifier_words(raw: &str) -> bool {
    bounded_any(raw, &["account", "login", "user", "id", "identifier"], false)
        || contains_any(raw, &["аккаунт", "идентификатор", "логин", "счёт", "счет"])
}

fn amount_words(raw: &str) -> bool {
    contains_any(
        raw,
        &[
            "amount", "price", "total", "cost", "balance", "quantity", "сумма", "суммы", "итого", "стоимос", "цена", "цены",
            "количеств", "баланс", "оплате", "платеж", "платёж", "betrag", "summe", "preis", "gesamt", "kosten", "menge",
            "anzahl", "guthaben", "gebühr", "gebuhr", "importe", "monto", "precio", "cantidad", "coste", "costo", "saldo",
            "tarifa", "montant", "prix", "coût", "cout", "frais", "quantité", "quantite", "solde", "importo", "prezzo", "totale",
            "quantità", "quantita", "tariffa", "kwota", "kwoty", "cena", "ceny", "razem", "ilość", "ilosc", "koszt", "valor",
            "preço", "preco", "montante", "quantidade", "custo", "taxa", "金額", "値段", "価格", "合計", "小計", "数量", "残高",
            "料金",
        ],
    ) || bounded_any(raw, &["sum", "fee", "wert", "suma", "soma", "qty", "value"], false)
}

fn local_words(raw: &str) -> bool {
    bounded(raw, "username", false)
        || contains_any(
            raw,
            &[
                "user name", "логин", "имя пользователя", "nickname", "никнейм", "benutzername", "nutzername", "benutzer name",
                "nombre de usuario", "nombre usuario", "nom d'utilisateur", "nom d’utilisateur", "nom utilisateur",
                "nome utente", "nome de usuário", "nome de usuario", "nome do usuário", "nome do usuario", "nome usuario",
                "nazwa użytkownika", "nazwa uzytkownika", "ユーザー名", "ログイン名", "ユーザーid", "ユーザー id",
            ],
        )
}

fn fixed_domain(raw: &str) -> bool {
    FIXED_DOMAIN.is_match(raw)
}

fn email_words(raw: &str) -> bool {
    contains_any(raw, &["почт", "inbox", "correo", "courriel", "correio", "posta elettronica", "poczta", "メール"])
        || EMAIL_HYPHEN.is_match(raw)
        || bounded(raw, "mail", false)
}

fn sms_words(raw: &str) -> bool {
    bounded_any(raw, &["sms", "text message"], false) || contains_any(raw, &["смс", "сообщени"])
}

fn signup_screen(raw: &str) -> bool {
    bounded_regex(raw, &SIGNUP_BOUNDED)
        || SIGNUP_SUBSTR.is_match(raw)
        || contains_any(
            raw,
            &[
                "зарегистр", "регистрац", "inscri", "créer un compte", "créer un mot de passe", "s'inscrire", "nouveau mot de passe", "registrarse",
                "crea password", "crea una password", "crea account", "nuova password", "registrati", "cadastr", "criar senha", "nova senha",
                "zarejestruj", "nowe hasło", "utwórz konto", "utwórz hasło", "konto erstellen", "passwort erstellen", "passwort festlegen",
                "neues passwort", "registrieren", "新規登録", "アカウント作成", "パスワードを作成",
            ],
        )
}

static LOGIN_PLACE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)log_?in|sign_?in|sign_?on|signup|sign_?up|auth|credential|password|register|onboard|welcome").unwrap());

fn login_place(place: &str) -> bool {
    LOGIN_PLACE.is_match(place)
}

fn signin_screen(raw: &str) -> bool {
    bounded_regex(raw, &SIGNIN_BOUNDED) || contains_any(raw, &["войти", "введите пароль", "anmelden", "einloggen", "iniciar sesión", "connexion", "se connecter", "accedi", "zaloguj", "entrar", "ログイン"]) || bounded(raw, "вход", true)
}

fn change_screen(raw: &str) -> bool {
    contains_any(
        raw,
        &[
            "change password", "update password", "reset password", "forgot password", "reset your password", "сменить пароль", "изменить пароль",
            "сброс пароля", "забыли пароль", "новый пароль", "восстановить пароль", "passwort ändern", "passwort zurücksetzen",
            "cambiar contraseña", "restablecer contraseña", "modifier le mot de passe", "réinitialiser", "modificare la password", "reimposta",
            "zmień hasło", "zresetuj hasło", "alterar senha", "redefinir senha", "パスワードを変更", "パスワードをリセット",
        ],
    )
}

impl Verdict {
    pub fn certain_codes(&self) -> Vec<usize> {
        let certain = |index: &usize| !WEAK_CODE.contains(&self.reasons[*index].as_str()) && !self.reasons[*index].starts_with("manual request");
        if self.code_boxes || (self.codes.len() == 1 && self.codes.iter().all(certain)) { self.codes.clone() } else { Vec::new() }
    }
}

impl Field {
    fn lower_value(value: &Option<String>) -> String {
        value.as_deref().unwrap_or_default().to_lowercase()
    }

    pub(crate) fn hints(&self) -> Vec<String> {
        self.hints
            .iter()
            .map(|hint| hint.trim().to_lowercase())
            .filter(|hint| !hint.is_empty() && hint != "off")
            .collect()
    }

    pub(crate) fn autocomplete(&self) -> Vec<String> {
        self.autocomplete.to_lowercase().split(' ').map(str::trim).filter(|token| !token.is_empty()).map(str::to_owned).collect()
    }

    pub(crate) fn html_type(&self) -> String {
        self.html_type.to_lowercase()
    }

    fn inputmode(&self) -> String {
        self.inputmode.to_lowercase()
    }

    pub(crate) fn words(&self) -> String {
        let parts = [
            self.id_entry.clone().unwrap_or_default(),
            self.hint.clone().unwrap_or_default(),
            self.label.clone().unwrap_or_default(),
            Self::lower_value(&self.name),
            Self::lower_value(&self.html_id),
            Self::lower_value(&self.placeholder),
            Self::lower_value(&self.aria_label),
            Self::lower_value(&self.html_label),
            Self::lower_value(&self.title),
        ];
        camel(&parts.join(" ")).to_lowercase()
    }

    fn clean_words(&self) -> String {
        clean(&self.words())
    }

    fn number_class(&self) -> bool {
        self.kind == FieldKind::Number || self.inputmode() == "numeric" || self.html_type() == "number"
    }

    fn box_like(&self) -> bool {
        self.max_length == 1 || BOX_POSITION.is_match(&self.words())
    }

    fn otp_hint(&self) -> bool {
        self.autocomplete().iter().any(|token| token == "one-time-code")
            || self.hints().iter().any(|hint| hint.contains("otp") || hint.contains("one-time") || hint.contains("2fa") || hint.contains("sms"))
    }

    fn phone_class(&self) -> bool {
        self.kind == FieldKind::Phone || self.html_type() == "tel"
    }

    fn phone_hint(&self) -> bool {
        self.autocomplete().iter().any(|token| token == "tel")
            || self.hints().iter().any(|hint| hint.contains("phone") || hint == "tel")
    }

    fn country_hint(&self) -> bool {
        self.autocomplete().iter().any(|token| {
            matches!(token.as_str(), "country" | "country-name" | "postal-code" | "address-level1" | "address-level2")
        })
    }

    fn country_words(&self) -> bool {
        let raw = self.words();
        let words = NEGATED_COUNTRY.replace_all(&raw, " ");
        contains_any(
            &words,
            &[
                "country", "region", "province", "territory", "nationality", "страна", "страны", "регион", "область", "гражданств",
                "государств", "индекс", "länder", "laender", "staat", "bundesland", "nationalität", "postleitzahl", "plz", "país",
                "pais", "provincia", "región", "comunidad", "nacionalidad", "estado", "pays", "région", "département",
                "nationalité", "paese", "regione", "nazionalità", "kraj", "województwo", "wojewodztwo", "narodowość",
                "narodowosc", "państwo", "panstwo", "pocztow", "região", "regiao", "província", "nacionalidade", "国", "国名",
                "都道府県", "地域", "国籍",
            ],
        ) || bounded_any(&words, &["state", "land"], false)
    }

    fn person_name(&self) -> bool {
        self.person_name_input
            || self.hints().iter().any(|hint| hint == "name" || hint.starts_with("personname") || hint.starts_with("persongiven") || hint.starts_with("personfamily"))
            || self.autocomplete().iter().any(|token| PERSON_NAMES.contains(&token.as_str()))
    }

    fn plausible_login(&self) -> bool {
        if matches!(self.kind, FieldKind::Phone | FieldKind::Number | FieldKind::DateTime) {
            return false;
        }
        let html_type = self.html_type();
        if matches!(
            html_type.as_str(),
            "tel" | "date" | "month" | "week" | "time" | "datetime-local" | "number" | "hidden" | "search" | "checkbox" | "radio" | "password"
        ) {
            return false;
        }
        if self.inputmode() == "numeric" {
            return false;
        }
        let words = self.clean_words();
        if self.person_name() || person_name_words(&words) || date_words(&words) || search_words(&words) || amount_words(&words) {
            return false;
        }
        if self.country_words() || self.country_hint() {
            return false;
        }
        if (phone_words(&words) || self.phone_hint()) && !login_words(&words) && !email_words(&words) {
            return false;
        }
        let autocomplete = self.autocomplete();
        let hints = self.hints();
        if autocomplete.iter().any(|token| {
            token == "one-time-code" || token == "search" || token.starts_with("bday") || token.starts_with("cc-")
        }) {
            return false;
        }
        if hints.iter().any(|hint| {
            hint.starts_with("creditcard")
                || hint.starts_with("cc-")
                || hint.contains("otp")
                || hint.contains("one-time")
                || hint.contains("2fa")
                || hint.contains("sms")
                || hint.contains("bday")
                || hint.contains("birthday")
                || hint.contains("birth")
                || hint.contains("search")
                || hint == "name"
                || hint.starts_with("personname")
                || hint.starts_with("persongiven")
                || hint.starts_with("personfamily")
                || hint.contains("organization")
        }) {
            return false;
        }
        if other_codes(&words) || code_words(&words) || password_words(&words) {
            return false;
        }
        true
    }

    fn phone_login(&self) -> bool {
        let words = self.clean_words();
        let phone = self.kind == FieldKind::Phone || self.html_type() == "tel" || self.inputmode() == "tel" || phone_words(&words) || self.phone_hint();
        phone && !self.multiline && !self.person_name() && !self.country_words()
    }

    fn lone_login(&self) -> bool {
        let terminal = self.kind == FieldKind::Empty && !self.web;
        self.plausible_login() && !self.multiline && !terminal && !self.denied()
    }

    fn denied(&self) -> bool {
        self.decimal || self.inputmode() == "decimal" || denied_words(&self.clean_words())
    }

    fn strong_login(&self) -> bool {
        self.masked
            || self.autocomplete().iter().any(|token| matches!(token.as_str(), "username" | "current-password" | "new-password" | "one-time-code"))
            || self.hints().iter().any(|hint| hint.contains("username") || hint.contains("password") || hint.contains("otp") || hint.contains("one-time"))
    }

    fn marks_current(&self) -> bool {
        let hints = self.hints();
        let autocomplete = self.autocomplete();
        if autocomplete.iter().any(|token| token == "current-password") {
            return true;
        }
        if hints.iter().any(|hint| hint.contains("currentpassword") || hint.contains("current-password")) {
            return true;
        }
        let visible = [
            self.hint.clone().unwrap_or_default(),
            self.label.clone().unwrap_or_default(),
            Self::lower_value(&self.placeholder),
            Self::lower_value(&self.aria_label),
            Self::lower_value(&self.html_label),
            Self::lower_value(&self.title),
        ]
        .join(" ");
        if current_words(&clean(&visible).to_lowercase()) {
            return true;
        }
        let explicit_new = autocomplete.iter().any(|token| token == "new-password")
            || hints.iter().any(|hint| {
                hint.contains("newpassword") || hint.contains("new-password") || hint.contains("new-passwor") || hint.contains("newpass")
            });
        if explicit_new {
            return false;
        }
        current_words(&self.clean_words())
    }

    pub(crate) fn explicit_username(&self) -> bool {
        let words = self.clean_words();
        local_words(&words)
            || self.hints().iter().any(|hint| hint.contains("username") || hint.contains("nickname"))
            || self.autocomplete().iter().any(|token| token == "username" || token == "nickname")
    }

    pub(crate) fn email_like(&self) -> bool {
        self.html_type() == "email"
            || self.hints().iter().any(|hint| hint.contains("email"))
            || self.autocomplete().iter().any(|token| token == "email")
            || email_words(&self.clean_words())
    }

    fn marks_new_label(&self) -> bool {
        let words = self.clean_words();
        new_password_words(&words) && !current_words(&words)
    }

    fn marks_new_hint(&self) -> bool {
        if self.autocomplete().iter().any(|token| token == "new-password") {
            return true;
        }
        self.hints().iter().any(|hint| {
            hint.contains("newpassword") || hint.contains("new-password") || hint.contains("new-passwor") || hint.contains("newpass")
        })
    }

    fn role(&self) -> (Role, &'static str) {
        let hints = self.hints();
        let autocomplete = self.autocomplete();
        let html_type = self.html_type();
        let raw = self.clean_words();
        let number_class = self.number_class();
        let phone_class = self.phone_class();
        let password_variation = self.masked;
        let html_password = html_type == "password";
        let card = hints.iter().any(|hint| hint.starts_with("creditcard") || hint.starts_with("cc-"))
            || autocomplete.iter().any(|token| token.starts_with("cc-"));
        let otp = autocomplete.iter().any(|token| token == "one-time-code")
            || hints.iter().any(|hint| hint.contains("otp") || hint.contains("one-time") || hint.contains("2fa") || hint.contains("sms"));
        let new_hint = autocomplete.iter().any(|token| token == "new-password")
            || hints.iter().any(|hint| {
                hint.contains("newpassword") || hint.contains("new-password") || hint.contains("new-passwor") || hint.contains("newpass")
            });
        let current_hint = autocomplete.iter().any(|token| token == "current-password")
            || hints.iter().any(|hint| hint.contains("currentpassword") || hint.contains("current-password"));
        let password_hint = new_hint || current_hint || hints.iter().any(|hint| hint.contains("password") || hint.contains("passcode"));
        let user_hint = autocomplete.iter().any(|token| token == "username" || token == "email")
            || hints.iter().any(|hint| hint.contains("user") || hint.contains("email") || hint.contains("login"));
        let phone_hint = autocomplete.iter().any(|token| token == "tel") || hints.iter().any(|hint| hint.contains("phone") || hint == "tel");
        let phone_field = phone_class || phone_hint;
        let country_hint = autocomplete.iter().any(|token| {
            matches!(token.as_str(), "country" | "country-name" | "postal-code" | "address-level1" | "address-level2")
        });
        let name_hint = autocomplete.iter().any(|token| PERSON_NAMES.contains(&token.as_str()))
            || hints.iter().any(|hint| {
                hint == "name" || hint.starts_with("personname") || hint.starts_with("persongiven") || hint.starts_with("personfamily")
                    || hint.contains("organization")
            });
        let date_hint = autocomplete.iter().any(|token| token.starts_with("bday"))
            || hints.iter().any(|hint| hint.contains("bday") || hint.contains("birthday") || hint.contains("birth"))
            || self.kind == FieldKind::DateTime
            || matches!(html_type.as_str(), "date" | "month" | "week" | "time" | "datetime-local");
        let search_hint = html_type == "search" || autocomplete.iter().any(|token| token == "search") || hints.iter().any(|hint| hint.contains("search"));
        let code_keyword = code_words(&raw);
        let password_keyword = password_words(&raw);
        let login_keyword = login_words(&raw) || user_hint;
        let identifier_keyword = identifier_words(&raw) && !password_keyword;
        if card {
            return (Role::Other, "card hint");
        }
        if search_hint {
            return (Role::Other, "search field");
        }
        if date_hint {
            return (Role::Other, "date hint");
        }
        if name_hint {
            return (Role::Other, "name hint");
        }
        if country_hint {
            return (Role::Other, "country hint");
        }
        if otp {
            return (Role::Code, "one-time-code hint");
        }
        if !phone_field && (html_password || password_variation || self.number_password) {
            if self.number_password && (MIN_CODE..=MAX_CODE).contains(&self.max_length) && !current_hint && !new_hint {
                return (Role::Code, "numeric password with code length");
            }
            if html_type == "text" && login_keyword && !password_keyword {
                return (Role::Username, "text input with login word");
            }
            if identifier_keyword && !user_hint {
                return (Role::Username, "masked account identifier");
            }
            return (Role::Password, "password input");
        }
        if !phone_field && password_hint {
            if html_type == "text" && login_keyword && !password_keyword {
                return (Role::Username, "text input with login word and password mention");
            }
            if identifier_keyword {
                return (Role::Username, "account identifier with password mention");
            }
            return (Role::Password, "password hint or word");
        }
        if autocomplete.iter().any(|token| token == "username" || token == "email") {
            return (Role::Username, "username or email autocomplete");
        }
        if user_hint {
            return (Role::Username, "user hint");
        }
        if phone_field {
            if email_or_login(&raw) {
                return (Role::Username, "phone field named as login");
            }
            if phone_words(&raw) {
                return (Role::Other, "phone field");
            }
            if code_keyword {
                return (Role::Code, "phone field named as code");
            }
            return (Role::Other, "phone field");
        }
        if html_type == "email" {
            return (Role::Username, "email input");
        }
        if self.country_words() {
            return (Role::Other, "country field");
        }
        if other_codes(&raw) {
            return (Role::Other, "other code word");
        }
        if amount_words(&raw) {
            return (Role::Other, "amount field");
        }
        if code_keyword {
            return (Role::Code, "code word");
        }
        if password_keyword {
            return (Role::Password, "password word");
        }
        if person_name_words(&raw) {
            return (Role::Other, "name word");
        }
        if date_words(&raw) {
            return (Role::Other, "date word");
        }
        if login_keyword {
            return (Role::Username, "login word");
        }
        if phone_words(&raw) {
            return (Role::Other, "phone word");
        }
        if number_class && (MIN_CODE..=MAX_CODE).contains(&self.max_length) {
            return (Role::Code, "numeric field with code length");
        }
        (Role::Other, "no login signals")
    }
}

fn screen_mode(screen: &str, buttons: &str) -> (Screen, &'static str) {
    let signup = signup_screen(screen);
    let signin = signin_screen(screen);
    if signup && !signin {
        return (Screen::Signup, "screen says sign up");
    }
    if signin && !signup {
        return (Screen::Signin, "screen says sign in");
    }
    if signup {
        let signup_button = signup_screen(buttons);
        let signin_button = signin_screen(buttons);
        if signup_button && !signin_button {
            return (Screen::Signup, "button says sign up");
        }
        if signin_button && !signup_button {
            return (Screen::Signin, "button says sign in");
        }
    }
    (Screen::Unknown, "no screen wording")
}

fn fresh_passwords(fields: &[Field], passwords: &[usize], mode: Screen, change: bool) -> Vec<usize> {
    if passwords.is_empty() {
        return Vec::new();
    }
    let current: Vec<usize> = passwords.iter().copied().filter(|index| fields[*index].marks_current()).collect();
    if !current.is_empty() && current.len() < passwords.len() {
        return passwords.iter().copied().filter(|index| !current.contains(index)).collect();
    }
    if passwords.len() >= 3 {
        return passwords[1..].to_vec();
    }
    if passwords.len() == 2 {
        return passwords.to_vec();
    }
    let index = passwords[0];
    let field = &fields[index];
    if field.marks_current() {
        return Vec::new();
    }
    if field.marks_new_label() {
        return vec![index];
    }
    if field.marks_new_hint() && mode != Screen::Signin {
        return vec![index];
    }
    if mode == Screen::Signup {
        return vec![index];
    }
    if change && field.marks_new_label() {
        return vec![index];
    }
    Vec::new()
}

pub fn classify(input: &Input) -> Verdict {
    let count = input.fields.len();
    let mut roles: Vec<Role> = vec![Role::Other; count];
    let mut reasons: Vec<String> = vec![String::new(); count];
    let mut work: Vec<usize> = Vec::new();
    for (index, field) in input.fields.iter().enumerate() {
        if !field.visible {
            reasons[index] = "hidden".into();
            continue;
        }
        let (role, why) = field.role();
        roles[index] = role;
        reasons[index] = why.into();
        work.push(index);
    }
    let mut notes: Vec<String> = Vec::new();
    let focused = work.iter().copied().find(|index| input.fields[*index].focused);
    if input.manual
        && let Some(index) = focused.filter(|index| roles[*index] == Role::Other && reasons[*index] == "no login signals")
    {
        let field = &input.fields[index];
        let guess = if field.number_class() {
            Some((Role::Code, "manual request: numeric field"))
        } else if field.plausible_login() {
            Some((Role::Username, "manual request"))
        } else {
            None
        };
        if let Some((role, why)) = guess {
            roles[index] = role;
            reasons[index] = why.into();
            notes.push("manual request decided the focused field".into());
        }
    }
    let mut best: Vec<usize> = Vec::new();
    let mut run: Vec<usize> = Vec::new();
    for index in &work {
        let field = &input.fields[*index];
        if (field.max_length == 1 || field.box_like()) && (roles[*index] == Role::Other || roles[*index] == Role::Code) {
            run.push(*index);
        } else {
            run.clear();
        }
        if run.len() > best.len() {
            best = run.clone();
        }
    }
    let boxes = (MIN_BOXES..=MAX_BOXES).contains(&best.len());
    if boxes {
        for index in &best {
            roles[*index] = Role::Code;
            reasons[*index] = "digit boxes".into();
        }
        notes.push(format!("{} digit boxes", best.len()));
    }
    let screen = input.screen.to_lowercase();
    let buttons = input.buttons.to_lowercase();
    let (mode, mode_why) = screen_mode(&screen, &buttons);
    let reset = change_screen(&screen) || change_screen(&buttons);
    let history_signal = input.previous_modes.iter().any(|mode| *mode != Screen::Unknown);
    let masked = work.iter().any(|index| roles[*index] == Role::Password);
    let phone_sign_in = input.phone_logins && (mode == Screen::Signin || signin_screen(&buttons));
    let login_context = input.manual || masked || phone_sign_in || mode != Screen::Unknown || reset || history_signal || !input.previous.is_empty() || login_place(&input.place);
    let code_context = input.manual
        || code_words(&screen)
        || sms_words(&screen)
        || work.iter().any(|index| input.fields[*index].otp_hint() || code_words(&input.fields[*index].clean_words()));
    for index in &work {
        let field = &input.fields[*index];
        let doubtful = roles[*index] == Role::Username || roles[*index] == Role::Code && WEAK_CODE.contains(&reasons[*index].as_str());
        if doubtful && field.denied() && !field.strong_login() && !(masked && roles[*index] == Role::Username) {
            roles[*index] = Role::Other;
            reasons[*index] = "never offered here".into();
            continue;
        }
        let weak = match roles[*index] {
            Role::Username => WEAK_LOGIN.contains(&reasons[*index].as_str()) && !login_context,
            Role::Code => WEAK_CODE.contains(&reasons[*index].as_str()) && !code_context,
            _ => false,
        };
        if weak {
            roles[*index] = Role::Other;
            reasons[*index] = "no login evidence".into();
        }
    }
    if !login_context {
        notes.push("no login context".into());
    }
    let passwords: Vec<usize> = work.iter().copied().filter(|index| roles[*index] == Role::Password).collect();
    let codes: Vec<usize> = work.iter().copied().filter(|index| roles[*index] == Role::Code).collect();
    let contiguous = codes.windows(2).all(|pair| pair[1] == pair[0] + 1);
    let signals = codes.iter().filter(|index| input.fields[**index].box_like() || input.fields[**index].otp_hint()).count();
    let split_boxes = boxes
        || ((MIN_BOXES..=MAX_BOXES).contains(&codes.len()) && contiguous && signals >= codes.len() - 1);
    if split_boxes && !boxes {
        notes.push(format!("{} split code boxes", codes.len()));
    }
    let contact = passwords.is_empty()
        && work.iter().any(|index| roles[*index] == Role::Other && input.fields[*index].person_name());
    let mut usernames: Vec<usize> = if contact {
        notes.push("contact form: no username".into());
        Vec::new()
    } else {
        work.iter().copied().filter(|index| roles[*index] == Role::Username).collect()
    };
    let first_password = work.iter().position(|index| roles[*index] == Role::Password);
    if usernames.is_empty()
        && !passwords.is_empty()
        && let Some(position) = first_password
    {
        let pick = work[..position].iter().rev().copied().find(|index| {
            roles[*index] == Role::Other && input.fields[*index].plausible_login()
        });
        if let Some(index) = pick {
            usernames = vec![index];
            roles[index] = Role::Username;
            reasons[index] = "login name before the first password".into();
            notes.push(format!("field {} is the login name before the password", index));
        }
    }
    if usernames.is_empty() && passwords.is_empty() && codes.is_empty() && !contact && login_context {
        let candidates: Vec<usize> = work
            .iter()
            .copied()
            .filter(|index| {
                let field = &input.fields[*index];
                roles[*index] == Role::Other && (field.lone_login() || (phone_sign_in && field.phone_login() && !field.denied()))
            })
            .collect();
        let pick = focused.filter(|index| candidates.contains(index)).or_else(|| candidates.first().copied());
        if let Some(index) = pick {
            usernames = vec![index];
            roles[index] = Role::Username;
            reasons[index] = "only plausible login field".into();
            notes.push(format!("field {} is the only plausible login", index));
        }
    }
    notes.push(mode_why.into());
    let before_password = |index: usize| first_password.and_then(|position| work.iter().position(|item| item == &index).map(|at| at < position));
    let login = usernames
        .iter()
        .copied()
        .find(|index| Some(*index) == focused)
        .or_else(|| {
            let before: Vec<usize> = usernames.iter().copied().filter(|index| before_password(*index).unwrap_or(true)).collect();
            before
                .iter()
                .copied()
                .rev()
                .find(|index| input.fields[*index].explicit_username() && !input.fields[*index].email_like())
                .or_else(|| before.iter().copied().rev().find(|index| !input.fields[*index].email_like()))
                .or_else(|| before.last().copied())
        })
        .or_else(|| usernames.first().copied());
    let label_login = label_login(&input.screen);
    let fresh = fresh_passwords(&input.fields, &passwords, mode, change_screen(&screen));
    let code_text: String = codes.iter().map(|index| input.fields[*index].words()).collect::<Vec<_>>().join(" ");
    let code_hint_sms = codes.iter().any(|index| {
        input.fields[*index].hints().iter().any(|hint| hint.contains("sms") || hint.contains("otp"))
    });
    let email_code = !codes.is_empty()
        && if email_words(&screen) && !sms_words(&screen) {
            true
        } else if sms_words(&screen) && !email_words(&screen) {
            false
        } else {
            email_words(&code_text) && !sms_words(&code_text) && !code_hint_sms
        };
    let user_words = login.map(|index| input.fields[index].clean_words()).unwrap_or_default();
    let local = !usernames.is_empty()
        && passwords.is_empty()
        && codes.is_empty()
        && (user_words.contains('@')
            || local_words(&screen) && fixed_domain(&screen)
            || local_words(&user_words) && fixed_domain(&user_words));
    if local {
        notes.push("username field with a fixed domain".into());
    }
    if email_code {
        notes.push("e-mail code screen".into());
    }
    let unmarked = passwords.len() == 1
        && passwords.iter().all(|index| {
            let field = &input.fields[*index];
            !field.marks_current() && !field.marks_new_label() && !field.marks_new_hint()
        });
    let unknown = !passwords.is_empty() && fresh.is_empty() && mode == Screen::Unknown && !history_signal && unmarked && !contact;
    if unknown {
        notes.push("no sign-in or sign-up signal".into());
    }
    let mut current_signature: Vec<String> = Vec::new();
    if let Some(index) = login {
        current_signature.push(input.fields[index].key.clone());
    }
    current_signature.extend(passwords.iter().map(|index| input.fields[*index].key.clone()));
    current_signature.extend(codes.iter().map(|index| input.fields[*index].key.clone()));
    let current_signature = current_signature.join(",");
    let steps = input
        .previous
        .iter()
        .map(|signature| signature.join(","))
        .filter(|signature| signature != &current_signature)
        .collect::<HashSet<_>>()
        .len();
    Verdict {
        roles,
        reasons,
        usernames,
        passwords,
        codes,
        fresh: fresh.clone(),
        login,
        label_login,
        signup: !fresh.is_empty(),
        reset,
        local_part: local,
        email_code,
        code_boxes: split_boxes,
        screen: mode,
        steps: steps as u32,
        unknown,
        notes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(hint: Option<&str>, kind: FieldKind, hints: &[&str]) -> Field {
        Field {
            key: hint.unwrap_or_default().into(),
            hint: hint.map(str::to_owned),
            kind,
            hints: hints.iter().map(|hint| (*hint).to_owned()).collect(),
            visible: true,
            max_length: -1,
            ..Field::default()
        }
    }

    fn web(html_type: &str, autocomplete: &str, attrs: (&str, &str)) -> Field {
        Field {
            key: attrs.1.into(),
            html_type: html_type.into(),
            autocomplete: autocomplete.into(),
            name: Some(attrs.1.into()),
            html_label: Some(attrs.0.into()),
            kind: FieldKind::Text,
            web: true,
            visible: true,
            max_length: -1,
            ..Field::default()
        }
    }

    fn text(hint: &str) -> Field {
        let mut field = field(Some(hint), FieldKind::Text, &[]);
        field.key = hint.into();
        field
    }

    fn password(hint: &str, hints: &[&str]) -> Field {
        let mut field = field(Some(hint), FieldKind::Text, hints);
        field.masked = true;
        field
    }

    fn classify_fields(fields: Vec<Field>) -> Verdict {
        classify(&Input { fields, ..Input::default() })
    }

    fn role_names(verdict: &Verdict) -> Vec<Role> {
        verdict.roles.clone()
    }

    #[test]
    fn hint_keywords_beat_without_country_code_and_without_code() {
        let mut email = field(Some("Email/Phone (without country code)"), FieldKind::Text, &["username"]);
        email.html_type = "email".into();
        let verdict = classify_fields(vec![email, password("Password", &["password"])]);
        assert_eq!(role_names(&verdict), vec![Role::Username, Role::Password]);
        assert_eq!(verdict.usernames, vec![0]);
        assert_eq!(verdict.passwords, vec![1]);

        let mut bybit = field(Some("Enter email/phone (without code)"), FieldKind::Text, &[]);
        bybit.html_type = "text".into();
        let verdict = classify_fields(vec![bybit, password("Password", &["password"])]);
        assert_eq!(role_names(&verdict), vec![Role::Username, Role::Password]);
        assert!(verdict.passwords.len() == 1 && verdict.fresh.is_empty());

        let page = classify_fields(vec![
            web("email", "", ("Email/Phone (without country code)", "email")),
            web("password", "current-password", ("Password", "password")),
        ]);
        assert_eq!(role_names(&page), vec![Role::Username, Role::Password]);
    }

    #[test]
    fn masked_account_identifiers_are_usernames() {
        let mut id = field(Some("Account ID"), FieldKind::Text, &["passwordAuto"]);
        id.masked = true;
        let mut number = field(Some("Account number"), FieldKind::Text, &["password"]);
        number.masked = true;
        let verdict = classify_fields(vec![id, number]);
        assert_eq!(role_names(&verdict), vec![Role::Username, Role::Username]);
        assert!(verdict.passwords.is_empty());
    }

    #[test]
    fn phone_date_and_name_fields_are_not_usernames() {
        let mut phone = field(Some("Phone number"), FieldKind::Phone, &["phoneNumber"]);
        phone.html_type = "tel".into();
        let mut month = field(Some("Month"), FieldKind::Number, &["bday-month"]);
        month.html_type = "number".into();
        let name = field(Some("First name"), FieldKind::Text, &["personGivenName"]);
        let mut email = field(Some("Email"), FieldKind::Text, &["email"]);
        email.html_type = "email".into();
        let verdict = classify_fields(vec![phone, month, name, email, password("Password", &["password"])]);
        assert_eq!(role_names(&verdict), vec![Role::Other, Role::Other, Role::Other, Role::Username, Role::Password]);
        assert_eq!(verdict.usernames, vec![3]);
    }

    #[test]
    fn bare_text_field_is_a_username_only_on_a_sign_in_screen_and_search_is_not() {
        let verdict = classify_fields(vec![text("")]);
        assert_eq!(role_names(&verdict), vec![Role::Other], "a bare field alone is no evidence");
        let verdict = classify(&Input { fields: vec![text("")], screen: "Sign in".into(), ..Input::default() });
        assert_eq!(role_names(&verdict), vec![Role::Username]);
        assert_eq!(verdict.usernames, vec![0]);
        assert!(verdict.passwords.is_empty());

        let mut search = text("Search");
        search.kind = FieldKind::Text;
        let verdict = classify_fields(vec![search, password("Password", &["password"])]);
        assert_eq!(role_names(&verdict), vec![Role::Other, Role::Password]);
        assert!(verdict.usernames.is_empty());
    }

    #[test]
    fn sign_up_screen_and_new_password_hints_decide_fresh() {
        let signup = classify(&Input {
            fields: vec![web("email", "email", ("Email", "email")), web("password", "password", ("Password", "password"))],
            screen: "Create account".into(),
            ..Input::default()
        });
        assert_eq!(role_names(&signup), vec![Role::Username, Role::Password]);
        assert_eq!(signup.fresh, vec![1]);
        assert!(signup.signup);

        let signin = classify(&Input {
            fields: vec![web("email", "email", ("Email", "email")), web("password", "new-password", ("Password", "password"))],
            screen: "Sign in".into(),
            ..Input::default()
        });
        assert!(signin.fresh.is_empty());
        assert!(!signin.signup);

        let plain = classify(&Input {
            fields: vec![password("Password", &["password"])],
            screen: "Welcome back".into(),
            ..Input::default()
        });
        assert!(plain.fresh.is_empty());
    }

    #[test]
    fn a_new_password_hint_beats_a_current_password_id_or_name() {
        let email = web("email", "username", ("Email", "email"));
        let mut by_hint = password("Password", &["new-password"]);
        by_hint.html_type = "password".into();
        by_hint.name = Some("password".into());
        by_hint.html_id = Some("current-password".into());
        let hint = classify(&Input {
            fields: vec![email.clone(), by_hint],
            screen: "Welcome to Figma".into(),
            buttons: "Create account".into(),
            ..Input::default()
        });
        assert_eq!(hint.fresh, vec![1]);
        assert!(hint.signup);

        let mut by_autocomplete = password("Password", &[]);
        by_autocomplete.html_type = "password".into();
        by_autocomplete.name = Some("current-password".into());
        by_autocomplete.html_id = Some("current-password".into());
        by_autocomplete.autocomplete = "new-password".into();
        let autocomplete = classify(&Input {
            fields: vec![email, by_autocomplete],
            screen: "Welcome to Figma".into(),
            buttons: "Create account".into(),
            ..Input::default()
        });
        assert_eq!(autocomplete.fresh, vec![1]);
        assert!(autocomplete.signup);
    }

    #[test]
    fn two_new_password_fields_are_both_fresh_and_three_skip_the_first() {
        let two = classify_fields(vec![password("New password", &["new-password"]), password("Confirm password", &["new-password"])]);
        assert_eq!(two.fresh, vec![0, 1]);
        let three = classify_fields(vec![
            password("Current password", &["current-password"]),
            password("New password", &["new-password"]),
            password("Confirm password", &["new-password"]),
        ]);
        assert_eq!(three.fresh, vec![1, 2]);
    }

    #[test]
    fn email_code_is_a_code_and_e_mail_wins_over_sms() {
        let mut code = field(Some("Code"), FieldKind::Number, &["one-time-code"]);
        code.html_type = "number".into();
        code.max_length = 6;
        let verdict = classify(&Input {
            fields: vec![code],
            screen: "Verify email enter code from email".into(),
            ..Input::default()
        });
        assert_eq!(role_names(&verdict), vec![Role::Code]);
        assert!(verdict.email_code);

        let mut code = field(Some("Code"), FieldKind::Number, &[]);
        code.html_type = "number".into();
        code.max_length = 6;
        let sms = classify(&Input {
            fields: vec![code],
            screen: "Verify phone we sent an sms code".into(),
            ..Input::default()
        });
        assert_eq!(role_names(&sms), vec![Role::Code]);
        assert!(!sms.email_code);
    }

    #[test]
    fn numeric_password_with_code_length_is_a_code() {
        let mut code = field(Some("Code"), FieldKind::Number, &[]);
        code.number_password = true;
        code.max_length = 6;
        let verdict = classify_fields(vec![code]);
        assert_eq!(role_names(&verdict), vec![Role::Code]);
        assert_eq!(verdict.codes, vec![0]);
    }

    #[test]
    fn hidden_fields_are_ignored() {
        let mut old = password("Old password", &["password"]);
        old.key = "old".into();
        old.visible = false;
        let mut stale = password("Stale password", &["password"]);
        stale.key = "stale".into();
        stale.visible = false;
        let mut email = field(Some("Email"), FieldKind::Text, &["username"]);
        email.key = "email".into();
        let mut pass = password("Password", &["password"]);
        pass.key = "pass".into();
        let verdict = classify_fields(vec![old, stale, email, pass]);
        assert_eq!(role_names(&verdict), vec![Role::Other, Role::Other, Role::Username, Role::Password]);
        assert_eq!(verdict.passwords, vec![3]);
        assert_eq!(verdict.reasons[0], "hidden");
    }

    #[test]
    fn local_part_username_field_with_fixed_domain() {
        let mut field = field(Some("Username"), FieldKind::Text, &["emailAddress"]);
        field.key = "user".into();
        let verdict = classify(&Input {
            fields: vec![field],
            screen: "Create proton account username proton.me".into(),
            ..Input::default()
        });
        assert_eq!(role_names(&verdict), vec![Role::Username]);
        assert!(verdict.local_part);
    }

    #[test]
    fn full_email_username_is_not_a_local_part() {
        let mut field = field(Some("Email"), FieldKind::Text, &["username"]);
        field.html_type = "email".into();
        let verdict = classify_fields(vec![field]);
        assert_eq!(role_names(&verdict), vec![Role::Username]);
        assert!(!verdict.local_part);
    }

    #[test]
    fn web_text_input_with_new_password_hint_stays_a_username() {
        let verdict = classify_fields(vec![
            web("text", "new-password", ("Username", "username")),
            web("password", "new-password", ("Password", "password")),
            web("password", "new-password", ("Repeat password", "repeat")),
        ]);
        assert_eq!(role_names(&verdict), vec![Role::Username, Role::Password, Role::Password]);
        assert_eq!(verdict.fresh, vec![1, 2]);
    }

    #[test]
    fn a_login_before_the_first_password_is_picked_even_when_unnamed() {
        let mut field = field(None, FieldKind::Text, &[]);
        field.hint = None;
        field.id_entry = Some("editText".into());
        let verdict = classify_fields(vec![field, password("Password", &["password"])]);
        assert_eq!(role_names(&verdict), vec![Role::Username, Role::Password]);
        assert_eq!(verdict.usernames, vec![0]);
    }

    #[test]
    fn manual_request_guesses_the_focused_field() {
        let mut other = field(Some("Field 7"), FieldKind::Text, &[]);
        other.focused = true;
        let verdict = classify(&Input { fields: vec![password("Password", &["password"]), other], manual: true, ..Input::default() });
        assert_eq!(role_names(&verdict), vec![Role::Password, Role::Username]);

        let mut number = field(Some("Field 8"), FieldKind::Number, &[]);
        number.focused = true;
        let verdict = classify(&Input { fields: vec![number], manual: true, ..Input::default() });
        assert_eq!(role_names(&verdict), vec![Role::Code]);
        assert!(verdict.certain_codes().is_empty(), "a guess on request is never filled by itself");
    }

    #[test]
    fn digit_boxes_become_code() {
        let mut boxes: Vec<Field> = (0..6)
            .map(|index| Field { key: format!("box{index}"), hint: Some(format!("Digit {}", index + 1)), max_length: 1, visible: true, kind: FieldKind::Number, ..Field::default() })
            .collect();
        boxes[2].focused = true;
        let verdict = classify_fields(boxes);
        assert_eq!(verdict.codes.len(), 6);
        assert!(verdict.passwords.is_empty());
        assert!(verdict.code_boxes);
        assert_eq!(verdict.certain_codes(), verdict.codes, "digit boxes are certainly a code");
    }

    #[test]
    fn booking_and_zoom_boxes_without_a_max_length_are_split_boxes() {
        let booking: Vec<Field> = (0..6)
            .map(|index| {
                let mut field = web(
                    "text",
                    "one-time-code",
                    (&format!("Enter verification code character {} of 6", index + 1), &format!("code_{index}")),
                );
                field.max_length = -1;
                field
            })
            .collect();
        let verdict = classify_fields(booking);
        assert_eq!(verdict.codes.len(), 6);
        assert!(verdict.code_boxes);

        let zoom: Vec<Field> = (0..6)
            .map(|index| {
                let hint = if index == 0 { "Enter your PIN code".to_owned() } else { format!("Digit {} of 6", index + 1) };
                let mut field = field(Some(&hint), FieldKind::Number, &[]);
                field.max_length = -1;
                field
            })
            .collect();
        let verdict = classify_fields(zoom);
        assert_eq!(verdict.codes.len(), 6);
        assert!(verdict.code_boxes);
    }

    #[test]
    fn one_code_field_is_not_a_split_box() {
        let code = field(Some("Verification code"), FieldKind::Number, &["one-time-code"]);
        let verdict = classify_fields(vec![code]);
        assert_eq!(verdict.codes, vec![0]);
        assert!(!verdict.code_boxes);
        assert_eq!(verdict.certain_codes(), vec![0], "a one-time-code field is certainly a code");
    }

    #[test]
    fn a_bare_number_on_a_code_screen_is_offered_but_not_certain() {
        let mut number = field(Some("Field 8"), FieldKind::Number, &[]);
        number.max_length = 6;
        let verdict = classify(&Input { fields: vec![number], screen: "Two-step verification".into(), ..Input::default() });
        assert_eq!(verdict.codes, vec![0]);
        assert!(verdict.certain_codes().is_empty());
    }

    #[test]
    fn contact_form_without_password_has_no_username() {
        let first = field(Some("First name"), FieldKind::Text, &["personGivenName"]);
        let last = field(Some("Last name"), FieldKind::Text, &["personFamilyName"]);
        let email = field(Some("Email"), FieldKind::Text, &["email"]);
        let verdict = classify_fields(vec![first, last, email]);
        assert!(verdict.usernames.is_empty());
    }

    #[test]
    fn steps_count_distinct_earlier_forms() {
        let mut email = field(Some("Email"), FieldKind::Text, &["username"]);
        email.key = "email".into();
        let mut pass = password("Password", &["password"]);
        pass.key = "pass".into();
        let input = Input {
            fields: vec![email, pass],
            previous: vec![vec!["email".into()], vec!["email".into(), "pass".into()], vec!["phone".into()]],
            ..Input::default()
        };
        let verdict = classify(&input);
        assert_eq!(verdict.steps, 2);
    }

    #[test]
    fn screen_wording_in_nine_languages_is_recognised() {
        assert!(signup_screen("создать аккаунт"));
        assert!(signup_screen("registrarse"));
        assert!(signup_screen("créer un compte"));
        assert!(signup_screen("zarejestruj"));
        assert!(signin_screen("введите пароль"));
        assert!(signin_screen("anmelden"));
        assert!(signin_screen("se connecter"));
        assert!(change_screen("сменить пароль"));
        assert!(change_screen("modifier le mot de passe"));
        assert!(change_screen("パスワードを変更"));
    }

    #[test]
    fn hints_win_over_country_and_code_words() {
        let mut country = field(Some("Country/region"), FieldKind::Text, &[]);
        country.visible = true;
        let card = field(Some("Card number"), FieldKind::Text, &["creditCardNumber"]);
        let invite = field(Some("Invite code"), FieldKind::Text, &[]);
        let promo = field(Some("Promo code"), FieldKind::Text, &[]);
        let verdict = classify_fields(vec![country, card, invite, promo, password("Password", &["password"])]);
        assert_eq!(role_names(&verdict), vec![Role::Other, Role::Other, Role::Other, Role::Other, Role::Password]);
    }

    fn web_binance() -> Field {
        web("email", "", ("Email/Phone (without country code)", "email"))
    }

    #[test]
    fn web_binance_and_bybit_shapes() {
        let verdict = classify_fields(vec![web_binance(), web("password", "current-password", ("Password", "password"))]);
        assert_eq!(role_names(&verdict), vec![Role::Username, Role::Password]);
        let bybit = web("text", "", ("Enter email/phone (without code)", "email"));
        let verdict = classify_fields(vec![bybit, web("password", "password", ("Password", "password"))]);
        assert_eq!(role_names(&verdict), vec![Role::Username, Role::Password]);
    }

    #[test]
    fn ivpn_mullvad_masked_and_truncated_hints() {
        let mut auto = field(Some("Account ID"), FieldKind::Text, &["passwordAuto"]);
        auto.masked = true;
        assert_eq!(role_names(&classify_fields(vec![auto])), vec![Role::Username]);

        let truncated = Field {
            key: "p".into(),
            hint: Some("Password".into()),
            hints: vec!["new-passwor".into()],
            masked: true,
            visible: true,
            max_length: -1,
            kind: FieldKind::Text,
            ..Field::default()
        };
        let verdict = classify_fields(vec![truncated]);
        assert_eq!(role_names(&verdict), vec![Role::Password]);
        assert_eq!(verdict.fresh, vec![0]);
    }

    #[test]
    fn proton_mail_hints_email_address_local_part() {
        let mut field = field(Some("Username"), FieldKind::Text, &["emailAddress"]);
        field.html_type = "text".into();
        let verdict = classify(&Input {
            fields: vec![field],
            screen: "Create account username at proton.me".into(),
            ..Input::default()
        });
        assert_eq!(role_names(&verdict), vec![Role::Username]);
        assert!(verdict.local_part);
    }

    #[test]
    fn tuta_username_input_with_new_password_autocomplete() {
        let verdict = classify_fields(vec![
            web("text", "new-password", ("Username", "username")),
            web("password", "new-password", ("Password", "password")),
            web("password", "new-password", ("Repeat", "repeat")),
        ]);
        assert_eq!(role_names(&verdict), vec![Role::Username, Role::Password, Role::Password]);
    }

    #[test]
    fn goodreads_otp_tel_field_is_code() {
        let mut field = field(Some("Enter security code"), FieldKind::Phone, &[]);
        field.html_type = "tel".into();
        let verdict = classify_fields(vec![field]);
        assert_eq!(role_names(&verdict), vec![Role::Code]);
    }

    #[test]
    fn snapchat_set_a_password_two_onboarding_fields_are_new() {
        let verdict = classify(&Input {
            fields: vec![web("password", "", ("Password", "password")), web("password", "", ("Password", "confirm"))],
            screen: "Set a password".into(),
            ..Input::default()
        });
        assert_eq!(verdict.fresh, vec![0, 1]);
    }

    #[test]
    fn email_code_is_not_offered_on_username_forms() {
        let mut email = field(Some("Email"), FieldKind::Text, &["username"]);
        email.html_type = "email".into();
        let verdict = classify(&Input {
            fields: vec![email],
            screen: "Sign in".into(),
            ..Input::default()
        });
        assert!(verdict.codes.is_empty());
        assert!(!verdict.email_code);
    }

    #[test]
    fn trip_new_password_hint_under_sign_in_stays_current() {
        let verdict = classify(&Input {
            fields: vec![web("email", "email", ("Email", "email")), web("password", "new-password", ("Password", "password"))],
            screen: "Sign in".into(),
            ..Input::default()
        });
        assert!(!verdict.signup);
        assert!(verdict.fresh.is_empty());
    }

    #[test]
    fn more_real_shapes_from_the_campaign() {
        let username_only = field(Some("Username or email"), FieldKind::Text, &["username"]);
        let verdict = classify(&Input { fields: vec![username_only], screen: "Sign in".into(), ..Input::default() });
        assert_eq!(verdict.usernames, vec![0]);
        assert!(verdict.passwords.is_empty());

        let mut phone_login = field(Some("Phone or email"), FieldKind::Phone, &[]);
        phone_login.html_type = "text".into();
        let verdict = classify_fields(vec![phone_login, password("Password", &["password"])]);
        assert_eq!(verdict.usernames, vec![0]);

        let mut nickname = field(Some("Nickname"), FieldKind::Text, &[]);
        nickname.html_type = "text".into();
        let verdict = classify_fields(vec![nickname, password("Password", &["password"])]);
        assert_eq!(verdict.usernames, vec![0]);

        let mut birth = field(Some("Date of birth"), FieldKind::DateTime, &[]);
        birth.html_type = "date".into();
        let verdict = classify_fields(vec![birth]);
        assert_eq!(verdict.roles, vec![Role::Other]);

        let mut invite = field(Some("Invite code"), FieldKind::Text, &[]);
        invite.html_type = "text".into();
        let verdict = classify_fields(vec![invite, password("Password", &["password"])]);
        assert_eq!(verdict.roles[0], Role::Other);

        let mut card = field(Some("Card number"), FieldKind::Text, &["creditCardNumber"]);
        card.html_type = "text".into();
        let verdict = classify_fields(vec![card]);
        assert_eq!(verdict.roles, vec![Role::Other]);
    }
    #[test]
    fn campaign_sign_up_screens_ask_for_a_new_password() {
        for (screen, hint) in [
            ("Create a password", "password"),
            ("Create password", "password"),
            ("Регистрация придумайте пароль", "password"),
            ("Passwort erstellen", "password"),
            ("Créer un compte", "password"),
        ] {
            let verdict = classify(&Input {
                fields: vec![web("password", "", ("Password", "password"))],
                screen: screen.into(),
                ..Input::default()
            });
            assert!(!verdict.fresh.is_empty(), "screen: {screen}");
            assert!(verdict.signup, "screen: {screen}");
            assert_eq!(verdict.passwords.len(), 1, "hint: {hint}");
        }
        let signin = classify(&Input {
            fields: vec![web("password", "", ("Password", "password"))],
            screen: "Sign in".into(),
            ..Input::default()
        });
        assert!(signin.fresh.is_empty());
    }

    #[test]
    fn pcloud_setup_password_truncated_hint_is_a_new_password() {
        let field = web("password", "", ("Setup password", "password"));
        let mut field = field;
        field.hints = vec!["new-passwor".into()];
        let verdict = classify_fields(vec![field]);
        assert_eq!(verdict.roles, vec![Role::Password]);
        assert_eq!(verdict.fresh, vec![0]);
    }

    #[test]
    fn yahoo_birthdate_and_dropbox_names_are_not_usernames() {
        let day = field(Some("Day"), FieldKind::Number, &[]);
        let month = field(Some("Month"), FieldKind::Number, &[]);
        let year = field(Some("Year"), FieldKind::Number, &[]);
        let first = field(Some("First name"), FieldKind::Text, &["personGivenName"]);
        let last = field(Some("Last name"), FieldKind::Text, &["personFamilyName"]);
        let verdict = classify_fields(vec![day, month, year, first, last]);
        assert!(verdict.usernames.is_empty());
        assert!(verdict.roles.iter().all(|role| *role == Role::Other));
    }

    #[test]
    fn strong_password_is_never_offered_on_sign_in_without_a_saved_entry() {
        let mut email = field(Some("Email"), FieldKind::Text, &["username"]);
        email.html_type = "email".into();
        let verdict = classify(&Input {
            fields: vec![email, web("password", "current-password", ("Password", "password"))],
            screen: "Log in to your account".into(),
            ..Input::default()
        });
        assert_eq!(verdict.usernames, vec![0]);
        assert_eq!(verdict.passwords, vec![1]);
        assert!(verdict.fresh.is_empty());
        assert!(!verdict.signup);
    }
    #[test]
    fn a_password_form_without_any_signal_is_unknown() {
        let todoist = classify_fields(vec![
            field(Some(""), FieldKind::Text, &["emailAddress"]),
            password("Password", &["password"]),
        ]);
        assert!(todoist.unknown);
        assert!(todoist.fresh.is_empty());
        assert_eq!(todoist.passwords, vec![1]);

        let deezer = classify(&Input {
            fields: vec![password("Password", &["password"])],
            previous: vec![vec!["email".into()]],
            previous_modes: vec![Screen::Unknown],
            ..Input::default()
        });
        assert!(deezer.unknown);
        assert!(deezer.fresh.is_empty());
    }

    #[test]
    fn any_sign_in_signal_keeps_a_password_form_known() {
        let wording = classify(&Input {
            fields: vec![password("Password", &["password"])],
            screen: "Sign in".into(),
            ..Input::default()
        });
        assert!(!wording.unknown);
        let russian = classify(&Input {
            fields: vec![password("Password", &["password"])],
            screen: "Войти".into(),
            ..Input::default()
        });
        assert!(!russian.unknown);
        let current = classify_fields(vec![web("password", "current-password", ("Password", "password"))]);
        assert!(!current.unknown);
        let history = classify(&Input {
            fields: vec![password("Password", &["password"])],
            previous_modes: vec![Screen::Signin],
            ..Input::default()
        });
        assert!(!history.unknown);
        let new_hint = classify_fields(vec![password("Password", &["new-password"])]);
        assert!(!new_hint.unknown);
        assert_eq!(new_hint.fresh, vec![0]);
        let pair = classify_fields(vec![password("Password", &["password"]), password("Confirm", &["password"])]);
        assert!(!pair.unknown);
        assert_eq!(pair.fresh.len(), 2);
    }

    #[test]
    fn a_username_shown_in_a_label_is_read_from_the_screen() {
        assert_eq!(label_login("Your username is alexmorgan27023"), Some("alexmorgan27023".into()));
        assert_eq!(label_login("Your username is\nalexmorgan27023\nKeep it safe"), Some("alexmorgan27023".into()));
        assert_eq!(label_login("Log in with tigardrew+trello@gmail.com"), Some("tigardrew+trello@gmail.com".into()));
        assert_eq!(label_login("Finish setting up your account\n  tigardrew+bitbucket@gmail.com  "), Some("tigardrew+bitbucket@gmail.com".into()));
        assert_eq!(label_login("Ваш логин: alex_org"), Some("alex_org".into()));
        assert_eq!(
            label_login("Reset password — Please set your new password for your Zoom account: tigardrew+zoom@gmail.com"),
            Some("tigardrew+zoom@gmail.com".into())
        );
        assert_eq!(label_login("Log in with ti****@gmail.com"), None);
        assert_eq!(label_login("Username is required"), None);
        assert_eq!(label_login("Need help? Contact support@example.com"), None);
        assert_eq!(
            label_login("Ваш код дтвееЀавлен на email: ur@eaple.com"),
            Some("ur@eaple.com".into())
        );
        assert_eq!(
            label_login("Уважаемый пользователь, ваш логин для входа в систему: test@example.com"),
            Some("test@example.com".into())
        );
        let mut password_field = password("Password", &["new-password"]);
        password_field.key = "password".into();
        let verdict = classify(&Input {
            fields: vec![password_field],
            screen: "Your username is\nalexmorgan27023".into(),
            ..Input::default()
        });
        assert_eq!(verdict.label_login.as_deref(), Some("alexmorgan27023"));
    }

    #[test]
    fn an_explicit_username_field_beats_the_email_field() {
        let email = web("email", "", ("Email", "email"));
        let username = web("text", "", ("Username", "username"));
        let mut pass = web("password", "new-password", ("Password", "password"));
        pass.masked = true;
        let verdict = classify(&Input {
            fields: vec![email, username, pass],
            screen: "Join Twitch today".into(),
            ..Input::default()
        });
        assert_eq!(verdict.usernames, vec![0, 1]);
        assert_eq!(verdict.login, Some(1));
    }

    #[test]
    fn a_reset_password_screen_is_not_a_sign_up() {
        let reset = classify(&Input {
            fields: vec![password("New password", &["password"]), password("Confirm", &["password"])],
            screen: "Reset your password\nEnter your new password".into(),
            ..Input::default()
        });
        assert!(reset.reset);
        let signup = classify(&Input {
            fields: vec![password("Create a password", &["new-password"])],
            screen: "Create your account".into(),
            ..Input::default()
        });
        assert!(!signup.reset);
    }

    #[test]
    fn manual_request_keeps_non_login_fields_other() {
        let cases = [
            ("Phone number", FieldKind::Phone),
            ("Phone number", FieldKind::Text),
            ("Date of birth", FieldKind::Text),
            ("First name", FieldKind::Text),
            ("Country", FieldKind::Text),
            ("Country code", FieldKind::Text),
            ("Amount", FieldKind::Text),
            ("Field 1", FieldKind::DateTime),
        ];
        for (hint, kind) in cases {
            let mut field = field(Some(hint), kind, &[]);
            field.focused = true;
            let verdict = classify(&Input { fields: vec![field], manual: true, ..Input::default() });
            assert_eq!(verdict.roles, vec![Role::Other], "manual request turned {hint:?} into a login");
            assert!(verdict.usernames.is_empty(), "{hint:?} became a username on a manual request");
        }
        let mut masked = field(Some("Card number"), FieldKind::Phone, &[]);
        masked.masked = true;
        masked.focused = true;
        let verdict = classify(&Input { fields: vec![masked], manual: true, ..Input::default() });
        assert_eq!(verdict.roles, vec![Role::Other]);
        assert!(verdict.usernames.is_empty());
    }

    #[test]
    fn phone_and_number_fields_are_not_usernames_under_password_signals() {
        let mut masked_phone = field(Some("Card number"), FieldKind::Phone, &[]);
        masked_phone.masked = true;
        let mut masked_number = field(Some("Phone number"), FieldKind::Text, &[]);
        masked_number.masked = true;
        let mut password_phone = field(Some("Last name"), FieldKind::Phone, &[]);
        password_phone.hint = Some("phoneNumber".into());
        password_phone.autocomplete = "current-password".into();
        let hinted_phone = field(Some("Phone number"), FieldKind::Phone, &["current-password"]);
        let hinted_text = field(Some("Phone number"), FieldKind::Text, &["phoneNumber"]);
        let mut autocomplete_phone = field(Some("Phone number"), FieldKind::Phone, &[]);
        autocomplete_phone.autocomplete = "current-password".into();
        let verdict = classify_fields(vec![masked_phone, masked_number, password_phone, hinted_phone, hinted_text, autocomplete_phone]);
        assert!(verdict.usernames.is_empty());
        assert_eq!(verdict.roles[0], Role::Other);
        assert_eq!(verdict.roles[2], Role::Other);
        assert_eq!(verdict.roles[3], Role::Other);
        assert_eq!(verdict.roles[5], Role::Other);
        assert_ne!(verdict.roles[1], Role::Username);
        assert_ne!(verdict.roles[4], Role::Username);
    }

    #[test]
    fn phone_date_name_country_and_amount_fields_in_nine_languages_are_not_usernames() {
        let rows: [(&str, [&str; 6]); 9] = [
            ("en", ["Phone number", "Date of birth", "Year", "First name", "Country", "Amount"]),
            ("ru", ["Номер телефона", "Дата рождения", "Год", "Имя", "Страна", "Сумма"]),
            ("de", ["Telefonnummer", "Geburtsdatum", "Jahr", "Vorname", "Land", "Betrag"]),
            ("es", ["Teléfono", "Fecha de nacimiento", "Año", "Nombre", "País", "Importe"]),
            ("fr", ["Numéro de téléphone", "Date de naissance", "Année", "Prénom", "Pays", "Montant"]),
            ("it", ["Numero di telefono", "Data di nascita", "Anno", "Nome", "Paese", "Importo"]),
            ("pl", ["Numer telefonu", "Data urodzenia", "Rok", "Imię", "Kraj", "Kwota"]),
            ("pt", ["Número de telefone", "Data de nascimento", "Ano", "Nome", "País", "Valor"]),
            ("ja", ["電話番号", "生年月日", "年", "名前", "国", "金額"]),
        ];
        for (language, labels) in rows {
            for label in labels {
                let only = classify_fields(vec![field(Some(label), FieldKind::Text, &[])]);
                assert!(only.usernames.is_empty(), "{language} {label} alone became a username");
                assert_ne!(only.roles[0], Role::Username, "{language} {label}");
                let before_password =
                    classify_fields(vec![field(Some(label), FieldKind::Text, &[]), password("Password", &["password"])]);
                assert!(before_password.usernames.is_empty(), "{language} {label} before a password became a login");
            }
        }
    }

    #[test]
    fn hint_only_non_login_fields_are_not_usernames() {
        let make = |hints: &[&str], autocomplete: &str| Field {
            key: "f".into(),
            hints: hints.iter().map(|hint| (*hint).to_owned()).collect(),
            autocomplete: autocomplete.into(),
            kind: FieldKind::Text,
            visible: true,
            max_length: -1,
            ..Field::default()
        };
        let cases = [
            ("phone", make(&["phoneNumber"], "")),
            ("date", make(&["bday-month"], "bday-month")),
            ("name", make(&["personGivenName"], "")),
            ("country", make(&[], "country")),
            ("card", make(&[], "cc-number")),
        ];
        for (name, field) in cases {
            let verdict = classify_fields(vec![field]);
            assert!(verdict.usernames.is_empty(), "{name} hint-only field became a username");
            assert_ne!(verdict.roles[0], Role::Username, "{name}");
        }
    }

    #[test]
    fn message_boxes_and_terminals_are_not_lone_logins() {
        let mut slack = field(Some("Message #general"), FieldKind::Text, &[]);
        slack.id_entry = Some("message_input".into());
        slack.multiline = true;
        let mut unnamed_multiline = field(None, FieldKind::Text, &[]);
        unnamed_multiline.multiline = true;
        let mut textarea = web("", "", ("", "body"));
        textarea.multiline = true;
        let mut terminal = field(None, FieldKind::Empty, &[]);
        terminal.id_entry = Some("terminal_view".into());
        let cases = [
            ("slack composer", slack),
            ("unnamed multi-line field", unnamed_multiline),
            ("web textarea", textarea),
            ("terminal", terminal),
            ("telegram message", field(Some("Message"), FieldKind::Text, &[])),
            ("russian chat", field(Some("Написать сообщение…"), FieldKind::Text, &[])),
            ("comment", field(Some("Add a comment"), FieldKind::Text, &[])),
            ("reply", field(Some("Reply to Anna"), FieldKind::Text, &[])),
        ];
        for (name, mut box_field) in cases {
            box_field.focused = true;
            let verdict = classify_fields(vec![box_field]);
            assert!(verdict.usernames.is_empty(), "{name} became a login");
            assert_eq!(verdict.roles, vec![Role::Other], "{name}");
            assert!(verdict.login.is_none(), "{name}");
        }
    }

    #[test]
    fn lone_login_fields_still_offer_logins() {
        let mut email = field(Some("Email"), FieldKind::Text, &[]);
        email.multiline = true;
        let unnamed = field(None, FieldKind::Text, &[]);
        let mut page = web("text", "", ("", "identifier"));
        page.kind = FieldKind::Empty;
        let chatwork = field(Some("chatwork"), FieldKind::Text, &[]);
        for (name, lone) in [("email", email), ("unnamed single-line", unnamed), ("web field without a type", page), ("a word that only starts with chat", chatwork)] {
            let verdict = classify(&Input { fields: vec![lone], screen: "Log in to continue".into(), ..Input::default() });
            assert_eq!(verdict.usernames, vec![0], "{name} is not offered a login");
        }
        let mut composer = field(None, FieldKind::Text, &[]);
        composer.multiline = true;
        let verdict = classify_fields(vec![composer, password("Password", &["password"])]);
        assert_eq!(verdict.usernames, vec![0], "a login before a password is still found");
    }

    fn judged(fields: Vec<Field>, screen: &str, place: &str) -> Verdict {
        classify(&Input { fields, screen: screen.into(), place: place.into(), ..Input::default() })
    }

    fn offers(verdict: &Verdict) -> bool {
        !verdict.usernames.is_empty() || !verdict.passwords.is_empty() || !verdict.codes.is_empty()
    }

    #[test]
    fn only_fields_with_login_evidence_are_offered_anything() {
        let mut amount = field(Some("Amount"), FieldKind::Number, &[]);
        amount.decimal = true;
        let mut bare_amount = field(None, FieldKind::Number, &[]);
        bare_amount.decimal = true;
        bare_amount.focused = true;
        let mut six = field(None, FieldKind::Number, &[]);
        six.max_length = 6;
        let mut note = field(None, FieldKind::Text, &[]);
        note.multiline = true;
        let mut email = field(Some("Email"), FieldKind::Text, &[]);
        email.html_type = "email".into();
        let mut name = field(Some("Name"), FieldKind::Text, &[]);
        name.person_name_input = true;
        let nothing: Vec<(&str, Vec<Field>, &str, &str)> = vec![
            ("bank transfer", vec![text("Recipient"), amount, text("Message to the recipient")], "Transfer", "com.bank.TransferActivity"),
            ("unlabelled bank transfer", vec![text(""), bare_amount, text("")], "Transfer", "com.bank.PaymentActivity"),
            ("iban and account number", vec![text("IBAN"), text("Account number"), text("Payment reference")], "New payment", ""),
            ("six digit number", vec![six.clone()], "Transfer", ""),
            ("chat", vec![text("Message")], "", "org.chat.ConversationActivity"),
            ("notes app", vec![text("Title"), note], "", "org.notes.EditorActivity"),
            ("search bar", vec![text("Search")], "", ""),
            ("profile", vec![name, email.clone()], "Profile", "com.shop.ProfileActivity"),
            ("lone email without context", vec![email.clone()], "Newsletter", "com.shop.MainActivity"),
            ("lone field without context", vec![text("")], "", ""),
        ];
        for (case, fields, screen, place) in nothing {
            let verdict = judged(fields, screen, place);
            assert!(!offers(&verdict), "{case} is offered something: {:?} {:?}", verdict.roles, verdict.reasons);
        }
        assert_eq!(judged(vec![email.clone()], "Sign in", "").usernames, vec![0], "a lone email on a sign-in screen");
        assert_eq!(judged(vec![email.clone()], "", "com.example.auth.LoginActivity").usernames, vec![0], "a lone email in a login activity");
        assert_eq!(judged(vec![email, password("Password", &[])], "", "").usernames, vec![0], "an email next to a password");
        let mut hinted = text("");
        hinted.hints = vec!["username".into()];
        assert_eq!(judged(vec![hinted], "", "").usernames, vec![0], "an autofill hint is evidence by itself");
        assert_eq!(judged(vec![six.clone()], "Enter the code we sent you", "").codes, vec![0], "a numeric field on a code screen");
        assert_eq!(classify(&Input { fields: vec![six], previous: vec![vec!["user".into()]], ..Input::default() }).codes.len(), 0, "a number after a login step without code words stays plain");
    }

    #[test]
    fn the_deny_list_stops_doubtful_guesses_and_strong_evidence_still_wins() {
        let categories = [
            ("amount", "Amount"),
            ("sum in russian", "Сумма перевода"),
            ("currency", "Währung"),
            ("iban", "IBAN"),
            ("account number", "Número de cuenta"),
            ("transfer", "Virement"),
            ("recipient", "Получатель"),
            ("payee", "Payee e-mail"),
            ("purpose", "Verwendungszweck"),
            ("reference", "Payment reference"),
            ("message", "Messaggio"),
            ("chat", "Chat"),
            ("note", "Note"),
            ("description", "Descrição"),
            ("search", "Szukaj"),
            ("coupon", "Kupon"),
            ("promo", "Promo code"),
            ("contact name", "連絡先"),
        ];
        for (category, label) in categories {
            let doubtful = field(Some(label), FieldKind::Text, &["emailAddress"]);
            let verdict = judged(vec![doubtful], "Sign in", "");
            assert!(!offers(&verdict), "{category} ({label}) is still offered: {:?} {:?}", verdict.roles, verdict.reasons);
            let hinted = field(Some(label), FieldKind::Text, &["username"]);
            assert_eq!(judged(vec![hinted], "", "").usernames, vec![0], "{category}: a username hint still wins");
            let before = field(Some(label), FieldKind::Text, &["emailAddress"]);
            assert_eq!(judged(vec![before, password("Password", &[])], "", "").usernames, vec![0], "{category}: a password in the form still wins");
        }
        let mut decimal = field(Some("Email"), FieldKind::Number, &[]);
        decimal.decimal = true;
        assert!(!offers(&judged(vec![decimal], "Sign in", "")), "a decimal field is never a login");
        let mut web_decimal = web("text", "", ("", "email"));
        web_decimal.inputmode = "decimal".into();
        assert!(!offers(&judged(vec![web_decimal], "Sign in", "")), "a decimal web field is never a login");
        let code = field(Some("Code from the SMS message"), FieldKind::Number, &[]);
        assert_eq!(judged(vec![code], "", "").codes, vec![0], "a labelled code keeps its code even with a message word");
    }

    #[test]
    fn localized_login_words_are_usernames() {
        let usernames = [
            ("en", "Username"),
            ("ru", "Имя пользователя"),
            ("de", "Benutzername"),
            ("es", "Nombre de usuario"),
            ("fr", "Nom d'utilisateur"),
            ("it", "Nome utente"),
            ("pl", "Nazwa użytkownika"),
            ("pt", "Nome de usuário"),
            ("ja", "ユーザー名"),
        ];
        for (language, label) in usernames {
            let verdict = classify_fields(vec![field(Some(label), FieldKind::Text, &[]), password("Password", &["password"])]);
            assert_eq!(verdict.usernames, vec![0], "{language} {label} is not a username");
        }
        let phones = [
            ("en", "Phone or email"),
            ("ru", "Телефон или почта"),
            ("de", "Telefon oder E-Mail"),
            ("es", "Teléfono o correo"),
            ("fr", "Téléphone ou courriel"),
            ("it", "Telefono o email"),
            ("pl", "Telefon lub poczta"),
            ("pt", "Telefone ou correio"),
            ("ja", "電話番号またはメール"),
        ];
        for (language, label) in phones {
            let verdict = classify_fields(vec![field(Some(label), FieldKind::Text, &[]), password("Password", &["password"])]);
            assert_eq!(verdict.usernames, vec![0], "{language} {label} is not a phone login");
        }
    }

    #[test]
    fn a_country_code_field_is_not_a_username() {
        let verdict =
            classify_fields(vec![field(Some("Country code"), FieldKind::Text, &[]), password("Password", &["password"])]);
        assert_eq!(verdict.roles, vec![Role::Other, Role::Password]);
        assert!(verdict.usernames.is_empty());
    }

    #[test]
    fn a_phone_field_with_a_password_type_and_a_cyrillic_login_word_is_not_a_username() {
        let field = Field {
            key: "phone".into(),
            title: Some("логин".into()),
            html_type: "password".into(),
            kind: FieldKind::Phone,
            visible: true,
            max_length: -1,
            ..Field::default()
        };
        let verdict = classify_fields(vec![field]);
        assert_eq!(verdict.roles, vec![Role::Other]);
        assert_eq!(verdict.reasons, vec!["phone field"]);
        assert!(verdict.usernames.is_empty());
        assert!(verdict.passwords.is_empty());
    }

    #[test]
    fn newpass_is_a_password_word_for_the_judge_and_the_oracle() {
        assert!(password_words("newpass"));
        let field = field(Some("newpass"), FieldKind::Text, &["newpass"]);
        let verdict = classify_fields(vec![field]);
        assert_eq!(verdict.roles, vec![Role::Password]);
        assert_eq!(verdict.passwords, vec![0]);
    }

    #[test]
    fn a_lone_phone_field_on_a_sign_in_page_is_the_login_only_when_a_saved_login_is_a_phone() {
        let mut phone = web("tel", "off", ("+7 (000) 000-00-00", ""));
        phone.inputmode = "tel".into();
        phone.kind = FieldKind::Phone;
        phone.focused = true;
        let signin = |phone_logins: bool, screen: &str, buttons: &str| {
            classify(&Input { fields: vec![phone.clone()], screen: screen.into(), buttons: buttons.into(), phone_logins, ..Input::default() }).usernames
        };
        assert_eq!(signin(true, "Войдите с Яндекс ID", "Войти"), vec![0]);
        assert_eq!(signin(true, "Log in Enter your phone number", "🇷🇺 or QR code More"), vec![0], "the sign-in can be in the page title only");
        assert!(signin(false, "Войдите с Яндекс ID", "Войти").is_empty(), "a phone field is no login without a saved phone login");
        assert!(signin(true, "Перевод по номеру телефона", "Перевести").is_empty(), "a money transfer to a phone number is no sign-in");
        let mut amount = web("tel", "off", ("Сумма перевода", "amount"));
        amount.inputmode = "tel".into();
        let verdict = classify(&Input { fields: vec![amount], screen: "Войти".into(), phone_logins: true, ..Input::default() });
        assert!(verdict.usernames.is_empty(), "an amount is never a login");
    }

}
