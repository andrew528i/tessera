use zeroize::Zeroizing;

use crate::id::Id;

pub const EXACT: i32 = 100;
pub const PAGE: i32 = 90;
pub const SAME_SITE: i32 = 80;
pub const APP: i32 = 60;

const SECOND_LEVEL: &[&str] = &["co", "com", "org", "net", "gov", "ac", "edu", "or", "ne", "go"];
const SHARED_HOSTING: &[&str] = &[
    "github.io", "gitlab.io", "vercel.app", "netlify.app", "pages.dev", "herokuapp.com", "blogspot.com", "web.app",
    "firebaseapp.com", "azurewebsites.net", "cloudfront.net", "appspot.com", "onrender.com", "fly.dev", "notion.site",
    "surge.sh", "glitch.me",
];
const NOISE: &[&str] = &["com", "org", "net", "android", "app", "apps", "mobile", "client", "ru", "io", "dev", "www", "google"];

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Target {
    pub domain: Option<String>,
    pub package: Option<String>,
    #[serde(default)]
    pub via_app: bool,
}

impl Target {
    pub fn url(&self) -> String {
        let mut urls = Vec::new();
        if let Some(domain) = &self.domain {
            urls.push(format!("https://{}", domain.strip_prefix("www.").unwrap_or(domain)));
        }
        if let Some(package) = &self.package
            && (self.domain.is_none() || self.via_app)
        {
            urls.push(format!("androidapp://{package}"));
        }
        urls.join("\n")
    }
}

#[derive(Clone, Debug)]
pub struct Candidate {
    pub id: Id,
    pub title: String,
    pub username: Option<String>,
    pub urls: Vec<String>,
    pub used: Option<u64>,
    pub password: Option<Zeroizing<String>>,
}

