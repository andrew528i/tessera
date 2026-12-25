use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{RSA_PKCS1_SHA256, RsaKeyPair};
use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::runtime::Handle;
use tokio::sync::mpsc;
use zeroize::Zeroizing;

const SCOPE: &str = "https://www.googleapis.com/auth/firebase.messaging";
const FCM: &str = "https://fcm.googleapis.com";
const QUIET: Duration = Duration::from_secs(2);
const GAP: Duration = Duration::from_secs(5 * 60);
const TOKEN_LIFETIME: u64 = 3600;
const TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Deserialize)]
struct Account {
    project_id: String,
    client_email: String,
    private_key: Zeroizing<String>,
    token_uri: String,
}

pub type Targets = Arc<dyn Fn() -> Vec<(String, String)> + Send + Sync>;

pub struct Push {
    changes: mpsc::UnboundedSender<Option<String>>,
}

impl Push {
    pub fn start(credentials: &Path, targets: Targets, handle: &Handle) -> Result<Self, String> {
        let text = Zeroizing::new(
            std::fs::read_to_string(credentials).map_err(|error| format!("cannot read {}: {error}", credentials.display()))?,
        );
        let account: Account = serde_json::from_str(&text).map_err(|error| format!("unreadable service account: {error}"))?;
        let mut fcm = Fcm::new(account, FCM)?;
        let (changes, mut received) = mpsc::unbounded_channel::<Option<String>>();
        handle.spawn(async move {
            while let Some(first) = received.recv().await {
                let mut origins = BTreeSet::from([first]);
                while let Ok(Some(origin)) = tokio::time::timeout(QUIET, received.recv()).await {
                    origins.insert(origin);
                }
                let skip = match origins.into_iter().collect::<Vec<_>>().as_slice() {
                    [Some(only)] => Some(only.clone()),
                    _ => None,
                };
                let lookup = targets.clone();
                let delivered = tokio::task::spawn_blocking(move || {
                    fcm.deliver(&lookup(), skip.as_deref());
                    fcm
                });
                match delivered.await {
                    Ok(returned) => fcm = returned,
                    Err(_) => return,
                }
                tokio::time::sleep(GAP).await;
            }
        });
        Ok(Self { changes })
    }

    pub fn changed(&self, origin: Option<String>) {
        let _ = self.changes.send(origin);
    }
}

enum Delivery {
    Sent,
    Gone,
}

struct Fcm {
    agent: ureq::Agent,
    endpoint: String,
    account: Account,
    key: RsaKeyPair,
    access: Option<(Zeroizing<String>, Instant)>,
    gone: BTreeSet<String>,
}

