use std::sync::LazyLock;

use regex::Regex;
use url::Url;

static LINKS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)<link\b[^>]*>").expect("a valid pattern"));
static METAS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)<meta\b[^>]*>").expect("a valid pattern"));
const PICTURES: [&str; 3] = ["msapplication-tileimage", "image", "og:image"];

pub fn declared(html: &str, page: &Url) -> Vec<String> {
    let mut icons: Vec<(String, bool, u32)> = LINKS
        .find_iter(html)
        .filter_map(|found| {
            let tag = found.as_str();
            let rel = relations(tag)?;
            let apple = rel.iter().any(|word| word.starts_with("apple-touch-icon"));
            if !apple && !rel.iter().any(|word| word == "icon") {
                return None;
            }
            let address = resolve(attribute(tag, "href").as_deref(), page)?;
            Some((address, apple, largest(attribute(tag, "sizes").as_deref())))
        })
        .collect();
    icons.sort_by(|first, second| second.1.cmp(&first.1).then(second.2.cmp(&first.2)));
    let mut shown: Vec<(usize, String)> = METAS
        .find_iter(html)
        .filter_map(|found| {
            let tag = found.as_str();
            let kind = attribute(tag, "name").or_else(|| attribute(tag, "itemprop")).or_else(|| attribute(tag, "property"))?.to_lowercase();
            let rank = PICTURES.iter().position(|picture| *picture == kind)?;
            Some((rank, resolve(attribute(tag, "content").as_deref(), page)?))
        })
        .collect();
    shown.sort_by_key(|(rank, _)| *rank);
    distinct(icons.into_iter().map(|(address, _, _)| address).chain(shown.into_iter().map(|(_, address)| address)))
}

pub fn manifest(html: &str, page: &Url) -> Option<Url> {
    let tag = LINKS.find_iter(html).find(|found| relations(found.as_str()).is_some_and(|rel| rel.iter().any(|word| word == "manifest")))?;
    Url::parse(&resolve(attribute(tag.as_str(), "href").as_deref(), page)?).ok()
}

pub fn manifest_icons(json: &str, manifest: &Url) -> Vec<String> {
    let Ok(parsed) = serde_json::from_str::<serde_json::Value>(json) else {
        return Vec::new();
    };
    let Some(icons) = parsed.get("icons").and_then(|icons| icons.as_array()) else {
        return Vec::new();
    };
    let mut listed: Vec<(String, u32)> = icons
        .iter()
        .filter_map(|icon| {
            let icon = icon.as_object()?;
            let text = |key: &str| icon.get(key).and_then(|value| value.as_str()).unwrap_or_default();
            if text("purpose").to_lowercase().contains("monochrome") {
                return None;
            }
            Some((resolve(Some(text("src")), manifest)?, largest(Some(text("sizes")))))
        })
        .collect();
    listed.sort_by_key(|(_, size)| std::cmp::Reverse(*size));
    distinct(listed.into_iter().map(|(address, _)| address))
}

pub fn square(width: u32, height: u32) -> bool {
    u64::from(width) * 5 >= u64::from(height) * 4 && u64::from(height) * 5 >= u64::from(width) * 4
}

fn relations(tag: &str) -> Option<Vec<String>> {
    Some(attribute(tag, "rel")?.to_lowercase().split_whitespace().map(str::to_owned).collect())
}

