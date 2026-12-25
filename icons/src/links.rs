use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use url::Url;

static LINKS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)<link\b[^>]*>").expect("a valid pattern"));
static METAS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)<meta\b[^>]*>").expect("a valid pattern"));
const PICTURES: [&str; 5] = ["og:image", "og:image:url", "twitter:image", "msapplication-tileimage", "image"];
const LIMIT: usize = 32;
const MAX_ADDRESS: usize = 2048;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SourceKind {
    Icon,
    AppleTouch,
    MaskIcon,
    Manifest,
    OpenGraph,
    #[default]
    WellKnown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub address: String,
    pub source: SourceKind,
    pub sizes: Option<u32>,
    pub media_type: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Declared {
    pub icons: Vec<Candidate>,
    pub manifest: Option<Url>,
    pub pictures: Vec<Candidate>,
}

pub fn parse(html: &str, base: &str) -> Option<Declared> {
    let page = Url::parse(base).ok()?;
    (page.scheme() == "https").then(|| declared(html, &page))
}

pub fn manifest_icons_from(json: &str, base: &str) -> Vec<Candidate> {
    let Ok(page) = Url::parse(base) else {
        return Vec::new();
    };
    manifest_icons(json, &page)
}

pub fn declared(html: &str, page: &Url) -> Declared {
    let mut icons: Vec<(usize, Candidate)> = Vec::new();
    for found in LINKS.find_iter(html).take(256) {
        let tag = found.as_str();
        let Some(rel) = relations(tag) else {
            continue;
        };
        let group = if rel.iter().any(|word| word == "icon" || word == "shortcut") {
            0
        } else if rel.iter().any(|word| word == "apple-touch-icon" || word == "apple-touch-icon-precomposed") {
            1
        } else if rel.iter().any(|word| word == "mask-icon") {
            2
        } else {
            continue;
        };
        let Some(address) = resolve(attribute(tag, "href").as_deref(), page) else {
            continue;
        };
        let source = match group {
            0 => SourceKind::Icon,
            1 => SourceKind::AppleTouch,
            _ => SourceKind::MaskIcon,
        };
        let sizes = Some(largest(attribute(tag, "sizes").as_deref())).filter(|size| *size > 0);
        let media_type = attribute(tag, "type").map(|value| value.to_ascii_lowercase());
        icons.push((group, Candidate { address, source, sizes, media_type }));
    }
    icons.sort_by(|(first_group, first), (second_group, second)| {
        first_group
            .cmp(second_group)
            .then(second.sizes.cmp(&first.sizes))
            .then(first.sizes.cmp(&second.sizes))
    });
    let manifest = LINKS.find_iter(html).take(256).find_map(|found| {
        let tag = found.as_str();
        let rel = relations(tag)?;
        if !rel.iter().any(|word| word == "manifest") {
            return None;
        }
        Url::parse(&resolve(attribute(tag, "href").as_deref(), page)?).ok()
    });
    let mut pictures: Vec<(usize, Candidate)> = METAS
        .find_iter(html)
        .take(256)
        .filter_map(|found| {
            let tag = found.as_str();
            let kind = attribute(tag, "property")
                .or_else(|| attribute(tag, "name"))
                .or_else(|| attribute(tag, "itemprop"))?
                .to_lowercase();
            let rank = PICTURES.iter().position(|picture| *picture == kind)?;
            let address = resolve(attribute(tag, "content").as_deref(), page)?;
            Some((rank, Candidate { address, source: SourceKind::OpenGraph, sizes: None, media_type: None }))
        })
        .collect();
    pictures.sort_by_key(|(rank, _)| *rank);
    Declared {
        icons: distinct(icons.into_iter().map(|(_, candidate)| candidate)),
        manifest,
        pictures: distinct(pictures.into_iter().map(|(_, candidate)| candidate)),
    }
}

pub fn manifest_icons(json: &str, manifest: &Url) -> Vec<Candidate> {
    let Ok(parsed) = serde_json::from_str::<serde_json::Value>(json) else {
        return Vec::new();
    };
    let Some(icons) = parsed.get("icons").and_then(|icons| icons.as_array()) else {
        return Vec::new();
    };
    let mut listed: Vec<(u32, Candidate)> = icons
        .iter()
        .take(256)
        .filter_map(|icon| {
            let icon = icon.as_object()?;
            let text = |key: &str| icon.get(key).and_then(|value| value.as_str()).unwrap_or_default();
            if text("purpose").to_lowercase().contains("monochrome") {
                return None;
            }
            let sizes = largest(Some(text("sizes")));
            let media_type = (!text("type").is_empty()).then(|| text("type").to_ascii_lowercase());
            Some((
                sizes,
                Candidate {
                    address: resolve(Some(text("src")), manifest)?,
                    source: SourceKind::Manifest,
                    sizes: (sizes > 0).then_some(sizes),
                    media_type,
                },
            ))
        })
        .collect();
    listed.sort_by_key(|item| std::cmp::Reverse(item.0));
    distinct(listed.into_iter().map(|(_, candidate)| candidate))
}

pub fn well_known(host: &str) -> impl Iterator<Item = Candidate> + '_ {
    ["apple-touch-icon.png", "favicon.svg", "favicon.ico"].into_iter().map(move |name| Candidate {
        address: format!("https://{host}/{name}"),
        source: SourceKind::WellKnown,
        sizes: None,
        media_type: None,
    })
}

