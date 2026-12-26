use aws_lc_rs::digest;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;

use crate::error::{Error, Result, invalid};
use crate::hidden::Space;
use crate::id::{ID_LEN, Id};
use crate::item::{Item, Kind, field};
use crate::vault::Vault;

pub const MAX_APP_PACKAGE: usize = 128;
pub const MAX_APP_NAME: usize = 128;
pub const MAX_APP_ICON: usize = 128 * 1024;
pub const MAX_APP_SOURCE: usize = 512 * 1024;

const NOISE: [&str; 16] = ["com", "org", "net", "android", "android_apps", "app", "apps", "mobile", "client", "ru", "io", "dev", "www", "google", "co", "uk"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppInfo {
    pub package: String,
    pub name: String,
    pub icon: Option<Vec<u8>>,
}

impl Vault {
    pub fn remember_app(&mut self, package: &str, name: &str, icon: Option<&[u8]>) -> Result<bool> {
        if self.space() == Space::Hidden {
            return Ok(false);
        }
        let package = package_key(package)?;
        let name = app_name(name)?;
        let icon = match icon {
            Some(bytes) => {
                if bytes.len() > MAX_APP_SOURCE {
                    return Err(invalid("the app icon is too large"));
                }
                let tile = tessera_icons::app_tile_png(bytes).ok_or_else(|| invalid("the app icon is not a picture"))?;
                if tile.len() > MAX_APP_ICON {
                    return Err(invalid("the app icon is too large"));
                }
                Some(STANDARD.encode(tile))
            }
            None => None,
        };
        self.refresh()?;
        let id = app_id(&package)?;
        let existing = self.records(Kind::AppIcon)?.into_iter().find(|item| item.id == id);
        if existing.as_ref().is_some_and(|item| {
            item.value(field::APP_PACKAGE) == Some(package.as_str())
                && item.value(field::APP_NAME) == Some(name.as_str())
                && icon.as_ref().is_none_or(|icon| item.value(field::APP_ICON) == Some(icon.as_str()))
        }) {
            return Ok(false);
        }
        self.write(|batch| {
            let mut item = match batch.load(id) {
                Ok(item) => item,
                Err(Error::NotFound) => Item::new(id, Kind::AppIcon, batch.stamp),
                Err(error) => return Err(error),
            };
            item.set(field::APP_PACKAGE, Some(package.clone()), false, batch.stamp);
            item.set(field::APP_NAME, Some(name.clone()), false, batch.stamp);
            if let Some(icon) = &icon {
                item.set(field::APP_ICON, Some(icon.clone()), false, batch.stamp);
            }
            batch.save(item)
        })?;
        Ok(true)
    }

    pub fn app(&mut self, package: &str) -> Result<Option<AppInfo>> {
        let package = package.trim().to_ascii_lowercase();
        if package_key(&package).is_err() {
            return Ok(None);
        }
        let id = app_id(&package)?;
        Ok(self.records(Kind::AppIcon)?.iter().find(|item| item.id == id).map(app_info))
    }

    pub fn apps(&mut self) -> Result<Vec<AppInfo>> {
        let mut apps: Vec<AppInfo> = self.records(Kind::AppIcon)?.iter().map(app_info).collect();
        apps.sort_by(|left, right| left.package.cmp(&right.package));
        Ok(apps)
    }
}

pub fn fallback_name(package: &str) -> String {
    let labels: Vec<&str> = package.trim().split('.').filter(|label| !label.is_empty()).collect();
    let chosen = labels
        .iter()
        .copied()
        .find(|label| label.len() > 2 && !NOISE.iter().any(|noise| label.eq_ignore_ascii_case(noise)))
        .or_else(|| labels.last().copied())
        .unwrap_or_default();
    let mut chars = chosen.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

fn app_info(item: &Item) -> AppInfo {
    let icon = item
        .value(field::APP_ICON)
        .and_then(|encoded| STANDARD.decode(encoded).ok())
        .filter(|bytes| bytes.len() <= MAX_APP_ICON);
    AppInfo {
        package: item.value(field::APP_PACKAGE).unwrap_or_default().to_owned(),
        name: item.value(field::APP_NAME).unwrap_or_default().to_owned(),
        icon,
    }
}

fn app_id(package: &str) -> Result<Id> {
    let mut input = b"tessera app ".to_vec();
    input.extend_from_slice(package.as_bytes());
    let hash = digest::digest(&digest::SHA256, &input);
    Id::from_slice(&hash.as_ref()[..ID_LEN])
}

fn package_key(text: &str) -> Result<String> {
    let package = text.trim().to_ascii_lowercase();
    let valid = !package.is_empty()
        && package.len() <= MAX_APP_PACKAGE
        && package.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'));
    if !valid {
        return Err(invalid("the app package name is not valid"));
    }
    Ok(package)
}

fn app_name(text: &str) -> Result<String> {
    let name = text.trim();
    let valid = !name.is_empty() && name.chars().count() <= MAX_APP_NAME && !name.chars().any(char::is_control);
    if !valid {
        return Err(invalid("an app name has 1 to {} printable characters"));
    }
    Ok(name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::{KdfParams, test_kdf};
    use crate::item::field;
    use crate::vault::Change;
    use image::RgbaImage;

    fn vault() -> (tempfile::TempDir, Vault) {
        let directory = tempfile::tempdir().unwrap();
        let vault = Vault::create(&directory.path().join("vault.db"), b"password", test_kdf()).unwrap();
        (directory, vault)
    }

    fn png(size: u32) -> Vec<u8> {
        let mut encoded = std::io::Cursor::new(Vec::new());
        RgbaImage::from_pixel(size, size, image::Rgba([40, 90, 200, 255])).write_to(&mut encoded, image::ImageFormat::Png).unwrap();
        encoded.into_inner()
    }

    fn png_size(bytes: &[u8]) -> (u32, u32) {
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
        (u32::from_be_bytes(bytes[16..20].try_into().unwrap()), u32::from_be_bytes(bytes[20..24].try_into().unwrap()))
    }

    #[test]
    fn an_app_is_stored_by_package_with_a_bounded_tile_and_name() {
        let (_directory, mut vault) = vault();
        assert!(vault.remember_app(" Com.Slack ", " Slack ", Some(&png(64))).unwrap());
        let stored = vault.app("com.slack").unwrap().unwrap();
        assert_eq!(stored.package, "com.slack");
        assert_eq!(stored.name, "Slack");
        let icon = stored.icon.unwrap();
        assert_eq!(png_size(&icon), (192, 192), "an app icon is a website-style tile");
        let pixels = image::load_from_memory(&icon).unwrap().to_rgba8();
        assert_eq!(pixels.get_pixel(0, 0)[3], 0, "an app icon has the rounded corners of a tile");
        assert_eq!(pixels.get_pixel(96, 96)[3], 255);
        assert!(icon.len() <= MAX_APP_ICON);
        assert!(!vault.remember_app("com.slack", "Slack", Some(&png(64))).unwrap(), "the same app does not churn the vault");
        assert!(vault.remember_app("com.slack", "Slack Workspace", None).unwrap());
        let renamed = vault.app("com.slack").unwrap().unwrap();
        assert_eq!(renamed.name, "Slack Workspace");
        assert_eq!(renamed.icon, Some(icon), "a later call without a picture keeps the stored one");
        assert!(vault.entries().unwrap().is_empty(), "app data is not an entry");
        assert!(vault.apps().unwrap().iter().all(|app| app.package == "com.slack"));
        assert_eq!(vault.app("no.such.app").unwrap(), None);
        assert_eq!(vault.app("bad package!").unwrap(), None);
    }

    #[test]
    fn app_data_stays_small_and_never_accepts_garbage() {
        let (_directory, mut vault) = vault();
        assert!(matches!(vault.remember_app("", "Slack", None), Err(Error::Invalid(_))));
        assert!(matches!(vault.remember_app("a".repeat(MAX_APP_PACKAGE + 1).as_str(), "Slack", None), Err(Error::Invalid(_))));
        assert!(matches!(vault.remember_app("com.slack", "", None), Err(Error::Invalid(_))));
        assert!(matches!(vault.remember_app("com.slack", "a\nb", None), Err(Error::Invalid(_))));
        assert!(matches!(vault.remember_app("com.slack", "S".repeat(MAX_APP_NAME + 1).as_str(), None), Err(Error::Invalid(_))));
        assert!(matches!(vault.remember_app("com.slack", "Slack", Some(&vec![0; MAX_APP_SOURCE + 1])), Err(Error::Invalid(_))));
        assert!(matches!(vault.remember_app("com.slack", "Slack", Some(b"not a picture")), Err(Error::Invalid(_))));
        assert!(matches!(vault.remember_app("com.slack", "Slack", Some(&png(8))), Err(Error::Invalid(_))), "too tiny to be an icon");
        let mut wide = std::io::Cursor::new(Vec::new());
        RgbaImage::from_pixel(120, 40, image::Rgba([1, 2, 3, 255])).write_to(&mut wide, image::ImageFormat::Png).unwrap();
        assert!(matches!(vault.remember_app("com.slack", "Slack", Some(&wide.into_inner())), Err(Error::Invalid(_))), "a banner is not an app icon");
        assert!(vault.apps().unwrap().is_empty());
    }

    #[test]
    fn app_icons_are_not_part_of_a_backup_or_an_entry_list() {
        let (directory, mut vault) = vault();
        vault.remember_app("com.slack", "Slack", Some(&png(64))).unwrap();
        vault.create_item(Kind::Login, &[Change::set(field::TITLE, "Slack")]).unwrap();
        let backup = vault.backup(b"password", KdfParams::with_cost(KdfParams::MIN_MEMORY_KIB, KdfParams::MIN_ITERATIONS, 1).unwrap(), 1).unwrap();
        let (_, opened) = crate::backup::open(&backup, b"password").unwrap();
        assert!(opened.items.iter().all(|item| item.kind != Kind::AppIcon));
        assert_eq!(vault.entries().unwrap().len(), 1);
        drop(vault);
        assert!(std::fs::metadata(directory.path().join("vault.db")).is_ok());
    }

    #[test]
    fn a_package_without_a_stored_app_gets_a_plain_readable_name() {
        assert_eq!(fallback_name("com.slack"), "Slack");
        assert_eq!(fallback_name("org.mozilla.firefox"), "Mozilla");
        assert_eq!(fallback_name("com.callpod.android_apps.keeper"), "Callpod");
        assert_eq!(fallback_name("com.a"), "A");
        assert_eq!(fallback_name(""), "");
    }
}
