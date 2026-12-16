use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use tessera_core::clock::Stamp;
use tessera_core::{Id, Kind, Tag};
use zeroize::Zeroizing;

pub const DEFAULT_SOCKET: &str = "/run/tessera/tessera.sock";
pub const MAX_LINE: u64 = 32 * 1024 * 1024;

pub type Secret = Zeroizing<String>;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "kebab-case")]
pub enum Request {
    Status,
    Init { password: Secret },
    Unlock { password: Secret },
    Lock,
    Pair { link: Secret, name: String },
    List,
    Trashed,
    Item { id: Id },
    Reveal { id: Id, field: String, #[serde(default)] version: Option<Stamp> },
    Totp { id: Id },
    Used { id: Id },
    Create { kind: Kind, fields: Vec<FieldInput>, #[serde(default)] group: Option<Id> },
    Update { id: Id, fields: Vec<FieldInput> },
    Move { id: Id, group: Option<Id> },
    Trash { id: Id },
    Restore { id: Id },
    Purge { id: Id },
    Groups,
    CreateGroup { name: String },
    RenameGroup { id: Id, name: String },
    MoveGroup { id: Id, index: usize },
    DeleteGroup { id: Id },
    Attach { id: Id, name: String, data: Secret },
    Detach { id: Id, attachment: Id },
    Attachment { id: Id, attachment: Id },
    History { id: Id },
    Revert { id: Id, version: Stamp },
    Generate { style: Style },
    Health,
    ChangePassword { current: Secret, new: Secret },
    Sync,
    Devices,
    Invite { #[serde(default)] name: Option<String> },
    Codes,
    Generated,
    KeepGenerated { password: Secret, #[serde(default)] place: Option<String> },
    ForgetGenerated { id: Id },
    RenameDevice { fingerprint: String, name: String },
    RemoveDevice { fingerprint: String },
    Recover { password: Secret },
    Export { password: Secret },
    ExportPasskey { id: Id, password: Secret },
    Import { data: Secret, password: Secret },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Style {
    Strong,
    Letters { length: usize },
    Symbols { length: usize },
    Pin { length: usize },
    Words { count: usize },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FieldInput {
    pub name: String,
    pub value: Option<Secret>,
    #[serde(default)]
    pub protected: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupRef {
    pub id: Id,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub id: Id,
    pub kind: Kind,
    pub title: String,
    pub username: Option<String>,
    pub urls: Vec<String>,
    pub group: Option<GroupRef>,
    pub password: bool,
    pub totp: bool,
    #[serde(default)]
    pub totp_period: Option<u64>,
    pub attachments: usize,
    pub created: u64,
    pub modified: u64,
    pub trashed: Option<u64>,
    #[serde(default)]
    pub used: Option<u64>,
    #[serde(default)]
    pub tags: Vec<Tag>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldView {
    pub name: String,
    pub value: Option<String>,
    pub protected: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttachmentView {
    pub id: Id,
    pub name: String,
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemView {
    pub entry: Entry,
    pub fields: Vec<FieldView>,
    pub attachments: Vec<AttachmentView>,
    pub history: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersionView {
    pub version: Stamp,
    pub at: u64,
    pub fields: Vec<FieldView>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupView {
    pub id: Id,
    pub name: String,
    pub count: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntryRef {
    pub id: Id,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WeakView {
    pub id: Id,
    pub title: String,
    pub score: u8,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HealthView {
    pub reused: Vec<Vec<EntryRef>>,
    pub weak: Vec<WeakView>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Revealed {
    pub value: Secret,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SmsCode {
    pub code: Secret,
    pub sender: String,
    pub received: u64,
    pub device: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Code {
    pub code: Secret,
    pub remaining: u64,
    pub period: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Created {
    pub id: Id,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct File {
    pub name: String,
    pub data: Secret,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Exported {
    pub data: Secret,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ExportedPasskey {
    pub file: Secret,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportReport {
    pub added: usize,
    pub merged: usize,
    pub skipped: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Generated {
    pub password: Secret,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GeneratedView {
    pub id: Id,
    pub password: Secret,
    pub place: Option<String>,
    pub created: u64,
    #[serde(default)]
    pub username: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Status {
    pub vault: bool,
    pub unlocked: bool,
    pub devices: usize,
    pub listening: Option<String>,
    pub last_sync: Option<u64>,
    pub sync_error: Option<String>,
    pub recovery: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncReport {
    pub received: usize,
    pub sent: usize,
    pub files: usize,
    pub peers: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceView {
    pub fingerprint: String,
    pub name: String,
    pub kind: String,
    pub this: bool,
    pub added: u64,
    pub seen: Option<u64>,
    pub addresses: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InviteView {
    pub link: Secret,
    pub expires: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ErrorCode {
    WrongPassword,
    Locked,
    NoVault,
    Rekeyed,
    NotFound,
    Duplicate { id: Id },
    Invalid,
    Network,
    Corrupt,
    Internal,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[error("{message}")]
pub struct ApiError {
    pub code: ErrorCode,
    pub message: String,
}

impl ApiError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self { code, message: message.into() }
    }
}

impl From<tessera_core::Error> for ApiError {
    fn from(error: tessera_core::Error) -> Self {
        use tessera_core::Error;
        let code = match &error {
            Error::WrongPassword => ErrorCode::WrongPassword,
            Error::Rekeyed => ErrorCode::Rekeyed,
            Error::NotFound => ErrorCode::NotFound,
            Error::Duplicate { id } => ErrorCode::Duplicate { id: *id },
            Error::Invalid(_) => ErrorCode::Invalid,
            Error::Network(_) => ErrorCode::Network,
            Error::Corrupt => ErrorCode::Corrupt,
            Error::Crypto | Error::Storage(_) => ErrorCode::Internal,
        };
        Self::new(code, error.to_string())
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Response {
    Ok(serde_json::Value),
    Error(ApiError),
}

pub struct Client {
    reader: BufReader<UnixStream>,
    writer: UnixStream,
}

impl Client {
    pub fn connect(path: &Path) -> Result<Self, ApiError> {
        let stream = UnixStream::connect(path).map_err(|error| {
            ApiError::new(ErrorCode::Internal, format!("the Tessera daemon is not running ({}: {error})", path.display()))
        })?;
        let writer = stream.try_clone().map_err(|error| ApiError::new(ErrorCode::Internal, error.to_string()))?;
        Ok(Self { reader: BufReader::new(stream), writer })
    }

    pub fn call<T: DeserializeOwned>(&mut self, request: &Request) -> Result<T, ApiError> {
        let broken = |error: std::io::Error| ApiError::new(ErrorCode::Internal, format!("the daemon connection broke: {error}"));
        let mut line = Zeroizing::new(serde_json::to_vec(request).expect("requests always serialize"));
        line.push(b'\n');
        self.writer.write_all(&line).map_err(broken)?;
        let reply = read_line(&mut self.reader).map_err(broken)?;
        if reply.is_empty() {
            return Err(ApiError::new(ErrorCode::Internal, "the daemon closed the connection"));
        }
        match serde_json::from_slice(&reply) {
            Ok(Response::Ok(value)) => serde_json::from_value(value)
                .map_err(|error| ApiError::new(ErrorCode::Internal, format!("unexpected reply: {error}"))),
            Ok(Response::Error(error)) => Err(error),
            Err(error) => Err(ApiError::new(ErrorCode::Internal, format!("unreadable reply: {error}"))),
        }
    }
}

pub fn read_line(reader: &mut impl BufRead) -> std::io::Result<Zeroizing<Vec<u8>>> {
    let mut line = Zeroizing::new(Vec::new());
    let read = reader.take(MAX_LINE + 1).read_until(b'\n', &mut line)?;
    if read as u64 > MAX_LINE {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "the message is too long"));
    }
    if line.last() == Some(&b'\n') {
        line.pop();
    }
    Ok(line)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_use_a_flat_json_shape() {
        let request = Request::Reveal { id: Id([1; 16]), field: "password".into(), version: None };
        let json = serde_json::to_value(&request).unwrap();
        assert_eq!(json["op"], "reveal");
        assert_eq!(json["field"], "password");
        let parsed: Request = serde_json::from_str(r#"{"op":"unlock","password":"pw"}"#).unwrap();
        assert!(matches!(parsed, Request::Unlock { password } if password.as_str() == "pw"));
        let style: Request = serde_json::from_str(r#"{"op":"generate","style":{"kind":"letters","length":12}}"#).unwrap();
        assert!(matches!(style, Request::Generate { style: Style::Letters { length: 12 } }));
        let words: Request = serde_json::from_str(r#"{"op":"generate","style":{"kind":"words","count":6}}"#).unwrap();
        assert!(matches!(words, Request::Generate { style: Style::Words { count: 6 } }));
    }

    #[test]
    fn responses_carry_either_a_value_or_an_error() {
        let ok = serde_json::to_string(&Response::Ok(serde_json::json!({"id": Id([2; 16])}))).unwrap();
        assert!(ok.starts_with(r#"{"ok":"#));
        let error = serde_json::to_string(&Response::Error(ApiError::new(ErrorCode::Locked, "locked"))).unwrap();
        assert_eq!(error, r#"{"error":{"code":"locked","message":"locked"}}"#);
        let duplicate = ApiError::from(tessera_core::Error::Duplicate { id: Id([3; 16]) });
        let json = serde_json::to_value(&duplicate).unwrap();
        assert_eq!(json["code"]["duplicate"]["id"], Id([3; 16]).to_string());
        assert_eq!(serde_json::from_value::<ApiError>(json).unwrap(), duplicate);
    }

    #[test]
    fn long_lines_are_refused() {
        let mut input = std::io::Cursor::new(vec![b'x'; MAX_LINE as usize + 10]);
        assert!(read_line(&mut input).is_err());
        let mut input = std::io::Cursor::new(b"one\ntwo\n".to_vec());
        assert_eq!(read_line(&mut input).unwrap().as_slice(), b"one");
        assert_eq!(read_line(&mut input).unwrap().as_slice(), b"two");
        assert!(read_line(&mut input).unwrap().is_empty());
    }
}
