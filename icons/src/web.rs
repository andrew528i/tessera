use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use rustls::CertificateError;
use ureq::Agent;
use ureq::http::StatusCode;
use ureq::tls::TlsConfig;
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    Untrusted,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trust {
    Verified,
    Unverified,
}

pub trait Web: Send + Sync {
    fn page(&self, address: &str, trust: Trust) -> Result<Page, Failure>;
    fn download(&self, address: &str, trust: Trust) -> Result<Vec<u8>, Failure>;
    fn clear_cookies(&self) {}
}

pub struct Http {
    agent: String,
    client: Agent,
    unverified: Agent,
    jar: Mutex<HashMap<String, Vec<(String, String)>>>,
}

impl Http {
    pub fn new(agent: impl Into<String>) -> Self {
        let agent = agent.into();
        let agent = if agent.trim().is_empty() { BROWSER.to_owned() } else { agent };
        Self { agent, client: client(false), unverified: client(true), jar: Mutex::default() }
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

    fn fetch(&self, address: &str, accept: &str, trust: Trust) -> Result<(StatusCode, Vec<u8>, Url, Vec<String>), Failure> {
        let verified = trust == Trust::Verified;
        let mut current = Url::parse(address).ok().filter(|url| url.scheme() == "https").ok_or(Failure::Other)?;
        let mut hosts = vec![current.host_str().ok_or(Failure::Other)?.to_owned()];
        let mut seen = HashSet::new();
        for _ in 0..=MAX_REDIRECTS {
            if !seen.insert(current.as_str().to_owned()) {
                return Err(Failure::Other);
            }
            let host = current.host_str().ok_or(Failure::Other)?.to_owned();
            let mut request = if verified { &self.client } else { &self.unverified }
                .get(current.as_str())
                .header("User-Agent", &self.agent)
                .header("Accept", accept)
                .header("Accept-Language", LANGUAGE);
            if let Some(cookie) = self.cookies(&host).filter(|_| verified) {
                request = request.header("Cookie", &cookie);
            }
            let mut response = request.call().map_err(|error| failure(&error))?;
            let status = response.status();
            if verified {
                self.remember(&host, response.headers());
            }
            if status.is_redirection() {
                let next = response
                    .headers()
                    .get("location")
                    .and_then(|location| location.to_str().ok())
                    .and_then(|location| current.join(location).ok());
                let Some(next) = next.filter(|next| next.scheme() == "https" && next.username().is_empty() && next.password().is_none()) else {
                    return Ok((status, Vec::new(), current, hosts));
                };
                let next_host = next.host_str().ok_or(Failure::Other)?.to_owned();
                if !hosts.contains(&next_host) {
                    hosts.push(next_host);
                }
                current = next;
                continue;
            }
            let mut bytes = Vec::new();
            response.body_mut().as_reader().take(MAX_BYTES).read_to_end(&mut bytes).map_err(|_| Failure::Other)?;
            return Ok((status, bytes, current, hosts));
        }
        Ok((StatusCode::FOUND, Vec::new(), current, hosts))
    }
}

impl Web for Http {
    fn page(&self, address: &str, trust: Trust) -> Result<Page, Failure> {
        let (status, bytes, address, hosts) = self.fetch(address, PAGE_ACCEPT, trust)?;
        let html = (status == StatusCode::OK).then(|| String::from_utf8_lossy(&bytes).into_owned());
        Ok(Page { html, address, hosts })
    }

    fn download(&self, address: &str, trust: Trust) -> Result<Vec<u8>, Failure> {
        let (status, bytes, _, _) = self.fetch(address, IMAGE_ACCEPT, trust)?;
        if status == StatusCode::OK && !bytes.is_empty() { Ok(bytes) } else { Err(Failure::Other) }
    }

    fn clear_cookies(&self) {
        jar(&self.jar).clear();
    }
}

fn client(unverified: bool) -> Agent {
    Agent::config_builder()
        .https_only(true)
        .http_status_as_error(false)
        .max_redirects(0)
        .timeout_connect(Some(TIMEOUT))
        .timeout_recv_response(Some(TIMEOUT))
        .timeout_recv_body(Some(TIMEOUT))
        .tls_config(TlsConfig::builder().disable_verification(unverified).build())
        .build()
        .new_agent()
}

fn failure(error: &ureq::Error) -> Failure {
    let tls = match error {
        ureq::Error::Rustls(tls) => Some(tls),
        ureq::Error::Io(io) => io.get_ref().and_then(|inner| inner.downcast_ref::<rustls::Error>()),
        _ => None,
    };
    match tls {
        Some(rustls::Error::InvalidCertificate(reason)) if untrusted(reason) => Failure::Untrusted,
        _ => Failure::Other,
    }
}

fn untrusted(reason: &CertificateError) -> bool {
    matches!(
        reason,
        CertificateError::UnknownIssuer
            | CertificateError::Expired
            | CertificateError::ExpiredContext { .. }
            | CertificateError::NotValidYet
            | CertificateError::NotValidYetContext { .. }
            | CertificateError::NotValidForName
            | CertificateError::NotValidForNameContext { .. }
    )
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
    fn only_certificate_trust_expiry_and_name_errors_count_as_untrusted() {
        let certificate = |reason: CertificateError| failure(&ureq::Error::Rustls(rustls::Error::InvalidCertificate(reason)));
        for reason in [CertificateError::UnknownIssuer, CertificateError::Expired, CertificateError::NotValidYet, CertificateError::NotValidForName] {
            assert_eq!(certificate(reason.clone()), Failure::Untrusted, "{reason:?}");
        }
        for reason in [CertificateError::Revoked, CertificateError::BadSignature, CertificateError::BadEncoding] {
            assert_eq!(certificate(reason.clone()), Failure::Other, "{reason:?}");
        }
        let wrapped = std::io::Error::new(std::io::ErrorKind::InvalidData, rustls::Error::InvalidCertificate(CertificateError::UnknownIssuer));
        assert_eq!(failure(&ureq::Error::Io(wrapped)), Failure::Untrusted, "a handshake error reported through the socket");
        assert_eq!(failure(&ureq::Error::Io(std::io::ErrorKind::ConnectionRefused.into())), Failure::Other);
        assert_eq!(failure(&ureq::Error::Timeout(ureq::Timeout::Connect)), Failure::Other);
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
