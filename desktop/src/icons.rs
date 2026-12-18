use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use image::RgbaImage;
use tessera_icons::{Http, Icons};

const SAMPLE: u32 = 24;
const MAX_APP_TILE: usize = 256 * 1024;

const CORNER: f32 = 0.28;
const AGENT: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";

pub struct WebsiteIcons {
    icons: Icons,
    tiles: PathBuf,
    seen: Mutex<HashSet<String>>,
}

pub struct Tile {
    pub site: String,
    pub url: String,
    pub quality: u32,
}

impl WebsiteIcons {
    pub fn new(cache: &Path) -> Self {
        Self { icons: Icons::new(cache.join("website-icons"), Http::new(AGENT)), tiles: cache.join("tiles"), seen: Mutex::default() }
    }

    pub fn shown(&self, site: &str) -> String {
        let tile = self.tile(site);
        if site.is_empty() || !tile.exists() { String::new() } else { url(&tile, 0) }
    }

    pub fn update(&self, site: &str, vpn: bool) -> Option<Tile> {
        let first = self.seen.lock().unwrap_or_else(PoisonError::into_inner).insert(site.to_owned());
        let stored = self.tile(site).exists();
        let fresh = if first && !stored { self.icons.load(site, vpn) } else { None };
        if first && stored {
            self.icons.cached(site);
        }
        let picture = fresh.or_else(|| self.icons.sharper(site, vpn))?;
        let quality = self.icons.size(site).unwrap_or(1);
        match self.store(site, &picture) {
            Ok(path) => Some(Tile { site: site.to_owned(), url: url(&path, quality), quality }),
            Err(error) => {
                eprintln!("Cannot keep the icon of {site}: {error}");
                None
            }
        }
    }

    pub fn pixels(&self, site: &str) -> Option<Vec<u8>> {
        let tile = self.tile(site);
        if site.is_empty() || !tile.exists() {
            return None;
        }
        let picture = image::open(tile).ok()?.to_rgba8();
        Some(image::imageops::resize(&picture, SAMPLE, SAMPLE, image::imageops::FilterType::Triangle).into_raw())
    }

    pub fn remember_app(&self, package: &str, encoded: &str) -> String {
        let Some(package) = safe_package(package) else {
            return String::new();
        };
        let Ok(bytes) = STANDARD.decode(encoded) else {
            return String::new();
        };
        if bytes.len() > MAX_APP_TILE || !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            return String::new();
        }
        let path = self.app_tile(&package);
        if fs::read(&path).is_ok_and(|known| known == bytes) {
            return url(&path, 0);
        }
        if fs::create_dir_all(&self.tiles).is_err() {
            return String::new();
        }
        let partial = self.tiles.join(format!("app-{package}.partial.png"));
        if fs::write(&partial, bytes).is_ok() && fs::rename(&partial, &path).is_ok() { url(&path, 0) } else { String::new() }
    }

    pub fn app_shown(&self, package: &str) -> String {
        let Some(package) = safe_package(package) else {
            return String::new();
        };
        let tile = self.app_tile(&package);
        if tile.exists() { url(&tile, 0) } else { String::new() }
    }

    fn app_tile(&self, package: &str) -> PathBuf {
        self.tiles.join(format!("app-{package}.png"))
    }

    fn tile(&self, site: &str) -> PathBuf {
        self.tiles.join(format!("{site}.png"))
    }

    fn store(&self, site: &str, picture: &RgbaImage) -> image::ImageResult<PathBuf> {
        fs::create_dir_all(&self.tiles)?;
        let path = self.tile(site);
        let partial = self.tiles.join(format!("{site}.partial.png"));
        rounded(picture).save(&partial)?;
        fs::rename(&partial, &path)?;
        Ok(path)
    }
}

pub fn site(address: &str) -> String {
    let address = address.trim().to_lowercase();
    if address.starts_with("androidapp://") {
        return String::new();
    }
    let rest = address.split_once("://").map_or(address.as_str(), |(_, rest)| rest);
    let host = rest.split(['/', '?', '#', ':']).next().unwrap_or_default();
    let host = host.strip_prefix("www.").unwrap_or(host);
    let label = |part: &str| {
        !part.is_empty() && part.chars().all(|character| character.is_ascii_lowercase() || character.is_ascii_digit() || character == '-')
    };
    let parts: Vec<&str> = host.split('.').collect();
    if parts.len() >= 2 && parts.iter().all(|part| label(part)) { host.to_owned() } else { String::new() }
}

