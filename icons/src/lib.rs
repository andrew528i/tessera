mod fonts;
mod links;
mod tile;
mod web;

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use image::{ImageFormat, RgbaImage};
use regex::Regex;
use resvg::{tiny_skia, usvg};
use serde::{Deserialize, Serialize};

pub use links::{declared, manifest_icons, manifest_icons_from, parse, square, well_known, Candidate, Declared, SourceKind};
pub use tile::{app_tile, blank, flat, opaque, tile, SIZE};
pub use web::{Failure, Http, Page, Trust, Web, BROWSER};

const SMALLEST: u32 = 16;
const FULL: u32 = 192;
const SHARP: u32 = 96;
const OPAQUE_BONUS: u32 = 64;
const VECTOR_SCORE: u32 = 100_000;
const MONOCHROME_SCORE: u32 = 1;
const RULES: &str = "3";
const VIA_VPN: &str = "vpn";
const DIRECT: &str = "direct";
const RETRY: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const SHARPEN: Duration = Duration::from_secs(24 * 60 * 60);
const MAX_DOWNLOADS: usize = 24;
const LARGEST_EMBEDDED: u32 = 4096;
const DEEPEST_VARIABLE: usize = 8;
const HEAD: usize = 4096;
const WELL_KNOWN: [&str; 3] = ["apple-touch-icon.png", "favicon.svg", "favicon.ico"];

