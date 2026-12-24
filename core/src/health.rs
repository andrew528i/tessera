use std::collections::BTreeMap;

use crate::error::Result;
use crate::id::Id;
use crate::item::{Kind, field};
use crate::vault::Vault;

pub const STRONG_SCORE: u8 = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Flagged {
    pub id: Id,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Weak {
    pub id: Id,
    pub title: String,
    pub score: u8,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Health {
    pub reused: Vec<Vec<Flagged>>,
    pub weak: Vec<Weak>,
}

pub fn password_strength(password: &str) -> u8 {
    if password.is_empty() {
        return 0;
    }
    u8::from(zxcvbn::zxcvbn(password, &[]).score())
}

impl Vault {
    pub fn health(&mut self) -> Result<Health> {
        let mut shared: BTreeMap<&str, Vec<Flagged>> = BTreeMap::new();
        let mut weak = Vec::new();
        for item in self.entries()?.into_iter().filter(|item| item.kind == Kind::Login) {
            let Some(password) = item.value(field::PASSWORD) else {
                continue;
            };
            let title = item.value(field::TITLE).unwrap_or_default();
            shared.entry(password).or_default().push(Flagged { id: item.id, title: title.to_owned() });
            let hints: Vec<&str> = [item.value(field::USERNAME).unwrap_or_default(), title].into_iter().filter(|hint| !hint.is_empty()).collect();
            let score = u8::from(zxcvbn::zxcvbn(password, &hints).score());
            if score < STRONG_SCORE {
                weak.push(Weak { id: item.id, title: title.to_owned(), score });
            }
        }
        let mut reused: Vec<Vec<Flagged>> = shared.into_values().filter(|group| group.len() > 1).collect();
        reused.sort_by_cached_key(|group| (group[0].title.to_lowercase(), group[0].id));
        Ok(Health { reused, weak })
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_master_password_strength_is_the_same_score_the_health_check_uses() {
        assert_eq!(password_strength(""), 0);
        assert!(password_strength("password1") < STRONG_SCORE, "a common password is weak");
        assert!(password_strength("correct horse battery staple violin") >= STRONG_SCORE, "a long passphrase is strong");
    }

    use super::*;
    use crate::crypto::test_kdf;
    use crate::generator::{Style, generate};
    use crate::vault::Change;

    fn vault() -> (tempfile::TempDir, Vault) {
        let directory = tempfile::tempdir().unwrap();
        let vault = Vault::create(&directory.path().join("vault.db"), b"password", test_kdf()).unwrap();
        (directory, vault)
    }

    fn login(vault: &mut Vault, title: &str, username: &str, password: &str) -> Id {
        vault
            .create_item(
                Kind::Login,
                &[Change::set(field::TITLE, title), Change::set(field::USERNAME, username), Change::secret(field::PASSWORD, password)],
            )
            .unwrap()
    }

    fn titles(entries: &[Flagged]) -> Vec<&str> {
        entries.iter().map(|entry| entry.title.as_str()).collect()
    }

    #[test]
    fn reused_passwords_are_grouped_among_live_logins_only() {
        let (_directory, mut vault) = vault();
        let shared = generate(Style::Strong).unwrap();
        let other = generate(Style::Strong).unwrap();
        let mail = login(&mut vault, "Mail", "me", &shared);
        let forum = login(&mut vault, "Forum", "me", &shared);
        let old = login(&mut vault, "Old forum", "me", &shared);
        vault.trash_item(old).unwrap();
        login(&mut vault, "Bank", "me", &other);
        login(&mut vault, "Shop", "me", &other);
        login(&mut vault, "Alone", "me", &generate(Style::Strong).unwrap());
        login(&mut vault, "No password", "me", "");
        login(&mut vault, "No password either", "me", "");
        vault.create_item(Kind::Note, &[Change::set(field::TITLE, "Note"), Change::secret(field::PASSWORD, &*shared)]).unwrap();

        let health = vault.health().unwrap();
        assert_eq!(health.reused.iter().map(|group| titles(group)).collect::<Vec<_>>(), [vec!["Bank", "Shop"], vec!["Forum", "Mail"]]);
        assert_eq!(health.reused[1].iter().map(|entry| entry.id).collect::<Vec<_>>(), [forum, mail]);
        assert!(health.weak.is_empty(), "{:?}", health.weak);
    }

    #[test]
    fn weak_passwords_are_found_with_their_score() {
        let (_directory, mut vault) = vault();
        let common = login(&mut vault, "Router", "admin", "password1");
        login(&mut vault, "Forum", "alex", "alex2024");
        login(&mut vault, "Short", "me", "qwerty");
        login(&mut vault, "Strong", "me", &generate(Style::Strong).unwrap());
        login(&mut vault, "Words", "me", &generate(Style::Words { count: 5 }).unwrap());
        login(&mut vault, "Long", "me", "7tR#q9!vXm2&Lp4@");

        let health = vault.health().unwrap();
        let weak: Vec<(&str, u8)> = health.weak.iter().map(|entry| (entry.title.as_str(), entry.score)).collect();
        assert_eq!(weak.iter().map(|(title, _)| *title).collect::<Vec<_>>(), ["Forum", "Router", "Short"]);
        assert!(weak.iter().all(|(_, score)| *score < STRONG_SCORE));
        assert_eq!(health.weak[1].id, common);
    }
}