pub fn square(width: u32, height: u32) -> bool {
    u64::from(width) * 5 >= u64::from(height) * 4 && u64::from(height) * 5 >= u64::from(width) * 4
}

fn relations(tag: &str) -> Option<Vec<String>> {
    Some(attribute(tag, "rel")?.to_lowercase().split_whitespace().map(str::to_owned).collect())
}

fn attribute(tag: &str, name: &str) -> Option<String> {
    let bytes = tag.as_bytes();
    let mut index = 0;
    while index < bytes.len() && !bytes[index].is_ascii_whitespace() && bytes[index] != b'>' {
        index += 1;
    }
    while index < bytes.len() {
        while index < bytes.len() && (bytes[index].is_ascii_whitespace() || bytes[index] == b'/') {
            index += 1;
        }
        if index >= bytes.len() || bytes[index] == b'>' {
            break;
        }
        let name_start = index;
        while index < bytes.len() && !bytes[index].is_ascii_whitespace() && !matches!(bytes[index], b'=' | b'>' | b'/') {
            index += 1;
        }
        let found = &bytes[name_start..index];
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        if index >= bytes.len() || bytes[index] != b'=' {
            continue;
        }
        index += 1;
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        if index >= bytes.len() {
            break;
        }
        let value = if matches!(bytes[index], b'"' | b'\'') {
            let quote = bytes[index];
            index += 1;
            let start = index;
            while index < bytes.len() && bytes[index] != quote {
                index += 1;
            }
            let end = index;
            if index < bytes.len() {
                index += 1;
            }
            &tag[start..end]
        } else {
            let start = index;
            while index < bytes.len() && !bytes[index].is_ascii_whitespace() && bytes[index] != b'>' {
                index += 1;
            }
            &tag[start..index]
        };
        if found.eq_ignore_ascii_case(name.as_bytes()) {
            let decoded = decode_entities(value);
            return (!decoded.is_empty()).then_some(decoded);
        }
    }
    None
}

fn decode_entities(text: &str) -> String {
    if !text.contains('&') {
        return text.to_owned();
    }
    text.replace("&amp;", "&").replace("&quot;", "\"").replace("&#39;", "'").replace("&lt;", "<").replace("&gt;", ">")
}

fn resolve(href: Option<&str>, base: &Url) -> Option<String> {
    let text = href?.trim();
    if text.is_empty() || text.to_ascii_lowercase().starts_with("data:") {
        return None;
    }
    base.join(text).ok().filter(|address| address.scheme() == "https" && address.as_str().len() <= MAX_ADDRESS).map(String::from)
}

fn largest(sizes: Option<&str>) -> u32 {
    sizes.unwrap_or_default().to_lowercase().split(' ').filter_map(|size| size.split('x').next()?.parse().ok()).max().unwrap_or(0)
}

