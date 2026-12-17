mod links;
mod tile;
mod web;

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use image::{ImageFormat, RgbaImage};
use resvg::{tiny_skia, usvg};

pub use links::{declared, manifest, manifest_icons, square};
pub use tile::{SIZE, app_tile, tile};
pub use web::{Http, Page, Web};

const SMALLEST: u32 = 16;
const FULL: u32 = 192;
const SHARP: u32 = 96;
const RULES: &str = "3";
const VIA_VPN: &str = "vpn";
const DIRECT: &str = "direct";
const RETRY: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const SHARPEN: Duration = Duration::from_secs(24 * 60 * 60);
const FALLBACKS: [&str; 4] = ["apple-touch-icon.png", "apple-touch-icon-precomposed.png", "favicon.svg", "favicon.ico"];

pub struct Icons<W: Web = Http> {
    directory: PathBuf,
    web: W,
    sizes: Mutex<HashMap<String, u32>>,
    attempts: Mutex<HashMap<String, Attempt>>,
    locks: Mutex<HashMap<String, Arc<Mutex<()>>>>,
}

#[derive(Clone, Copy)]
struct Attempt {
    at: Option<u64>,
    via_vpn: bool,
}

struct Picture {
    image: RgbaImage,
    quality: u32,
}

impl<W: Web> Icons<W> {
    pub fn new(directory: impl Into<PathBuf>, web: W) -> Self {
        Self { directory: directory.into(), web, sizes: Mutex::default(), attempts: Mutex::default(), locks: Mutex::default() }
    }

    pub fn cached(&self, host: &str) -> Option<RgbaImage> {
        let lock = self.lock(host);
        let _held = guard(&lock);
        self.stored(host).map(|image| tile(&image))
    }

    pub fn load(&self, host: &str, vpn: bool) -> Option<RgbaImage> {
        let lock = self.lock(host);
        let _held = guard(&lock);
        self.stored(host).or_else(|| self.fetched(host, vpn)).map(|image| tile(&image))
    }

    pub fn sharper(&self, host: &str, vpn: bool) -> Option<RgbaImage> {
        let size = *guard(&self.sizes).get(host)?;
        if size >= SHARP {
            return None;
        }
        if let Some(known) = guard(&self.attempts).get(host).copied()
            && !known.via_vpn
            && now().saturating_sub(known.at.unwrap_or(0)) < millis(SHARPEN)
        {
            return None;
        }
        let lock = self.lock(host);
        let _held = guard(&lock);
        let current = *guard(&self.sizes).get(host)?;
        let marker = self.file(host, "small");
        let last = *guard(&self.attempts)
            .entry(host.to_owned())
            .or_insert_with(|| Attempt { at: modified(&marker), via_vpn: fs::read_to_string(&marker).is_ok_and(|text| text == VIA_VPN) });
        if !sharpen_due(current, last.at, last.via_vpn, vpn, now()) {
            return None;
        }
        let Some(better) = self.best(host).filter(|found| found.quality > current) else {
            self.attempted(host, vpn);
            return None;
        };
        self.store(host, &better.image, vpn);
        Some(tile(&better.image))
    }

    pub fn refresh(&self, host: &str, vpn: bool) -> Option<RgbaImage> {
        let lock = self.lock(host);
        let _held = guard(&lock);
        let current = guard(&self.sizes).get(host).copied().or_else(|| self.stored(host).map(|image| shortest(&image)));
        let found = self.best(host).filter(|found| current.is_none_or(|current| found.quality >= current))?;
        self.store(host, &found.image, vpn);
        let _ = fs::remove_file(self.file(host, "missing"));
        Some(tile(&found.image))
    }

    pub fn size(&self, host: &str) -> Option<u32> {
        guard(&self.sizes).get(host).copied()
    }

    pub fn clear(&self) {
        guard(&self.sizes).clear();
        guard(&self.attempts).clear();
        if let Ok(files) = fs::read_dir(&self.directory) {
            for file in files.flatten() {
                let _ = fs::remove_file(file.path());
            }
        }
    }

    fn lock(&self, host: &str) -> Arc<Mutex<()>> {
        guard(&self.locks).entry(host.to_owned()).or_default().clone()
    }

    fn file(&self, host: &str, kind: &str) -> PathBuf {
        self.directory.join(format!("{host}.{kind}"))
    }

    fn stored(&self, host: &str) -> Option<RgbaImage> {
        let image = image::load_from_memory_with_format(&fs::read(self.file(host, "png")).ok()?, ImageFormat::Png).ok()?.to_rgba8();
        guard(&self.sizes).insert(host.to_owned(), shortest(&image));
        Some(image)
    }

