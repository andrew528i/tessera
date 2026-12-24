use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::Deserialize;
use tessera_icons::{quality_of, Failure, IconData, Icons, Page, Quality, SourceKind, Trust, Web, SIZE};

#[derive(Deserialize)]
struct Index {
    sites: HashMap<String, String>,
}

#[derive(Deserialize)]
struct Fixture {
    pages: HashMap<String, FixturePage>,
    responses: HashMap<String, FixtureResponse>,
}

#[derive(Deserialize)]
struct FixturePage {
    #[serde(default)]
    chain: Vec<Hop>,
    #[serde(rename = "final")]
    final_address: String,
    #[serde(default)]
    hosts: Vec<String>,
    #[serde(default)]
    file: Option<String>,
}

#[derive(Deserialize)]
struct Hop {
    #[serde(default)]
    location: Option<String>,
}

#[derive(Deserialize)]
struct FixtureResponse {
    status: u16,
    #[serde(default)]
    file: Option<String>,
}

fn fixture_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

struct FixtureWeb {
    base: PathBuf,
    fixture: Fixture,
    downloads: AtomicUsize,
    clears: AtomicUsize,
    hosts_asked: Mutex<Vec<String>>,
}

impl FixtureWeb {
    fn open(name: &str) -> Self {
        let root = fixture_root();
        let index: Index = serde_json::from_str(&fs::read_to_string(root.join("index.json")).unwrap()).unwrap();
        let path = root.join(index.sites.get(name).unwrap_or_else(|| panic!("no recorded fixture for {name}")));
        let fixture: Fixture = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        Self {
            base: path.parent().unwrap().to_path_buf(),
            fixture,
            downloads: AtomicUsize::default(),
            clears: AtomicUsize::default(),
            hosts_asked: Mutex::default(),
        }
    }
}

impl FixtureWeb {
    fn recorded_page(&self, address: &str) -> Option<Page> {
        guard(&self.hosts_asked).push(address.to_owned());
        let page = self.fixture.pages.get(address)?;
        let html = page.file.as_ref().and_then(|file| fs::read(self.base.join(file)).ok()).map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
        let final_address = if page.final_address.is_empty() {
            page.chain.last().and_then(|hop| hop.location.clone()).unwrap_or_else(|| address.to_owned())
        } else {
            page.final_address.clone()
        };
        let url = url::Url::parse(&final_address).or_else(|_| url::Url::parse(address)).ok()?;
        let mut hosts = page.hosts.clone();
        if hosts.is_empty() {
            hosts.push(url.host_str()?.to_owned());
        }
        Some(Page { html, address: url, hosts })
    }

    fn recorded_file(&self, address: &str) -> Option<Vec<u8>> {
        let response = self.fixture.responses.get(address)?;
        if response.status != 200 {
            return None;
        }
        let file = response.file.as_ref()?;
        fs::read(self.base.join(file)).ok()
    }
}

impl Web for FixtureWeb {
    fn page(&self, address: &str, _: Trust) -> Result<Page, Failure> {
        self.recorded_page(address).ok_or(Failure::Other)
    }

    fn download(&self, address: &str, _: Trust) -> Result<Vec<u8>, Failure> {
        self.downloads.fetch_add(1, Ordering::SeqCst);
        self.recorded_file(address).ok_or(Failure::Other)
    }

    fn clear_cookies(&self) {
        self.clears.fetch_add(1, Ordering::SeqCst);
    }
}

fn guard<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn load(name: &str) -> (tempfile::TempDir, Icons<FixtureWeb>) {
    let directory = tempfile::tempdir().unwrap();
    let icons = Icons::new(directory.path(), FixtureWeb::open(name));
    (directory, icons)
}

#[test]
fn gosuslugi_only_declares_a_tiny_icon_and_keeps_it_as_a_poor_score() {
    let (_directory, icons) = load("gosuslugi.ru");
    let tile = icons.load("gosuslugi.ru", false).expect("the recorded favicon is still usable");
    assert_eq!(tile.dimensions(), (SIZE, SIZE));
    let quality = icons.quality("gosuslugi.ru").unwrap();
    assert_eq!(quality.pixels, 16, "gosuslugi.ru only serves a 16x16 favicon");
    assert_eq!(quality.source, SourceKind::WellKnown);
    assert!(!quality.good(), "a 16px icon is marked poor for the later retry");
    let before = icons.web().downloads.load(Ordering::SeqCst);
    assert!(icons.retry("gosuslugi.ru", false).is_none(), "nothing better is recorded");
    let after_retry = icons.web().downloads.load(Ordering::SeqCst);
    assert!(after_retry > before);
    assert!(icons.retry("gosuslugi.ru", false).is_none());
    assert_eq!(icons.web().downloads.load(Ordering::SeqCst), after_retry, "a retry is made at most once a day per site");
    assert!(icons.web().clears.load(Ordering::SeqCst) >= 4, "cookies are not kept between sites or fetches");
}