fn attribute(tag: &str, name: &str) -> Option<String> {
    let pattern = Regex::new(&format!(r#"(?i)\b{name}\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))"#)).ok()?;
    let captures = pattern.captures(tag)?;
    (1..=3).filter_map(|group| captures.get(group)).map(|found| found.as_str().to_owned()).find(|value| !value.is_empty())
}

fn resolve(href: Option<&str>, base: &Url) -> Option<String> {
    let text = href?.trim();
    if text.is_empty() || text.to_ascii_lowercase().starts_with("data:") {
        return None;
    }
    base.join(text).ok().filter(|address| address.scheme() == "https").map(String::from)
}

fn largest(sizes: Option<&str>) -> u32 {
    sizes.unwrap_or_default().to_lowercase().split(' ').filter_map(|size| size.split('x').next()?.parse().ok()).max().unwrap_or(0)
}

fn distinct(addresses: impl Iterator<Item = String>) -> Vec<String> {
    let mut seen = Vec::new();
    for address in addresses {
        if !seen.contains(&address) {
            seen.push(address);
        }
    }
    seen
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(address: &str) -> Url {
        Url::parse(address).unwrap()
    }

    #[test]
    fn the_largest_touch_icon_comes_first_then_ordinary_icons_and_unusable_ones_are_left_out() {
        let html = r#"
            <html><head>
            <link rel="stylesheet" href="/style.css">
            <link rel="icon" href="/favicon.ico" sizes="32x32">
            <LINK REL="apple-touch-icon" SIZES="120x120" HREF="/touch-120.png">
            <link href='https://www.gstatic.com/touch-180.png' rel='apple-touch-icon' sizes='180x180'>
            <link rel="shortcut icon" href=//cdn.example.com/plain.png>
            <link rel="icon" href="data:image/png;base64,AAAA">
            <link rel="icon" type="image/svg+xml" href="/logo.svg?v=2">
            <link rel="icon" href="http://insecure.example.com/i.png">
            <link rel="icon" href="/favicon.ico" sizes="16x16 32x32">
            </head></html>
        "#;
        assert_eq!(
            declared(html, &page("https://www.google.com/gmail/about/")),
            [
                "https://www.gstatic.com/touch-180.png",
                "https://www.google.com/touch-120.png",
                "https://www.google.com/favicon.ico",
                "https://cdn.example.com/plain.png",
                "https://www.google.com/logo.svg?v=2",
            ],
        );
    }

    #[test]
    fn a_page_without_icons_gives_nothing() {
        assert!(declared("<html><head><title>x</title></head></html>", &page("https://example.com/")).is_empty());
        assert!(declared("<link rel=icon>", &page("https://example.com/")).is_empty());
    }

    #[test]
    fn pictures_named_in_meta_tags_come_after_the_declared_icons() {
        let html = r#"
            <meta property="og:image" content="https://bank.example.am/wide-logo.png">
            <meta itemprop="image" content="/images/g-128.png">
            <meta name="msapplication-TileImage" content="/tile-144.png">
            <meta name="description" content="not a picture">
            <link rel="icon" href="/favicon.ico">
        "#;
        assert_eq!(
            declared(html, &page("https://www.google.com/")),
            [
                "https://www.google.com/favicon.ico",
                "https://www.google.com/tile-144.png",
                "https://www.google.com/images/g-128.png",
                "https://bank.example.am/wide-logo.png",
            ],
        );
    }

    #[test]
    fn the_largest_manifest_icons_come_first_and_monochrome_ones_are_left_out() {
        let shop = page("https://shop.example.com/");
        let listed = manifest(r#"<link rel="manifest" href="/app.webmanifest">"#, &shop).unwrap();
        assert_eq!(listed.as_str(), "https://shop.example.com/app.webmanifest");
        let json = r#"{"icons":[{"src":"icons/192.png","sizes":"192x192"},{"src":"/512.png","sizes":"512x512","purpose":"any maskable"},{"src":"/mono.png","sizes":"1024x1024","purpose":"monochrome"},{"src":"http://insecure.example.com/x.png","sizes":"256x256"}]}"#;
        assert_eq!(manifest_icons(json, &listed), ["https://shop.example.com/512.png", "https://shop.example.com/icons/192.png"]);
        assert!(manifest_icons("not json", &listed).is_empty());
        assert_eq!(manifest("<link rel=icon href=/a.png>", &shop), None);
    }

    #[test]
    fn only_roughly_square_pictures_can_be_icons() {
        assert!(square(512, 512));
        assert!(square(180, 160));
        assert!(!square(1200, 630), "a wide banner is not an icon");
        assert!(!square(100, 300));
    }
}
