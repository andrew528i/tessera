use std::io::{Read, Write};

use serde::{Deserialize, Serialize};
use tessera_api::Secret;
use tessera_core::Id;
use tessera_core::form::{Field, FieldKind, Input};
use zeroize::Zeroizing;

pub const MAX_MESSAGE: usize = 64 * 1024;
pub const MAX_REPLY: usize = 1024 * 1024;
pub const MAX_FIELDS: usize = 200;
pub const MAX_TEXT: usize = 256;
pub const MAX_PAGE_TEXT: usize = 4096;

#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    TooLong,
    Truncated,
    Invalid,
}

#[derive(Debug)]
pub enum Command {
    Logins { origin: String },
    Fill { origin: String, id: Id, form: Input },
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Message {
    Logins { origin: String },
    Fill { origin: String, id: Id, form: Form },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Form {
    fields: Vec<Described>,
    #[serde(default)]
    screen: String,
    #[serde(default)]
    buttons: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Described {
    #[serde(rename = "type", default)]
    html_type: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    id: String,
    #[serde(default)]
    autocomplete: String,
    #[serde(default)]
    placeholder: String,
    #[serde(default)]
    label: String,
    #[serde(default)]
    aria_label: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    inputmode: String,
    #[serde(default = "no_limit")]
    max_length: i32,
    #[serde(default)]
    focused: bool,
}

fn no_limit() -> i32 {
    -1
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reply<T> {
    Ok(T),
    Error(&'static str),
}

#[derive(Debug, Serialize)]
pub struct Filled {
    pub values: Vec<Value>,
    pub reason: Option<&'static str>,
}

#[derive(Debug, Serialize)]
pub struct Value {
    pub index: usize,
    pub kind: &'static str,
    pub value: Secret,
}

pub fn read(reader: &mut impl Read) -> Result<Option<Zeroizing<Vec<u8>>>, Refusal> {
    let mut length = [0u8; 4];
    let mut got = 0;
    while got < length.len() {
        match reader.read(&mut length[got..]) {
            Ok(0) if got == 0 => return Ok(None),
            Ok(0) => return Err(Refusal::Truncated),
            Ok(count) => got += count,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return Err(Refusal::Truncated),
        }
    }
    let length = u32::from_ne_bytes(length) as usize;
    if length == 0 || length > MAX_MESSAGE {
        return Err(Refusal::TooLong);
    }
    let mut message = Zeroizing::new(vec![0u8; length]);
    reader.read_exact(&mut message).map_err(|_| Refusal::Truncated)?;
    Ok(Some(message))
}

pub fn write(writer: &mut impl Write, reply: &impl Serialize) -> std::io::Result<()> {
    let mut body = Zeroizing::new(serde_json::to_vec(reply).map_err(std::io::Error::other)?);
    if body.len() > MAX_REPLY {
        body = Zeroizing::new(serde_json::to_vec(&Reply::<()>::Error("failed")).map_err(std::io::Error::other)?);
    }
    let mut framed = Zeroizing::new(Vec::with_capacity(body.len() + 4));
    framed.extend_from_slice(&(body.len() as u32).to_ne_bytes());
    framed.extend_from_slice(&body);
    writer.write_all(&framed)?;
    writer.flush()
}

pub fn parse(bytes: &[u8]) -> Result<Command, Refusal> {
    let message: Message = serde_json::from_slice(bytes).map_err(|_| Refusal::Invalid)?;
    match message {
        Message::Logins { origin } => Ok(Command::Logins { origin: checked_origin(origin)? }),
        Message::Fill { origin, id, form } => Ok(Command::Fill { origin: checked_origin(origin)?, id, form: checked_form(form)? }),
    }
}

fn checked_origin(origin: String) -> Result<String, Refusal> {
    tessera_core::site::origin(&origin).map(|_| origin).ok_or(Refusal::Invalid)
}

fn checked_form(form: Form) -> Result<Input, Refusal> {
    if form.fields.len() > MAX_FIELDS || form.screen.len() > MAX_PAGE_TEXT || form.buttons.len() > MAX_PAGE_TEXT {
        return Err(Refusal::Invalid);
    }
    let fields = form.fields.into_iter().enumerate().map(|(index, described)| field(index, described)).collect::<Result<Vec<_>, _>>()?;
    Ok(Input { fields, screen: form.screen, buttons: form.buttons, manual: true, ..Input::default() })
}

fn field(index: usize, described: Described) -> Result<Field, Refusal> {
    let texts = [
        &described.html_type,
        &described.name,
        &described.id,
        &described.autocomplete,
        &described.placeholder,
        &described.label,
        &described.aria_label,
        &described.title,
        &described.inputmode,
    ];
    if texts.iter().any(|text| text.len() > MAX_TEXT) || described.max_length < -1 {
        return Err(Refusal::Invalid);
    }
    let html_type = described.html_type.to_ascii_lowercase();
    let kind = match html_type.as_str() {
        "number" => FieldKind::Number,
        "tel" => FieldKind::Phone,
        "date" | "datetime-local" | "month" | "time" | "week" => FieldKind::DateTime,
        _ => FieldKind::Text,
    };
    let present = |text: String| Some(text).filter(|text| !text.trim().is_empty());
    Ok(Field {
        key: index.to_string(),
        name: present(described.name),
        html_id: present(described.id),
        placeholder: present(described.placeholder),
        aria_label: present(described.aria_label),
        html_label: present(described.label),
        title: present(described.title),
        autocomplete: described.autocomplete,
        masked: html_type == "password",
        html_type,
        inputmode: described.inputmode,
        kind,
        max_length: described.max_length,
        visible: true,
        web: true,
        focused: described.focused,
        ..Field::default()
    })
}

pub struct Targets {
    pub username: Option<usize>,
    pub password: Option<usize>,
    pub reason: Option<&'static str>,
}

pub fn targets(form: &Input, username: Option<&str>) -> Targets {
    let verdict = tessera_core::form::classify(form);
    let password = verdict.passwords.iter().copied().find(|index| !verdict.fresh.contains(index));
    let username = verdict.login.filter(|_| !(verdict.local_part && username.is_some_and(|name| name.contains('@'))));
    let reason = match (username, password) {
        (None, None) if !verdict.fresh.is_empty() => Some("signup"),
        (None, None) => Some("no_form"),
        _ => None,
    };
    Targets { username, password, reason }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn framed(body: &[u8]) -> Vec<u8> {
        let mut bytes = (body.len() as u32).to_ne_bytes().to_vec();
        bytes.extend_from_slice(body);
        bytes
    }

    fn form(fields: &str) -> String {
        format!(r#"{{"op":"fill","origin":"https://example.com","id":"{}","form":{{"fields":{fields},"screen":"Sign in","buttons":"Sign in"}}}}"#, Id([7; 16]))
    }

    fn command(body: &str) -> Result<Command, Refusal> {
        parse(body.as_bytes())
    }

    #[test]
    fn messages_are_framed_by_a_native_length_and_bounded() {
        let mut input = std::io::Cursor::new([framed(b"{\"op\":\"x\"}"), framed(b"{}")].concat());
        assert_eq!(read(&mut input).unwrap().unwrap().as_slice(), b"{\"op\":\"x\"}");
        assert_eq!(read(&mut input).unwrap().unwrap().as_slice(), b"{}");
        assert!(read(&mut input).unwrap().is_none(), "the browser closing the pipe ends the host quietly");
        let mut long = std::io::Cursor::new(((MAX_MESSAGE + 1) as u32).to_ne_bytes().to_vec());
        assert_eq!(read(&mut long).unwrap_err(), Refusal::TooLong);
        let mut empty = std::io::Cursor::new(0u32.to_ne_bytes().to_vec());
        assert_eq!(read(&mut empty).unwrap_err(), Refusal::TooLong);
        let mut cut = std::io::Cursor::new(framed(b"{\"op\":\"logins\"}")[..8].to_vec());
        assert_eq!(read(&mut cut).unwrap_err(), Refusal::Truncated);
        let mut half = std::io::Cursor::new(vec![3u8, 0]);
        assert_eq!(read(&mut half).unwrap_err(), Refusal::Truncated);
        let mut out = Vec::new();
        write(&mut out, &Reply::Ok(["a"])).unwrap();
        assert_eq!(out, framed(br#"{"ok":["a"]}"#));
    }

    #[test]
    fn a_reply_too_large_for_the_browser_becomes_an_error() {
        let mut out = Vec::new();
        write(&mut out, &Reply::Ok("x".repeat(MAX_REPLY))).unwrap();
        assert_eq!(out, framed(br#"{"error":"failed"}"#));
    }

    #[test]
    fn only_known_requests_with_a_real_origin_pass() {
        assert!(matches!(command(r#"{"op":"logins","origin":"https://github.com"}"#), Ok(Command::Logins { origin }) if origin == "https://github.com"));
        for refused in [
            "",
            "[]",
            "not json",
            r#"{"origin":"https://github.com"}"#,
            r#"{"op":"reveal","origin":"https://github.com"}"#,
            r#"{"op":"unlock","password":"x"}"#,
            r#"{"op":"logins","origin":"https://github.com","extra":1}"#,
            r#"{"op":"logins","origin":"https://github.com/login"}"#,
            r#"{"op":"logins","origin":"https://GitHub.com"}"#,
            r#"{"op":"logins","origin":"null"}"#,
            r#"{"op":"logins","origin":"moz-extension://abc"}"#,
            r#"{"op":"logins","origin":"file:///home"}"#,
            r#"{"op":"logins","origin":7}"#,
            r#"{"op":"logins"}"#,
        ] {
            assert_eq!(command(refused).unwrap_err(), Refusal::Invalid, "{refused}");
        }
    }

    #[test]
    fn a_fill_request_needs_a_real_id_and_a_bounded_form() {
        assert!(matches!(command(&form("[]")), Ok(Command::Fill { form, .. }) if form.fields.is_empty() && form.manual));
        let bad_id = form("[]").replace(&Id([7; 16]).to_string(), "github");
        assert_eq!(command(&bad_id).unwrap_err(), Refusal::Invalid);
        let unknown = form(r#"[{"type":"text","value":"secret"}]"#);
        assert_eq!(command(&unknown).unwrap_err(), Refusal::Invalid, "a page value never travels to the host");
        let long = form(&format!(r#"[{{"label":"{}"}}]"#, "a".repeat(MAX_TEXT + 1)));
        assert_eq!(command(&long).unwrap_err(), Refusal::Invalid);
        let many = form(&format!("[{}]", vec!["{}"; MAX_FIELDS + 1].join(",")));
        assert_eq!(command(&many).unwrap_err(), Refusal::Invalid);
        let most = form(&format!("[{}]", vec!["{}"; MAX_FIELDS].join(",")));
        assert!(command(&most).is_ok());
        let screen = form("[]").replace("\"screen\":\"Sign in\"", &format!("\"screen\":\"{}\"", "a".repeat(MAX_PAGE_TEXT + 1)));
        assert_eq!(command(&screen).unwrap_err(), Refusal::Invalid);
        assert_eq!(command(&form(r#"[{"max_length":-2}]"#)).unwrap_err(), Refusal::Invalid);
    }

    fn fill_form(fields: &str) -> Input {
        match command(&form(fields)) {
            Ok(Command::Fill { form, .. }) => form,
            other => panic!("not a fill: {other:?}"),
        }
    }

    #[test]
    fn the_core_picks_the_login_and_the_current_password() {
        let sign_in = fill_form(
            r#"[{"type":"search","name":"q","placeholder":"Search"},{"type":"email","name":"login","autocomplete":"username"},{"type":"password","name":"password","autocomplete":"current-password"}]"#,
        );
        let picked = targets(&sign_in, Some("alex@example.com"));
        assert_eq!((picked.username, picked.password, picked.reason), (Some(1), Some(2), None));

        let plain = fill_form(r#"[{"type":"text","name":"user"},{"type":"password","name":"pass"}]"#);
        let picked = targets(&plain, Some("alex"));
        assert_eq!((picked.username, picked.password), (Some(0), Some(1)));

        let first_step = fill_form(r#"[{"type":"email","name":"identifier","autocomplete":"username","focused":true}]"#);
        let picked = targets(&first_step, Some("alex@example.com"));
        assert_eq!((picked.username, picked.password, picked.reason), (Some(0), None, None));
    }

    #[test]
    fn a_sign_up_form_or_a_page_without_one_gets_nothing() {
        let sign_up = fill_form(
            r#"[{"type":"password","name":"new","autocomplete":"new-password","label":"New password"},{"type":"password","name":"confirm","autocomplete":"new-password","label":"Confirm password"}]"#,
        );
        let picked = targets(&sign_up, Some("alex"));
        assert_eq!((picked.username, picked.password, picked.reason), (None, None, Some("signup")));

        let search = fill_form(r#"[{"type":"search","name":"q","placeholder":"Search"}]"#);
        let picked = targets(&search, Some("alex"));
        assert_eq!((picked.username, picked.password, picked.reason), (None, None, Some("no_form")));
    }
}