static CSS_VARIABLE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(--[\w-]+)\s*:\s*([^;{}<>]{1,200})").expect("a valid pattern"));
static CSS_USE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"var\(\s*(--[\w-]+)\s*(?:,\s*((?:[^()]|\([^()]*\))*))?\)").expect("a valid pattern"));

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Quality {
    pub source: SourceKind,
    pub pixels: u32,
    pub opaque: bool,
    #[serde(default)]
    pub vector: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unverified: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub flat: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct StoredQuality {
    source: SourceKind,
    pixels: u32,
    opaque: bool,
    vector: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    unverified: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    flat: bool,
}

impl Quality {
    pub fn score(&self) -> u32 {
        if self.monochrome() {
            MONOCHROME_SCORE
        } else if self.vector {
            VECTOR_SCORE
        } else {
            self.pixels.saturating_add(if self.opaque { OPAQUE_BONUS } else { 0 })
        }
    }

    pub fn good(&self) -> bool {
        !self.monochrome() && !self.unverified && (self.vector || self.pixels >= SHARP)
    }

    fn monochrome(&self) -> bool {
        self.source == SourceKind::MaskIcon || self.flat
    }

    fn scalable(&self) -> bool {
        self.vector && !self.monochrome()
    }

    fn priority(&self) -> u8 {
        match self.source {
            SourceKind::AppleTouch => 6,
            SourceKind::Manifest => 5,
            SourceKind::Icon => 4,
            SourceKind::MaskIcon => 3,
            SourceKind::OpenGraph => 2,
            SourceKind::WellKnown => 1,
        }
    }

    fn rank(&self) -> (u8, u8, u32, u32, u8, u8) {
        (u8::from(!self.unverified), u8::from(self.scalable()), self.score(), self.pixels, u8::from(self.opaque), self.priority())
    }
}

impl PartialOrd for Quality {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Quality {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.rank().cmp(&other.rank())
    }
}

pub struct Icons<W: Web = Http> {
    directory: PathBuf,
    web: W,
    sizes: Mutex<HashMap<String, u32>>,
    qualities: Mutex<HashMap<String, Quality>>,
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
    quality: Quality,
}

#[derive(Clone, Debug)]
pub struct IconData {
    pub pixels: Vec<u8>,
    pub png: Vec<u8>,
    pub quality: Quality,
}

impl<W: Web> Icons<W> {
    pub fn new(directory: impl Into<PathBuf>, web: W) -> Self {
        Self {
            directory: directory.into(),
            web,
            sizes: Mutex::default(),
            qualities: Mutex::default(),
            attempts: Mutex::default(),
            locks: Mutex::default(),
        }
    }

    pub fn web(&self) -> &W {
        &self.web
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

    pub fn cached_data(&self, host: &str) -> Option<IconData> {
        let lock = self.lock(host);
        let _held = guard(&lock);
        self.packaged(host, self.stored(host).map(|image| tile(&image))?)
    }

    pub fn load_data(&self, host: &str, vpn: bool) -> Option<IconData> {
        let lock = self.lock(host);
        let _held = guard(&lock);
        self.packaged(host, self.stored(host).or_else(|| self.fetched(host, vpn)).map(|image| tile(&image))?)
    }

    pub fn shared_data(&self, host: &str) -> Option<IconData> {
        let lock = self.lock(host);
        let _held = guard(&lock);
        self.packaged(host, self.stored(host).map(|image| tile(&image))?)
    }

    pub fn adopt(&self, host: &str, png: &[u8], quality: &Quality) -> bool {
        if quality.unverified || !valid_tile(png) {
            return false;
        }
        let Some(image) = image::load_from_memory_with_format(png, ImageFormat::Png).ok().map(|image| image.to_rgba8()) else {
            return false;
        };
        let quality = Quality { flat: quality.flat || flat(&image), ..*quality };
        let lock = self.lock(host);
        let _held = guard(&lock);
        let _ = self.stored(host);
        if self.quality(host).is_some_and(|current| current >= quality) {
            return false;
        }
        self.store(host, &Picture { image, quality }, false);
        let _ = fs::remove_file(self.file(host, "missing"));
        true
    }

    fn packaged(&self, host: &str, image: RgbaImage) -> Option<IconData> {
        let quality = self.quality(host)?;
        let pixels = image.as_raw().clone();
        let mut encoded = Cursor::new(Vec::new());
        image.write_to(&mut encoded, ImageFormat::Png).ok()?;
        Some(IconData { pixels, png: encoded.into_inner(), quality })
    }

    pub fn sharper(&self, host: &str, vpn: bool) -> Option<RgbaImage> {
        let current = self.quality(host)?;
        if current.good() {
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
        let current = self.quality(host)?;
        if current.good() {
            return None;
        }
        let marker = self.file(host, "small");
        let last = *guard(&self.attempts)
            .entry(host.to_owned())
            .or_insert_with(|| Attempt { at: modified(&marker), via_vpn: fs::read_to_string(&marker).is_ok_and(|text| text == VIA_VPN) });
        if !sharpen_due(current.good(), last.at, last.via_vpn, vpn, now()) {
            return None;
        }
        let Some(better) = self.best(host).filter(|found| found.quality > current) else {
            self.attempted(host, vpn);
            return None;
        };
        self.store(host, &better, vpn);
        Some(tile(&better.image))
    }

    pub fn retry(&self, host: &str, vpn: bool) -> Option<RgbaImage> {
        let lock = self.lock(host);
        let _held = guard(&lock);
        self.retried(host, vpn).map(|image| tile(&image))
    }

    pub fn retry_data(&self, host: &str, vpn: bool) -> Option<IconData> {
        let lock = self.lock(host);
        let _held = guard(&lock);
        let image = self.retried(host, vpn).map(|image| tile(&image))?;
        self.packaged(host, image)
    }

    fn retried(&self, host: &str, vpn: bool) -> Option<RgbaImage> {
        let current = self.quality(host);
        if current.is_some_and(|quality| quality.good()) {
            return None;
        }
        let marker = self.file(host, "retry");
        if modified(&marker).is_some_and(|at| now().saturating_sub(at) < millis(SHARPEN)) {
            return None;
        }
        let _ = fs::create_dir_all(&self.directory);
        let _ = fs::write(&marker, now().to_string());
        let found = self.best(host).filter(|found| current.is_none_or(|quality| found.quality > quality))?;
        self.store(host, &found, vpn);
        let _ = fs::remove_file(self.file(host, "missing"));
        Some(found.image)
    }

    pub fn retry_due(&self, host: &str) -> bool {
        let current = self.quality(host);
        if current.is_some_and(|quality| quality.good()) {
            return false;
        }
        let marker = self.file(host, "retry");
        modified(&marker).is_none_or(|at| now().saturating_sub(at) >= millis(SHARPEN))
    }

    pub fn refresh(&self, host: &str, vpn: bool) -> Option<RgbaImage> {
        let lock = self.lock(host);
        let _held = guard(&lock);
        self.refreshed(host, vpn).map(|image| tile(&image))
    }

    pub fn refresh_data(&self, host: &str, vpn: bool) -> Option<IconData> {
        let lock = self.lock(host);
        let _held = guard(&lock);
        let image = self.refreshed(host, vpn).map(|image| tile(&image))?;
        self.packaged(host, image)
    }

    fn refreshed(&self, host: &str, vpn: bool) -> Option<RgbaImage> {
        let current = self.quality(host);
        let found = self.best(host).filter(|found| current.is_none_or(|current| found.quality >= current))?;
        self.store(host, &found, vpn);
        let _ = fs::remove_file(self.file(host, "missing"));
        Some(found.image)
    }

    pub fn size(&self, host: &str) -> Option<u32> {
        guard(&self.sizes).get(host).copied()
    }

    pub fn quality(&self, host: &str) -> Option<Quality> {
        if let Some(quality) = guard(&self.qualities).get(host).copied() {
            return Some(quality);
        }
        let text = fs::read_to_string(self.file(host, "quality")).ok()?;
        serde_json::from_str::<StoredQuality>(&text).ok().map(|stored| Quality {
            source: stored.source,
            pixels: stored.pixels,
            opaque: stored.opaque,
            vector: stored.vector,
            unverified: stored.unverified,
            flat: stored.flat,
        })
    }

    pub fn score(&self, host: &str) -> Option<u32> {
        self.quality(host).map(|quality| quality.score())
    }

    pub fn quality_json(&self, host: &str) -> Option<String> {
        let quality = self.quality(host)?;
        let stored = StoredQuality { source: quality.source, pixels: quality.pixels, opaque: quality.opaque, vector: quality.vector, unverified: quality.unverified, flat: quality.flat };
        serde_json::to_string(&stored).ok()
    }

    pub fn clear(&self) {
        guard(&self.sizes).clear();
        guard(&self.qualities).clear();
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
        if let Some(quality) = self.read_quality(host, &image) {
            guard(&self.qualities).insert(host.to_owned(), quality);
        }
        Some(image)
    }

    fn read_quality(&self, host: &str, image: &RgbaImage) -> Option<Quality> {
        if let Ok(text) = fs::read_to_string(self.file(host, "quality"))
            && let Ok(stored) = serde_json::from_str::<StoredQuality>(&text)
        {
            return Some(Quality { source: stored.source, pixels: stored.pixels, opaque: stored.opaque, vector: stored.vector, unverified: stored.unverified, flat: stored.flat || flat(image) });
        }
        Some(Quality { source: SourceKind::WellKnown, pixels: shortest(image), opaque: opaque(image), vector: false, unverified: false, flat: flat(image) })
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
        self.store(host, &found, vpn);
        let _ = fs::remove_file(&missing);
        Some(found.image)
    }

    fn store(&self, host: &str, picture: &Picture, vpn: bool) {
        let _ = fs::create_dir_all(&self.directory);
        let mut encoded = Cursor::new(Vec::new());
        if picture.image.write_to(&mut encoded, ImageFormat::Png).is_ok() {
            let _ = fs::write(self.file(host, "png"), encoded.into_inner());
        }
        let quality = picture.quality;
        let stored = StoredQuality { source: quality.source, pixels: quality.pixels, opaque: quality.opaque, vector: quality.vector, unverified: quality.unverified, flat: quality.flat };
        if let Ok(text) = serde_json::to_string(&stored) {
            let _ = fs::write(self.file(host, "quality"), text);
        }
        guard(&self.sizes).insert(host.to_owned(), shortest(&picture.image));
        guard(&self.qualities).insert(host.to_owned(), quality);
        if !quality.good() {
            self.attempted(host, vpn);
        } else {
            let _ = fs::remove_file(self.file(host, "small"));
            guard(&self.attempts).remove(host);
        }
    }

    fn reach<T>(&self, source: Option<SourceKind>, fetch: impl Fn(Trust) -> Result<T, Failure>) -> Option<(T, Trust)> {
        match fetch(Trust::Verified) {
            Ok(found) => Some((found, Trust::Verified)),
            Err(failure) if retry_unverified(failure, source) => fetch(Trust::Unverified).ok().map(|found| (found, Trust::Unverified)),
            Err(_) => None,
        }
    }

    fn attempted(&self, host: &str, vpn: bool) {
        let _ = fs::write(self.file(host, "small"), if vpn { VIA_VPN } else { DIRECT });
        guard(&self.attempts).insert(host.to_owned(), Attempt { at: Some(now()), via_vpn: vpn });
    }

    fn best(&self, host: &str) -> Option<Picture> {
        if host.is_empty() {
            return None;
        }
        let base = psl::domain_str(host).unwrap_or(host).to_owned();
        let mut sites = vec![host.to_owned()];
        if base != host && !base.is_empty() {
            sites.push(base.clone());
        }
        let www = format!("www.{base}");
        if !sites.contains(&www) {
            sites.push(www);
        }
        self.web.clear_cookies();
        let mut seen = HashSet::new();
        let mut chosen: Option<Picture> = None;
        let mut downloads = 0usize;
        for site in sites {
            if chosen.as_ref().is_some_and(|found| found.quality.good()) {
                break;
            }
            let page = self.reach(None, |trust| self.web.page(&format!("https://{site}/"), trust));
            let listed_by = page.as_ref().map_or(Trust::Verified, |(_, trust)| *trust);
            let page = page.map(|(page, _)| page);
            let mut candidates: Vec<Candidate> = Vec::new();
            if let Some(page) = &page
                && let Some(html) = &page.html
            {
                let parsed = declared(html, &page.address);
                candidates.extend(parsed.icons);
                if let Some(listed) = parsed.manifest
                    && let Some((bytes, _)) = self.reach(None, |trust| self.web.download(listed.as_str(), trust))
                {
                    candidates.extend(manifest_icons(&String::from_utf8_lossy(&bytes), &listed));
                }
                if listed_by == Trust::Verified {
                    candidates.extend(parsed.pictures);
                }
            }
            let mut hosts = vec![site.clone()];
            for visited in page.as_ref().map(|page| page.hosts.clone()).unwrap_or_default() {
                if !hosts.contains(&visited) {
                    hosts.push(visited);
                }
            }
            for name in hosts {
                for file in WELL_KNOWN {
                    candidates.push(Candidate {
                        address: format!("https://{name}/{file}"),
                        source: SourceKind::WellKnown,
                        sizes: None,
                        media_type: None,
                    });
                }
            }
            for candidate in candidates {
                if downloads >= MAX_DOWNLOADS {
                    break;
                }
                if !seen.insert(candidate.address.clone()) {
                    continue;
                }
                downloads += 1;
                let Some((bytes, trust)) = self.reach(Some(candidate.source), |trust| self.web.download(&candidate.address, trust)) else {
                    continue;
                };
                let Some(mut found) = picture(&bytes, candidate.source) else {
                    continue;
                };
                found.quality.unverified = trust == Trust::Unverified || listed_by == Trust::Unverified;
                let scalable = found.quality.scalable();
                if chosen.as_ref().is_none_or(|current| found.quality > current.quality) {
                    chosen = Some(found);
                }
                if scalable {
                    self.web.clear_cookies();
                    return chosen;
                }
            }
        }
        self.web.clear_cookies();
        chosen
    }
}

pub fn retry_unverified(failure: Failure, source: Option<SourceKind>) -> bool {
    failure == Failure::Untrusted && source != Some(SourceKind::OpenGraph)
}

pub fn sharpen_due(good: bool, last_attempt: Option<u64>, last_via_vpn: bool, on_vpn: bool, now: u64) -> bool {
    match last_attempt {
        _ if good => false,
        None => true,
        Some(_) if last_via_vpn && !on_vpn => true,
        Some(at) => now.saturating_sub(at) >= millis(SHARPEN),
    }
}

pub fn quality_of(bytes: &[u8], source: SourceKind) -> Option<Quality> {
    picture(bytes, source).map(|picture| picture.quality)
}

pub fn app_tile_png(bytes: &[u8]) -> Option<Vec<u8>> {
    let picture = picture(bytes, SourceKind::Manifest)?;
    let rendered = app_tile(&picture.image);
    let mut encoded = Cursor::new(Vec::new());
    rendered.write_to(&mut encoded, ImageFormat::Png).ok()?;
    Some(encoded.into_inner())
}

pub fn tile_quality(png: &[u8], quality: &Quality) -> Quality {
    let drawn_flat = image::load_from_memory_with_format(png, ImageFormat::Png).is_ok_and(|image| flat(&image.to_rgba8()));
    Quality { flat: quality.flat || drawn_flat, ..*quality }
}

pub fn valid_tile(bytes: &[u8]) -> bool {
    matches!(image::load_from_memory_with_format(bytes, ImageFormat::Png), Ok(image) if {
        let image = image.to_rgba8();
        image.width() == SIZE && image.height() == SIZE && !blank(&image)
    })
}

fn vector(bytes: &[u8]) -> bool {
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(HEAD)]);
    head.trim_start_matches(|letter: char| letter.is_whitespace() || letter == '\u{feff}').starts_with('<') && head.contains("<svg")
}

fn embedded(data: &[u8], deeper: bool) -> Option<usvg::ImageKind> {
    if vector(data) {
        return if deeper { parsed(&String::from_utf8_lossy(data), false).map(usvg::ImageKind::SVG) } else { None };
    }
    let mut reader = image::ImageReader::new(Cursor::new(data)).with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(LARGEST_EMBEDDED);
    limits.max_image_height = Some(LARGEST_EMBEDDED);
    reader.limits(limits);
    let mut encoded = Cursor::new(Vec::new());
    reader.decode().ok()?.to_rgba8().write_to(&mut encoded, ImageFormat::Png).ok()?;
    Some(usvg::ImageKind::PNG(Arc::new(encoded.into_inner())))
}

fn with_colors(text: &str) -> String {
    let mut values: HashMap<&str, &str> = HashMap::new();
    for found in CSS_VARIABLE.captures_iter(text) {
        if let (Some(name), Some(value)) = (found.get(1), found.get(2)) {
            values.entry(name.as_str()).or_insert(value.as_str().trim());
        }
    }
    CSS_USE
        .replace_all(text, |found: &regex::Captures| {
            let fallback = found.get(2).map(|value| value.as_str().trim());
            let mut value = values.get(&found[1]).copied().or(fallback).unwrap_or("currentColor");
            for _ in 0..DEEPEST_VARIABLE {
                let Some(next) = CSS_USE.captures(value).and_then(|inner| inner.get(1)).and_then(|name| values.get(name.as_str())) else {
                    break;
                };
                value = next;
            }
            value.to_owned()
        })
        .into_owned()
}

fn parsed(text: &str, deeper: bool) -> Option<usvg::Tree> {
    let resolvers = usvg::Resolvers {
        image_href: usvg::ImageHrefResolver { resolve_data: Box::new(move |_, data, _, _| embedded(&data, deeper)), resolve_string: Box::new(|_, _, _| None) },
        font: fonts::system(),
    };
    usvg::Tree::from_str(&with_colors(text), &usvg::Options::default(), &resolvers).ok()
}

pub fn drawn(text: &str) -> Option<RgbaImage> {
    let tree = parsed(text, true)?;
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

fn picture(bytes: &[u8], source: SourceKind) -> Option<Picture> {
    if vector(bytes) {
        return drawn(&String::from_utf8_lossy(bytes)).filter(|image| !blank(image)).map(|image| {
            let quality = Quality { source, pixels: FULL, opaque: opaque(&image), vector: true, unverified: false, flat: flat(&image) };
            Picture { image, quality }
        });
    }
    let frame = if bytes.starts_with(&[0, 0, 1, 0]) { ico_frame(bytes) } else { None };
    let bytes = frame.as_deref().unwrap_or(bytes);
    let image = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (width, height) = image.dimensions();
    if width < SMALLEST || height < SMALLEST || !square(width, height) || blank(&image) {
        return None;
    }
    let quality = Quality { source, pixels: width.min(height), opaque: opaque(&image), vector: false, unverified: false, flat: flat(&image) };
    Some(Picture { image, quality })
}

fn ico_frame(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.len() < 6 || u16::from_le_bytes([bytes[4], bytes[5]]) == 0 {
        return None;
    }
    let count = usize::from(u16::from_le_bytes([bytes[4], bytes[5]])).min(64);
    let mut best: Option<(u32, u16, usize)> = None;
    for index in 0..count {
        let offset = 6 + index * 16;
        let entry = bytes.get(offset..offset + 16)?;
        let width = if entry[0] == 0 { 256u32 } else { u32::from(entry[0]) };
        let height = if entry[1] == 0 { 256u32 } else { u32::from(entry[1]) };
        let bits = u16::from_le_bytes([entry[6], entry[7]]);
        let size = u32::from_le_bytes([entry[8], entry[9], entry[10], entry[11]]) as usize;
        let data = u32::from_le_bytes([entry[12], entry[13], entry[14], entry[15]]) as usize;
        if data.checked_add(size)? > bytes.len() || size == 0 {
            continue;
        }
        let score = (width.saturating_mul(height), bits, index);
        if best.is_none_or(|(area, depth, _)| score.0 > area || (score.0 == area && score.1 > depth)) {
            best = Some((score.0, score.1, index));
        }
    }
    let (_, _, index) = best?;
    let entry = &bytes[6 + index * 16..6 + index * 16 + 16];
    let size = u32::from_le_bytes([entry[8], entry[9], entry[10], entry[11]]) as usize;
    let data = u32::from_le_bytes([entry[12], entry[13], entry[14], entry[15]]) as usize;
    let mut single = Vec::with_capacity(22 + size);
    single.extend_from_slice(&[0, 0, 1, 0, 1, 0]);
    single.extend_from_slice(&entry[..8]);
    single.extend_from_slice(&(size as u32).to_le_bytes());
    single.extend_from_slice(&22u32.to_le_bytes());
    single.extend_from_slice(&bytes[data..data + size]);
    Some(single)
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
    use base64::{Engine, engine::general_purpose::STANDARD};
    use std::sync::atomic::{AtomicUsize, Ordering};

    use image::Rgba;

    use super::*;

    #[derive(Default)]
    struct Fake {
        pages: Mutex<HashMap<String, String>>,
        files: Mutex<HashMap<String, Vec<u8>>>,
        downloads: AtomicUsize,
        failing: Mutex<HashMap<String, Failure>>,
        unverified: Mutex<Vec<String>>,
    }

    impl Fake {
        fn serve(&self, address: &str, bytes: Vec<u8>) {
            guard(&self.files).insert(address.to_owned(), bytes);
        }

        fn serve_page(&self, address: &str, html: &str) {
            guard(&self.pages).insert(address.to_owned(), html.to_owned());
        }
    }

    impl Fake {
        fn fail(&self, host: &str, failure: Failure) {
            guard(&self.failing).insert(host.to_owned(), failure);
        }

        fn reached(&self, address: &str, trust: Trust) -> Result<url::Url, Failure> {
            let parsed = url::Url::parse(address).map_err(|_| Failure::Other)?;
            let host = parsed.host_str().ok_or(Failure::Other)?.to_owned();
            match guard(&self.failing).get(&host).copied() {
                Some(Failure::Untrusted) if trust == Trust::Unverified => {
                    guard(&self.unverified).push(address.to_owned());
                    Ok(parsed)
                }
                Some(failure) => Err(failure),
                None => Ok(parsed),
            }
        }
    }

    impl Web for Fake {
        fn page(&self, address: &str, trust: Trust) -> Result<Page, Failure> {
            let parsed = self.reached(address, trust)?;
            let html = guard(&self.pages).get(address).cloned();
            Ok(Page { html, hosts: vec![parsed.host_str().ok_or(Failure::Other)?.to_owned()], address: parsed })
        }

        fn download(&self, address: &str, trust: Trust) -> Result<Vec<u8>, Failure> {
            self.reached(address, trust)?;
            self.downloads.fetch_add(1, Ordering::SeqCst);
            guard(&self.files).get(address).cloned().ok_or(Failure::Other)
        }
    }

    fn png(size: u32) -> Vec<u8> {
        let mut encoded = Cursor::new(Vec::new());
        RgbaImage::from_pixel(size, size, Rgba([40, 90, 200, 255])).write_to(&mut encoded, ImageFormat::Png).unwrap();
        encoded.into_inner()
    }

    fn store_with(fake: Fake) -> (tempfile::TempDir, Icons<Fake>) {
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

    const WRAPPED_PICTURE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="32" height="32" viewBox="0 0 32 32"><image width="32" height="32" xlink:href="data:image/png;base64,iVBORw0KGgo="/></svg>"##;

    #[test]
    fn a_vector_icon_that_draws_nothing_gives_way_to_the_next_picture() {
        assert!(quality_of(WRAPPED_PICTURE.as_bytes(), SourceKind::Icon).is_none());
        let fake = Fake::default();
        fake.serve_page("https://wrapped.example/", r#"<link rel="icon" href="/favicon.svg"><link rel="apple-touch-icon" href="/touch.png">"#);
        fake.serve("https://wrapped.example/favicon.svg", WRAPPED_PICTURE.as_bytes().to_vec());
        fake.serve("https://wrapped.example/touch.png", png(180));
        let (directory, icons) = store_with(fake);
        let nothing = RgbaImage::new(FULL, FULL);
        nothing.save(directory.path().join("wrapped.example.png")).unwrap();
        fs::write(directory.path().join("wrapped.example.quality"), r#"{"source":"icon","pixels":192,"opaque":false,"vector":true}"#).unwrap();
        let shared = icons.shared_data("wrapped.example").unwrap();
        assert!(!tile_quality(&shared.png, &Quality { flat: false, ..shared.quality }).good(), "nor is the empty tile another device has shared");
        assert!(!valid_tile(&shared.png), "and it is not taken over from there");
        assert!(!icons.quality("wrapped.example").unwrap().good(), "an empty picture kept by an older version is not good");
        assert!(icons.retry("wrapped.example", false).is_some());
        let quality = icons.quality("wrapped.example").unwrap();
        assert_eq!((quality.source, quality.pixels, quality.vector), (SourceKind::AppleTouch, 180, false));
    }

    #[test]
    fn a_picture_inside_a_vector_icon_is_drawn() {
        let encoded = STANDARD.encode(png(64));
        let wrapped = WRAPPED_PICTURE.replace("iVBORw0KGgo=", &encoded);
        let image = drawn(&wrapped).unwrap();
        assert_eq!(*image.get_pixel(96, 96), Rgba([40, 90, 200, 255]));
        let nested = WRAPPED_PICTURE.replace("image/png;base64,iVBORw0KGgo=", &format!("image/svg+xml;base64,{}", STANDARD.encode(&wrapped)));
        assert_eq!(*drawn(&nested).unwrap().get_pixel(96, 96), Rgba([40, 90, 200, 255]));
        let outside = WRAPPED_PICTURE.replace("data:image/png;base64,iVBORw0KGgo=", "https://elsewhere.example/a.png");
        assert!(blank(&drawn(&outside).unwrap()), "addresses outside the file are never opened");
    }

    #[test]
    fn colours_kept_in_css_variables_are_drawn() {
        let svg = r##"<!-- made by hand --><svg xmlns="http://www.w3.org/2000/svg" width="100" height="100"><style>:root { --base: #ff0000; --fill: var(--base); }</style><rect width="100" height="50" fill="var(--fill)"/><rect y="50" width="100" height="50" fill="var(--none, #0000ff)"/></svg>"##;
        let picture = picture(svg.as_bytes(), SourceKind::Icon).unwrap();
        assert_eq!(*picture.image.get_pixel(96, 40), Rgba([255, 0, 0, 255]));
        assert_eq!(*picture.image.get_pixel(96, 150), Rgba([0, 0, 255, 255]));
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
        assert!(sharpen_due(false, None, false, false, now), "an icon found before this rule existed gets one more try");
        assert!(sharpen_due(false, Some(now - hour), true, false, now), "leaving the VPN is reason enough to try again at once");
        assert!(!sharpen_due(false, Some(now - hour), true, true, now), "still on the VPN it waits a day");
        assert!(!sharpen_due(false, Some(now - hour), false, false, now), "a try without the VPN is not repeated within a day");
        assert!(sharpen_due(false, Some(now - 25 * hour), false, false, now));
        assert!(!sharpen_due(true, None, true, false, now), "sharp icons are never fetched again");
    }

    #[test]
    fn a_site_that_keeps_its_icon_on_www_is_found_from_the_bare_domain() {
        let fake = Fake::default();
        fake.serve("https://www.network.example/favicon.ico", png(64));
        let (_directory, icons) = store_with(fake);
        assert!(icons.load("network.example", false).is_some());
        assert_eq!(icons.size("network.example"), Some(64));
        assert!(icons.load("www.network.example", false).is_some(), "a host with www is asked once, not twice");
    }

    const PINNED_TAB: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M2 1h12v8l-6 6-6-6z"/></svg>"##;

    #[test]
    fn a_one_colour_pinned_tab_icon_loses_to_a_sharp_picture_and_is_looked_up_again() {
        let fake = Fake::default();
        fake.serve_page("https://vault.example.com/", r##"<link rel="mask-icon" href="/pinned.svg" color="#175DDC"><link rel="apple-touch-icon" href="/touch.png">"##);
        fake.serve("https://vault.example.com/pinned.svg", PINNED_TAB.as_bytes().to_vec());
        fake.serve("https://vault.example.com/touch.png", png(180));
        let (_directory, icons) = store_with(fake);
        assert!(icons.load("vault.example.com", false).is_some());
        assert_eq!(icons.quality("vault.example.com").unwrap().source, SourceKind::AppleTouch, "the coloured picture wins over the black outline");
        let pinned = quality_of(PINNED_TAB.as_bytes(), SourceKind::MaskIcon).unwrap();
        assert!(!pinned.good(), "a pinned tab outline alone is worth another look later");
        assert!(pinned < quality_of(&png(16), SourceKind::Icon).unwrap(), "even the smallest coloured favicon beats it");
    }

    #[test]
    fn a_subdomain_keeps_its_own_sharp_icon_and_the_main_domain_is_only_a_fallback() {
        let fake = Fake::default();
        fake.serve("https://vault.example.com/apple-touch-icon.png", png(180));
        fake.serve("https://example.com/apple-touch-icon.png", png(512));
        fake.serve("https://small.example.org/favicon.ico", png(32));
        fake.serve("https://example.org/apple-touch-icon.png", png(180));
        let (_directory, icons) = store_with(fake);
        assert!(icons.load("vault.example.com", false).is_some());
        assert_eq!(icons.size("vault.example.com"), Some(180), "the subdomain's own icon is kept although the main site has a bigger one");
        assert!(icons.load("small.example.org", false).is_some());
        assert_eq!(icons.size("small.example.org"), Some(180), "a blurry subdomain icon falls back to the main domain");
    }

    const BLANK_DISC: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="180" height="180"><rect width="180" height="180" rx="90"/><path d="M60 60h60v60H60z"/></svg>"##;

    #[test]
    fn a_picture_that_draws_as_one_blank_shape_loses_to_a_real_logo() {
        let flat_disc = quality_of(BLANK_DISC.as_bytes(), SourceKind::Icon).unwrap();
        assert!(flat_disc.flat, "the mark has the colour of the disc");
        assert!(!flat_disc.good());
        let fake = Fake::default();
        fake.serve_page("https://knot.example/", r#"<link rel="icon" href="/favicon.svg"><link rel="apple-touch-icon" href="/apple-icon.png">"#);
        fake.serve("https://knot.example/favicon.svg", BLANK_DISC.as_bytes().to_vec());
        let mut touch = RgbaImage::from_pixel(180, 180, Rgba([0, 0, 0, 255]));
        for y in 60..120 {
            for x in 60..120 {
                touch.put_pixel(x, y, Rgba([255, 255, 255, 255]));
            }
        }
        let mut encoded = Cursor::new(Vec::new());
        touch.write_to(&mut encoded, ImageFormat::Png).unwrap();
        fake.serve("https://knot.example/apple-icon.png", encoded.into_inner());
        let (_directory, icons) = store_with(fake);
        assert!(icons.load("knot.example", false).is_some());
        let chosen = icons.quality("knot.example").unwrap();
        assert_eq!(chosen.source, SourceKind::AppleTouch, "the picture with the actual logo wins");
        assert!(!chosen.flat);
    }

    #[test]
    fn the_main_domain_fallback_follows_the_public_suffix_list() {
        let fake = Fake::default();
        fake.serve("https://bank.example.co.uk/favicon.ico", png(16));
        fake.serve("https://example.co.uk/apple-touch-icon.png", png(180));
        fake.serve("https://co.uk/apple-touch-icon.png", png(512));
        let (_directory, icons) = store_with(fake);
        assert!(icons.load("bank.example.co.uk", false).is_some());
        assert_eq!(icons.size("bank.example.co.uk"), Some(180), "the registrable domain is example.co.uk, never the suffix co.uk");
    }

    #[test]
    fn a_shared_sharp_tile_replaces_a_stored_pinned_tab_outline() {
        let fake = Fake::default();
        fake.serve_page("https://pinned.example/", r#"<link rel="mask-icon" href="/pinned.svg">"#);
        fake.serve("https://pinned.example/pinned.svg", PINNED_TAB.as_bytes().to_vec());
        let (_directory, icons) = store_with(fake);
        assert!(icons.load("pinned.example", false).is_some());
        let shared = icons.load_data("pinned.example", false).unwrap();
        let sharp = Quality { source: SourceKind::Manifest, pixels: 192, opaque: true, vector: false, unverified: false, flat: false };
        assert!(icons.adopt("pinned.example", &shared.png, &sharp), "another device's sharp picture is taken");
        assert!(!icons.adopt("pinned.example", &shared.png, &quality_of(PINNED_TAB.as_bytes(), SourceKind::MaskIcon).unwrap()), "the outline never replaces it again");
    }

    #[test]
    fn only_a_certificate_trust_problem_allows_an_unverified_retry_and_never_for_banners() {
        assert!(retry_unverified(Failure::Untrusted, Some(SourceKind::AppleTouch)));
        assert!(retry_unverified(Failure::Untrusted, Some(SourceKind::Manifest)));
        assert!(retry_unverified(Failure::Untrusted, Some(SourceKind::WellKnown)));
        assert!(retry_unverified(Failure::Untrusted, None), "the page and manifest that list the icons");
        assert!(!retry_unverified(Failure::Untrusted, Some(SourceKind::OpenGraph)), "a share banner is not an icon resource");
        assert!(!retry_unverified(Failure::Other, Some(SourceKind::AppleTouch)), "a refused or timed out connection is not retried");
    }

    #[test]
    fn a_site_with_an_untrusted_certificate_gets_an_unverified_icon_that_a_verified_one_replaces() {
        let fake = Fake::default();
        fake.fail("bank.example", Failure::Untrusted);
        fake.serve_page("https://bank.example/", r#"<link rel="apple-touch-icon" href="/touch.png"><meta property="og:image" content="/banner.png">"#);
        fake.serve("https://bank.example/touch.png", png(180));
        fake.serve("https://bank.example/banner.png", png(600));
        let (_directory, icons) = store_with(fake);
        assert!(icons.load("bank.example", false).is_some(), "the icon still loads");
        let quality = icons.quality("bank.example").unwrap();
        assert!(quality.unverified, "it is marked as fetched without a trusted certificate");
        assert_eq!(quality.pixels, 180, "the share banner is never fetched without verification");
        assert!(!quality.good(), "it is looked up again later");
        assert!(!guard(&icons.web.unverified).iter().any(|address| address.contains("banner")));
        assert!(!icons.adopt("bank.example", &icons.load_data("bank.example", false).unwrap().png, &quality), "an unverified icon is never adopted from elsewhere");
        let verified = Quality { source: SourceKind::Icon, pixels: 32, opaque: false, vector: false, unverified: false, flat: false };
        assert!(verified > quality, "any verified icon outranks an unverified one");
        assert!(icons.adopt("bank.example", &icons.load_data("bank.example", false).unwrap().png, &verified), "a device that trusts the chain replaces it");
        assert!(!icons.quality("bank.example").unwrap().unverified);
    }

    #[test]
    fn a_connection_error_is_never_retried_without_verification() {
        let fake = Fake::default();
        fake.fail("down.example", Failure::Other);
        fake.serve("https://down.example/apple-touch-icon.png", png(180));
        let (_directory, icons) = store_with(fake);
        assert!(icons.load("down.example", false).is_none());
        assert!(guard(&icons.web.unverified).is_empty(), "nothing was asked without verification");
    }

    #[test]
    fn an_icon_is_downloaded_once_and_a_miss_is_not_retried_within_a_week() {
        let fake = Fake::default();
        fake.serve("https://found.example/apple-touch-icon.png", png(180));
        let (_directory, icons) = store_with(fake);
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
        let (_directory, icons) = store_with(fake);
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
        let (_directory, icons) = store_with(fake);
        assert!(icons.load("shop.example", false).is_some());
        guard(&icons.web.files).clear();
        icons.web.serve("https://shop.example/favicon.ico", png(32));
        assert!(icons.refresh("shop.example", false).is_none());
        let kept = image::load_from_memory(&fs::read(icons.file("shop.example", "png")).unwrap()).unwrap();
        assert_eq!(kept.width(), 180);
        assert!(icons.refresh("new.example", false).is_none(), "nothing found leaves nothing behind");
    }

    #[test]
    fn a_poor_icon_is_retried_at_most_once_a_day_and_only_a_better_one_replaces_it() {
        let fake = Fake::default();
        fake.serve("https://tiny.example/favicon.ico", png(16));
        let (_directory, icons) = store_with(fake);
        assert!(icons.load("tiny.example", false).is_some());
        assert_eq!(icons.quality("tiny.example").unwrap().pixels, 16);
        assert!(!icons.quality("tiny.example").unwrap().good());
        icons.web.serve("https://tiny.example/apple-touch-icon.png", png(180));
        assert!(icons.retry("tiny.example", false).is_some(), "a poor icon is tried again on details");
        assert_eq!(icons.quality("tiny.example").unwrap().pixels, 180);
        assert!(icons.quality("tiny.example").unwrap().opaque);
        assert!(icons.retry("tiny.example", false).is_none(), "a good icon is not looked for again");
        let other_fake = Fake::default();
        other_fake.serve("https://poor.example/favicon.ico", png(16));
        let (other_dir, other) = store_with(other_fake);
        assert!(other.load("poor.example", false).is_some());
        other.web.serve("https://poor.example/favicon.svg", br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect width="10" height="10" fill="#336699"/></svg>"##.to_vec());
        assert!(other.retry("poor.example", false).is_some());
        assert!(other.quality("poor.example").unwrap().vector);
        let before = other.quality("poor.example").unwrap();
        let _ = other.refresh("poor.example", false);
        assert_eq!(other.quality("poor.example").unwrap(), before, "a refresh never keeps a worse icon");
        let _ = other_dir;
    }

    #[test]
    fn a_better_candidate_wins_even_when_it_is_declared_later() {
        let fake = Fake::default();
        fake.serve_page(
            "https://pick.example/",
            r#"<link rel="icon" href="/small.png" sizes="32x32"><link rel="manifest" href="/site.webmanifest"><meta property="og:image" content="/wide.png">"#,
        );
        fake.serve("https://pick.example/small.png", png(32));
        fake.serve("https://pick.example/site.webmanifest", br#"{"icons":[{"src":"/big.png","sizes":"256x256","type":"image/png"}]}"#.to_vec());
        fake.serve("https://pick.example/big.png", png(256));
        let (_directory, icons) = store_with(fake);
        assert!(icons.load("pick.example", false).is_some());
        assert_eq!(icons.quality("pick.example").unwrap().source, SourceKind::Manifest);
        assert_eq!(icons.size("pick.example"), Some(256));
    }

    #[derive(Default)]
    struct CookieProbe {
        jar: Mutex<HashMap<String, String>>,
        sent: Mutex<Vec<(String, bool)>>,
        cleared: AtomicUsize,
    }

    impl Web for &CookieProbe {
        fn page(&self, address: &str, _: Trust) -> Result<Page, Failure> {
            let parsed = url::Url::parse(address).map_err(|_| Failure::Other)?;
            let host = parsed.host_str().ok_or(Failure::Other)?.to_owned();
            let had = guard(&self.jar).contains_key(&host);
            guard(&self.sent).push((host.clone(), had));
            guard(&self.jar).insert(host.clone(), "session=1".to_owned());
            Ok(Page { html: Some(String::new()), hosts: vec![host], address: parsed })
        }

        fn download(&self, address: &str, _: Trust) -> Result<Vec<u8>, Failure> {
            let parsed = url::Url::parse(address).map_err(|_| Failure::Other)?;
            let host = parsed.host_str().ok_or(Failure::Other)?.to_owned();
            let had = guard(&self.jar).contains_key(&host);
            guard(&self.sent).push((host, had));
            Err(Failure::Other)
        }

        fn clear_cookies(&self) {
            self.cleared.fetch_add(1, Ordering::SeqCst);
            guard(&self.jar).clear();
        }
    }

    #[test]
    fn fetch_cookies_are_forgotten_between_sites_and_after_a_fetch() {
        let fake = CookieProbe::default();
        let directory = tempfile::tempdir().unwrap();
        let icons = Icons::new(directory.path(), &fake);
        assert!(icons.load("first.example", false).is_none());
        assert!(guard(&fake.jar).is_empty(), "no cookie outlives a fetch");
        assert!(fake.cleared.load(Ordering::SeqCst) >= 2, "the jar is cleared before and after a fetch");
        guard(&fake.sent).clear();
        let cleared = fake.cleared.load(Ordering::SeqCst);
        assert!(icons.load("second.example", false).is_none());
        assert!(guard(&fake.jar).is_empty());
        assert!(fake.cleared.load(Ordering::SeqCst) > cleared);
        let sent = guard(&fake.sent).clone();
        assert!(!sent.is_empty());
        assert!(!sent[0].1, "a new site gets no cookie from the previous fetch");
        let mut seen: Vec<&String> = Vec::new();
        for (host, had) in &sent {
            assert!(host == "second.example" || host == "www.second.example", "unexpected host {host}");
            if *had {
                assert!(seen.contains(&host), "a cookie was sent before that site set one: {sent:?}");
            }
            seen.push(host);
        }
        let mut names: Vec<String> = fs::read_dir(directory.path()).unwrap().flatten().filter_map(|entry| entry.file_name().into_string().ok()).collect();
        names.sort();
        assert!(names.iter().all(|name| name.ends_with(".missing")), "only the icon cache is kept on disk: {names:?}");
    }

    #[test]
    fn an_opaque_icon_scores_above_a_transparent_one_of_the_same_size() {
        let transparent = Quality { source: SourceKind::Icon, pixels: 180, opaque: false, vector: false, unverified: false, flat: false };
        let solid = Quality { source: SourceKind::AppleTouch, pixels: 180, opaque: true, vector: false, unverified: false, flat: false };
        let vector = Quality { source: SourceKind::Icon, pixels: 192, opaque: false, vector: true, unverified: false, flat: false };
        let _unused = (SourceKind::Icon, SourceKind::AppleTouch, SourceKind::Manifest, SourceKind::MaskIcon, SourceKind::OpenGraph, SourceKind::WellKnown);
        assert!(solid > transparent);
        assert!(vector > solid);
        assert!(solid > Quality { source: SourceKind::Icon, pixels: 192, opaque: false, vector: false, unverified: false, flat: false }, "an opaque apple-touch wins over a slightly larger transparent favicon");
        assert!(Quality { source: SourceKind::Icon, pixels: 512, opaque: false, vector: false, unverified: false, flat: false } > solid);
    }
}