impl Fcm {
    fn new(account: Account, endpoint: &str) -> Result<Self, String> {
        let body: String = account.private_key.lines().filter(|line| !line.starts_with("-----")).collect();
        let der = Zeroizing::new(STANDARD.decode(body.trim()).map_err(|_| "the service account key is not PEM".to_owned())?);
        let key = RsaKeyPair::from_pkcs8(&der).map_err(|_| "the service account key is not a PKCS#8 RSA key".to_owned())?;
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(TIMEOUT))
            .http_status_as_error(false)
            .build()
            .new_agent();
        Ok(Self { agent, endpoint: endpoint.to_owned(), account, key, access: None, gone: BTreeSet::new() })
    }

    fn deliver(&mut self, targets: &[(String, String)], skip: Option<&str>) {
        self.gone.retain(|token| targets.iter().any(|(_, known)| known == token));
        for (device, token) in targets {
            if Some(device.as_str()) == skip || self.gone.contains(token) {
                continue;
            }
            match self.send(token) {
                Ok(Delivery::Sent) => {}
                Ok(Delivery::Gone) => {
                    eprintln!("tesserad: {device} no longer takes pushes under its token, it is left alone until it sends a new one");
                    self.gone.insert(token.clone());
                }
                Err(error) => eprintln!("tesserad: push to {device} failed: {error}"),
            }
        }
    }

    fn send(&mut self, token: &str) -> Result<Delivery, String> {
        let access = self.access_token()?;
        let url = format!("{}/v1/projects/{}/messages:send", self.endpoint, self.account.project_id);
        let message = json!({
            "message": {
                "token": token,
                "data": { "event": "changed" },
                "android": { "priority": "NORMAL", "ttl": "3600s", "collapse_key": "changed" },
            }
        });
        let mut response = self
            .agent
            .post(&url)
            .header("Authorization", format!("Bearer {}", access.as_str()))
            .header("Content-Type", "application/json")
            .send(message.to_string())
            .map_err(|error| error.to_string())?;
        let status = response.status().as_u16();
        let body = response.body_mut().read_to_string().unwrap_or_default();
        match status {
            200 => Ok(Delivery::Sent),
            404 => Ok(Delivery::Gone),
            403 if body.contains("SENDER_ID_MISMATCH") || body.contains("SenderId mismatch") => Ok(Delivery::Gone),
            400 if body.contains("UNREGISTERED") || body.contains("not a valid FCM registration token") => Ok(Delivery::Gone),
            401 => {
                self.access = None;
                Err(format!("FCM refused the access token: {}", reason(&body)))
            }
            _ => Err(format!("FCM answered {status}: {}", reason(&body))),
        }
    }

    fn access_token(&mut self) -> Result<Zeroizing<String>, String> {
        if let Some((token, expires)) = &self.access
            && Instant::now() < *expires
        {
            return Ok(token.clone());
        }
        let assertion = self.assertion()?;
        let mut response = self
            .agent
            .post(&self.account.token_uri)
            .send_form([("grant_type", "urn:ietf:params:oauth:grant-type:jwt-bearer"), ("assertion", assertion.as_str())])
            .map_err(|error| error.to_string())?;
        let status = response.status().as_u16();
        let body = Zeroizing::new(response.body_mut().read_to_string().map_err(|error| error.to_string())?);
        if status != 200 {
            return Err(format!("Google refused the service account ({status}): {}", reason(&body)));
        }
        let reply: Value = serde_json::from_str(&body).map_err(|error| error.to_string())?;
        let token = Zeroizing::new(reply["access_token"].as_str().ok_or("Google sent no access token")?.to_owned());
        let lifetime = reply["expires_in"].as_u64().unwrap_or(TOKEN_LIFETIME);
        self.access = Some((token.clone(), Instant::now() + Duration::from_secs(lifetime.saturating_sub(60))));
        Ok(token)
    }

    fn assertion(&self) -> Result<Zeroizing<String>, String> {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_err(|error| error.to_string())?.as_secs();
        let header = URL_SAFE_NO_PAD.encode(json!({ "alg": "RS256", "typ": "JWT" }).to_string());
        let claims = URL_SAFE_NO_PAD.encode(
            json!({
                "iss": self.account.client_email,
                "scope": SCOPE,
                "aud": self.account.token_uri,
                "iat": now,
                "exp": now + TOKEN_LIFETIME,
            })
            .to_string(),
        );
        let signed = format!("{header}.{claims}");
        let mut signature = vec![0; self.key.public_modulus_len()];
        self.key
            .sign(&RSA_PKCS1_SHA256, &SystemRandom::new(), signed.as_bytes(), &mut signature)
            .map_err(|_| "cannot sign the service account assertion".to_owned())?;
        Ok(Zeroizing::new(format!("{signed}.{}", URL_SAFE_NO_PAD.encode(signature))))
    }
}

