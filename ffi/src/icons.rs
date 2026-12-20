use std::sync::Arc;

use tessera_icons::{Http, IconData, Icons, Quality, SIZE};

#[derive(uniffi::Record)]
pub struct IconInfo {
    pub pixels: Vec<u8>,
    pub png: Vec<u8>,
    pub quality: String,
    pub score: u32,
    pub good: bool,
}

fn info(data: IconData) -> IconInfo {
    IconInfo {
        pixels: data.pixels,
        png: data.png,
        quality: serde_json::to_string(&data.quality).unwrap_or_default(),
        score: data.quality.score(),
        good: data.quality.good(),
    }
}

#[derive(uniffi::Object)]
pub struct WebsiteIconStore {
    icons: Icons,
}

#[uniffi::export]
impl WebsiteIconStore {
    #[uniffi::constructor]
    pub fn new(directory: String, agent: String) -> Arc<Self> {
        Arc::new(Self { icons: Icons::new(directory, Http::new(agent)) })
    }

    pub fn cached(&self, host: String) -> Option<Vec<u8>> {
        self.icons.cached(&host).map(|tile| tile.into_raw())
    }

    pub fn cached_icon(&self, host: String) -> Option<IconInfo> {
        Some(info(self.icons.cached_data(&host)?))
    }

    pub fn load(&self, host: String, vpn: bool) -> Option<Vec<u8>> {
        self.icons.load(&host, vpn).map(|tile| tile.into_raw())
    }

    pub fn load_icon(&self, host: String, vpn: bool) -> Option<IconInfo> {
        Some(info(self.icons.load_data(&host, vpn)?))
    }

    pub fn sharper(&self, host: String, vpn: bool) -> Option<Vec<u8>> {
        self.icons.sharper(&host, vpn).map(|tile| tile.into_raw())
    }

    pub fn retry(&self, host: String, vpn: bool) -> Option<IconInfo> {
        Some(info(self.icons.retry_data(&host, vpn)?))
    }

    pub fn retry_due(&self, host: String) -> bool {
        self.icons.retry_due(&host)
    }

    pub fn refresh(&self, host: String, vpn: bool) -> Option<Vec<u8>> {
        self.icons.refresh(&host, vpn).map(|tile| tile.into_raw())
    }

    pub fn refresh_icon(&self, host: String, vpn: bool) -> Option<IconInfo> {
        Some(info(self.icons.refresh_data(&host, vpn)?))
    }

    pub fn shared(&self, host: String) -> Option<IconInfo> {
        Some(info(self.icons.shared_data(&host)?))
    }

    pub fn adopt(&self, host: String, png: Vec<u8>, quality: String) -> bool {
        let Ok(quality) = parse_quality(&quality) else {
            return false;
        };
        self.icons.adopt(&host, &png, &quality)
    }

    pub fn score(&self, host: String) -> Option<u32> {
        self.icons.score(&host)
    }

    pub fn clear(&self) {
        self.icons.clear();
    }
}

fn parse_quality(text: &str) -> Result<Quality, serde_json::Error> {
    serde_json::from_str(text)
}

#[uniffi::export]
pub fn website_icon_size() -> u32 {
    SIZE
}

#[uniffi::export]
pub fn website_icon_fetch_allowed(hidden: bool, host: String) -> bool {
    tessera_core::websites::fetch_allowed(hidden, &host)
}