    fn fetched(&self, host: &str, vpn: bool) -> Option<RgbaImage> {
        let _ = fs::remove_file(self.file(host, "none"));
        let missing = self.file(host, "missing");
        let fresh = modified(&missing).is_some_and(|at| now().saturating_sub(at) < millis(RETRY));
        if fresh && fs::read_to_string(&missing).is_ok_and(|text| text == RULES) {
            return None;
        }
        let Some(found) = self.best(host) else {
            let _ = fs::create_dir_all(&self.directory);
            let _ = fs::write(&missing, RULES);
            return None;
        };
        self.store(host, &found.image, vpn);
        let _ = fs::remove_file(&missing);
        Some(found.image)
    }

    fn store(&self, host: &str, image: &RgbaImage, vpn: bool) {
        let _ = fs::create_dir_all(&self.directory);
        let mut encoded = Cursor::new(Vec::new());
        if image.write_to(&mut encoded, ImageFormat::Png).is_ok() {
            let _ = fs::write(self.file(host, "png"), encoded.into_inner());
        }
        let size = shortest(image);
        guard(&self.sizes).insert(host.to_owned(), size);
        if size < SHARP {
            self.attempted(host, vpn);
        } else {
            let _ = fs::remove_file(self.file(host, "small"));
            guard(&self.attempts).remove(host);
        }
    }

    fn attempted(&self, host: &str, vpn: bool) {
        let _ = fs::write(self.file(host, "small"), if vpn { VIA_VPN } else { DIRECT });
        guard(&self.attempts).insert(host.to_owned(), Attempt { at: Some(now()), via_vpn: vpn });
    }

    fn best(&self, host: &str) -> Option<Picture> {
        let base = host.rsplit('.').take(2).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join(".");
        let mut sites = vec![host.to_owned()];
        if base != host {
            sites.push(base.clone());
        }
        let www = format!("www.{base}");
        if !sites.contains(&www) {
            sites.push(www);
        }
        let mut seen = HashSet::new();
        let mut chosen: Option<Picture> = None;
        for site in sites {
            let page = self.web.page(&format!("https://{site}/"));
            let html = page.as_ref().and_then(|page| page.html.as_deref());
            let address = page.as_ref().map(|page| &page.address);
            if let (Some(html), Some(address)) = (html, address) {
                for found in declared(html, address) {
                    if self.consider(&found, &mut seen, &mut chosen) {
                        return chosen;
                    }
                }
                if let Some(listed) = manifest(html, address) {
                    let icons = self.web.download(listed.as_str()).map(|bytes| manifest_icons(&String::from_utf8_lossy(&bytes), &listed));
                    for found in icons.unwrap_or_default() {
                        if self.consider(&found, &mut seen, &mut chosen) {
                            return chosen;
                        }
                    }
                }
            }
            let mut hosts = vec![site.clone()];
            for visited in page.map(|page| page.hosts).unwrap_or_default() {
                if !hosts.contains(&visited) {
                    hosts.push(visited);
                }
            }
            for name in hosts {
                for file in FALLBACKS {
                    if self.consider(&format!("https://{name}/{file}"), &mut seen, &mut chosen) {
                        return chosen;
                    }
                }
            }
        }
        chosen
    }

    fn consider(&self, address: &str, seen: &mut HashSet<String>, chosen: &mut Option<Picture>) -> bool {
        if !seen.insert(address.to_owned()) {
            return false;
        }
        let Some(found) = self.web.download(address).and_then(|bytes| picture(&bytes)) else {
            return false;
        };
        let full = found.quality >= FULL;
        if found.quality > chosen.as_ref().map_or(0, |chosen| chosen.quality) {
            *chosen = Some(found);
        }
        full
    }
}

pub fn sharpen_due(size: u32, last_attempt: Option<u64>, last_via_vpn: bool, on_vpn: bool, now: u64) -> bool {
    match last_attempt {
        _ if size >= SHARP => false,
        None => true,
        Some(_) if last_via_vpn && !on_vpn => true,
        Some(at) => now.saturating_sub(at) >= millis(SHARPEN),
    }
}

pub fn app_tile_png(bytes: &[u8]) -> Option<Vec<u8>> {
    let picture = picture(bytes)?;
    let rendered = app_tile(&picture.image);
    let mut encoded = Cursor::new(Vec::new());
    rendered.write_to(&mut encoded, ImageFormat::Png).ok()?;
    Some(encoded.into_inner())
}

