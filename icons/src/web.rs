use std::io::Read;
use std::time::Duration;

use ureq::Agent;
use ureq::http::StatusCode;
use url::Url;

const MAX_BYTES: u64 = 512 * 1024;
const MAX_REDIRECTS: usize = 5;
const TIMEOUT: Duration = Duration::from_secs(5);

pub struct Page {
    pub html: Option<String>,
    pub address: Url,
    pub hosts: Vec<String>,
}

pub trait Web: Send + Sync {
    fn page(&self, address: &str) -> Option<Page>;
    fn download(&self, address: &str) -> Option<Vec<u8>>;
}

pub struct Http {
    agent: String,
    pages: Agent,
    files: Agent,
}

impl Http {
    pub fn new(agent: impl Into<String>) -> Self {
        let configured = |redirects: u32| {
            Agent::config_builder()
                .https_only(true)
                .http_status_as_error(false)
                .max_redirects(redirects)
                .timeout_connect(Some(TIMEOUT))
                .timeout_recv_response(Some(TIMEOUT))
                .timeout_recv_body(Some(TIMEOUT))
                .build()
                .new_agent()
        };
        Self { agent: agent.into(), pages: configured(0), files: configured(MAX_REDIRECTS as u32) }
    }
}

impl Web for Http {
    fn page(&self, address: &str) -> Option<Page> {
        let mut current = Url::parse(address).ok()?;
        let mut hosts = vec![current.host_str()?.to_owned()];
        for _ in 0..=MAX_REDIRECTS {
            let mut response = self.pages.get(current.as_str()).header("User-Agent", &self.agent).call().ok()?;
            let status = response.status();
            if status.is_redirection() {
                let next =
                    response.headers().get("Location").and_then(|location| location.to_str().ok()).and_then(|location| current.join(location).ok());
                let Some(next) = next.filter(|next| next.scheme() == "https") else {
                    return Some(Page { html: None, address: current, hosts });
                };
                hosts.push(next.host_str()?.to_owned());
                current = next;
                continue;
            }
            let html = if status == StatusCode::OK {
                let mut bytes = Vec::new();
                response.body_mut().as_reader().take(MAX_BYTES).read_to_end(&mut bytes).ok()?;
                Some(String::from_utf8_lossy(&bytes).into_owned())
            } else {
                None
            };
            return Some(Page { html, address: current, hosts });
        }
        Some(Page { html: None, address: current, hosts })
    }

    fn download(&self, address: &str) -> Option<Vec<u8>> {
        let mut response = self.files.get(address).header("User-Agent", &self.agent).call().ok()?;
        if response.status() != StatusCode::OK {
            return None;
        }
        response.body_mut().with_config().limit(MAX_BYTES).read_to_vec().ok()
    }
}
