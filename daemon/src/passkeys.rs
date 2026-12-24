use tessera_api::{ApiError, ErrorCode, PagePasskey, PagePasskeys, PasskeyCreated, PasskeySigned};
use tessera_core::webauthn::{self, Caller};
use tessera_core::{Id, Vault};

pub const MAX_REQUEST: usize = 64 * 1024;

fn caller(origin: &str, request: &str) -> Result<Caller, ApiError> {
    if request.len() > MAX_REQUEST {
        return Err(ApiError::new(ErrorCode::Invalid, "the passkey request is too long"));
    }
    if tessera_core::site::origin(origin).is_none() {
        return Err(ApiError::new(ErrorCode::Invalid, "the page origin is not valid"));
    }
    Ok(Caller::web(origin))
}

pub fn list(vault: &mut Vault, origin: &str, request: &str, create: bool) -> Result<PagePasskeys, ApiError> {
    let caller = caller(origin, request)?;
    let rp_id = if create { webauthn::check_creation(request, &caller) } else { webauthn::request_rp_id(request, &caller) }.map_err(tessera_core::Error::from)?;
    let allowed = if create { Vec::new() } else { webauthn::allowed(request) };
    let passkeys = vault
        .passkeys()?
        .into_iter()
        .filter(|stored| stored.rp_id == rp_id && (allowed.is_empty() || allowed.contains(&stored.credential_id)))
        .map(|stored| PagePasskey { id: stored.id, title: stored.title, user_name: stored.user_name })
        .collect();
    Ok(PagePasskeys { rp_id, passkeys })
}

pub fn sign(vault: &mut Vault, origin: &str, id: Id, request: &str) -> Result<PasskeySigned, ApiError> {
    let caller = caller(origin, request)?;
    Ok(PasskeySigned { credential: vault.sign_passkey(id, request, &caller)? })
}

pub fn create(vault: &mut Vault, origin: &str, request: &str) -> Result<PasskeyCreated, ApiError> {
    let caller = caller(origin, request)?;
    let created = vault.create_passkey(request, &caller)?;
    Ok(PasskeyCreated { credential: created.json, id: created.id, title: created.title, saved: created.saved })
}
