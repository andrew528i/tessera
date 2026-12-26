use std::io::{Read, Write};

use serde::{Deserialize, Serialize};
use tessera_api::{PageFieldChange, PageSaveInput, Secret};
use tessera_core::Id;
use tessera_core::checkout::{self, Choice, Section};
use tessera_core::form::{Field, FieldKind, Input};
use zeroize::Zeroizing;

pub const MAX_MESSAGE: usize = 256 * 1024;
pub const MAX_REPLY: usize = 1000 * 1000;
pub const MAX_FIELDS: usize = 200;
const MAX_HINTS: usize = 8;
pub const MAX_TEXT: usize = 256;
pub const MAX_PAGE_TEXT: usize = 4096;
pub const MAX_QUERY: usize = 200;
pub const MAX_HOSTS: usize = 50;
pub const MAX_OPTIONS: usize = 400;
pub const MAX_NAME: usize = 64;
pub const MAX_PASSKEY_REQUEST: usize = 64 * 1024;
pub const MAX_CREDENTIAL_ID: usize = 1366;
pub const MAX_SECRET: usize = 1024;

#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    TooLong,
    Truncated,
    Invalid,
}

#[derive(Debug)]
pub struct Page {
    pub input: Input,
    pub groups: Vec<i32>,
    pub buttons: Vec<(i32, String)>,
    pub choices: Vec<Vec<Choice>>,
    pub sections: Vec<Option<Section>>,
    pub dials: Vec<Option<(String, bool)>>,
    pub hints: Vec<Vec<String>>,
    pub selected: Vec<Option<usize>>,
}