#[test]
fn rutracker_follows_its_redirect_and_picks_the_largest_unblocked_icon() {
    let (_directory, icons) = load("rutracker.org");
    assert!(icons.load("rutracker.org", false).is_some());
    let quality: Quality = icons.quality("rutracker.org").unwrap();
    assert_eq!(quality.source, SourceKind::Icon);
    assert_eq!(quality.pixels, 32, "the 32px favicon beats the 16px one; blocked manifest icons are skipped");
    let asked = guard(&icons.web().hosts_asked);
    assert!(asked.iter().all(|address| address.starts_with("https://")));
    assert!(asked.iter().any(|address| address == "https://rutracker.org/"));
}

#[test]
fn a_declared_svg_icon_wins_even_after_a_redirect_chain() {
    let (_directory, icons) = load("developer.mozilla.org");
    assert!(icons.load("developer.mozilla.org", false).is_some());
    let quality = icons.quality("developer.mozilla.org").unwrap();
    assert_eq!(quality.source, SourceKind::Icon);
    assert!(quality.vector, "the declared SVG icon beats the manifest rasters");
    let asked = guard(&icons.web().hosts_asked);
    assert!(asked.contains(&"https://developer.mozilla.org/".to_owned()));
}

#[test]
fn a_site_with_a_manifest_picks_the_largest_manifest_icon() {
    let (_directory, icons) = load("web.dev");
    assert!(icons.load("web.dev", false).is_some());
    let quality = icons.quality("web.dev").unwrap();
    assert_eq!(quality.source, SourceKind::Manifest);
    assert_eq!(quality.pixels, 512);
    assert!(quality.good());
}

#[test]
fn an_svg_favicon_wins_and_is_rasterised_at_tile_size() {
    let (_directory, icons) = load("esbuild.github.io");
    let tile = icons.load("esbuild.github.io", false).unwrap();
    assert_eq!(tile.dimensions(), (SIZE, SIZE));
    let quality = icons.quality("esbuild.github.io").unwrap();
    assert_eq!(quality.source, SourceKind::Icon);
    assert!(quality.vector, "the SVG favicon is chosen over rasters");
    assert_eq!(quality.pixels, 192);
    assert_eq!(quality.score(), 100_000);
}

#[test]
fn an_ico_with_several_frames_uses_the_largest_frame() {
    let bytes = fs::read(fixture_root().join("en.wikipedia.org/favicon.ico")).unwrap();
    let quality = quality_of(&bytes, SourceKind::Icon).expect("the recorded ico decodes");
    assert_eq!(quality.pixels, 48, "the 48px frame wins over 32px and 16px frames");
    let (_directory, icons) = load("en.wikipedia.org");
    assert!(icons.load("en.wikipedia.org", false).is_some());
    assert!(icons.quality("en.wikipedia.org").unwrap().pixels >= 48);
}

#[test]
fn an_app_icon_with_its_own_white_plate_fills_the_whole_tile() {
    let (_directory, icons) = load("lk.seven-sky.net");
    let tile = icons.load("lk.seven-sky.net", false).unwrap();
    assert_eq!(icons.quality("lk.seven-sky.net").unwrap().pixels, 192, "the largest manifest icon is used");
    let logo: Vec<u32> = tile.enumerate_pixels().filter(|(_, _, pixel)| pixel.0[1] < 128).map(|(x, _, _)| x).collect();
    let width = logo.iter().max().unwrap() - logo.iter().min().unwrap();
    assert!(width as f32 > SIZE as f32 * 0.6, "the logo is drawn large, not as a small sticker on a light tile: {width} px wide");
    for (x, y) in [(0, 0), (SIZE - 1, SIZE - 1), (2, SIZE / 2)] {
        assert!(tile.get_pixel(x, y).0[..3].iter().all(|channel| *channel >= 230), "the icon's own light plate reaches the edge at {x},{y}");
    }
}

#[test]
fn recorded_pages_are_served_without_any_live_network() {
    let (directory, icons) = load("gosuslugi.ru");
    assert!(icons.load("gosuslugi.ru", false).is_some());
    assert!(directory.path().join("gosuslugi.ru.png").exists());
}


fn render_one(name: &str) -> Option<IconData> {
    let (_directory, icons) = load(name);
    let data = icons.load_data(name, false)?;
    Some(data)
}

#[test]
#[ignore = "writes the rendered screenshot icons to TESSERA_ICON_SHOTS"]
fn render_screenshot_icons() {
    let out = PathBuf::from(std::env::var("TESSERA_ICON_SHOTS").expect("the output directory"));
    fs::create_dir_all(&out).unwrap();
    let mut rendered = serde_json::Map::new();
    for name in ["gosuslugi.ru", "rutracker.org", "lk.seven-sky.net", "github.com", "apple.com", "x.com", "en.wikipedia.org", "web.dev"] {
        let site = name;
        let (_directory, icons) = load(name);
        let Some(data) = icons.load_data(site, false) else {
            panic!("no icon for {name}");
        };
        let quality = serde_json::to_string(&data.quality).unwrap();
        rendered.insert(name.to_owned(), serde_json::json!({ "png": data.png, "quality": quality }));
        fs::write(out.join(format!("{name}.png")), &data.png).unwrap();
        fs::write(out.join(format!("{name}.quality")), &quality).unwrap();
        let _ = render_one;
    }
    fs::write(out.join("icons.json"), serde_json::to_vec_pretty(&rendered).unwrap()).unwrap();
}