pub fn drawn(text: &str) -> Option<RgbaImage> {
    let resolvers = usvg::Resolvers {
        image_href: usvg::ImageHrefResolver { resolve_data: Box::new(|_, _, _, _| None), resolve_string: Box::new(|_, _, _| None) },
    };
    let tree = usvg::Tree::from_str(text, &usvg::Options::default(), &resolvers).ok()?;
    let size = tree.size();
    let scale = FULL as f32 / size.width().max(size.height());
    let left = (FULL as f32 - size.width() * scale) / 2.0;
    let top = (FULL as f32 - size.height() * scale) / 2.0;
    let mut pixmap = tiny_skia::Pixmap::new(FULL, FULL)?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale).post_translate(left, top), &mut pixmap.as_mut());
    let pixels = pixmap.pixels().iter().flat_map(|pixel| {
        let color = pixel.demultiply();
        [color.red(), color.green(), color.blue(), color.alpha()]
    });
    RgbaImage::from_raw(FULL, FULL, pixels.collect())
}

fn picture(bytes: &[u8]) -> Option<Picture> {
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(512)]);
    let head = head.trim_start();
    if head.starts_with("<svg") || (head.starts_with("<?xml") && head.contains("<svg")) {
        return drawn(&String::from_utf8_lossy(bytes)).map(|image| Picture { image, quality: FULL });
    }
    let image = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (width, height) = image.dimensions();
    (width >= SMALLEST && height >= SMALLEST && square(width, height)).then(|| Picture { quality: width.min(height), image })
}

fn shortest(image: &RgbaImage) -> u32 {
    image.width().min(image.height())
}

fn guard<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_millis() as u64)
}

fn millis(duration: Duration) -> u64 {
    duration.as_millis() as u64
}