#[derive(Debug)]
pub enum Command {
    Pair { name: String, token: Secret },
    State { token: Secret },
    Unlock { token: Secret },
    Logins { token: Secret, origin: String },
    Search { token: Secret, query: String },
    Value { token: Secret, id: Id, field: Copied },
    Icons { token: Secret, hosts: Vec<String> },
    Cards { token: Secret },
    Used { token: Secret, id: Id },
    SaveCheck { token: Secret, origin: String, save: PageSaveInput },
    Save { token: Secret, origin: String, save: PageSaveInput, update: Option<Id>, as_new: bool, unless_known: bool },
    Unsave { token: Secret, id: Id },
    Editable { token: Secret, id: Id },
    Edit { token: Secret, id: Id, changes: Vec<PageFieldChange> },
    Generate { token: Secret },
    KeepGenerated { token: Secret, origin: String, password: Secret },
    Rested { token: Secret, visit: bool },
    Judge { origin: String, page: Page, previous: Option<String> },
    Fill { token: Secret, origin: String, id: Id, page: Page, anchor: Option<usize>, code: bool },
    FillCard { token: Secret, origin: String, id: Id, page: Page, anchor: Option<usize> },
    CardValue { token: Secret, id: Id, field: CopiedCard },
    Passkeys { token: Secret, origin: String, request: String, create: bool, top_origin: Option<String>, related: Option<String> },
    PasskeySign { token: Secret, origin: String, id: Id, request: String, top_origin: Option<String>, credential: Option<String>, related: Option<String> },
    PasskeyCreate { token: Secret, origin: String, request: String, top_origin: Option<String>, related: Option<String> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Copied {
    Username,
    Password,
    Code,
}

impl Copied {
    pub fn name(self) -> &'static str {
        match self {
            Self::Username => "username",
            Self::Password => "password",
            Self::Code => "code",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CopiedCard {
    Number,
    Expiry,
    Code,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Message {
    Pair { name: String, token: Secret },
    State { token: Secret },
    Unlock { token: Secret },
    Logins { token: Secret, origin: String },
    Search { token: Secret, query: String },
    Value { token: Secret, id: Id, field: Copied },
    Icons { token: Secret, hosts: Vec<String> },
    Cards { token: Secret },
    Used { token: Secret, id: Id },
    SaveCheck { token: Secret, origin: String, save: PageSaveInput },
    Save { token: Secret, origin: String, save: PageSaveInput, #[serde(default)] update: Option<Id>, #[serde(default)] as_new: bool, #[serde(default)] unless_known: bool },
    Unsave { token: Secret, id: Id },
    Editable { token: Secret, id: Id },
    Edit { token: Secret, id: Id, changes: Vec<PageFieldChange> },
    Generate { token: Secret },
    KeepGenerated { token: Secret, origin: String, password: Secret },
    Rested { token: Secret, visit: bool },
    Judge { origin: String, form: Form, #[serde(default)] previous: Option<String> },
    Fill { token: Secret, origin: String, id: Id, form: Form, #[serde(default)] anchor: Option<usize>, #[serde(default)] code: bool },
    FillCard { token: Secret, origin: String, id: Id, form: Form, #[serde(default)] anchor: Option<usize> },
    CardValue { token: Secret, id: Id, field: CopiedCard },
    Passkeys { token: Secret, origin: String, request: String, #[serde(default)] create: bool, #[serde(default)] top_origin: Option<String>, #[serde(default)] related: Option<String> },
    PasskeySign { token: Secret, origin: String, id: Id, request: String, #[serde(default)] top_origin: Option<String>, #[serde(default)] credential: Option<String>, #[serde(default)] related: Option<String> },
    PasskeyCreate { token: Secret, origin: String, request: String, #[serde(default)] top_origin: Option<String>, #[serde(default)] related: Option<String> },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Form {
    fields: Vec<Described>,
    #[serde(default)]
    screen: String,
    #[serde(default)]
    buttons: String,
    #[serde(default)]
    forms: Vec<Group>,
    #[serde(default)]
    headings: Vec<Heading>,
    #[serde(default)]
    phone_logins: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Heading {
    text: String,
    at: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Group {
    group: i32,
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
    #[serde(default = "no_group")]
    group: i32,
    #[serde(default)]
    options: Vec<Offered>,
    #[serde(default)]
    dial: String,
    #[serde(default)]
    dial_beside: bool,
    #[serde(default)]
    hints: Vec<String>,
    #[serde(default = "no_selection")]
    selected: i32,
}

fn no_selection() -> i32 {
    -1
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Offered {
    #[serde(default)]
    value: String,
    #[serde(default)]
    text: String,
}

fn no_limit() -> i32 {
    -1
}

fn no_group() -> i32 {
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<&'static str>,
    pub kind: &'static str,
    pub value: Secret,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prefix: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub first: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub national: Option<Secret>,
}

#[derive(Debug, Serialize)]
pub struct Judged {
    pub roles: Vec<Option<&'static str>>,
    pub continues: bool,
    pub sure_code: bool,
    pub sign_ups: Vec<usize>,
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
    Ok(match message {
        Message::Pair { name, token } if name.chars().count() <= MAX_NAME => Command::Pair { name, token: checked_token(token)? },
        Message::Pair { .. } => return Err(Refusal::Invalid),
        Message::State { token } => Command::State { token: checked_token(token)? },
        Message::Unlock { token } => Command::Unlock { token: checked_token(token)? },
        Message::Cards { token } => Command::Cards { token: checked_token(token)? },
        Message::Used { token, id } => Command::Used { token: checked_token(token)?, id },
        Message::SaveCheck { token, origin, save } => Command::SaveCheck { token: checked_token(token)?, origin: checked_origin(origin)?, save: checked_save(save)? },
        Message::Save { token, origin, save, update, as_new, unless_known } => {
            Command::Save { token: checked_token(token)?, origin: checked_origin(origin)?, save: checked_save(save)?, update, as_new, unless_known }
        }
        Message::Unsave { token, id } => Command::Unsave { token: checked_token(token)?, id },
        Message::Editable { token, id } => Command::Editable { token: checked_token(token)?, id },
        Message::Edit { token, id, changes } => Command::Edit { token: checked_token(token)?, id, changes: checked_changes(changes)? },
        Message::Generate { token } => Command::Generate { token: checked_token(token)? },
        Message::KeepGenerated { token, origin, password } if !password.is_empty() && password.chars().count() <= MAX_SECRET => {
            Command::KeepGenerated { token: checked_token(token)?, origin: checked_origin(origin)?, password }
        }
        Message::Rested { token, visit } => Command::Rested { token: checked_token(token)?, visit },
        Message::KeepGenerated { .. } => return Err(Refusal::Invalid),
        Message::Logins { token, origin } => Command::Logins { token: checked_token(token)?, origin: checked_origin(origin)? },
        Message::Search { token, query } if !query.trim().is_empty() && query.chars().count() <= MAX_QUERY => Command::Search { token: checked_token(token)?, query },
        Message::Search { .. } => return Err(Refusal::Invalid),
        Message::Value { token, id, field } => Command::Value { token: checked_token(token)?, id, field },
        Message::CardValue { token, id, field } => Command::CardValue { token: checked_token(token)?, id, field },
        Message::Icons { token, hosts } if hosts.len() <= MAX_HOSTS && hosts.iter().all(|host| tessera_core::site::origin(&format!("https://{host}")).is_some()) => {
            Command::Icons { token: checked_token(token)?, hosts }
        }
        Message::Icons { .. } => return Err(Refusal::Invalid),
        Message::Judge { origin, form, previous } => Command::Judge {
            origin: checked_origin(origin)?,
            page: checked_form(form)?,
            previous: previous.map(checked_origin).transpose()?,
        },
        Message::Fill { token, origin, id, form, anchor, code } => {
            let page = checked_form(form)?;
            Command::Fill { token: checked_token(token)?, origin: checked_origin(origin)?, id, anchor: checked_anchor(anchor, &page)?, page, code }
        }
        Message::FillCard { token, origin, id, form, anchor } => {
            let page = checked_form(form)?;
            Command::FillCard { token: checked_token(token)?, origin: checked_origin(origin)?, id, anchor: checked_anchor(anchor, &page)?, page }
        }
        Message::Passkeys { token, origin, request, create, top_origin, related } => Command::Passkeys {
            token: checked_token(token)?,
            origin: checked_origin(origin)?,
            request: checked_request(request)?,
            create,
            top_origin: top_origin.map(checked_origin).transpose()?,
            related: related.map(checked_related).transpose()?,
        },
        Message::PasskeySign { token, origin, id, request, top_origin, credential, related } => Command::PasskeySign {
            token: checked_token(token)?,
            origin: checked_origin(origin)?,
            id,
            request: checked_request(request)?,
            top_origin: top_origin.map(checked_origin).transpose()?,
            credential: credential.map(checked_credential).transpose()?,
            related: related.map(checked_related).transpose()?,
        },
        Message::PasskeyCreate { token, origin, request, top_origin, related } => Command::PasskeyCreate {
            token: checked_token(token)?,
            origin: checked_origin(origin)?,
            request: checked_request(request)?,
            top_origin: top_origin.map(checked_origin).transpose()?,
            related: related.map(checked_related).transpose()?,
        },
    })
}

fn checked_token(token: Secret) -> Result<Secret, Refusal> {
    let fits = (32..=128).contains(&token.len()) && token.chars().all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_'));
    if fits { Ok(token) } else { Err(Refusal::Invalid) }
}

fn checked_save(save: PageSaveInput) -> Result<PageSaveInput, Refusal> {
    let secret = |value: &str| !value.is_empty() && value.chars().count() <= MAX_SECRET;
    let fits = secret(&save.password)
        && save.current.as_deref().is_none_or(|current| secret(current))
        && save.username.as_deref().is_none_or(|name| name.chars().count() <= MAX_TEXT);
    if fits { Ok(save) } else { Err(Refusal::Invalid) }
}

fn checked_changes(changes: Vec<PageFieldChange>) -> Result<Vec<PageFieldChange>, Refusal> {
    let fits = changes.len() <= 4
        && changes.iter().all(|change| {
            let limit = if change.field == "password" { MAX_SECRET } else { MAX_PAGE_TEXT };
            matches!(change.field.as_str(), "title" | "username" | "password" | "website") && change.before.chars().count() <= limit && change.after.chars().count() <= limit
        });
    if fits { Ok(changes) } else { Err(Refusal::Invalid) }
}

fn checked_origin(origin: String) -> Result<String, Refusal> {
    tessera_core::site::origin(&origin).map(|_| origin).ok_or(Refusal::Invalid)
}

fn checked_request(request: String) -> Result<String, Refusal> {
    if request.len() <= MAX_PASSKEY_REQUEST && serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&request).is_ok() { Ok(request) } else { Err(Refusal::Invalid) }
}

fn checked_related(related: String) -> Result<String, Refusal> {
    if related.len() <= tessera_core::webauthn::MAX_RELATED_BYTES { Ok(related) } else { Err(Refusal::Invalid) }
}

fn checked_credential(credential: String) -> Result<String, Refusal> {
    let valid = (1..=MAX_CREDENTIAL_ID).contains(&credential.len()) && credential.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'));
    if valid { Ok(credential) } else { Err(Refusal::Invalid) }
}

fn checked_anchor(anchor: Option<usize>, page: &Page) -> Result<Option<usize>, Refusal> {
    match anchor {
        Some(index) if index >= page.input.fields.len() => Err(Refusal::Invalid),
        anchor => Ok(anchor),
    }
}

fn checked_form(form: Form) -> Result<Page, Refusal> {
    if form.fields.len() > MAX_FIELDS
        || form.screen.len() > MAX_PAGE_TEXT
        || form.buttons.len() > MAX_PAGE_TEXT
        || form.forms.len() > MAX_FIELDS
        || form.forms.iter().any(|group| group.buttons.len() > MAX_PAGE_TEXT)
        || form.headings.len() > MAX_FIELDS
        || form.headings.iter().any(|heading| too_long(&heading.text))
    {
        return Err(Refusal::Invalid);
    }
    let groups = form.fields.iter().map(|described| described.group).collect();
    let mut choices: Vec<Vec<Choice>> = Vec::with_capacity(form.fields.len());
    let mut dials = Vec::with_capacity(form.fields.len());
    let mut hints = Vec::with_capacity(form.fields.len());
    let mut selected = Vec::with_capacity(form.fields.len());
    let mut fields = Vec::with_capacity(form.fields.len());
    for (index, mut described) in form.fields.into_iter().enumerate() {
        if described.options.len() > MAX_OPTIONS || described.options.iter().any(|option| too_long(&option.value) || too_long(&option.text)) {
            return Err(Refusal::Invalid);
        }
        choices.push(std::mem::take(&mut described.options).into_iter().map(|option| Choice { value: option.value, text: option.text }).collect());
        let dial = std::mem::take(&mut described.dial);
        if !dial.is_empty() && checkout::dial_code(&dial).is_none() {
            return Err(Refusal::Invalid);
        }
        dials.push(Some(dial).filter(|dial| !dial.is_empty()).map(|dial| (dial, described.dial_beside)));
        let phone_hints = std::mem::take(&mut described.hints);
        if phone_hints.len() > MAX_HINTS || phone_hints.iter().any(|hint| too_long(hint)) || described.selected < -1 {
            return Err(Refusal::Invalid);
        }
        hints.push(phone_hints);
        selected.push(usize::try_from(described.selected).ok().filter(|chosen| *chosen < choices[index].len()));
        fields.push(field(index, described)?);
    }
    let sections = sections(fields.len(), &form.headings);
    Ok(Page {
        input: Input { fields, screen: form.screen, buttons: form.buttons, manual: true, phone_logins: form.phone_logins, ..Input::default() },
        groups,
        buttons: form.forms.into_iter().map(|group| (group.group, group.buttons)).collect(),
        choices,
        sections,
        dials,
        hints,
        selected,
    })
}

fn sections(count: usize, headings: &[Heading]) -> Vec<Option<Section>> {
    let mut ordered: Vec<&Heading> = headings.iter().collect();
    ordered.sort_by_key(|heading| heading.at);
    let mut pending = ordered.into_iter().peekable();
    let mut current = None;
    (0..count)
        .map(|index| {
            while let Some(heading) = pending.next_if(|heading| heading.at <= index) {
                current = checkout::section(&heading.text).or(current);
            }
            current
        })
        .collect()
}

fn too_long(text: &str) -> bool {
    text.chars().count() > MAX_TEXT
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
    if texts.iter().any(|text| too_long(text)) || described.max_length < -1 {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn framed(body: &[u8]) -> Vec<u8> {
        let mut bytes = (body.len() as u32).to_ne_bytes().to_vec();
        bytes.extend_from_slice(body);
        bytes
    }

    const TOKEN: &str = "f3Kq9vXn2LmP8sTzR4wYb7cJh1dGe6uA0oNiVkEx5yQ";

    fn form(fields: &str) -> String {
        format!(r#"{{"op":"fill","token":"{TOKEN}","origin":"https://example.com","id":"{}","form":{{"fields":{fields},"screen":"Sign in","buttons":"Sign in"}}}}"#, Id([7; 16]))
    }

    fn with_token(body: &str) -> String {
        body.replacen("{", &format!(r#"{{"token":"{TOKEN}","#), 1)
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
        assert!(matches!(command(&with_token(r#"{"op":"logins","origin":"https://github.com"}"#)), Ok(Command::Logins { origin, .. }) if origin == "https://github.com"));
        assert!(matches!(command(&with_token(r#"{"op":"state"}"#)), Ok(Command::State { .. })));
        assert!(matches!(command(&with_token(r#"{"op":"unlock"}"#)), Ok(Command::Unlock { .. })));
        assert_eq!(command(r#"{"op":"unlock"}"#).unwrap_err(), Refusal::Invalid, "opening Tessera needs the pairing key too");
        assert!(matches!(command(&with_token(r#"{"op":"cards"}"#)), Ok(Command::Cards { .. })));
        assert!(matches!(command(&with_token(r#"{"op":"keep_generated","origin":"https://github.com","password":"made-Secret-1"}"#)), Ok(Command::KeepGenerated { .. })));
        assert!(command(&with_token(r#"{"op":"keep_generated","origin":"https://github.com","password":""}"#)).is_err());
        assert!(matches!(command(&with_token(r#"{"op":"rested","visit":true}"#)), Ok(Command::Rested { visit: true, .. })));
        let id = Id([7; 16]);
        assert!(matches!(command(&with_token(&format!(r#"{{"op":"card_value","id":"{id}","field":"number"}}"#))), Ok(Command::CardValue { field: CopiedCard::Number, .. })));
        assert!(command(&with_token(&format!(r#"{{"op":"card_value","id":"{id}","field":"pin"}}"#))).is_err());
        assert!(matches!(command(&with_token(&format!(r#"{{"op":"used","id":"{}"}}"#, Id([7; 16])))), Ok(Command::Used { .. })));
        assert_eq!(command(&with_token(r#"{"op":"used","id":"github"}"#)).unwrap_err(), Refusal::Invalid, "only a real entry id is marked as used");
        let save = r#""save":{"username":"alex","password":"typed-Secret-1","signup":true}"#;
        assert!(matches!(command(&with_token(&format!(r#"{{"op":"save_check","origin":"https://github.com",{save}}}"#))), Ok(Command::SaveCheck { save, .. }) if save.signup));
        assert!(matches!(command(&with_token(&format!(r#"{{"op":"save","origin":"https://github.com",{save},"update":"{}"}}"#, Id([7; 16])))), Ok(Command::Save { update: Some(_), as_new: false, unless_known: false, .. })));
        assert!(matches!(command(&with_token(&format!(r#"{{"op":"save","origin":"https://github.com",{save},"as_new":true,"unless_known":true}}"#))), Ok(Command::Save { update: None, as_new: true, unless_known: true, .. })));
        assert_eq!(command(&with_token(r#"{"op":"save","origin":"https://github.com","save":{"username":"alex","password":""}}"#)).unwrap_err(), Refusal::Invalid, "an empty password is never saved");
        assert_eq!(command(&with_token(&format!(r#"{{"op":"save","origin":"https://github.com","save":{{"password":"{}"}}}}"#, "x".repeat(MAX_SECRET + 1)))).unwrap_err(), Refusal::Invalid);
        assert_eq!(command(&with_token(&format!(r#"{{"op":"save","origin":"chrome://settings",{save}}}"#))).unwrap_err(), Refusal::Invalid, "only a web page is saved for");
        assert!(matches!(command(&with_token(r#"{"op":"generate"}"#)), Ok(Command::Generate { .. })));
        let edit = format!(r#""id":"{}","changes":[{{"field":"title","before":"github.com","after":"GitHub"}}]"#, Id([7; 16]));
        assert!(matches!(command(&with_token(&format!(r#"{{"op":"edit",{edit}}}"#))), Ok(Command::Edit { changes, .. }) if changes.len() == 1));
        assert_eq!(command(&with_token(&format!(r#"{{"op":"edit","id":"{}","changes":[{{"field":"notes","before":"","after":"x"}}]}}"#, Id([7; 16])))).unwrap_err(), Refusal::Invalid, "only the four login fields are edited from the browser");
        assert!(matches!(command(&with_token(&format!(r#"{{"op":"editable","id":"{}"}}"#, Id([7; 16])))), Ok(Command::Editable { .. })));
        assert!(matches!(command(&with_token(&format!(r#"{{"op":"unsave","id":"{}"}}"#, Id([7; 16])))), Ok(Command::Unsave { .. })));
        assert!(matches!(command(&with_token(r#"{"op":"pair","name":"Firefox"}"#)), Ok(Command::Pair { .. })));
        assert_eq!(command(r#"{"op":"state"}"#).unwrap_err(), Refusal::Invalid, "every vault request carries the pairing key");
        assert_eq!(command(r#"{"op":"state","token":"short"}"#).unwrap_err(), Refusal::Invalid);
        assert_eq!(command(&format!(r#"{{"op":"state","token":"{TOKEN}!"}}"#)).unwrap_err(), Refusal::Invalid);
        assert_eq!(command(&with_token(&format!(r#"{{"op":"pair","name":"{}"}}"#, "x".repeat(65)))).unwrap_err(), Refusal::Invalid);
        for refused in [
            "",
            "[]",
            "not json",
            r#"{"origin":"https://github.com"}"#,
            r#"{"op":"reveal","origin":"https://github.com"}"#,
            r#"{"op":"unlock","password":"x"}"#,
            r#"{"op":"state","origin":"https://github.com"}"#,
            r#"{"op":"logins","origin":"https://github.com","extra":1}"#,
            r#"{"op":"logins","origin":"https://github.com/login"}"#,
            r#"{"op":"logins","origin":"https://GitHub.com"}"#,
            r#"{"op":"logins","origin":"null"}"#,
            r#"{"op":"logins","origin":"moz-extension://abc"}"#,
            r#"{"op":"logins","origin":"file:///home"}"#,
            r#"{"op":"logins","origin":7}"#,
            r#"{"op":"logins"}"#,
        ] {
            let refused = &with_token(refused);
            assert_eq!(command(refused).unwrap_err(), Refusal::Invalid, "{refused}");
        }
    }

    #[test]
    fn search_copy_and_icon_requests_are_bounded() {
        assert!(matches!(command(&with_token(r#"{"op":"search","query":"git"}"#)), Ok(Command::Search { query, .. }) if query == "git"));
        let id = Id([7; 16]);
        assert!(matches!(command(&with_token(&format!(r#"{{"op":"value","id":"{id}","field":"password"}}"#))), Ok(Command::Value { field: Copied::Password, .. })));
        assert!(matches!(command(&with_token(&format!(r#"{{"op":"value","id":"{id}","field":"code"}}"#))), Ok(Command::Value { field: Copied::Code, .. })));
        assert!(matches!(command(&with_token(r#"{"op":"icons","hosts":["github.com","xn--80ak6aa92e.com"]}"#)), Ok(Command::Icons { hosts, .. }) if hosts.len() == 2));
        for refused in [
            r#"{"op":"search","query":"  "}"#.to_owned(),
            format!(r#"{{"op":"search","query":"{}"}}"#, "a".repeat(MAX_QUERY + 1)),
            format!(r#"{{"op":"value","id":"{id}","field":"notes"}}"#),
            r#"{"op":"value","id":"github","field":"password"}"#.to_owned(),
            r#"{"op":"icons","hosts":["github.com/login"]}"#.to_owned(),
            r#"{"op":"icons","hosts":["../etc"]}"#.to_owned(),
            format!(r#"{{"op":"icons","hosts":[{}]}}"#, vec![r#""a.com""#; MAX_HOSTS + 1].join(",")),
        ] {
            let refused = with_token(&refused);
            assert_eq!(command(&refused).unwrap_err(), Refusal::Invalid, "{refused}");
        }
    }

    #[test]
    fn a_fill_request_needs_a_real_id_and_a_bounded_form() {
        assert!(matches!(command(&form("[]")), Ok(Command::Fill { page, .. }) if page.input.fields.is_empty() && page.input.manual));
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
        let options = format!(r#"[{{"type":"select","options":[{}]}}]"#, vec![r#"{"value":"a","text":"b"}"#; MAX_OPTIONS + 1].join(","));
        assert_eq!(command(&form(&options)).unwrap_err(), Refusal::Invalid);
        let anchored = form("[{}]").replace(r#""form":"#, r#""anchor":1,"form":"#);
        assert_eq!(command(&anchored).unwrap_err(), Refusal::Invalid, "the anchor must be one of the described fields");
        let russian = form(&format!(r#"[{{"label":"{}"}}]"#, "я".repeat(MAX_TEXT)));
        assert!(command(&russian).is_ok(), "the limit counts characters, so a long label in another script still passes");
    }

    #[test]
    fn headings_place_each_field_in_the_section_above_it() {
        let headed = form("[{},{},{},{}]").replace(
            r#""buttons":"Sign in"}"#,
            r#""buttons":"Sign in","headings":[{"text":"Billing address","at":3},{"text":"Delivery address","at":0},{"text":"Payment","at":2}]}"#,
        );
        let Ok(Command::Fill { page, .. }) = command(&headed) else { panic!("the form with headings is refused") };
        assert_eq!(page.sections, [Some(Section::Shipping), Some(Section::Shipping), Some(Section::Shipping), Some(Section::Billing)]);
        let long = form("[{}]").replace(r#""buttons":"Sign in"}"#, &format!(r#""buttons":"Sign in","headings":[{{"text":"{}","at":0}}]}}"#, "a".repeat(MAX_TEXT + 1)));
        assert_eq!(command(&long).unwrap_err(), Refusal::Invalid);
    }

    #[test]
    fn passkey_requests_carry_one_bounded_json_object_and_a_real_origin() {
        let body = |op: &str, origin: &str, request: &str| with_token(&format!(r#"{{"op":"{op}","origin":"{origin}","request":{}}}"#, serde_json::to_string(request).unwrap()));
        assert!(matches!(command(&body("passkeys", "https://example.com", r#"{"challenge":"abc"}"#)), Ok(Command::Passkeys { create: false, .. })));
        assert!(matches!(command(&body("passkey_create", "http://localhost:8080", "{}")), Ok(Command::PasskeyCreate { .. })));
        let signing = body("passkey_sign", "https://example.com", "{}").replacen(r#""op":"passkey_sign","#, &format!(r#""op":"passkey_sign","id":"{}","#, Id([7; 16])), 1);
        assert!(matches!(command(&signing), Ok(Command::PasskeySign { credential: None, .. })));
        let chosen = signing.replacen(r#""op":"passkey_sign","#, r#""op":"passkey_sign","credential":"AAEC-_x","#, 1);
        assert!(matches!(command(&chosen), Ok(Command::PasskeySign { credential: Some(credential), .. }) if credential == "AAEC-_x"));
        let related = signing.replacen(r#""op":"passkey_sign","#, r#""op":"passkey_sign","related":"{\"origins\":[]}","#, 1);
        assert!(matches!(command(&related), Ok(Command::PasskeySign { related: Some(_), .. })));
        let huge = signing.replacen(r#""op":"passkey_sign","#, &format!(r#""op":"passkey_sign","related":"{}","#, "a".repeat(tessera_core::webauthn::MAX_RELATED_BYTES + 1)), 1);
        assert!(command(&huge).is_err(), "an oversized well-known file is refused");
        for wrong in ["", "AA EC", "AA.EC", &"A".repeat(MAX_CREDENTIAL_ID + 1)] {
            let refused = signing.replacen(r#""op":"passkey_sign","#, &format!(r#""op":"passkey_sign","credential":"{wrong}","#), 1);
            assert!(command(&refused).is_err(), "credential {wrong:?} is refused");
        }
        let long = format!(r#"{{"challenge":"{}"}}"#, "a".repeat(MAX_PASSKEY_REQUEST));
        for refused in [
            body("passkeys", "https://example.com", "not json"),
            body("passkeys", "https://example.com", "[]"),
            body("passkeys", "https://example.com", &long),
            body("passkeys", "https://example.com/login", "{}"),
            body("passkeys", "moz-extension://abc", "{}"),
            body("passkey_sign", "https://example.com", "{}"),
            body("passkey_create", "https://example.com", "{}").replacen("{", r#"{"key":"x","#, 1),
            r#"{"op":"passkeys","origin":"https://example.com","request":"{}"}"#.to_owned(),
        ] {
            assert_eq!(command(&refused).unwrap_err(), Refusal::Invalid, "{refused}");
        }
    }

    #[test]
    fn a_judge_request_checks_the_previous_origin_too() {
        let body = |previous: &str| format!(r#"{{"op":"judge","origin":"https://accounts.google.com","previous":"{previous}","form":{{"fields":[]}}}}"#);
        assert!(matches!(command(&body("https://google.com")), Ok(Command::Judge { previous: Some(_), .. })));
        assert_eq!(command(&body("javascript:alert(1)")).unwrap_err(), Refusal::Invalid);
    }
}