#[derive(Clone, Debug)]
pub struct SaveRequest {
    pub target: Target,
    pub title: String,
    pub username: Option<String>,
    pub password: Zeroizing<String>,
    pub current: Option<Zeroizing<String>>,
    pub signup: bool,
    pub changing: bool,
    pub picked: Option<Id>,
    pub as_new: bool,
    pub id: Option<Id>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveMatch {
    pub entry: Option<Id>,
    pub title: Option<String>,
    pub reason: &'static str,
    pub related: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveOutcome {
    Created { id: Id, title: String },
    UpdatedPassword { id: Id, title: String },
    AddedLogin { id: Id, title: String },
    AlreadyHasPassword { id: Id, title: String },
}

impl SaveOutcome {
    pub fn id(&self) -> Id {
        match self {
            Self::Created { id, .. } | Self::UpdatedPassword { id, .. } | Self::AddedLogin { id, .. } | Self::AlreadyHasPassword { id, .. } => *id,
        }
    }

    pub fn title(&self) -> &str {
        match self {
            Self::Created { title, .. } | Self::UpdatedPassword { title, .. } | Self::AddedLogin { title, .. } | Self::AlreadyHasPassword { title, .. } => title,
        }
    }

    pub fn created(&self) -> bool {
        matches!(self, Self::Created { .. })
    }
}

pub fn is_address(host: &str) -> bool {
    let bare = match host.rsplit_once(':') {
        Some((head, port)) if !port.is_empty() && port.chars().all(|character| character.is_ascii_digit()) && !head.ends_with(']') => head,
        Some((head, port)) if !port.is_empty() && port.chars().all(|character| character.is_ascii_digit()) && head.starts_with('[') && host.contains("]:") => &host[..host.rfind(']').map_or(host.len(), |index| index + 1)],
        _ => host,
    };
    if !bare.is_empty() && bare.chars().all(|character| character.is_ascii_digit() || character == '.') {
        return true;
    }
    let inner = bare.strip_prefix('[').and_then(|rest| rest.strip_suffix(']')).unwrap_or(bare);
    !inner.is_empty() && inner.chars().all(|character| character.is_ascii_hexdigit() || character == ':')
}

pub fn base(host: &str) -> String {
    if is_address(host) {
        return host.to_owned();
    }
    let lowercase = host.to_lowercase();
    let labels: Vec<&str> = lowercase.trim_matches('.').split('.').filter(|label| !label.is_empty()).collect();
    if labels.len() <= 2 {
        return labels.join(".");
    }
    let suffix = labels[labels.len() - 2..].join(".");
    let keep = if SHARED_HOSTING.contains(&suffix.as_str()) {
        3
    } else if labels.last().is_some_and(|last| last.len() == 2) && SECOND_LEVEL.contains(&labels[labels.len() - 2]) {
        3
    } else {
        2
    };
    labels[labels.len().saturating_sub(keep)..].join(".")
}

pub fn tokens(package: &str) -> Vec<String> {
    package.to_lowercase().split('.').filter(|token| token.len() >= 2 && !NOISE.contains(token)).map(str::to_owned).collect()
}

pub fn app_token(host: &str) -> String {
    base(host).split('.').next().unwrap_or_default().to_owned()
}

pub fn host(url: &str) -> String {
    let lowercase = url.trim().to_lowercase();
    let without_scheme = match lowercase.find("://") {
        Some(index) => &lowercase[index + 3..],
        None => lowercase.as_str(),
    };
    let host = without_scheme
        .split(['/', '?', ':'])
        .next()
        .unwrap_or_default();
    host.strip_prefix("www.").unwrap_or(host).to_owned()
}

fn hosts(urls: &[String]) -> Vec<String> {
    urls.iter()
        .map(|url| url.trim().to_lowercase())
        .filter(|url| !url.starts_with("androidapp://"))
        .map(|url| host(&url))
        .filter(|host| !host.is_empty())
        .collect()
}

fn apps(urls: &[String]) -> Vec<String> {
    urls.iter().map(|url| url.trim().to_lowercase()).filter(|url| url.starts_with("androidapp://")).collect()
}

pub fn score(candidate: &Candidate, target: &Target) -> i32 {
    let aliases = apps(&candidate.urls);
    let found = hosts(&candidate.urls);
    let domain = target.domain.as_deref().map(|domain| domain.to_lowercase()).map(|domain| domain.strip_prefix("www.").unwrap_or(&domain).to_owned()).filter(|_| !target.via_app);
    if let Some(domain) = domain {
        if found.iter().any(|known| known == &domain) {
            return EXACT;
        }
        if found.iter().any(|known| base(known) == base(&domain)) {
            return SAME_SITE;
        }
        return 0;
    }
    let Some(package) = target.package.as_deref().map(str::to_lowercase) else {
        return 0;
    };
    let page = target.domain.as_deref().map(str::to_lowercase).map(|domain| domain.strip_prefix("www.").unwrap_or(&domain).to_owned()).filter(|_| target.via_app);
    let app = format!("androidapp://{package}");
    if aliases.iter().any(|alias| alias == &app) {
        return if page.as_ref().is_some_and(|page| found.iter().any(|known| known == page)) { EXACT + 10 } else { EXACT };
    }
    let names = tokens(&package);
    let named = names.contains(&candidate.title.to_lowercase().replace(' ', ""));
    if found.iter().any(|known| names.contains(&app_token(known))) {
        APP
    } else if page.as_ref().is_some_and(|page| found.iter().any(|known| known == page)) {
        PAGE
    } else if named {
        40
    } else {
        0
    }
}

pub fn belongs(candidate: &Candidate, target: &Target) -> bool {
    let package = target.package.as_deref().map(str::to_lowercase);
    if let Some(package) = &package
        && apps(&candidate.urls).iter().any(|alias| alias == &format!("androidapp://{package}"))
    {
        return true;
    }
    let domain = target.domain.as_deref().map(str::to_lowercase).map(|domain| domain.strip_prefix("www.").unwrap_or(&domain).to_owned());
    if let Some(domain) = &domain {
        return hosts(&candidate.urls).iter().any(|known| base(known) == base(domain));
    }
    let Some(package) = package else {
        return false;
    };
    let names = tokens(&package);
    hosts(&candidate.urls).iter().any(|known| names.contains(&app_token(known)))
}

pub fn rank<'a>(candidates: &'a [Candidate], target: &Target) -> Vec<&'a Candidate> {
    let mut scored: Vec<(i32, &Candidate)> = candidates.iter().map(|candidate| (score(candidate, target), candidate)).filter(|(score, _)| *score > 0).collect();
    scored.sort_by(|(left_score, left), (right_score, right)| {
        right_score
            .cmp(left_score)
            .then_with(|| (right.used.unwrap_or(0)).cmp(&left.used.unwrap_or(0)))
            .then_with(|| left.title.to_lowercase().cmp(&right.title.to_lowercase()))
            .then_with(|| left.id.cmp(&right.id))
    });
    scored.into_iter().map(|(_, candidate)| candidate).collect()
}

fn same_username(existing: Option<&str>, name: &str) -> bool {
    existing.is_some_and(|existing| existing.eq_ignore_ascii_case(name))
}

fn username_empty(existing: Option<&str>) -> bool {
    existing.is_none_or(str::is_empty)
}

fn password_is(candidate: &Candidate, password: &str) -> bool {
    candidate.password.as_deref().is_some_and(|stored| stored.as_str() == password)
}

