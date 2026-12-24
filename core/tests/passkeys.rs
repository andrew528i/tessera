use serde_json::{Value, json};
use tempfile::TempDir;
use tessera_core::crypto::KdfParams;
use tessera_core::item::field;
use tessera_core::webauthn::{Caller, PasskeySaved, Reason};
use tessera_core::{Change, Error, Id, Kind, Vault};

fn vault() -> (TempDir, Vault) {
    let directory = TempDir::new().unwrap();
    let kdf = KdfParams::with_cost(KdfParams::MIN_MEMORY_KIB, KdfParams::MIN_ITERATIONS, 1).unwrap();
    let vault = Vault::create(&directory.path().join("vault.db"), b"correct horse battery", kdf).unwrap();
    (directory, vault)
}

fn login(vault: &mut Vault, title: &str, username: Option<&str>, url: &str) -> Id {
    let mut changes = vec![Change::set(field::TITLE, title), Change::set(field::URLS, url), Change::secret(field::PASSWORD, "secret")];
    if let Some(username) = username {
        changes.push(Change::set(field::USERNAME, username));
    }
    vault.create_item(Kind::Login, &changes).unwrap()
}

fn request(rp_id: &str, user: &str) -> String {
    json!({
        "rp": { "id": rp_id, "name": rp_id },
        "user": { "id": "dXNlcg", "name": user, "displayName": user },
        "challenge": "Y3JlYXRl",
        "pubKeyCredParams": [{ "type": "public-key", "alg": -7 }],
    })
    .to_string()
}

fn value(vault: &mut Vault, id: Id, name: &str) -> Option<String> {
    vault.item(id).unwrap().value(name).map(str::to_owned)
}

#[test]
fn a_new_passkey_joins_the_login_of_the_same_account() {
    let (_directory, mut vault) = vault();
    let other = login(&mut vault, "GitHub work", Some("work@example.com"), "https://github.com");
    let mine = login(&mut vault, "GitHub", Some("Me@Example.com"), "https://github.com/login");
    let created = vault.create_passkey(&request("github.com", "me@example.com"), &Caller::web("https://github.com")).unwrap();
    assert_eq!((created.id, created.title.as_str(), created.saved), (mine, "GitHub", PasskeySaved::Added), "the username matches without regard to case");
    assert_eq!(value(&mut vault, mine, field::PASSKEY_RP).as_deref(), Some("github.com"));
    assert_eq!(value(&mut vault, mine, field::PASSWORD).as_deref(), Some("secret"));
    assert!(vault.item(mine).unwrap().history.len() == 1, "the login without the passkey stays in its history");
    assert_eq!(value(&mut vault, other, field::PASSKEY_RP), None);
    let credential: Value = serde_json::from_str(&created.json).unwrap();
    assert_eq!(credential["id"].as_str(), value(&mut vault, mine, field::PASSKEY_ID).as_deref());
}

#[test]
fn a_passkey_without_a_matching_login_gets_a_new_one_named_after_the_site() {
    let (_directory, mut vault) = vault();
    let holder = login(&mut vault, "Example", Some("jane"), "https://example.com");
    vault.create_passkey(&request("example.com", "jane"), &Caller::web("https://www.example.com")).unwrap();
    let second = vault.create_passkey(&request("www.example.co.uk", "bob"), &Caller::web("https://www.example.co.uk")).unwrap();
    assert_eq!((second.title.as_str(), second.saved), ("Example", PasskeySaved::Created));
    assert_eq!(value(&mut vault, second.id, field::URLS).as_deref(), Some("https://example.co.uk"));
    assert_eq!(value(&mut vault, second.id, field::USERNAME).as_deref(), Some("bob"));
    assert_ne!(second.id, holder);
    let nameless = vault.create_passkey(&request("shop.test.com", ""), &Caller::web("https://shop.test.com")).unwrap();
    assert_eq!((nameless.title.as_str(), value(&mut vault, nameless.id, field::USERNAME)), ("Test", None));
}