fn url(path: &Path, quality: u32) -> String {
    format!("file://{}?q={quality}", path.display())
}

fn safe_package(package: &str) -> Option<String> {
    let package = package.trim().to_ascii_lowercase();
    (!package.is_empty() && package.len() <= 128 && package.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-')))
        .then_some(package)
}

fn rounded(picture: &RgbaImage) -> RgbaImage {
    let side = picture.width() as f32;
    let radius = side * CORNER;
    let corner = picture.get_pixel(0, 0);
    let corner_red = corner[0] as f32 / 255.0;
    let corner_green = corner[1] as f32 / 255.0;
    let corner_blue = corner[2] as f32 / 255.0;
    let corner_saturation = corner_red.max(corner_green).max(corner_blue) - corner_red.min(corner_green).min(corner_blue);
    let corner_luminance = 0.299 * corner_red + 0.587 * corner_green + 0.114 * corner_blue;
    let light = corner[3] >= 200 && corner_luminance >= 0.80 && corner_saturation < 0.20;
    let mut rounded = picture.clone();
    for (x, y, pixel) in rounded.enumerate_pixels_mut() {
        if light && pixel[3] > 0 {
            let red = pixel[0] as f32 / 255.0;
            let green = pixel[1] as f32 / 255.0;
            let blue = pixel[2] as f32 / 255.0;
            let saturation = red.max(green).max(blue) - red.min(green).min(blue);
            let luminance = 0.299 * red + 0.587 * green + 0.114 * blue;
            if luminance > 0.80 && saturation < 0.20 {
                pixel[3] = (pixel[3] as f32 * ((0.95 - luminance) / 0.13).clamp(0.0, 1.0)).round() as u8;
            }
            if saturation < 0.22 && luminance < 0.60 {
                pixel[0] = 255;
                pixel[1] = 255;
                pixel[2] = 255;
            }
        }
        let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
        let dx = (radius - px).max(px - (side - radius)).max(0.0);
        let dy = (radius - py).max(py - (side - radius)).max(0.0);
        let coverage = (radius - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0);
        pixel[3] = (pixel[3] as f32 * coverage).round() as u8;
    }
    rounded
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sites_come_from_web_addresses_only() {
        assert_eq!(site("https://www.GitHub.com:443/login?next=/"), "github.com");
        assert_eq!(site("mail.example.com/inbox"), "mail.example.com");
        for value in ["", "androidapp://com.example", "https://localhost/", "https://../../etc", "file:///etc/passwd"] {
            assert_eq!(site(value), "", "{value}");
        }
    }

    #[test]
    fn tiles_get_round_corners_and_keep_their_middle() {
        let tile = rounded(&RgbaImage::from_pixel(192, 192, image::Rgba([51, 102, 153, 255])));
        assert_eq!(tile.get_pixel(0, 0)[3], 0);
        assert_eq!(tile.get_pixel(191, 191)[3], 0);
        assert_eq!(tile.get_pixel(96, 96).0, [51, 102, 153, 255]);
        assert_eq!(tile.get_pixel(96, 1)[3], 255);
    }

    #[test]
    fn a_stored_tile_is_shown_at_once_and_a_new_one_is_fetched_once() {
        let cache = tempfile::tempdir().unwrap();
        let icons = WebsiteIcons::new(cache.path());
        assert_eq!(icons.shown("example.com"), "");
        assert_eq!(icons.shown(""), "");
        icons.store("example.com", &RgbaImage::from_pixel(192, 192, image::Rgba([1, 2, 3, 255]))).unwrap();
        assert!(icons.shown("example.com").starts_with("file://"));
        assert!(icons.shown("example.com").ends_with("/tiles/example.com.png?q=0"));
        assert!(icons.update("example.com", false).is_none(), "a tile on disk is not fetched again");
    }
}