fn current_of(current: &Option<Zeroizing<String>>) -> Option<&str> {
    current.as_deref().map(|value| value.as_str())
}

pub fn match_save(candidates: &[Candidate], request: &SaveRequest) -> SaveMatch {
    let related: Vec<&Candidate> = rank(candidates, &request.target).into_iter().filter(|candidate| belongs(candidate, &request.target)).collect();
    let count = related.len();
    let name = request.username.as_deref();
    if request.as_new {
        return SaveMatch { entry: None, title: None, reason: "the user asked for a new login", related: count };
    }
    let existing: Option<&Candidate>;
    let reason: &'static str;
    if request.changing {
        let current = current_of(&request.current);
        existing = related
            .iter()
            .copied()
            .find(|candidate| current.is_some() && password_is(candidate, current.unwrap_or("")) && name.is_some_and(|name| same_username(candidate.username.as_deref(), name)))
            .or_else(|| related.iter().copied().find(|candidate| current.is_some() && password_is(candidate, current.unwrap_or(""))))
            .or_else(|| related.iter().copied().find(|candidate| current.is_none() && request.picked == Some(candidate.id)));
        reason = if existing.is_none() {
            "no login of this target has the current password"
        } else if current.is_some() {
            "the current password is stored in it"
        } else {
            "it is the login picked for the change form"
        };
    } else if request.signup {
        existing = related
            .iter()
            .copied()
            .find(|candidate| username_empty(candidate.username.as_deref()) && password_is(candidate, &request.password))
            .or_else(|| {
                related.iter().copied().find(|candidate| {
                    name.is_some_and(|name| same_username(candidate.username.as_deref(), name)) && password_is(candidate, &request.password)
                })
            });
        reason = if existing.is_some() { "the same new password is already there" } else { "a new sign-up login" };
    } else if current_of(&request.current).is_some_and(|current| current != request.password.as_str()) {
        let current = current_of(&request.current).unwrap_or("");
        existing = related.iter().copied().find(|candidate| password_is(candidate, current));
        reason = if existing.is_some() { "the current password is stored in it" } else { "no login of this target has the current password" };
    } else if let Some(name) = name {
        existing = related
            .iter()
            .copied()
            .find(|candidate| same_username(candidate.username.as_deref(), name))
            .or_else(|| related.iter().copied().find(|candidate| username_empty(candidate.username.as_deref()) && password_is(candidate, &request.password)));
        reason = if existing.is_some() { "the login belongs to this target" } else { "a new login" };
    } else {
        existing = related.iter().copied().find(|candidate| password_is(candidate, &request.password));
        reason = if existing.is_some() { "the password matches a login of this target" } else { "a new login" };
    }
    SaveMatch { entry: existing.map(|candidate| candidate.id), title: existing.map(|candidate| candidate.title.clone()), reason, related: count }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn login(id: u8, title: &str, username: Option<&str>, urls: &[&str], password: &str) -> Candidate {
        Candidate {
            id: Id([id; 16]),
            title: title.to_owned(),
            username: username.map(str::to_owned),
            urls: urls.iter().map(|url| url.to_string()).collect(),
            used: None,
            password: Some(Zeroizing::new(password.to_owned())),
        }
    }

    fn target(domain: Option<&str>, package: Option<&str>) -> Target {
        Target { domain: domain.map(str::to_owned), package: package.map(str::to_owned), via_app: false }
    }

    fn request(target: Target, title: &str, username: Option<&str>, password: &str) -> SaveRequest {
        SaveRequest {
            target,
            title: title.to_owned(),
            username: username.map(str::to_owned),
            password: Zeroizing::new(password.to_owned()),
            current: None,
            signup: false,
            changing: false,
            picked: None,
            as_new: false,
            id: None,
        }
    }

    #[test]
    fn hosts_reduce_to_the_registrable_site() {
        assert_eq!(base("github.com"), "github.com");
        assert_eq!(base("gist.github.com"), "github.com");
        assert_eq!(base("account.bbc.co.uk"), "bbc.co.uk");
        assert_eq!(base("alice.github.io"), "alice.github.io");
        assert_eq!(base("blog.alice.github.io"), "alice.github.io");
        assert_eq!(base("www.gosuslugi.ru"), "gosuslugi.ru");
        assert_eq!(host("https://WWW.GitHub.com/path?x=1"), "github.com");
        assert!(is_address("192.168.1.1:80"));
        assert!(is_address("[::1]:80"));
        assert!(!is_address("dead.beef"));
    }

    #[test]
    fn logins_match_only_their_site_or_app() {
        let gmail = login(1, "Gmail", Some("me@gmail.com"), &["https://mail.google.com"], "g");
        let bitwarden = login(2, "Bitwarden", None, &["https://vault.bitwarden.com"], "b");
        let keeper = target(None, Some("com.callpod.android_apps.keeper"));
        assert!(!belongs(&gmail, &keeper));
        let app = target(None, Some("com.x8bit.bitwarden"));
        assert!(belongs(&bitwarden, &app));
        assert_eq!(rank(&[gmail.clone(), bitwarden.clone()], &app).iter().map(|candidate| candidate.title.as_str()).collect::<Vec<_>>(), ["Bitwarden"]);
        assert!(belongs(&login(3, "Google", None, &["https://google.com"], "g"), &target(Some("accounts.google.com"), None)));
        assert!(belongs(&login(4, "Saved", None, &["https://www.example.com"], "g"), &target(Some("example.com"), None)));
        assert!(!belongs(&login(5, "Example", None, &["https://example.com"], "g"), &target(Some("evil-example.com"), None)));
        assert!(!belongs(&login(6, "Alice", None, &["https://alice.github.io"], "g"), &target(Some("bob.github.io"), None)));
        assert!(belongs(&login(7, "Keeper", None, &["androidapp://com.callpod.android_apps.keeper"], "g"), &keeper));
        assert!(belongs(&login(8, "Github", None, &["https://github.com"], "g"), &target(None, Some("com.github.android"))));
    }

    #[test]
    fn ranking_prefers_exact_hosts_and_used_logins() {
        let entries = vec![
            login(1, "GitHub", None, &["https://github.com"], "g"),
            login(2, "Work GitHub", None, &["https://github.com"], "g"),
            login(3, "GitHub Enterprise", None, &["https://git.corp.example.com"], "g"),
            login(4, "Note", None, &["https://github.com"], "g"),
        ];
        let mut work = entries[1].clone();
        work.used = Some(5);
        let vault = vec![entries[0].clone(), work, entries[2].clone(), entries[3].clone()];
        let names: Vec<&str> = rank(&vault, &target(Some("github.com"), None)).iter().map(|candidate| candidate.title.as_str()).collect();
        assert_eq!(names, ["Work GitHub", "GitHub", "Note"]);
        assert_eq!(rank(&vault, &target(Some("gist.github.com"), None)).len(), 3);
        assert!(rank(&vault, &target(Some("evil-github.com"), None)).is_empty());
    }

    #[test]
    fn the_save_match_follows_username_password_and_target() {
        let entries = vec![
            login(1, "Shop", Some("me@example.com"), &["https://shop.example"], "old"),
            login(2, "Other", Some("me@other.example"), &["https://other.example"], "other"),
        ];
        let found = match_save(&entries, &request(target(Some("shop.example"), None), "Shop", Some("ME@example.com"), "new"));
        assert_eq!(found.entry, Some(Id([1; 16])));
        assert_eq!(found.reason, "the login belongs to this target");
        let found = match_save(&entries, &request(target(Some("shop.example"), None), "Shop", None, "old"));
        assert_eq!(found.entry, Some(Id([1; 16])), "the password matches a login of this target");
        let found = match_save(&entries, &request(target(Some("shop.example"), None), "Shop", Some("me@example.com"), "brand-new"));
        assert_eq!(found.entry, Some(Id([1; 16])));
        let mut fresh = request(target(Some("shop.example"), None), "Shop", None, "brand-new");
        fresh.as_new = true;
        assert_eq!(match_save(&entries, &fresh).entry, None);
        let mut changing = request(target(Some("shop.example"), None), "Shop", Some("me@example.com"), "new");
        changing.changing = true;
        changing.current = Some(Zeroizing::new("old".to_owned()));
        assert_eq!(match_save(&entries, &changing).entry, Some(Id([1; 16])));
        let mut signup = request(target(Some("shop.example"), None), "Shop", Some("ME@example.com"), "old");
        signup.signup = true;
        assert_eq!(match_save(&entries, &signup).entry, Some(Id([1; 16])));
        let fresh = match_save(&entries, &request(target(Some("new.example"), None), "New", None, "p"));
        assert_eq!((fresh.entry, fresh.reason), (None, "a new login"));
    }

    #[test]
    fn a_target_knows_the_address_of_a_new_login() {
        assert_eq!(target(Some("www.github.com"), None).url(), "https://github.com");
        assert_eq!(target(None, Some("org.telegram.messenger")).url(), "androidapp://org.telegram.messenger");
        let mut webview = target(Some("accounts.google.com"), Some("com.factorialhr.factorialapp"));
        webview.via_app = true;
        assert_eq!(webview.url(), "https://accounts.google.com\nandroidapp://com.factorialhr.factorialapp");
    }
}