#[test]
fn a_second_passkey_for_the_same_account_replaces_the_first_and_keeps_it_in_history() {
    let (_directory, mut vault) = vault();
    let caller = Caller::web("https://example.com");
    let first = vault.create_passkey(&request("example.com", "jane"), &caller).unwrap();
    assert_eq!(first.saved, PasskeySaved::Created);
    let old_key = value(&mut vault, first.id, field::PASSKEY_KEY);
    let second = vault.create_passkey(&request("example.com", "jane"), &caller).unwrap();
    assert_eq!((second.id, second.saved), (first.id, PasskeySaved::Replaced), "the same title and username are the same login");
    assert_ne!(value(&mut vault, first.id, field::PASSKEY_KEY), old_key);
    let history = &vault.item(first.id).unwrap().history;
    assert!(history.iter().any(|version| version.fields.get(field::PASSKEY_KEY).map(|kept| kept.value.as_str()) == old_key.as_deref()), "the replaced key is in History");
}

#[test]
fn a_duplicate_of_another_site_gets_a_title_with_the_rp_id() {
    let (_directory, mut vault) = vault();
    login(&mut vault, "Example", Some("jane"), "https://unrelated.org");
    let created = vault.create_passkey(&request("example.com", "jane"), &Caller::web("https://example.com")).unwrap();
    assert_eq!((created.title.as_str(), created.saved), ("Example (example.com)", PasskeySaved::Created));
}

#[test]
fn signing_uses_only_live_logins_that_hold_a_passkey() {
    let (_directory, mut vault) = vault();
    let caller = Caller::web("https://example.com");
    let created = vault.create_passkey(&request("example.com", "jane"), &caller).unwrap();
    let get = json!({ "rpId": "example.com", "challenge": "c2lnbg" }).to_string();
    assert!(vault.sign_passkey(created.id, &get, &caller).is_ok());
    assert_eq!(vault.passkeys().unwrap().len(), 1);
    let plain = login(&mut vault, "Plain", None, "https://example.com");
    assert!(matches!(vault.sign_passkey(plain, &get, &caller), Err(Error::Refused(refusal)) if refusal.reason == Reason::NotAllowed));
    vault.trash_item(created.id).unwrap();
    assert!(matches!(vault.sign_passkey(created.id, &get, &caller), Err(Error::NotFound)));
    assert!(vault.passkeys().unwrap().is_empty(), "a trashed passkey is not offered");
}

fn second_step(rp_id: &str, user: &str) -> String {
    let mut options: Value = serde_json::from_str(&request(rp_id, user)).unwrap();
    options["authenticatorSelection"] = json!({ "residentKey": "discouraged", "userVerification": "discouraged" });
    options.to_string()
}

fn sign_in(rp_id: &str, allowed: &[&str]) -> String {
    json!({ "rpId": rp_id, "challenge": "c2lnbg", "allowCredentials": allowed.iter().map(|id| json!({ "type": "public-key", "id": id })).collect::<Vec<_>>() }).to_string()
}

#[test]
fn a_key_kept_only_for_the_second_step_is_never_offered_for_a_sign_in_without_a_list() {
    let (_directory, mut vault) = vault();
    let caller = Caller::web("https://vault.example.com");
    let created = vault.create_passkey(&second_step("vault.example.com", "jane"), &caller).unwrap();
    let credential: Value = serde_json::from_str(&created.json).unwrap();
    assert_eq!(credential["clientExtensionResults"]["credProps"]["rk"], false, "the site learns it is not discoverable");
    assert_eq!(value(&mut vault, created.id, field::PASSKEY_DISCOVERABLE).as_deref(), Some("false"));
    let id = credential["id"].as_str().unwrap();
    let stored = vault.passkeys().unwrap();
    assert!(!stored[0].discoverable && !stored[0].offered(&[]), "not offered when the site names no keys");
    assert!(stored[0].offered(&[tessera_core::webauthn::decode(id).unwrap()]), "offered when the site names it");
    assert!(matches!(vault.sign_passkey(created.id, &sign_in("vault.example.com", &[]), &caller), Err(Error::Refused(refusal)) if refusal.reason == Reason::NotAllowed));
    assert!(vault.sign_passkey(created.id, &sign_in("vault.example.com", &[id]), &caller).is_ok(), "the second step still signs");
    let login = vault.create_passkey(&request("other.example.org", "jane"), &Caller::web("https://other.example.org")).unwrap();
    assert_eq!(value(&mut vault, login.id, field::PASSKEY_DISCOVERABLE), None, "a sign-in key keeps today's fields");
}

