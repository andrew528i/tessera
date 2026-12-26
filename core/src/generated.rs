use rusqlite::params;
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

use crate::clock::Stamp;
use crate::error::{Error, Result, invalid};
use crate::id::Id;
use crate::item::{Item, Kind, field};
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

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Origin {
    pub place: Option<String>,
    pub domain: Option<String>,
    pub package: Option<String>,
    pub username: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GeneratedPassword {
    pub id: Id,
    pub password: Zeroizing<String>,
    pub origin: Origin,
    pub created: u64,
}

impl Vault {
    pub fn generated(&mut self, now: u64) -> Result<Vec<GeneratedPassword>> {
        let mut kept: Vec<GeneratedPassword> = self
            .records(Kind::Generated)?
            .into_iter()
            .filter(|item| now.saturating_sub(item.created.millis) < KEEP_MILLIS)
            .filter_map(|item| {
                Some(GeneratedPassword {
                    id: item.id,
                    password: Zeroizing::new(item.value(field::PASSWORD)?.to_owned()),
                    origin: Origin {
                        place: item.value(field::GENERATED_PLACE).map(str::to_owned),
                        domain: item.value(field::GENERATED_DOMAIN).map(str::to_owned),
                        package: item.value(field::GENERATED_PACKAGE).map(str::to_owned),
                        username: item.value(field::USERNAME).map(str::to_owned),
                    },
                    created: item.created.millis,
                })
            })
            .collect();
        kept.sort_by(|left, right| right.created.cmp(&left.created).then(left.id.cmp(&right.id)));
        kept.truncate(MAX_KEPT);
        Ok(kept)
    }

    pub fn keep_generated(&mut self, password: &str, origin: &Origin, now: u64) -> Result<Id> {
        if password.is_empty() || password.len() > MAX_PASSWORD {
            return Err(invalid(format!("a generated password has 1 to {MAX_PASSWORD} bytes")));
        }
        let origin = Origin {
            place: label(origin.place.as_deref())?,
            domain: label(origin.domain.as_deref())?,
            package: label(origin.package.as_deref())?,
            username: label(origin.username.as_deref())?,
        };
        let stale: Vec<Id> = self
            .generated(now)?
            .into_iter()
            .enumerate()
            .filter(|(index, kept)| kept.password.as_str() == password || *index + 1 >= MAX_KEPT)
            .map(|(_, kept)| kept.id)
            .collect();
        self.write(|batch| {
            for id in &stale {
                let old = batch.load(*id)?;
                batch.purge(old)?;
            }
            let id = batch.new_id()?;
            let created = Stamp { millis: now, ..batch.stamp };
            let mut item = Item::new(id, Kind::Generated, created);
            item.set(field::PASSWORD, Some(password.to_owned()), true, batch.stamp);
            item.set(field::GENERATED_PLACE, origin.place.clone(), false, batch.stamp);
            item.set(field::GENERATED_DOMAIN, origin.domain.clone(), false, batch.stamp);
            item.set(field::GENERATED_PACKAGE, origin.package.clone(), false, batch.stamp);
            item.set(field::USERNAME, origin.username.clone(), false, batch.stamp);
            batch.save(item)?;
            Ok(id)
        })
    }

    pub fn name_generated(&mut self, id: Id, username: &str) -> Result<()> {
        let username = label(Some(username))?;
        self.refresh()?;
        if self.records(Kind::Generated)?.iter().all(|item| item.id != id) {
            return Err(Error::NotFound);
        }
        self.write(|batch| {
            let mut item = batch.load(id)?;
            item.set(field::USERNAME, username, false, batch.stamp);
            batch.save(item)
        })
    }

    pub fn forget_generated(&mut self, id: Id) -> Result<()> {
        if self.records(Kind::Generated)?.iter().all(|item| item.id != id) {
            return Err(Error::NotFound);
        }
        self.write(|batch| {
            let item = batch.load(id)?;
            batch.purge(item)
        })
    }

    pub(crate) fn forget_generated_password(&mut self, password: &str, now: u64) -> Result<()> {
        let matching: Vec<Id> = self.generated(now)?.into_iter().filter(|kept| kept.password.as_str() == password).map(|kept| kept.id).collect();
        if matching.is_empty() {
            return Ok(());
        }
        self.write(|batch| {
            for id in &matching {
                let item = batch.load(*id)?;
                batch.purge(item)?;
            }
            Ok(())
        })
    }

    pub(crate) fn forget_old_generated(&mut self, now: u64) -> Result<usize> {
        let old: Vec<Id> = self
            .records(Kind::Generated)?
            .into_iter()
            .filter(|item| now.saturating_sub(item.created.millis) >= KEEP_MILLIS)
            .map(|item| item.id)
            .collect();
        if old.is_empty() {
            return Ok(0);
        }
        self.write(|batch| {
            for id in &old {
                let item = batch.load(*id)?;
                batch.purge(item)?;
            }
            Ok(old.len())
        })
    }

    pub(crate) fn adopt_local_generated(&mut self) -> Result<usize> {
        let rows: Vec<(Vec<u8>, u32, Vec<u8>, i64)> = {
            let mut statement = self.db.prepare("SELECT id, epoch, blob, created FROM generated ORDER BY created")?;
            let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        let mut adopted = 0;
        for (id, epoch, blob, created) in rows {
            let id = Id::from_slice(&id)?;
            if let Ok(plain) = self.keys.open_generated(id, epoch, &blob) {
                let sealed: Sealed = serde_json::from_slice(&plain).map_err(|_| Error::Corrupt)?;
                let origin = Origin { place: sealed.place.clone(), ..Origin::default() };
                self.keep_generated(&sealed.password, &origin, u64::try_from(created).map_err(|_| Error::Corrupt)?)?;
                adopted += 1;
            }
            self.db.execute("DELETE FROM generated WHERE id = ?1", params![id.as_bytes()])?;
        }
        Ok(adopted)
    }
}

fn label(text: Option<&str>) -> Result<Option<String>> {
    let text = text.map(str::trim).filter(|text| !text.is_empty());
    if text.is_some_and(|text| text.chars().count() > MAX_PLACE || text.chars().any(char::is_control)) {
        return Err(invalid(format!("a place has at most {MAX_PLACE} printable characters")));
    }
    Ok(text.map(str::to_owned))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::test_kdf;
    use crate::vault::Change;

    const DAY: u64 = 24 * 60 * 60 * 1000;

    fn vault() -> (tempfile::TempDir, Vault) {
        let directory = tempfile::tempdir().unwrap();
        let vault = Vault::create(&directory.path().join("vault.db"), b"password", test_kdf()).unwrap();
        (directory, vault)
    }

    fn at(place: &str) -> Origin {
        Origin { place: Some(place.to_owned()), ..Origin::default() }
    }

    #[test]
    fn kept_passwords_are_sealed_newest_first_and_deduplicated() {
        let (directory, mut vault) = vault();
        vault.keep_generated("first-secret", &at(" GitHub — Sign up "), 1_000).unwrap();
        let second = vault.keep_generated("second-secret", &Origin::default(), 2_000).unwrap();
        vault.keep_generated("first-secret", &at("Firefox"), 3_000).unwrap();
        let kept = vault.generated(3_000).unwrap();
        assert_eq!(kept.iter().map(|kept| kept.password.as_str()).collect::<Vec<_>>(), ["first-secret", "second-secret"]);
        assert_eq!(kept[0].origin.place.as_deref(), Some("Firefox"));
        assert_eq!(kept[1].id, second);
        assert_eq!(kept[1].origin.place, None);
        drop(vault);
        let raw = std::fs::read(directory.path().join("vault.db")).unwrap();
        assert!(!raw.windows(b"second-secret".len()).any(|window| window == b"second-secret"));
    }

    #[test]
    fn a_phone_password_keeps_where_it_was_made_and_for_whom() {
        let (_directory, mut vault) = vault();
        let origin = Origin { domain: Some("shop.example.com".into()), package: Some("org.mozilla.firefox".into()), username: Some(" me@shop ".into()), place: None };
        let id = vault.keep_generated("shop-secret", &origin, 5_000).unwrap();
        vault.name_generated(id, "buyer@shop").unwrap();
        let kept = vault.generated(5_000).unwrap();
        assert_eq!(kept[0].origin.domain.as_deref(), Some("shop.example.com"));
        assert_eq!(kept[0].origin.package.as_deref(), Some("org.mozilla.firefox"));
        assert_eq!(kept[0].origin.username.as_deref(), Some("buyer@shop"));
        assert!(vault.entries().unwrap().is_empty(), "the history never shows up as an entry");
        assert!(matches!(vault.item(id), Err(Error::NotFound)));
    }

    #[test]
    fn old_and_surplus_passwords_are_dropped() {
        let (_directory, mut vault) = vault();
        vault.keep_generated("ancient", &Origin::default(), DAY).unwrap();
        for index in 0..MAX_KEPT {
            vault.keep_generated(&format!("password-{index}"), &Origin::default(), 200 * DAY + index as u64).unwrap();
        }
        let kept = vault.generated(200 * DAY + MAX_KEPT as u64).unwrap();
        assert_eq!(kept.len(), MAX_KEPT);
        assert!(kept.iter().all(|kept| kept.password.as_str() != "ancient"));
        vault.keep_generated("newest", &Origin::default(), 201 * DAY).unwrap();
        let kept = vault.generated(201 * DAY).unwrap();
        assert_eq!(kept.len(), MAX_KEPT);
        assert_eq!(kept[0].password.as_str(), "newest");
        assert!(kept.iter().all(|kept| kept.password.as_str() != "password-0"));
        assert_eq!(vault.forget_old_generated(400 * DAY).unwrap(), MAX_KEPT + 1, "half a year later the whole history is gone, the long expired one too");
        assert!(vault.generated(400 * DAY).unwrap().is_empty());
    }

    #[test]
    fn saving_a_login_with_the_password_forgets_it() {
        let (_directory, mut vault) = vault();
        let kept = vault.keep_generated("for-the-shop", &at("Shop"), crate::clock::now_millis()).unwrap();
        vault.keep_generated("for-the-bank", &Origin::default(), crate::clock::now_millis()).unwrap();
        let id = vault.create_item(Kind::Login, &[Change::set(field::TITLE, "Shop"), Change::secret(field::PASSWORD, "for-the-shop")]).unwrap();
        let left = vault.generated(crate::clock::now_millis()).unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].password.as_str(), "for-the-bank");
        vault.update(id, &[Change::secret(field::PASSWORD, "for-the-bank")]).unwrap();
        assert!(vault.generated(crate::clock::now_millis()).unwrap().is_empty());
        assert!(matches!(vault.forget_generated(kept), Err(Error::NotFound)));
    }

    #[test]
    fn the_old_history_of_this_device_moves_into_the_vault() {
        let (_directory, mut vault) = vault();
        let id = Id::random().unwrap();
        let plain = serde_json::to_vec(&Sealed { password: "from-before".into(), place: Some("Firefox".into()) }).unwrap();
        let blob = vault.keys.seal_generated(id, &plain).unwrap();
        let created = crate::clock::now_millis() - DAY;
        vault.db.execute("INSERT INTO generated (id, epoch, blob, created) VALUES (?1, ?2, ?3, ?4)", params![id.as_bytes(), vault.keys.epoch(), blob, created as i64]).unwrap();
        assert_eq!(vault.adopt_local_generated().unwrap(), 1);
        let kept = vault.generated(crate::clock::now_millis()).unwrap();
        assert_eq!((kept[0].password.as_str(), kept[0].origin.place.as_deref(), kept[0].created), ("from-before", Some("Firefox"), created));
        let left: i64 = vault.db.query_row("SELECT count(*) FROM generated", [], |row| row.get(0)).unwrap();
        assert_eq!(left, 0);
        assert_eq!(vault.adopt_local_generated().unwrap(), 0, "it moves once");
    }

    #[test]
    fn bad_input_is_refused() {
        let (_directory, mut vault) = vault();
        assert!(matches!(vault.keep_generated("", &Origin::default(), 1), Err(Error::Invalid(_))));
        assert!(matches!(vault.keep_generated(&"x".repeat(MAX_PASSWORD + 1), &Origin::default(), 1), Err(Error::Invalid(_))));
        assert!(matches!(vault.keep_generated("secret", &at("a\nb"), 1), Err(Error::Invalid(_))));
        assert!(matches!(vault.keep_generated("secret", &at(&"p".repeat(MAX_PLACE + 1)), 1), Err(Error::Invalid(_))));
        assert!(vault.keep_generated("secret", &at("   "), 1).is_ok());
        assert!(matches!(vault.name_generated(Id::random().unwrap(), "me"), Err(Error::NotFound)));
    }
}
