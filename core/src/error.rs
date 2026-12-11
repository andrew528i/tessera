#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("wrong password")]
    WrongPassword,
    #[error("the password was changed on another device, unlock with the new one")]
    Rekeyed,
    #[error("the vault data is damaged")]
    Corrupt,
    #[error("no such item")]
    NotFound,
    #[error("{0}")]
    Invalid(String),
    #[error("the hub has a newer key epoch")]
    StaleEpoch,
    #[error("{0}")]
    Network(String),
    #[error("cryptography failure")]
    Crypto,
    #[error("storage: {0}")]
    Storage(#[from] rusqlite::Error),
}

pub type Result<T> = std::result::Result<T, Error>;

pub(crate) fn invalid(message: impl Into<String>) -> Error {
    Error::Invalid(message.into())
}
