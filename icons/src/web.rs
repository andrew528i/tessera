use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use ureq::Agent;
use ureq::http::StatusCode;
use url::Url;

const MAX_BYTES: u64 = 512 * 1024;
const MAX_REDIRECTS: usize = 5;
const TIMEOUT: Duration = Duration::from_secs(5);
pub const BROWSER: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";
const PAGE_ACCEPT: &str = "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,*/*;q=0.8";
const IMAGE_ACCEPT: &str = "image/avif,image/webp,image/apng,image/svg+xml,image/*,*/*;q=0.8";
const LANGUAGE: &str = "en-US,en;q=0.9,ru;q=0.8";

pub struct Page {
    pub html: Option<String>,
    pub address: Url,
    pub hosts: Vec<String>,
}

pub trait Web: Send + Sync {
    fn page(&self, address: &str) -> Option<Page>;
    fn download(&self, address: &str) -> Option<Vec<u8>>;
    fn clear_cookies(&self) {}
}

pub struct Http {
    agent: String,
    client: Agent,
    jar: Mutex<HashMap<String, Vec<(String, String)>>>,
}

impl Http {
    pub fn new(agent: impl Into<String>) -> Self {
        let agent = agent.into();
        let agent = if agent.trim().is_empty() { BROWSER.to_owned() } else { agent };
        let client = Agent::config_builder()
            .https_only(true)
            .http_status_as_error(false)
            .max_redirects(0)
            .timeout_connect(Some(TIMEOUT))
            .timeout_recv_response(Some(TIMEOUT))
            .timeout_recv_body(Some(TIMEOUT))
            .build()
            .new_agent();
        Self { agent, client, jar: Mutex::default() }
    }

    fn cookies(&self, host: &str) -> Option<String> {
        let jar = jar(&self.jar);
        let pairs = jar.get(host)?;
        (!pairs.is_empty()).then(|| pairs.iter().map(|(name, value)| format!("{name}={value}")).collect::<Vec<_>>().join("; "))
    }

    fn remember(&self, host: &str, headers: &ureq::http::HeaderMap) {
        let mut jar = jar(&self.jar);
        for header in headers.get_all("set-cookie").iter() {
            let Ok(text) = header.to_str() else {
                continue;
            };
            let Some(pair) = text.split(';').next().map(str::trim).filter(|pair| !pair.is_empty()) else {
                continue;
            };
            let Some((name, value)) = pair.split_once('=') else {
                continue;
            };
            let entry = jar.entry(host.to_owned()).or_default();
            if let Some(existing) = entry.iter_mut().find(|(known, _)| known == name.trim()) {
                existing.1 = value.trim().to_owned();
            } else if entry.len() < 16 {
                entry.push((name.trim().to_owned(), value.trim().to_owned()));
            }
        }
    }

    fn fetch(&self, address: &str, accept: &str, redirects: usize) -> Option<(StatusCode, Vec<u8>, Url, Vec<String>)> {
        let mut current = Url::parse(address).ok().filter(|url| url.scheme() == "https")?;
        let mut hosts = vec![current.host_str()?.to_owned()];
        let mut seen = HashSet::new();
        for _ in 0..=redirects {
            if !seen.insert(current.as_str().to_owned()) {
                return None;
            }
            let host = current.host_str()?.to_owned();
            let mut request = self
                .client
                .get(current.as_str())
                .header("User-Agent", &self.agent)
                .header("Accept", accept)
                .header("Accept-Language", LANGUAGE);
            if let Some(cookie) = self.cookies(&host) {
                request = request.header("Cookie", &cookie);
            }
            let mut response = request.call().ok()?;
            let status = response.status();
            self.remember(&host, response.headers());
            if status.is_redirection() {
                let next = response
                    .headers()
                    .get("location")
                    .and_then(|location| location.to_str().ok())
                    .and_then(|location| current.join(location).ok());
                let Some(next) = next.filter(|next| next.scheme() == "https" && next.username().is_empty() && next.password().is_none()) else {
                    return Some((status, Vec::new(), current, hosts));
                };
                let next_host = next.host_str()?.to_owned();
                if !hosts.contains(&next_host) {
                    hosts.push(next_host);
                }
                current = next;
                continue;
            }
            let mut bytes = Vec::new();
            response.body_mut().as_reader().take(MAX_BYTES).read_to_end(&mut bytes).ok()?;
            return Some((status, bytes, current, hosts));
        }
        Some((StatusCode::FOUND, Vec::new(), current, hosts))
    }
}

impl Web for Http {
    fn page(&self, address: &str) -> Option<Page> {
        let (status, bytes, address, hosts) = self.fetch(address, PAGE_ACCEPT, MAX_REDIRECTS)?;
        let html = (status == StatusCode::OK).then(|| String::from_utf8_lossy(&bytes).into_owned());
        Some(Page { html, address, hosts })
    }

    fn download(&self, address: &str) -> Option<Vec<u8>> {
        let (status, bytes, _, _) = self.fetch(address, IMAGE_ACCEPT, MAX_REDIRECTS)?;
        (status == StatusCode::OK && !bytes.is_empty()).then_some(bytes)
    }

    fn clear_cookies(&self) {
        jar(&self.jar).clear();
    }
}

fn jar<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browser_requests_carry_a_user_agent_language_and_right_accept() {
        let client = Http::new("");
        assert!(client.agent.starts_with("Mozilla/5.0"));
        assert!(client.agent.contains("Chrome/"));
        assert!(PAGE_ACCEPT.contains("text/html"));
        assert!(IMAGE_ACCEPT.contains("image/svg+xml") && IMAGE_ACCEPT.contains("image/*"));
        assert!(LANGUAGE.contains("en") && LANGUAGE.contains("ru"));
    }

    #[test]
    fn cookies_stay_with_their_own_host_and_are_forgotten_between_sites() {
        let client = Http::new(BROWSER);
        let mut headers = ureq::http::HeaderMap::new();
        headers.append("set-cookie", "session=abc; Path=/; Secure; HttpOnly".parse().unwrap());
        headers.append("set-cookie", "consent=1; Max-Age=3600".parse().unwrap());
        client.remember("example.com", &headers);
        assert_eq!(client.cookies("example.com").unwrap(), "session=abc; consent=1");
        assert_eq!(client.cookies("other.example"), None, "cookies are not sent to another host");
        client.clear_cookies();
        assert_eq!(client.cookies("example.com"), None);
    }
}
