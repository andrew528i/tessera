use aws_lc_rs::digest;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};
pub use tessera_icons::Quality;

pub fn parse_quality(text: &str) -> Result<Quality> {
    serde_json::from_str::<Quality>(text).map_err(|_| invalid("the website icon quality is not valid"))
}

pub fn quality_score(quality: &Quality) -> u32 {
    quality.score()
}

use crate::error::{Error, Result, invalid};
use crate::hidden::Space;
use crate::id::{ID_LEN, Id};
use crate::item::{Item, Kind, field};
use crate::vault::Vault;

pub const MAX_WEBSITE_HOST: usize = 253;
pub const MAX_WEBSITE_ICON: usize = 128 * 1024;

pub fn fetch_allowed(hidden: bool, host: &str) -> bool {
    !hidden && host_key(host).is_ok()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebsiteIcon {
    pub host: String,
    pub icon: Vec<u8>,
    pub quality: Quality,
}

impl Vault {
    pub fn remember_website_icon(&mut self, host: &str, icon: &[u8], quality: &Quality) -> Result<bool> {
        if self.space() == Space::Hidden {
            return Ok(false);
        }
        let host = host_key(host)?;
        if icon.len() > MAX_WEBSITE_ICON {
            return Err(invalid("the website icon is too large"));
        }
        if !tessera_icons::valid_tile(icon) {
            return Err(invalid("the website icon is not a tile picture"));
        }
        if quality.unverified {
            return Ok(false);
        }
        let quality = &tessera_icons::tile_quality(icon, quality);
        self.refresh()?;
        let id = website_id(&host)?;
        let existing = self.records(Kind::WebsiteIcon)?.into_iter().find(|item| item.id == id);
        if let Some(item) = &existing {
            if let Some(current) = item.value(field::WEBSITE_QUALITY).and_then(|text| serde_json::from_str::<Quality>(text).ok())
                && current_quality(item, current) >= *quality
            {
                return Ok(false);
            }
            if item.value(field::WEBSITE_HOST) == Some(host.as_str())
                && item.value(field::WEBSITE_ICON) == Some(STANDARD.encode(icon).as_str())
                && item.value(field::WEBSITE_QUALITY) == Some(serde_json::to_string(quality).unwrap_or_default().as_str())
            {
                return Ok(false);
            }
        }
        let encoded = STANDARD.encode(icon);
        let quality_text = serde_json::to_string(quality).map_err(|_| Error::Corrupt)?;
        self.write(|batch| {
            let mut item = match batch.load(id) {
                Ok(item) => item,
                Err(Error::NotFound) => Item::new(id, Kind::WebsiteIcon, batch.stamp),
                Err(error) => return Err(error),
            };
            item.set(field::WEBSITE_HOST, Some(host.clone()), false, batch.stamp);
            item.set(field::WEBSITE_ICON, Some(encoded.clone()), false, batch.stamp);
            item.set(field::WEBSITE_QUALITY, Some(quality_text.clone()), false, batch.stamp);
            batch.save(item)
        })?;
        Ok(true)
    }

    pub fn website_icon(&mut self, host: &str) -> Result<Option<WebsiteIcon>> {
        let host = host.trim().to_ascii_lowercase();
        let id = match website_id(&host) {
            Ok(id) => id,
            Err(_) => return Ok(None),
        };
        Ok(self.records(Kind::WebsiteIcon)?.into_iter().find(|item| item.id == id).and_then(|item| info(&item)))
    }

    pub fn website_icons(&mut self) -> Result<Vec<WebsiteIcon>> {
        let mut icons: Vec<WebsiteIcon> = self.records(Kind::WebsiteIcon)?.iter().filter_map(info).collect();
        icons.sort_by(|left, right| left.host.cmp(&right.host));
        Ok(icons)
    }
}

pub fn host_key(text: &str) -> Result<String> {
    let host = text.trim().trim_end_matches('.').to_ascii_lowercase();
    let valid = !host.is_empty()
        && host.len() <= MAX_WEBSITE_HOST
        && host.contains('.')
        && host.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        });
    if !valid {
        return Err(invalid("the website address is not a host name"));
    }
    Ok(host)
}

fn current_quality(item: &Item, quality: Quality) -> Quality {
    match item.value(field::WEBSITE_ICON).and_then(|encoded| STANDARD.decode(encoded).ok()) {
        Some(icon) => tessera_icons::tile_quality(&icon, &quality),
        None => quality,
    }
}

