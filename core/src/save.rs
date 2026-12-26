use zeroize::Zeroizing;

use crate::id::Id;
use crate::site::{self, Origin, base, host};

pub const EXACT: i32 = 100;
pub const PAGE: i32 = 90;
pub const LINKED: i32 = 85;
pub const SAME_SITE: i32 = 80;
pub const APP: i32 = 60;

const NOISE: &[&str] = &["com", "org", "net", "android", "app", "apps", "mobile", "client", "ru", "io", "dev", "www", "google"];

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct VerifiedApp {
    pub package: String,
    pub hosts: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Target {
    pub domain: Option<String>,
    pub package: Option<String>,
    #[serde(default)]
    pub via_app: bool,
    #[serde(default)]
    pub verified: Vec<VerifiedApp>,
    #[serde(default)]
    pub origin: Option<String>,
}

impl Target {
    pub fn url(&self) -> String {
        let mut urls = Vec::new();
        if let Some(origin) = self.origin.as_ref().filter(|origin| self.domain.is_none() || !site::origin(origin).is_some_and(|page| page.secure && page.port.is_none())) {
            urls.push(origin.clone());
        } else if let Some(domain) = &self.domain {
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
    pub group: Option<Id>,
    pub update: Option<Id>,
    pub id: Option<Id>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveMatch {
    pub entry: Option<Id>,
    pub title: Option<String>,
    pub reason: &'static str,
    pub related: usize,
    pub choice: bool,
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

pub fn site_title(domain: &str) -> String {
    let site = base(domain.strip_prefix("www.").unwrap_or(domain));
    let name = site.split('.').next().unwrap_or_default();
    let mut characters = name.chars();
    characters.next().map(|first| first.to_uppercase().chain(characters).collect()).unwrap_or_default()
}

pub fn tokens(package: &str) -> Vec<String> {
    package.to_lowercase().split('.').filter(|token| token.len() >= 2 && !NOISE.contains(token)).map(str::to_owned).collect()
}

pub fn app_token(host: &str) -> String {
    base(host).split('.').next().unwrap_or_default().to_owned()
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

fn verified_link(verified: &[VerifiedApp], packages: &[String], domain: &str) -> bool {
    packages.iter().any(|package| {
        verified
            .iter()
            .filter(|app| app.package.eq_ignore_ascii_case(package))
            .any(|app| app.hosts.iter().any(|host| crate::site::same_site(host, domain)))
    })
}

fn packages_of(urls: &[String]) -> Vec<String> {
    apps(urls).into_iter().map(|url| url.strip_prefix("androidapp://").unwrap_or(&url).to_owned()).collect()
}

fn token_link(urls: &[String], domain: &str) -> bool {
    let label = base(domain).split('.').next().unwrap_or("").to_lowercase();
    if label.chars().count() < 3 {
        return false;
    }
    packages_of(urls).iter().any(|package| tokens(package).iter().any(|token| token == &label))
}

pub fn score_urls(title: &str, urls: &[String], target: &Target) -> i32 {
    let aliases = apps(urls);
    let found = hosts(urls);
    let normal = target.domain.as_deref().map(str::to_lowercase).map(|domain| domain.strip_prefix("www.").unwrap_or(&domain).to_owned());
    let package = target.package.as_deref().map(str::to_lowercase);
    if let Some(package) = &package
        && target.domain.is_some()
        && target.via_app
        && aliases.iter().any(|alias| alias == &format!("androidapp://{package}"))
    {
        let page = normal.as_ref().filter(|page| found.iter().any(|known| known == *page));
        return if page.is_some() { EXACT + 10 } else { EXACT };
    }
    if !target.via_app
        && let Some(domain) = &normal
    {
        if found.iter().any(|known| known == domain) {
            return EXACT;
        }
        if found.iter().any(|known| base(known) == base(domain)) {
            return SAME_SITE;
        }
        if verified_link(&target.verified, &packages_of(urls), domain) {
            return LINKED;
        }
        if token_link(urls, domain) {
            return LINKED;
        }
        return 0;
    }
    let Some(package) = package else {
        return 0;
    };
    let page = normal.filter(|_| target.via_app);
    let app = format!("androidapp://{package}");
    if aliases.iter().any(|alias| alias == &app) {
        return if page.as_ref().is_some_and(|page| found.iter().any(|known| known == page)) { EXACT + 10 } else { EXACT };
    }
    let names = tokens(&package);
    let named = names.contains(&title.to_lowercase().replace(' ', ""));
    if found.iter().any(|known| names.contains(&app_token(known))) {
        APP
    } else if page.as_ref().is_some_and(|page| verified_link(&target.verified, &packages_of(urls), page)) {
        LINKED
    } else if page.as_ref().is_some_and(|page| found.iter().any(|known| known == page)) {
        PAGE
    } else if named {
        40
    } else {
        0
    }
}

pub fn score_page(urls: &[String], page: &Origin) -> i32 {
    let page_host = page.host.strip_prefix("www.").unwrap_or(&page.host);
    urls.iter()
        .map(|url| url.trim().to_lowercase())
        .filter(|url| !url.starts_with("androidapp://"))
        .map(|url| {
            let secure = match url.split_once("://").map(|(scheme, _)| scheme) {
                None | Some("https") => true,
                Some("http") => false,
                Some(_) => return 0,
            };
            let known = host(&url);
            if known.is_empty() || site::port(&url) != page.port || (secure && !page.secure) {
                return 0;
            }
            if known == page_host {
                EXACT
            } else if page.secure && !site::address(page_host) && base(&known) == base(page_host) {
                SAME_SITE
            } else {
                0
            }
        })
        .max()
        .unwrap_or(0)
}

pub fn belongs_urls(urls: &[String], target: &Target) -> bool {
    let package = target.package.as_deref().map(str::to_lowercase);
    if let Some(package) = &package
        && apps(urls).iter().any(|alias| alias == &format!("androidapp://{package}"))
        && (target.domain.is_none() || target.via_app)
    {
        return true;
    }
    let domain = target.domain.as_deref().map(str::to_lowercase).map(|domain| domain.strip_prefix("www.").unwrap_or(&domain).to_owned());
    if let Some(domain) = &domain {
        let page = target.origin.as_deref().and_then(site::origin);
        let same_port = |url: &str| page.as_ref().is_none_or(|page| site::port(url) == page.port);
        if urls.iter().any(|url| site::site(url).is_some_and(|known| known == base(domain)) && same_port(url)) {
            return true;
        }
        if verified_link(&target.verified, &packages_of(urls), domain) || ((!target.via_app || target.package.is_none()) && token_link(urls, domain)) {
            return true;
        }
        return target.via_app && package.as_ref().is_some_and(|package| apps(urls).iter().any(|alias| alias == &format!("androidapp://{package}")));
    }
    let Some(package) = package else {
        return false;
    };
    let names = tokens(&package);
    hosts(urls).iter().any(|known| names.contains(&app_token(known)))
}

pub fn score(candidate: &Candidate, target: &Target) -> i32 {
    score_urls(&candidate.title, &candidate.urls, target)
}

pub fn belongs(candidate: &Candidate, target: &Target) -> bool {
    belongs_urls(&candidate.urls, target)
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
    let name = request.username.as_deref().map(str::trim).filter(|name| !name.is_empty());
    if request.as_new {
        return SaveMatch { entry: None, title: None, reason: "the user asked for a new login", related: count, choice: false };
    }
    if let Some(id) = request.update {
        return match candidates.iter().find(|candidate| candidate.id == id) {
            Some(candidate) => SaveMatch { entry: Some(id), title: Some(candidate.title.clone()), reason: "the login picked in the sheet", related: count, choice: false },
            None => SaveMatch { entry: None, title: None, reason: "the picked login is gone", related: count, choice: false },
        };
    }
    let existing: Option<&Candidate>;
    let reason: &'static str;
    let mut choice = false;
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
        existing = match name {
            Some(name) => related
                .iter()
                .copied()
                .find(|candidate| {
                    same_username(candidate.username.as_deref(), name)
                        && (request.target.domain.is_some() || password_is(candidate, &request.password))
                })
                .or_else(|| related.iter().copied().find(|candidate| username_empty(candidate.username.as_deref()) && password_is(candidate, &request.password))),
            None => related
                .iter()
                .copied()
                .find(|candidate| password_is(candidate, &request.password))
                .or_else(|| {
                    if related.len() == 1 { related.first().copied() } else { None }
                }),
        };
        if existing.is_none() && name.is_none() && related.len() > 1 {
            choice = true;
        }
        reason = if existing.is_some() {
            "the login belongs to this target"
        } else if choice {
            "several logins of this target could take it"
        } else {
            "a new sign-up login"
        };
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
        let by_password = related.iter().copied().find(|candidate| password_is(candidate, &request.password));
        existing = by_password.or_else(|| {
            if related.len() == 1 { related.first().copied() } else { None }
        });
        if existing.is_none() && related.len() > 1 {
            choice = true;
        }
        reason = if by_password.is_some() {
            "the password matches a login of this target"
        } else if existing.is_some() {
            "it is the only login of this target"
        } else if choice {
            "several logins of this target could take it"
        } else {
            "a new login needs a username"
        };
    }
    SaveMatch { entry: existing.map(|candidate| candidate.id), title: existing.map(|candidate| candidate.title.clone()), reason, related: count, choice }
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
        Target { domain: domain.map(str::to_owned), package: package.map(str::to_owned), ..Target::default() }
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
            group: None,
            update: None,
            id: None,
        }
    }

    #[test]
    fn a_new_login_is_named_after_its_site() {
        assert_eq!(site_title("www.github.com"), "Github");
        assert_eq!(site_title("login.bbc.co.uk"), "Bbc");
        assert_eq!(site_title("über.example.de"), "Example");
        assert_eq!(site_title("ärzte.de"), "Ärzte");
        assert_eq!(site_title("localhost"), "Localhost");
    }

    #[test]
    fn a_page_gets_no_login_of_its_neighbour_under_a_public_suffix() {
        let page = |origin: &str| site::origin(origin).unwrap();
        let score = |url: &str, origin: &str| score_page(&[url.to_owned()], &page(origin));
        for suffix in ["me.uk", "co.uk", "github.io", "myshopify.com"] {
            assert_eq!(score(&format!("https://alice.{suffix}"), &format!("https://bob.{suffix}")), 0, "{suffix}");
            assert_eq!(score(&format!("https://{suffix}"), &format!("https://bob.{suffix}")), 0, "{suffix}");
            assert_eq!(score(&format!("https://alice.{suffix}"), &format!("https://admin.alice.{suffix}")), SAME_SITE, "{suffix}");
            assert_eq!(score(&format!("https://{suffix}"), &format!("https://{suffix}")), EXACT, "a login saved for the parent itself stays with it");
        }
        assert_eq!(score("https://login.example.com", "https://shop.example.com"), SAME_SITE);
        assert_eq!(score("https://192.168.1.1", "https://192.168.1.2"), 0);
        assert_eq!(score("http://intranet", "http://intranet"), EXACT);
        assert_eq!(score("http://localhost:3000", "http://localhost:3000"), EXACT);
        let bob = target(Some("bob.myshopify.com"), None);
        assert!(!belongs(&login(1, "Alice", None, &["https://alice.myshopify.com"], "a"), &bob), "a save for one shop never lands in another");
        assert_eq!(site_title("alice.myshopify.com"), "Alice");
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
        assert!(crate::site::address("192.168.1.1:80"));
        assert!(crate::site::address("[::1]:80"));
        assert!(!crate::site::address("dead.beef"));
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
        let entries = [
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
        assert_eq!((fresh.entry, fresh.reason), (None, "a new login needs a username"));
    }

    #[test]
    fn a_target_knows_the_address_of_a_new_login() {
        assert_eq!(target(Some("www.github.com"), None).url(), "https://github.com");
        assert_eq!(target(None, Some("org.telegram.messenger")).url(), "androidapp://org.telegram.messenger");
        let local = Target { origin: Some("http://127.0.0.1:8770".into()), ..target(Some("127.0.0.1"), None) };
        assert_eq!(local.url(), "http://127.0.0.1:8770", "a page without TLS or on its own port keeps its exact origin");
        let mut webview = target(Some("accounts.google.com"), Some("com.factorialhr.factorialapp"));
        webview.via_app = true;
        assert_eq!(webview.url(), "https://accounts.google.com\nandroidapp://com.factorialhr.factorialapp");
    }
    #[test]
    fn verified_web_domains_link_an_app_login_to_the_page() {
        let trello = login(9, "Trello", Some("me@example.com"), &["androidapp://com.trello"], "t");
        let bare = target(Some("id.atlassian.com"), None);
        assert_eq!(score(&trello, &bare), 0);
        let mut linked = target(Some("id.atlassian.com"), None);
        linked.verified = vec![VerifiedApp { package: "com.trello".into(), hosts: vec!["atlassian.com".into()] }];
        assert_eq!(score(&trello, &linked), LINKED);
        assert!(belongs(&trello, &linked));
        let wrong = VerifiedApp { package: "com.trello".into(), hosts: vec!["trello.com".into()] };
        let mut page = target(Some("id.atlassian.com"), None);
        page.verified = vec![wrong];
        assert_eq!(score(&trello, &page), 0);
        let other = target(Some("example.com"), None);
        let mut linked = other.clone();
        linked.verified = vec![VerifiedApp { package: "com.trello".into(), hosts: vec!["atlassian.com".into()] }];
        assert_eq!(score(&trello, &linked), 0);
        assert!(!belongs(&trello, &linked));
        assert!(score(&trello, &other) == 0);
    }

    #[test]
    fn a_via_app_page_prefers_the_saved_login_of_the_app_and_links_other_app_login() {
        let app = login(10, "Trello", Some("me@example.com"), &["androidapp://com.trello"], "t");
        let mut page = target(Some("id.atlassian.com"), Some("com.trello"));
        page.via_app = true;
        page.verified = vec![VerifiedApp { package: "com.trello".into(), hosts: vec!["atlassian.com".into()] }];
        assert_eq!(score(&app, &page), EXACT);
        assert!(belongs(&app, &page));
        let other = login(11, "Atlassian", Some("me@example.com"), &["androidapp://com.atlassian.app"], "t");
        assert_eq!(score(&other, &page), 0);
        let mut verified = page.clone();
        verified.verified.push(VerifiedApp { package: "com.atlassian.app".into(), hosts: vec!["atlassian.com".into()] });
        assert_eq!(score(&other, &verified), LINKED);
        assert!(belongs(&other, &verified));
    }

    #[test]
    fn an_app_saved_login_links_to_its_web_reset_page_by_verified_host_or_name() {
        let ostrovok = login(20, "Ostrovok", Some("me@example.com"), &["androidapp://ru.ostrovok.android"], "old");
        let web = target(Some("ostrovok.ru"), None);
        assert_eq!(score(&ostrovok, &web), LINKED);
        assert!(belongs(&ostrovok, &web));
        let mut checked = web.clone();
        checked.verified = vec![VerifiedApp { package: "ru.ostrovok.android".into(), hosts: vec!["ostrovok.ru".into()] }];
        assert_eq!(score(&ostrovok, &checked), LINKED);
        assert!(belongs(&ostrovok, &checked));
        let unrelated = login(21, "Shop", Some("me@example.com"), &["androidapp://com.other.shop"], "old");
        assert!(!belongs(&unrelated, &target(Some("ostrovok.ru"), None)));
    }

    #[test]
    fn a_signup_shaped_password_reset_updates_the_existing_login() {
        let entries = vec![login(1, "Tumblr", Some("me@example.com"), &["androidapp://com.tumblr"], "old")];
        let web = target(Some("www.tumblr.com"), None);
        let mut named = request(web.clone(), "Tumblr", Some("ME@example.com"), "new");
        named.signup = true;
        assert_eq!(match_save(&entries, &named).entry, Some(Id([1; 16])));
        let mut nameless = request(web.clone(), "Tumblr", None, "new");
        nameless.signup = true;
        assert_eq!(match_save(&entries, &nameless).entry, Some(Id([1; 16])));
        let mut second = request(web, "Tumblr", Some("other@example.com"), "new");
        second.signup = true;
        assert_eq!(match_save(&entries, &second).entry, None, "a second account stays a new login");
    }

    #[test]
    fn a_reset_with_the_same_username_updates_the_existing_login() {
        let entries = vec![login(1, "Ostrovok", Some("me@example.com"), &["androidapp://ru.ostrovok.android"], "old")];
        let reset = request(target(Some("ostrovok.ru"), None), "Ostrovok", Some("ME@example.com"), "new");
        let found = match_save(&entries, &reset);
        assert_eq!(found.entry, Some(Id([1; 16])));
        let second = request(target(Some("ostrovok.ru"), None), "Ostrovok", Some("other@example.com"), "new");
        assert_eq!(match_save(&entries, &second).entry, None);
        let alone = request(target(Some("ostrovok.ru"), None), "Ostrovok", None, "new");
        assert_eq!(match_save(&entries, &alone).entry, Some(Id([1; 16])));
    }

    #[test]
    fn a_password_only_reset_updates_the_only_login_and_asks_when_there_are_several() {
        let atlas = login(1, "Atlassian", Some("me@example.com"), &["https://id.atlassian.com"], "old");
        let second = login(2, "Atlassian work", Some("work@example.com"), &["https://id.atlassian.com"], "other");
        let reset = request(target(Some("id.atlassian.com"), None), "Atlassian", None, "new");
        let found = match_save(std::slice::from_ref(&atlas), &reset);
        assert_eq!(found.entry, Some(Id([1; 16])));
        assert_eq!(found.reason, "it is the only login of this target");
        assert!(!found.choice);
        let found = match_save(&[atlas.clone(), second.clone()], &reset);
        assert_eq!(found.entry, None);
        assert_eq!(found.related, 2);
        assert_eq!(found.reason, "several logins of this target could take it");
        assert!(found.choice);
        let found = match_save(&[], &reset);
        assert_eq!(found.entry, None);
        assert!(!found.choice);
        assert_eq!(found.reason, "a new login needs a username");
        let mut signup = reset.clone();
        signup.signup = true;
        let found = match_save(std::slice::from_ref(&atlas), &signup);
        assert_eq!(found.entry, Some(Id([1; 16])), "a password-only reset is never a new account");
        assert!(match_save(&[atlas, second], &signup).choice);
    }

    #[test]
    fn a_page_gets_only_the_logins_of_its_own_origin() {
        let page = |text: &str| crate::site::origin(text).expect("an origin");
        let urls = |list: &[&str]| list.iter().map(|url| url.to_string()).collect::<Vec<_>>();
        let github = urls(&["https://github.com/login", "androidapp://com.github.android"]);
        assert_eq!(score_page(&github, &page("https://github.com")), EXACT);
        assert_eq!(score_page(&github, &page("https://www.github.com")), EXACT);
        assert_eq!(score_page(&github, &page("https://gist.github.com")), SAME_SITE);
        assert_eq!(score_page(&urls(&["github.com"]), &page("https://github.com")), EXACT);
        assert_eq!(score_page(&urls(&["https://WWW.GitHub.com"]), &page("https://github.com")), EXACT);
        for other in ["https://evil-github.com", "https://github.com.evil.net", "https://github.io", "https://alice.github.io", "https://github.co"] {
            assert_eq!(score_page(&github, &page(other)), 0, "{other}");
        }
        let pages = urls(&["https://alice.github.io"]);
        assert_eq!(score_page(&pages, &page("https://blog.alice.github.io")), SAME_SITE);
        assert_eq!(score_page(&pages, &page("https://bob.github.io")), 0);
        assert_eq!(score_page(&urls(&["androidapp://com.github.android"]), &page("https://github.com")), 0, "an app link is no proof of owning the site");
        assert_eq!(score_page(&urls(&["ftp://github.com"]), &page("https://github.com")), 0);
        assert_eq!(score_page(&[], &page("https://github.com")), 0);
    }

    #[test]
    fn a_page_without_tls_gets_only_logins_saved_for_that_exact_http_address() {
        let page = |text: &str| crate::site::origin(text).expect("an origin");
        let urls = |list: &[&str]| list.iter().map(|url| url.to_string()).collect::<Vec<_>>();
        assert_eq!(score_page(&urls(&["https://bank.com"]), &page("http://bank.com")), 0);
        assert_eq!(score_page(&urls(&["bank.com"]), &page("http://bank.com")), 0);
        assert_eq!(score_page(&urls(&["http://bank.com"]), &page("http://bank.com")), EXACT);
        assert_eq!(score_page(&urls(&["http://www.bank.com"]), &page("http://login.bank.com")), 0);
        assert_eq!(score_page(&urls(&["http://bank.com"]), &page("https://bank.com")), EXACT);
        assert_eq!(score_page(&urls(&["http://192.168.1.1"]), &page("http://192.168.1.1")), EXACT);
        assert_eq!(score_page(&urls(&["http://192.168.1.1"]), &page("http://192.168.1.2")), 0);
        assert_eq!(score_page(&urls(&["http://[::1]:8080/"]), &page("http://[::1]:8080")), EXACT);
    }

    #[test]
    fn a_page_on_another_port_is_another_origin() {
        let page = |text: &str| crate::site::origin(text).expect("an origin");
        let urls = |list: &[&str]| list.iter().map(|url| url.to_string()).collect::<Vec<_>>();
        assert_eq!(score_page(&urls(&["https://example.com:8443/login"]), &page("https://example.com:8443")), EXACT);
        assert_eq!(score_page(&urls(&["example.com:8443"]), &page("https://example.com:8443")), EXACT);
        assert_eq!(score_page(&urls(&["https://example.com:8443"]), &page("https://example.com")), 0);
        assert_eq!(score_page(&urls(&["https://example.com"]), &page("https://example.com:8443")), 0);
        assert_eq!(score_page(&urls(&["https://example.com:443"]), &page("https://example.com")), EXACT);
        assert_eq!(score_page(&urls(&["http://127.0.0.1:8000"]), &page("http://127.0.0.1:8001")), 0);
        assert_eq!(score_page(&urls(&["https://example.com:8443", "https://example.com"]), &page("https://example.com")), EXACT);
    }
}
