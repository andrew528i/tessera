use tessera_api::FieldView;
use tessera_core::item::{CUSTOM_PREFIX, field, passkey_field, passkey_field_name};

const ALIASES: [(&str, &str); 25] = [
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
    ("billing-name", field::BILLING_NAME),
    ("billing-email", field::BILLING_EMAIL),
    ("billing-phone", field::BILLING_PHONE),
    ("billing-line1", field::BILLING_LINE1),
    ("billing-line2", field::BILLING_LINE2),
    ("billing-city", field::BILLING_CITY),
    ("billing-region", field::BILLING_REGION),
    ("billing-postal", field::BILLING_POSTAL),
    ("billing-country", field::BILLING_COUNTRY),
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

pub fn shown(fields: &[FieldView]) -> impl Iterator<Item = &FieldView> {
    let first = fields.iter().find(|field| field.name == field::PASSKEY_ID).and_then(|field| field.value.clone());
    fields.iter().filter(move |field| field.name != field::TITLE && !matches!(passkey_field(&field.name), Some((Some(slot), _)) if first.as_deref() == Some(slot)))
}

pub fn label(name: &str) -> String {
    if let Some(custom) = name.strip_prefix(CUSTOM_PREFIX) {
        return custom.to_owned();
    }
    if let Some((Some(_), part)) = passkey_field(name) {
        return label(&passkey_field_name(None, part));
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
        field::BILLING_NAME => "Billing name",
        field::BILLING_EMAIL => "Billing email",
        field::BILLING_PHONE => "Billing phone",
        field::BILLING_LINE1 => "Address line 1",
        field::BILLING_LINE2 => "Address line 2",
        field::BILLING_CITY => "City",
        field::BILLING_REGION => "Region",
        field::BILLING_POSTAL => "Postal code",
        field::BILLING_COUNTRY => "Country",
        field::SSH_PRIVATE => "Private key",
        field::SSH_PUBLIC => "Public key",
        field::SSH_PASSPHRASE => "Passphrase",
        field::PASSKEY_RP => "Passkey site",
        field::PASSKEY_ID => "Passkey ID",
        field::PASSKEY_USER => "Passkey user handle",
        field::PASSKEY_NAME => "Passkey account",
        field::PASSKEY_KEY => "Passkey private key",
        field::PASSKEY_DISCOVERABLE => "Passkey sign-in",
        field::PASSKEY_LABEL => "Passkey name",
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
        assert_eq!(name("Billing-Postal"), field::BILLING_POSTAL);
        assert_eq!(name(field::BILLING_COUNTRY), field::BILLING_COUNTRY);
        assert_eq!(label(field::BILLING_LINE1), "Address line 1");
        assert_eq!(name("Recovery codes"), "custom.Recovery codes");
        assert_eq!(name("option.markdown"), "custom.option.markdown", "a foreign option field is never hidden metadata");
        assert_eq!(name("option.future"), "custom.option.future");
        assert_eq!(label("custom.Recovery codes"), "Recovery codes");
        assert_eq!(label(field::TOTP), "One-time code");
        assert_eq!(label("passkey.AAEC.key"), "Passkey private key");
        assert_eq!(label("passkey.AAEC.label"), "Passkey name");
    }

    #[test]
    fn the_copy_of_the_first_passkey_is_shown_once() {
        let view = |name: &str, value: &str| FieldView { name: name.into(), value: Some(value.into()), protected: false };
        let fields = [view(field::TITLE, "Example"), view(field::PASSKEY_ID, "AAEC"), view("passkey.AAEC.id", "AAEC"), view("passkey.AAED.id", "AAED")];
        assert_eq!(shown(&fields).map(|field| field.name.as_str()).collect::<Vec<_>>(), [field::PASSKEY_ID, "passkey.AAED.id"]);
    }
}
