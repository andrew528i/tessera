use std::sync::Arc;

use tessera_icons::{Http, Icons, SIZE};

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

    pub fn load(&self, host: String, vpn: bool) -> Option<Vec<u8>> {
        self.icons.load(&host, vpn).map(|tile| tile.into_raw())
    }

    pub fn sharper(&self, host: String, vpn: bool) -> Option<Vec<u8>> {
        self.icons.sharper(&host, vpn).map(|tile| tile.into_raw())
    }

    pub fn refresh(&self, host: String, vpn: bool) -> Option<Vec<u8>> {
        self.icons.refresh(&host, vpn).map(|tile| tile.into_raw())
    }

    pub fn clear(&self) {
        self.icons.clear();
    }
}

#[uniffi::export]
pub fn website_icon_size() -> u32 {
    SIZE
}
