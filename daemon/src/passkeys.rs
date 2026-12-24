use tessera_api::{ApiError, ErrorCode, PagePasskey, PagePasskeys, PasskeyCreated, PasskeySigned};
use tessera_core::webauthn::{self, Caller};
use tessera_core::{Id, Vault};

pub const MAX_REQUEST: usize = 64 * 1024;

fn caller(origin: &str, top_origin: Option<&str>, request: &str) -> Result<Caller, ApiError> {
    if request.len() > MAX_REQUEST {
        return Err(ApiError::new(ErrorCode::Invalid, "the passkey request is too long"));
    }
    if tessera_core::site::origin(origin).is_none() || top_origin.is_some_and(|top| tessera_core::site::origin(top).is_none()) {
        return Err(ApiError::new(ErrorCode::Invalid, "the page origin is not valid"));
    }
    Ok(match top_origin {
        Some(top) => Caller::framed(origin, top),
        None => Caller::web(origin),
    })
}

pub fn list(vault: &mut Vault, origin: &str, top_origin: Option<&str>, request: &str, create: bool) -> Result<PagePasskeys, ApiError> {
    let caller = caller(origin, top_origin, request)?;
    let rp_id = if create { webauthn::check_creation(request, &caller) } else { webauthn::request_rp_id(request, &caller) }.map_err(tessera_core::Error::from)?;
    let allowed = if create { Vec::new() } else { webauthn::allowed(request) };
    let used = vault.used()?;
    let mut all: Vec<_> = vault.passkeys()?.into_iter().filter(|stored| stored.rp_id == rp_id).collect();
    all.sort_by_key(|stored| std::cmp::Reverse(used.get(&stored.id).copied().unwrap_or(0)));
    let passkeys = all
        .iter()
        .filter(|stored| create || stored.offered(&allowed))
        .map(|stored| PagePasskey {
            id: stored.id,
            title: stored.title.clone(),
            user_name: stored.user_name.clone(),
            discoverable: stored.discoverable,
            added: stored.added.millis,
            updated: stored.added.updated,
            twin: stored.twin(&all),
        })
        .collect();
    Ok(PagePasskeys { rp_id, passkeys, second_step: create && !webauthn::wants_discoverable(request) })
}

pub fn sign(vault: &mut Vault, origin: &str, top_origin: Option<&str>, id: Id, request: &str) -> Result<PasskeySigned, ApiError> {
    let caller = caller(origin, top_origin, request)?;
    let credential = vault.sign_passkey(id, request, &caller)?;
    let _ = vault.mark_used(id);
    Ok(PasskeySigned { credential })
}

pub fn create(vault: &mut Vault, origin: &str, top_origin: Option<&str>, request: &str) -> Result<PasskeyCreated, ApiError> {
    let caller = caller(origin, top_origin, request)?;
    let created = vault.create_passkey(request, &caller)?;
    Ok(PasskeyCreated { credential: created.json, id: created.id, title: created.title, saved: created.saved })
}