fn modified(path: &Path) -> Option<u64> {
    let at = fs::metadata(path).ok()?.modified().ok()?;
    Some(at.duration_since(UNIX_EPOCH).ok()?.as_millis() as u64)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use image::Rgba;

    use super::*;

    #[derive(Default)]
    struct Fake {
        pages: HashMap<String, String>,
        files: Mutex<HashMap<String, Vec<u8>>>,
        downloads: AtomicUsize,
    }

    impl Fake {
        fn serve(&self, address: &str, bytes: Vec<u8>) {
            guard(&self.files).insert(address.to_owned(), bytes);
        }
    }

    impl Web for Fake {
        fn page(&self, address: &str) -> Option<Page> {
            let parsed = url::Url::parse(address).ok()?;
            Some(Page { html: self.pages.get(address).cloned(), hosts: vec![parsed.host_str()?.to_owned()], address: parsed })
        }

        fn download(&self, address: &str) -> Option<Vec<u8>> {
            self.downloads.fetch_add(1, Ordering::SeqCst);
            guard(&self.files).get(address).cloned()
        }
    }

    fn png(size: u32) -> Vec<u8> {
        let mut encoded = Cursor::new(Vec::new());
        RgbaImage::from_pixel(size, size, Rgba([40, 90, 200, 255])).write_to(&mut encoded, ImageFormat::Png).unwrap();
        encoded.into_inner()
    }

    fn icons(fake: Fake) -> (tempfile::TempDir, Icons<Fake>) {
        let directory = tempfile::tempdir().unwrap();
        let icons = Icons::new(directory.path(), fake);
        (directory, icons)
    }

    #[test]
    fn an_svg_icon_is_drawn_sharp_at_full_size() {
        let with_view_box =
            drawn(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect width="10" height="10" fill="#336699"/></svg>"##).unwrap();
        assert_eq!(with_view_box.width(), FULL);
        assert_eq!(*with_view_box.get_pixel(96, 96), Rgba([0x33, 0x66, 0x99, 255]));
        let sized_only = drawn(r##"<?xml version="1.0"?><svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><circle cx="8" cy="8" r="8" fill="#ff0000"/></svg>"##).unwrap();
        assert_eq!(*sized_only.get_pixel(96, 96), Rgba([255, 0, 0, 255]), "an icon with only a width and height fills the picture");
        let both = drawn(r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32"><rect x="16" y="16" width="16" height="16" fill="#00ff00"/></svg>"##).unwrap();
        assert_eq!(*both.get_pixel(150, 150), Rgba([0, 255, 0, 255]), "a small declared size does not shrink the drawing");
        assert_eq!(both.get_pixel(40, 40)[3], 0);
    }

    #[test]
    fn broken_svg_gives_no_icon() {
        assert!(drawn("<svg").is_none());
        assert!(drawn("not an image at all").is_none());
    }

    #[test]
    fn an_app_picture_becomes_a_rounded_tile_png() {
        let tile = app_tile_png(&png(64)).unwrap();
        assert_eq!(&tile[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!((u32::from_be_bytes(tile[16..20].try_into().unwrap()), u32::from_be_bytes(tile[20..24].try_into().unwrap())), (SIZE, SIZE));
        assert!(app_tile_png(b"not an image").is_none());
    }

    #[test]
    fn a_blurry_icon_is_looked_up_again_once_the_vpn_is_off() {
        let hour = 60 * 60 * 1000;
        let now = 1_800_000_000_000;
        assert!(sharpen_due(32, None, false, false, now), "an icon found before this rule existed gets one more try");
        assert!(sharpen_due(32, Some(now - hour), true, false, now), "leaving the VPN is reason enough to try again at once");
        assert!(!sharpen_due(32, Some(now - hour), true, true, now), "still on the VPN it waits a day");
        assert!(!sharpen_due(32, Some(now - hour), false, false, now), "a try without the VPN is not repeated within a day");
        assert!(sharpen_due(32, Some(now - 25 * hour), false, false, now));
        assert!(!sharpen_due(96, None, true, false, now), "sharp icons are never fetched again");
    }

    #[test]
    fn a_site_that_keeps_its_icon_on_www_is_found_from_the_bare_domain() {
        let fake = Fake::default();
        fake.serve("https://www.network.example/favicon.ico", png(64));
        let (_directory, icons) = icons(fake);
        assert!(icons.load("network.example", false).is_some());
        assert_eq!(icons.size("network.example"), Some(64));
        assert!(icons.load("www.network.example", false).is_some(), "a host with www is asked once, not twice");
    }

    #[test]
    fn an_icon_is_downloaded_once_and_a_miss_is_not_retried_within_a_week() {
        let fake = Fake::default();
        fake.serve("https://found.example/apple-touch-icon.png", png(180));
        let (_directory, icons) = icons(fake);
        assert_eq!(icons.load("found.example", false).unwrap().dimensions(), (SIZE, SIZE));
        let after_first = icons.web.downloads.load(Ordering::SeqCst);
        assert!(icons.load("found.example", false).is_some());
        assert!(icons.cached("found.example").is_some());
        assert_eq!(icons.web.downloads.load(Ordering::SeqCst), after_first, "the stored icon is used again");
        assert!(icons.load("gone.example", false).is_none());
        let after_miss = icons.web.downloads.load(Ordering::SeqCst);
        assert!(icons.load("gone.example", false).is_none());
        assert_eq!(icons.web.downloads.load(Ordering::SeqCst), after_miss, "a site without icons is not asked again right away");
        assert!(icons.cached("gone.example").is_none());
    }

    #[test]
    fn a_small_icon_gives_way_to_a_sharper_one_but_only_when_a_try_is_due() {
        let fake = Fake::default();
        fake.serve("https://bank.example/favicon.ico", png(32));
        let (_directory, icons) = icons(fake);
        assert_eq!(icons.size("bank.example"), None);
        assert!(icons.load("bank.example", true).is_some());
        assert_eq!(icons.size("bank.example"), Some(32));
        icons.web.serve("https://bank.example/apple-touch-icon.png", png(180));
        assert!(icons.sharper("bank.example", true).is_none(), "still on the VPN, the try from a minute ago stands");
        assert!(icons.sharper("bank.example", false).is_some(), "off the VPN the sharper icon is fetched at once");
        assert_eq!(icons.size("bank.example"), Some(180));
        let fresh = Icons::new(icons.directory.clone(), Fake::default());
        assert!(fresh.cached("bank.example").is_some());
        assert!(fresh.sharper("bank.example", false).is_none(), "a sharp icon is never looked up again");
        assert_eq!(fresh.web.downloads.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn a_refresh_never_swaps_a_sharp_icon_for_a_smaller_one() {
        let fake = Fake::default();
        fake.serve("https://shop.example/apple-touch-icon.png", png(180));
        let (_directory, icons) = icons(fake);
        assert!(icons.load("shop.example", false).is_some());
        guard(&icons.web.files).clear();
        icons.web.serve("https://shop.example/favicon.ico", png(32));
        assert!(icons.refresh("shop.example", false).is_none());
        let kept = image::load_from_memory(&fs::read(icons.file("shop.example", "png")).unwrap()).unwrap();
        assert_eq!(kept.width(), 180);
        assert!(icons.refresh("new.example", false).is_none(), "nothing found leaves nothing behind");
    }
}