fn distinct(candidates: impl IntoIterator<Item = Candidate>) -> Vec<Candidate> {
    let mut seen = Vec::new();
    let mut output = Vec::new();
    for candidate in candidates {
        if seen.contains(&candidate.address) || output.len() >= LIMIT {
            continue;
        }
        seen.push(candidate.address.clone());
        output.push(candidate);
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(address: &str) -> Url {
        Url::parse(address).unwrap()
    }

    #[test]
    fn every_declared_kind_comes_in_the_spec_order_and_unusable_ones_are_left_out() {
        let html = r##"
            <html><head>
            <link rel="stylesheet" href="/style.css">
            <meta property="og:image" content="https://bank.example.am/wide-logo.png">
            <link rel="icon" href="/favicon.ico" sizes="32x32" type="image/x-icon">
            <link rel="mask-icon" href="/safari-pinned-tab.svg" color="#5bbad5">
            <LINK REL="apple-touch-icon" SIZES="120x120" HREF="/touch-120.png">
            <link href='https://www.gstatic.com/touch-180.png' rel='apple-touch-icon-precomposed' sizes='180x180' type='image/png'>
            <link rel="shortcut icon" href=//cdn.example.com/plain.png>
            <link rel="icon" href="data:image/png;base64,AAAA">
            <link rel="icon" type="image/svg+xml" href="/logo.svg?v=2&amp;x=1">
            <link rel="icon" href="http://insecure.example.com/i.png">
            <link rel="icon" href="/favicon.ico" sizes="16x16 32x32">
            <meta name="msapplication-TileImage" content="/tile-144.png">
            <link rel="manifest" href="/app.webmanifest">
            </head></html>
        "##;
        let found = declared(html, &page("https://www.google.com/gmail/about/"));
        let icons: Vec<_> = found.icons.iter().map(|candidate| (candidate.source, candidate.address.as_str(), candidate.sizes, candidate.media_type.as_deref())).collect();
        assert_eq!(
            icons,
            [
                (SourceKind::Icon, "https://www.google.com/favicon.ico", Some(32), Some("image/x-icon")),
                (SourceKind::Icon, "https://cdn.example.com/plain.png", None, None),
                (SourceKind::Icon, "https://www.google.com/logo.svg?v=2&x=1", None, Some("image/svg+xml")),
                (SourceKind::AppleTouch, "https://www.gstatic.com/touch-180.png", Some(180), Some("image/png")),
                (SourceKind::AppleTouch, "https://www.google.com/touch-120.png", Some(120), None),
                (SourceKind::MaskIcon, "https://www.google.com/safari-pinned-tab.svg", None, None),
            ],
        );
        assert_eq!(found.manifest.unwrap().as_str(), "https://www.google.com/app.webmanifest");
        assert_eq!(
            found.pictures.iter().map(|candidate| candidate.address.as_str()).collect::<Vec<_>>(),
            ["https://bank.example.am/wide-logo.png", "https://www.google.com/tile-144.png"]
        );
    }

    #[test]
    fn a_page_without_icons_gives_nothing() {
        let empty = declared("<html><head><title>x</title></head></html>", &page("https://example.com/"));
        assert!(empty.icons.is_empty() && empty.pictures.is_empty() && empty.manifest.is_none());
        let broken = declared("<link rel=icon>", &page("https://example.com/"));
        assert!(broken.icons.is_empty());
        let endless = "a".repeat(100_000);
        let long = declared(&format!(r#"<link rel=icon href="/{endless}"><meta property="og:image" content="/{endless}"><link rel=icon href="/short.png">"#), &page("https://example.com/"));
        assert_eq!(long.icons.iter().map(|candidate| candidate.address.as_str()).collect::<Vec<_>>(), ["https://example.com/short.png"]);
        assert!(long.pictures.is_empty());
    }

    #[test]
    fn the_largest_manifest_icons_come_first_and_monochrome_ones_are_left_out() {
        let shop = page("https://shop.example.com/");
        let listed = declared(r#"<link rel="manifest" href="/app.webmanifest">"#, &shop).manifest.unwrap();
        assert_eq!(listed.as_str(), "https://shop.example.com/app.webmanifest");
        let json = r#"{"icons":[{"src":"icons/192.png","sizes":"192x192","type":"image/png"},{"src":"/512.png","sizes":"512x512","purpose":"any maskable"},{"src":"/mono.png","sizes":"1024x1024","purpose":"monochrome"},{"src":"http://insecure.example.com/x.png","sizes":"256x256"}]}"#;
        let found = manifest_icons(json, &listed);
        assert_eq!(
            found.iter().map(|candidate| (candidate.address.as_str(), candidate.sizes, candidate.media_type.as_deref())).collect::<Vec<_>>(),
            [
                ("https://shop.example.com/512.png", Some(512), None),
                ("https://shop.example.com/icons/192.png", Some(192), Some("image/png")),
            ]
        );
        assert!(manifest_icons("not json", &listed).is_empty());
    }

    #[test]
    fn well_known_paths_are_offered_in_order() {
        let found: Vec<_> = well_known("example.com").map(|candidate| candidate.address).collect();
        assert_eq!(
            found,
            [
                "https://example.com/apple-touch-icon.png",
                "https://example.com/favicon.svg",
                "https://example.com/favicon.ico",
            ]
        );
    }

    #[test]
    fn only_roughly_square_pictures_can_be_icons() {
        assert!(square(512, 512));
        assert!(square(180, 160));
        assert!(!square(1200, 630), "a wide banner is not an icon");
        assert!(!square(100, 300));
    }
}
