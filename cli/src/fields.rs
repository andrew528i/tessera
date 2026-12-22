use tessera_core::item::{CUSTOM_PREFIX, field};

const ALIASES: [(&str, &str); 16] = [
    ("title", field::TITLE),
    ("username", field::USERNAME),
    ("user", field::USERNAME),
    ("password", field::PASSWORD),
    ("url", field::URLS),
    ("urls", field::URLS),
    ("notes", field::NOTES),
    ("totp", field::TOTP),
    ("holder", field::CARD_HOLDER),
    ("number", field::CARD_NUMBER),
    ("expiry", field::CARD_EXPIRY),
    ("cvv", field::CARD_CVV),
    ("pin", field::CARD_PIN),
    ("private-key", field::SSH_PRIVATE),
    ("public-key", field::SSH_PUBLIC),
    ("passphrase", field::SSH_PASSPHRASE),
];

pub fn name(alias: &str) -> String {
    let alias = alias.trim();
    if let Some((_, name)) = ALIASES.iter().find(|(candidate, _)| candidate.eq_ignore_ascii_case(alias)) {
        return (*name).to_owned();
    }
    if tessera_core::item::is_known_field(alias) {
        return alias.to_owned();
    }
    format!("{CUSTOM_PREFIX}{alias}")
}

pub fn label(name: &str) -> String {
    if let Some(custom) = name.strip_prefix(CUSTOM_PREFIX) {
        return custom.to_owned();
    }
    let label = match name {
        field::TITLE => "Title",
        field::USERNAME => "Username",
        field::PASSWORD => "Password",
        field::URLS => "URLs",
        field::NOTES => "Notes",
        field::TOTP => "One-time code",
        field::CARD_HOLDER => "Card holder",
        field::CARD_NUMBER => "Card number",
        field::CARD_EXPIRY => "Expiry",
        field::CARD_CVV => "CVV",
        field::CARD_PIN => "PIN",
        field::SSH_PRIVATE => "Private key",
        field::SSH_PUBLIC => "Public key",
        field::SSH_PASSPHRASE => "Passphrase",
        field::PASSKEY_RP => "Passkey site",
        field::PASSKEY_ID => "Passkey ID",
        field::PASSKEY_USER => "Passkey user handle",
        field::PASSKEY_NAME => "Passkey account",
        field::PASSKEY_KEY => "Passkey private key",
        other => other,
    };
    label.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aliases_map_to_stored_names() {
        assert_eq!(name("number"), field::CARD_NUMBER);
        assert_eq!(name("Private-Key"), field::SSH_PRIVATE);
        assert_eq!(name(field::CARD_PIN), field::CARD_PIN);
        assert_eq!(name("Recovery codes"), "custom.Recovery codes");
        assert_eq!(name("option.markdown"), "custom.option.markdown", "a foreign option field is never hidden metadata");
        assert_eq!(name("option.future"), "custom.option.future");
        assert_eq!(label("custom.Recovery codes"), "Recovery codes");
        assert_eq!(label(field::TOTP), "One-time code");
    }
}