#[test]
fn a_key_of_the_other_kind_is_never_replaced_but_gets_its_own_entry() {
    let (_directory, mut vault) = vault();
    let caller = Caller::web("https://vault.example.com");
    let second = vault.create_passkey(&second_step("vault.example.com", "jane"), &caller).unwrap();
    let old_key = value(&mut vault, second.id, field::PASSKEY_KEY);
    let login = vault.create_passkey(&request("vault.example.com", "jane"), &caller).unwrap();
    assert_ne!(login.id, second.id);
    assert_eq!((login.title.as_str(), login.saved), ("Example (passkey)", PasskeySaved::Created));
    assert_eq!(value(&mut vault, second.id, field::PASSKEY_KEY), old_key, "the second-step key still works");
    let again = vault.create_passkey(&second_step("vault.example.com", "jane"), &caller).unwrap();
    assert_eq!((again.id, again.saved), (second.id, PasskeySaved::Replaced), "a key of the same kind replaces as before, History keeps the old one");
    assert_eq!(vault.passkeys().unwrap().len(), 2);
}

#[test]
fn a_web_passkey_never_joins_an_entry_of_another_site() {
    let (_directory, mut vault) = vault();
    let app_only = login(&mut vault, "GitHub app", Some("jane"), "androidapp://com.github.android");
    let lookalike = login(&mut vault, "Hub", Some("jane"), "https://githubusercontent.com");
    let created = vault.create_passkey(&request("github.com", "jane"), &Caller::web("https://github.com")).unwrap();
    assert_eq!(created.saved, PasskeySaved::Created, "an entry linked only through an app name is not the same site");
    assert!(created.id != app_only && created.id != lookalike);
    assert_eq!(value(&mut vault, app_only, field::PASSKEY_KEY), None);
    let sub = login(&mut vault, "GitHub docs", Some("bob"), "https://docs.github.com");
    let joined = vault.create_passkey(&request("github.com", "bob"), &Caller::web("https://github.com")).unwrap();
    assert_eq!((joined.id, joined.saved), (sub, PasskeySaved::Added), "the same registrable domain still joins");
}

#[test]
fn the_day_a_key_was_added_survives_edits_and_says_updated_after_a_replacement() {
    let (_directory, mut vault) = vault();
    let caller = Caller::web("https://example.com");
    let created = vault.create_passkey(&request("example.com", "jane"), &caller).unwrap();
    let first = vault.passkeys().unwrap()[0].added;
    assert!(!first.updated && first.millis > 0);
    std::thread::sleep(std::time::Duration::from_millis(5));
    let again = vault.create_passkey(&request("example.com", "jane"), &caller).unwrap();
    assert_eq!(again.id, created.id);
    let after = vault.passkeys().unwrap()[0].added;
    assert!(after.millis > first.millis && after.updated, "a newer key in the entry reads as updated: {after:?}");
    let other = vault.create_passkey(&request("example.org", "bob"), &Caller::web("https://example.org")).unwrap();
    let before = vault.passkeys().unwrap().into_iter().find(|stored| stored.id == other.id).unwrap().added;
    vault.update(other.id, &[Change::set(field::TITLE, "Renamed too")]).unwrap();
    vault.mark_used(other.id).unwrap();
    assert_eq!(vault.passkeys().unwrap().into_iter().find(|stored| stored.id == other.id).unwrap().added, before, "renaming and using do not move the date");
}

#[test]
fn twins_are_keys_of_one_site_and_account() {
    let (_directory, mut vault) = vault();
    let caller = Caller::web("https://vault.example.com");
    vault.create_passkey(&second_step("vault.example.com", "Jane"), &caller).unwrap();
    vault.create_passkey(&request("vault.example.com", "jane"), &caller).unwrap();
    vault.create_passkey(&request("vault.example.com", "bob"), &caller).unwrap();
    let stored = vault.passkeys().unwrap();
    let twins: Vec<(String, bool)> = stored.iter().map(|held| (held.user_name.clone(), held.twin(&stored))).collect();
    assert_eq!(twins.iter().filter(|(_, twin)| *twin).count(), 2, "{twins:?}");
    assert!(twins.iter().any(|(name, twin)| name == "bob" && !twin));
}