fn reason(body: &str) -> String {
    serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|reply| {
            reply["error"]["message"]
                .as_str()
                .or_else(|| reply["error_description"].as_str())
                .or_else(|| reply["error"].as_str())
                .map(str::to_owned)
        })
        .unwrap_or_else(|| body.chars().take(200).collect())
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::sync::Mutex;

    use aws_lc_rs::encoding::AsDer;
    use aws_lc_rs::rsa::KeySize;
    use aws_lc_rs::signature::{KeyPair, RSA_PKCS1_2048_8192_SHA256, UnparsedPublicKey};

    use super::*;

    struct Exchange {
        path: String,
        authorization: String,
        body: String,
    }

    fn serve(replies: Vec<(u16, &'static str)>) -> (String, Arc<Mutex<Vec<Exchange>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        std::thread::spawn(move || {
            for (status, reply) in replies {
                let (stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream);
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                let path = line.split_whitespace().nth(1).unwrap().to_owned();
                let (mut length, mut authorization) = (0, String::new());
                loop {
                    let mut header = String::new();
                    reader.read_line(&mut header).unwrap();
                    let header = header.trim_end();
                    if header.is_empty() {
                        break;
                    }
                    let (name, value) = header.split_once(": ").unwrap();
                    match name.to_ascii_lowercase().as_str() {
                        "content-length" => length = value.parse().unwrap(),
                        "authorization" => authorization = value.to_owned(),
                        _ => {}
                    }
                }
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                log.lock().unwrap().push(Exchange { path, authorization, body: String::from_utf8(body).unwrap() });
                let mut stream = reader.into_inner();
                write!(stream, "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}", reply.len()).unwrap();
            }
        });
        (address, seen)
    }

    fn account(token_uri: String) -> (Account, Vec<u8>) {
        let key = RsaKeyPair::generate(KeySize::Rsa2048).unwrap();
        let pkcs8 = AsDer::<aws_lc_rs::encoding::Pkcs8V1Der>::as_der(&key).unwrap();
        let pem = format!("-----BEGIN PRIVATE KEY-----\n{}\n-----END PRIVATE KEY-----\n", STANDARD.encode(pkcs8.as_ref()));
        let public = key.public_key().as_ref().to_vec();
        let account = Account {
            project_id: "shift".into(),
            client_email: "push@shift.iam.gserviceaccount.com".into(),
            private_key: Zeroizing::new(pem),
            token_uri,
        };
        (account, public)
    }

    fn targets() -> Vec<(String, String)> {
        vec![("phone".into(), "phone-token".into()), ("tablet".into(), "tablet-token".into())]
    }

    #[test]
    fn delivers_to_every_other_device_with_one_signed_token_and_forgets_dead_ones() {
        let (address, seen) = serve(vec![
            (200, r#"{"access_token":"granted","expires_in":3600}"#),
            (200, "{}"),
            (404, r#"{"error":{"status":"NOT_FOUND","message":"Requested entity was not found."}}"#),
            (403, r#"{"error":{"code":403,"status":"PERMISSION_DENIED","message":"SenderId mismatch"}}"#),
            (200, "{}"),
            (200, "{}"),
        ]);
        let mut targets = targets();
        targets.push(("old phone".into(), "foreign-token".into()));
        let (account, public) = account(format!("{address}/token"));
        let mut fcm = Fcm::new(account, &address).unwrap();
        fcm.deliver(&targets, None);

        let exchanges = std::mem::take(&mut *seen.lock().unwrap());
        assert_eq!(exchanges.len(), 4);
        assert_eq!(exchanges[0].path, "/token");
        let form: Vec<(String, String)> = form_urlencoded::parse(exchanges[0].body.as_bytes()).into_owned().collect();
        assert_eq!(form[0], ("grant_type".into(), "urn:ietf:params:oauth:grant-type:jwt-bearer".into()));
        let assertion = &form[1].1;
        let (signed, signature) = assertion.rsplit_once('.').unwrap();
        UnparsedPublicKey::new(&RSA_PKCS1_2048_8192_SHA256, &public)
            .verify(signed.as_bytes(), &URL_SAFE_NO_PAD.decode(signature).unwrap())
            .unwrap();
        let claims: Value = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(signed.split('.').nth(1).unwrap()).unwrap()).unwrap();
        assert_eq!(claims["scope"], SCOPE);
        assert_eq!(claims["aud"], format!("{address}/token"));
        for (exchange, token) in exchanges[1..].iter().zip(["phone-token", "tablet-token", "foreign-token"]) {
            assert_eq!(exchange.path, "/v1/projects/shift/messages:send");
            assert_eq!(exchange.authorization, "Bearer granted");
            let message: Value = serde_json::from_str(&exchange.body).unwrap();
            assert_eq!(message["message"]["token"], token);
            assert_eq!(message["message"]["android"]["priority"], "NORMAL", "a change never pulls a phone out of deep sleep");
            assert_eq!(message["message"]["data"], json!({ "event": "changed" }));
        }
        assert!(fcm.gone.contains("tablet-token") && fcm.gone.contains("foreign-token"));

        fcm.deliver(&targets, Some("phone"));
        assert!(seen.lock().unwrap().is_empty(), "the device that brought the change is not woken and dead tokens are skipped");
        fcm.deliver(&targets, None);
        let exchanges = std::mem::take(&mut *seen.lock().unwrap());
        assert_eq!(exchanges.len(), 1);
        assert_eq!(exchanges[0].authorization, "Bearer granted");
        let renewed = vec![("tablet".to_owned(), "fresh-token".to_owned())];
        fcm.deliver(&renewed, None);
        assert!(fcm.gone.is_empty(), "a new token from the same device is tried again");
    }
}
