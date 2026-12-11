use rusqlite::params;
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

use crate::error::{Error, Result, invalid};
use crate::id::Id;
use crate::vault::Vault;

pub const KEEP_MILLIS: u64 = 180 * 24 * 60 * 60 * 1000;
pub const MAX_KEPT: usize = 100;
pub const MAX_PASSWORD: usize = 1024;
pub const MAX_PLACE: usize = 256;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
struct Sealed {
    password: String,
    place: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GeneratedPassword {
    pub id: Id,
    pub password: Zeroizing<String>,
    pub place: Option<String>,
    pub created: u64,
}

impl Vault {
    pub fn generated(&mut self, now: u64) -> Result<Vec<GeneratedPassword>> {
        self.db.execute("DELETE FROM generated WHERE created < ?1", params![sql(now.saturating_sub(KEEP_MILLIS))])?;
        let mut statement = self.db.prepare("SELECT id, epoch, blob, created FROM generated ORDER BY created DESC, id")?;
        let rows = statement
            .query_map([], |row| Ok((row.get::<_, Vec<u8>>(0)?, row.get::<_, u32>(1)?, row.get::<_, Vec<u8>>(2)?, row.get::<_, i64>(3)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        drop(statement);
        rows.into_iter()
            .take(MAX_KEPT)
            .map(|(id, epoch, blob, created)| {
                let id = Id::from_slice(&id)?;
                let plain = self.keys.open_generated(id, epoch, &blob)?;
                let sealed: Sealed = serde_json::from_slice(&plain).map_err(|_| Error::Corrupt)?;
                Ok(GeneratedPassword {
                    id,
                    password: Zeroizing::new(sealed.password.clone()),
                    place: sealed.place.clone(),
                    created: u64::try_from(created).map_err(|_| Error::Corrupt)?,
                })
            })
            .collect()
    }

    pub fn keep_generated(&mut self, password: &str, place: Option<&str>, now: u64) -> Result<Id> {
        if password.is_empty() || password.len() > MAX_PASSWORD {
            return Err(invalid(format!("a generated password has 1 to {MAX_PASSWORD} bytes")));
        }
        let place = place.map(str::trim).filter(|place| !place.is_empty());
        if place.is_some_and(|place| place.chars().count() > MAX_PLACE || place.chars().any(char::is_control)) {
            return Err(invalid(format!("a place has at most {MAX_PLACE} printable characters")));
        }
        self.forget_generated_password(password, now)?;
        let id = Id::random()?;
        let plain = Zeroizing::new(
            serde_json::to_vec(&Sealed { password: password.to_owned(), place: place.map(str::to_owned) })
                .map_err(|_| Error::Corrupt)?,
        );
        let blob = self.keys.seal_generated(id, &plain)?;
        self.db.execute(
            "INSERT INTO generated (id, epoch, blob, created) VALUES (?1, ?2, ?3, ?4)",
            params![id.as_bytes(), self.keys.epoch(), blob, sql(now)],
        )?;
        self.db.execute(
            "DELETE FROM generated WHERE id NOT IN (SELECT id FROM generated ORDER BY created DESC, id LIMIT ?1)",
            params![MAX_KEPT as i64],
        )?;
        Ok(id)
    }

    pub fn forget_generated(&mut self, id: Id) -> Result<()> {
        match self.db.execute("DELETE FROM generated WHERE id = ?1", params![id.as_bytes()])? {
            0 => Err(Error::NotFound),
            _ => Ok(()),
        }
    }

    pub(crate) fn forget_generated_password(&mut self, password: &str, now: u64) -> Result<()> {
        for kept in self.generated(now)? {
            if kept.password.as_str() == password {
                self.db.execute("DELETE FROM generated WHERE id = ?1", params![kept.id.as_bytes()])?;
            }
        }
        Ok(())
    }
}

fn sql(millis: u64) -> i64 {
    i64::try_from(millis).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::test_kdf;
    use crate::item::{Kind, field};
    use crate::vault::Change;

    const DAY: u64 = 24 * 60 * 60 * 1000;

    fn vault() -> (tempfile::TempDir, Vault) {
        let directory = tempfile::tempdir().unwrap();
        let vault = Vault::create(&directory.path().join("vault.db"), b"password", test_kdf()).unwrap();
        (directory, vault)
    }

    #[test]
    fn kept_passwords_are_sealed_newest_first_and_deduplicated() {
        let (directory, mut vault) = vault();
        vault.keep_generated("first-secret", Some(" GitHub — Sign up "), 1_000).unwrap();
        let second = vault.keep_generated("second-secret", None, 2_000).unwrap();
        vault.keep_generated("first-secret", Some("Firefox"), 3_000).unwrap();
        let kept = vault.generated(3_000).unwrap();
        assert_eq!(kept.iter().map(|kept| kept.password.as_str()).collect::<Vec<_>>(), ["first-secret", "second-secret"]);
        assert_eq!(kept[0].place.as_deref(), Some("Firefox"));
        assert_eq!(kept[1].id, second);
        assert_eq!(kept[1].place, None);
        let raw = std::fs::read(directory.path().join("vault.db")).unwrap();
        assert!(!raw.windows(b"second-secret".len()).any(|window| window == b"second-secret"));
    }

    #[test]
    fn old_and_surplus_passwords_are_dropped() {
        let (_directory, mut vault) = vault();
        vault.keep_generated("ancient", None, DAY).unwrap();
        for index in 0..MAX_KEPT {
            vault.keep_generated(&format!("password-{index}"), None, 200 * DAY + index as u64).unwrap();
        }
        let kept = vault.generated(200 * DAY + MAX_KEPT as u64).unwrap();
        assert_eq!(kept.len(), MAX_KEPT);
        assert!(kept.iter().all(|kept| kept.password.as_str() != "ancient"));
        vault.keep_generated("newest", None, 201 * DAY).unwrap();
        let kept = vault.generated(201 * DAY).unwrap();
        assert_eq!(kept.len(), MAX_KEPT);
        assert_eq!(kept[0].password.as_str(), "newest");
        assert!(kept.iter().all(|kept| kept.password.as_str() != "password-0"));
    }

    #[test]
    fn saving_a_login_with_the_password_forgets_it() {
        let (_directory, mut vault) = vault();
        let kept = vault.keep_generated("for-the-shop", Some("Shop"), crate::clock::now_millis()).unwrap();
        vault.keep_generated("for-the-bank", None, crate::clock::now_millis()).unwrap();
        let id = vault.create_item(Kind::Login, &[Change::set(field::TITLE, "Shop"), Change::secret(field::PASSWORD, "for-the-shop")]).unwrap();
        let left = vault.generated(crate::clock::now_millis()).unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].password.as_str(), "for-the-bank");
        vault.update(id, &[Change::secret(field::PASSWORD, "for-the-bank")]).unwrap();
        assert!(vault.generated(crate::clock::now_millis()).unwrap().is_empty());
        assert!(matches!(vault.forget_generated(kept), Err(Error::NotFound)));
    }

    #[test]
    fn bad_input_is_refused() {
        let (_directory, mut vault) = vault();
        assert!(matches!(vault.keep_generated("", None, 1), Err(Error::Invalid(_))));
        assert!(matches!(vault.keep_generated(&"x".repeat(MAX_PASSWORD + 1), None, 1), Err(Error::Invalid(_))));
        assert!(matches!(vault.keep_generated("secret", Some("a\nb"), 1), Err(Error::Invalid(_))));
        assert!(matches!(vault.keep_generated("secret", Some(&"p".repeat(MAX_PLACE + 1)), 1), Err(Error::Invalid(_))));
        assert!(vault.keep_generated("secret", Some("   "), 1).is_ok());
    }
}