fn info(item: &Item) -> Option<WebsiteIcon> {
    let host = item.value(field::WEBSITE_HOST)?.to_owned();
    let icon = STANDARD.decode(item.value(field::WEBSITE_ICON)?).ok().filter(|bytes| bytes.len() <= MAX_WEBSITE_ICON)?;
    let quality = serde_json::from_str::<Quality>(item.value(field::WEBSITE_QUALITY)?).ok()?;
    Some(WebsiteIcon { host, icon, quality })
}

fn website_id(host: &str) -> Result<Id> {
    let mut input = b"tessera website icon ".to_vec();
    input.extend_from_slice(host.as_bytes());
    let hash = digest::digest(&digest::SHA256, &input);
    Id::from_slice(&hash.as_ref()[..ID_LEN])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::{KdfParams, test_kdf};
    use crate::item::field;
    use tessera_icons::SourceKind;

    fn vault() -> (tempfile::TempDir, Vault) {
        let directory = tempfile::tempdir().unwrap();
        let vault = Vault::create(&directory.path().join("vault.db"), b"password", test_kdf()).unwrap();
        (directory, vault)
    }

    fn tile() -> Vec<u8> {
        let mut bytes = Vec::new();
        image::RgbImage::from_pixel(192, 192, image::Rgb([40, 90, 200])).write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png).unwrap();
        bytes
    }

    fn quality(pixels: u32, opaque: bool, vector: bool) -> Quality {
        Quality { source: SourceKind::AppleTouch, pixels, opaque, vector, unverified: false, flat: false }
    }

    #[test]
    fn the_hidden_space_never_fetches_a_website_icon() {
        assert!(fetch_allowed(false, "example.com"));
        assert!(!fetch_allowed(true, "example.com"), "a hidden entry would leak its site through DNS");
        assert!(!fetch_allowed(false, "bad host!"));
        assert!(!fetch_allowed(false, ""));
    }

    #[test]
    fn a_website_icon_is_a_small_bounded_record_outside_the_entry_list() {
        let (_directory, mut vault) = vault();
        let icon = tile();
        let high = quality(192, true, false);
        assert!(vault.remember_website_icon(" Example.COM. ", &icon, &high).unwrap());
        let stored = vault.website_icon("example.com").unwrap().unwrap();
        assert_eq!(stored.host, "example.com");
        assert_eq!(stored.icon, icon);
        assert_eq!(stored.quality, high);
        assert!(vault.entries().unwrap().is_empty(), "a shared icon is not an entry");
        assert!(vault.apps().unwrap().is_empty(), "a shared icon is not an app");
        assert_eq!(vault.website_icons().unwrap().len(), 1);
        assert!(!vault.remember_website_icon("example.com", &icon, &high).unwrap(), "the same icon does not churn the vault");
        assert!(!vault.remember_website_icon("example.com", &tile(), &quality(16, false, false)).unwrap(), "a worse icon never replaces a good one");
        assert_eq!(vault.website_icon("example.com").unwrap().unwrap().quality, high);
        assert!(matches!(vault.remember_website_icon("", &icon, &high), Err(Error::Invalid(_))));
        assert!(matches!(vault.remember_website_icon("bad host!", &icon, &high), Err(Error::Invalid(_))));
        assert!(matches!(vault.remember_website_icon("example.com", b"not a picture", &high), Err(Error::Invalid(_))));
        assert_eq!(vault.website_icon("no-such.example").unwrap(), None);
    }

    #[test]
    fn a_better_icon_replaces_a_poor_one() {
        let (_directory, mut vault) = vault();
        let icon = tile();
        assert!(vault.remember_website_icon("example.com", &icon, &quality(16, false, false)).unwrap());
        assert!(vault.remember_website_icon("example.com", &icon, &quality(192, true, false)).unwrap());
        assert_eq!(vault.website_icon("example.com").unwrap().unwrap().quality.pixels, 192);
        assert!(!vault.backup(b"password", KdfParams::with_cost(KdfParams::MIN_MEMORY_KIB, KdfParams::MIN_ITERATIONS, 1).unwrap(), 1).unwrap().is_empty());
        vault.create_item(Kind::Login, &[crate::Change::set(field::TITLE, "Mail")]).unwrap();
        assert_eq!(vault.entries().unwrap().len(), 1);
    }

    #[test]
    fn an_icon_fetched_without_a_trusted_certificate_is_never_shared() {
        let (_directory, mut vault) = vault();
        let unverified = Quality { unverified: true, ..quality(180, true, false) };
        assert!(!vault.remember_website_icon("tbank.ru", &tile(), &unverified).unwrap(), "an icon from an unchecked connection stays on its device");
        assert_eq!(vault.website_icon("tbank.ru").unwrap(), None);
        assert!(vault.remember_website_icon("tbank.ru", &tile(), &quality(32, false, false)).unwrap(), "a verified icon is shared as usual");
    }
}
