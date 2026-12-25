use crate::id::Id;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("wrong password")]
    WrongPassword,
    #[error("the password was changed on another device, unlock with the new one")]
    Rekeyed,
    #[error("the vault data is damaged")]
    Corrupt,
    #[error("the data comes from a newer Tessera")]
    Newer,
    #[error("Too many wrong passwords. Try again in {seconds} s")]
    Throttled { seconds: u32 },
    #[error("the other device does not know this one")]
    Unknown,
    #[error("no such item")]
    NotFound,
    #[error("this entry already exists")]
    Duplicate { id: Id },
    #[error("the entry changed while it was being edited")]
    Conflict,
    #[error("{0}")]
    Invalid(String),
    #[error("{0}")]
    Network(String),
    #[error("cryptography failure")]
    Crypto,
    #[error("storage: {0}")]
    Storage(#[from] rusqlite::Error),
    #[error("{0}")]
    Refused(#[from] crate::webauthn::Refusal),
}

pub type Result<T> = std::result::Result<T, Error>;

pub(crate) fn invalid(message: impl Into<String>) -> Error {
    Error::Invalid(message.into())
}
