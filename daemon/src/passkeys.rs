use tessera_api::{ApiError, ErrorCode, PagePasskey, PagePasskeys, PasskeyCreated, PasskeySigned};
use tessera_core::webauthn::{self, Caller};
use tessera_core::{Id, Vault};

pub const MAX_REQUEST: usize = 64 * 1024;

pub fn credential(text: &str) -> Result<Vec<u8>, ApiError> {
    webauthn::decode(text).filter(|credential| !credential.is_empty()).ok_or_else(|| ApiError::new(ErrorCode::Invalid, "the passkey id is not valid"))
}

pub struct Page<'a> {
    pub origin: &'a str,
    pub top_origin: Option<&'a str>,
    pub related: Option<&'a str>,
}

fn caller(page: &Page, request: &str) -> Result<Caller, ApiError> {
    if request.len() > MAX_REQUEST || page.related.is_some_and(|related| related.len() > webauthn::MAX_RELATED_BYTES) {
        return Err(ApiError::new(ErrorCode::Invalid, "the passkey request is too long"));
    }
    if tessera_core::site::origin(page.origin).is_none() || page.top_origin.is_some_and(|top| tessera_core::site::origin(top).is_none()) {
        return Err(ApiError::new(ErrorCode::Invalid, "the page origin is not valid"));
    }
    let caller = match page.top_origin {
        Some(top) => Caller::framed(page.origin, top),
        None => Caller::web(page.origin),
    };
    Ok(caller.related(page.related.map(str::to_owned)))
}

pub fn list(vault: &mut Vault, page: &Page, request: &str, create: bool) -> Result<PagePasskeys, ApiError> {
    let caller = caller(page, request)?;
    let rp_id = if create { webauthn::check_creation(request, &caller) } else { webauthn::request_rp_id(request, &caller) }.map_err(tessera_core::Error::from)?;
    let allowed = if create { Vec::new() } else { webauthn::allowed(request) };
    let used = vault.used()?;
    let keys = vault.passkeys_used()?;
    let mut all: Vec<_> = vault.passkeys()?.into_iter().filter(|stored| stored.rp_id == rp_id).collect();
    all.sort_by_key(|stored| {
        let key = keys.get(&(stored.id, stored.credential_id.clone())).copied();
        std::cmp::Reverse((key.or_else(|| used.get(&stored.id).copied()).unwrap_or(0), key.is_some(), stored.added.millis))
    });
    let passkeys = all
        .iter()
        .filter(|stored| create || stored.offered(&allowed))
        .map(|stored| PagePasskey {
            id: stored.id,
            title: stored.title.clone(),
            user_name: stored.user_name.clone(),
            credential: webauthn::encode(&stored.credential_id),
            label: stored.label.clone(),
            discoverable: stored.discoverable,
            added: stored.added.millis,
            updated: stored.added.updated,
        })
        .collect();
    Ok(PagePasskeys { rp_id, passkeys, second_step: create && !webauthn::wants_discoverable(request) })
}

pub fn sign(vault: &mut Vault, page: &Page, id: Id, credential: Option<&str>, request: &str) -> Result<PasskeySigned, ApiError> {
    let caller = caller(page, request)?;
    let chosen = credential.map(self::credential).transpose()?;
    let signed = vault.sign_passkey(id, chosen.as_deref(), request, &caller)?;
    let used = serde_json::from_str::<serde_json::Value>(&signed).ok().and_then(|value| value["id"].as_str().and_then(webauthn::decode));
    let _ = match used {
        Some(used) => vault.mark_passkey_used(id, &used),
        None => vault.mark_used(id),
    };
    Ok(PasskeySigned { credential: signed })
}

pub fn create(vault: &mut Vault, page: &Page, request: &str) -> Result<PasskeyCreated, ApiError> {
    let caller = caller(page, request)?;
    let created = vault.create_passkey(request, &caller)?;
    Ok(PasskeyCreated { credential: created.json, id: created.id, title: created.title, saved: created.saved })
}
