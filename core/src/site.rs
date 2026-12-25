const MAX_HOST: usize = 253;

const SECOND_LEVEL: [&str; 10] = ["co", "com", "org", "net", "gov", "ac", "edu", "or", "ne", "go"];

const UNLISTED: [&str; 1] = ["glitch.me"];

fn shared(domain: &str) -> bool {
    UNLISTED.contains(&domain) || domain.split_once('.').is_some_and(|(label, country)| country.len() == 2 && SECOND_LEVEL.contains(&label))
}

pub fn base(host: &str) -> String {
    if address(host) {
        return host.to_owned();
    }
    let lower = host.to_lowercase();
    let name = lower.split('.').filter(|label| !label.is_empty()).collect::<Vec<_>>().join(".");
    let domain = psl::domain_str(&name).unwrap_or(&name);
    if !shared(domain) {
        return domain.to_owned();
    }
    let owner = name.strip_suffix(domain).and_then(|rest| rest.trim_end_matches('.').rsplit('.').next()).filter(|label| !label.is_empty());
    owner.map_or_else(|| domain.to_owned(), |label| format!("{label}.{domain}"))
}

pub fn host(url: &str) -> String {
    let url = url.trim().to_lowercase();
    let rest = url.split_once("://").map_or(url.as_str(), |(_, rest)| rest);
    let authority = rest.split(['/', '?', '#', '\\']).next().unwrap_or("");
    let authority = authority.rsplit_once('@').map_or(authority, |(_, authority)| authority);
    let host = if let Some(rest) = authority.strip_prefix('[') {
        match rest.split_once(']') {
            Some((inside, after)) if after.is_empty() || after.strip_prefix(':').is_some_and(|port| port.chars().all(|character| character.is_ascii_digit())) => inside,
            _ => "",
        }
    } else if authority.contains('[') || authority.contains(']') {
        ""
    } else {
        match authority.split_once(':') {
            Some((host, port)) if host.contains(':') || !port.chars().all(|character| character.is_ascii_digit()) => "",
            Some((host, _)) => host,
            None => authority,
        }
    };
    let host = host.strip_prefix("www.").unwrap_or(host);
    host.to_owned()
}

pub fn site(url: &str) -> Option<String> {
    let trimmed = url.trim();
    if trimmed.to_lowercase().starts_with("androidapp://") {
        return None;
    }
    let host = host(trimmed);
    (!host.is_empty()).then(|| base(&host))
}

pub fn app(url: &str) -> Option<String> {
    let trimmed = url.trim().to_lowercase();
    trimmed.strip_prefix("androidapp://").map(str::trim).filter(|package| !package.is_empty()).map(str::to_owned)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Origin {
    pub secure: bool,
    pub host: String,
    pub port: Option<u16>,
}

pub fn origin(text: &str) -> Option<Origin> {
    let (secure, authority) = match text.split_once("://")? {
        ("https", authority) => (true, authority),
        ("http", authority) => (false, authority),
        _ => return None,
    };
    let (host, port) = if let Some(rest) = authority.strip_prefix('[') {
        let (inside, after) = rest.split_once(']')?;
        if inside.is_empty() || !inside.chars().all(|character| matches!(character, '0'..='9' | 'a'..='f' | ':' | '.')) {
            return None;
        }
        (inside, after)
    } else {
        let (host, after) = authority.find(':').map_or((authority, ""), |at| authority.split_at(at));
        let labels_ok = host.split('.').all(|label| {
            !label.is_empty() && label.len() <= 63 && !label.starts_with('-') && !label.ends_with('-')
                && label.chars().all(|character| character.is_ascii_lowercase() || character.is_ascii_digit() || character == '-')
        });
        if host.is_empty() || host.len() > MAX_HOST || !labels_ok {
            return None;
        }
        (host, after)
    };
    let port = match port.strip_prefix(':') {
        None if port.is_empty() => None,
        Some(digits) if (1..=5).contains(&digits.len()) && !digits.starts_with('0') && digits.chars().all(|character| character.is_ascii_digit()) => {
            let number: u16 = digits.parse().ok()?;
            (number != default_port(secure)).then_some(number)
        }
        _ => return None,
    };
    Some(Origin { secure, host: host.to_owned(), port })
}

pub fn port(url: &str) -> Option<u16> {
    let url = url.trim().to_lowercase();
    let (scheme, rest) = url.split_once("://").unwrap_or(("", &url));
    let authority = rest.split(['/', '?', '#', '\\']).next().unwrap_or("");
    let authority = authority.rsplit_once('@').map_or(authority, |(_, authority)| authority);
    let digits = match authority.strip_prefix('[') {
        Some(rest) => rest.split_once("]:")?.1,
        None => authority.split_once(':')?.1,
    };
    if !digits.chars().all(|character| character.is_ascii_digit()) {
        return None;
    }
    let number: u16 = digits.parse().ok()?;
    let secure = match scheme {
        "http" => false,
        "" | "https" => true,
        _ => return Some(number),
    };
    (number != default_port(secure)).then_some(number)
}

fn default_port(secure: bool) -> u16 {
    if secure { 443 } else { 80 }
}

pub fn same_site(left: &str, right: &str) -> bool {
    base(left) == base(right)
}

pub fn address(host: &str) -> bool {
    numeric(host) || hex(host)
}

fn numeric(host: &str) -> bool {
    let body = match host.split_once(':') {
        Some((body, port)) => {
            if port.is_empty() || !port.chars().all(|character| character.is_ascii_digit()) {
                return false;
            }
            body
        }
        None => host,
    };
    !body.is_empty() && body.chars().all(|character| character.is_ascii_digit() || character == '.')
}

fn hex(host: &str) -> bool {
    let (body, after) = if let Some(rest) = host.strip_prefix('[') {
        match rest.split_once(']') {
            Some((body, after)) => (body, after),
            None => return false,
        }
    } else {
        if host.contains(']') {
            return false;
        }
        (host, "")
    };
    let port_ok = after.is_empty()
        || after.strip_prefix(':').is_some_and(|digits| !digits.is_empty() && digits.chars().all(|character| character.is_ascii_digit()));
    port_ok && !body.is_empty() && body.chars().all(|character| character.is_ascii_hexdigit() || character == ':')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_subdomain_belongs_to_the_same_registrable_site() {
        assert!(same_site("gist.github.com", "github.com"));
        assert!(same_site("esia.gosuslugi.ru", "www.gosuslugi.ru"));
        assert!(same_site("www.bbc.co.uk", "account.bbc.co.uk"));
        assert!(!same_site("evil-github.com", "github.com"));
        assert!(!same_site("co.uk", "github.com"));
        assert!(same_site("e.mail.ru", "mail.ru"));
        assert!(!same_site("e.mail.ru", "mail.com"));
    }

    #[test]
    fn subdomains_of_a_site_belong_to_it() {
        assert!(same_site("accounts.google.com", "google.com"));
        assert!(same_site("login.live.com", "live.com"));
        assert!(same_site("id.atlassian.com", "atlassian.com"));
        assert!(same_site("mail.google.com", "google.com"));
        assert!(same_site("a.b.example.com", "c.d.example.com"));
    }

    #[test]
    fn www_is_the_same_site_on_both_sides() {
        assert!(same_site("www.example.com", "example.com"));
        assert!(same_site("example.com", "www.example.com"));
        assert!(same_site("www.example.com", "www.example.com"));
        assert!(same_site("app.example.com", "www.example.com"));
    }

    #[test]
    fn another_site_is_not_the_same() {
        assert!(!same_site("example.com", "evil-example.com"));
        assert!(!same_site("example.com", "example.org"));
        assert!(!same_site("example.com", "example.co.uk"));
        assert!(!same_site("mail.ru", "mail.com"));
    }

    #[test]
    fn two_sites_on_the_same_shared_host_are_different() {
        assert!(same_site("alice.github.io", "alice.github.io"));
        assert!(same_site("blog.alice.github.io", "alice.github.io"));
        assert!(!same_site("bob.github.io", "alice.github.io"));
        assert_eq!(base("blog.alice.github.io"), "alice.github.io");
        assert_eq!(base("bob.gitlab.io"), "bob.gitlab.io");
        assert!(!same_site("one.vercel.app", "two.vercel.app"));
        assert!(same_site("shop.netlify.app", "www.shop.netlify.app"));
        assert!(!same_site("github.com", "alice.github.io"));
    }

    #[test]
    fn neighbours_under_a_public_suffix_are_different_sites() {
        for suffix in ["me.uk", "myshopify.com", "workers.dev", "s3.amazonaws.com", "ngrok-free.app", "co.uk", "com.br", "github.io", "gitlab.io", "vercel.app", "netlify.app", "pages.dev", "herokuapp.com", "blogspot.com", "web.app", "firebaseapp.com", "azurewebsites.net", "cloudfront.net", "appspot.com", "onrender.com", "fly.dev", "notion.site", "surge.sh", "glitch.me", "co.cc", "co.tv", "com.be"] {
            assert!(!same_site(&format!("alice.{suffix}"), &format!("bob.{suffix}")), "{suffix}");
            assert!(same_site(&format!("alice.{suffix}"), &format!("login.alice.{suffix}")), "{suffix}");
            assert!(!same_site(&format!("alice.{suffix}"), suffix), "{suffix}");
            assert_eq!(base(suffix), suffix);
        }
    }

    #[test]
    fn local_names_and_international_names_keep_their_site() {
        assert_eq!(base("localhost"), "localhost");
        assert_eq!(base("intranet"), "intranet");
        assert!(!same_site("intranet", "wiki"));
        assert!(same_site("nas.home.lan", "router.home.lan"));
        assert!(!same_site("192.168.1.1", "192.168.1.2"));
        assert!(same_site("shop.müller.de", "müller.de"));
        assert!(same_site("shop.xn--mller-kva.de", "xn--mller-kva.de"));
        assert!(same_site("почта.пример.рф", "пример.рф"));
        assert!(same_site("a.xn--e1afmkfd.xn--p1ai", "b.xn--e1afmkfd.xn--p1ai"));
    }

    #[test]
    fn addresses_and_hosts_are_normalized() {
        assert_eq!(base("127.0.0.1"), "127.0.0.1");
        assert_eq!(base("127.0.0.1:8080"), "127.0.0.1:8080");
        assert_eq!(base("[::1]"), "[::1]");
        assert_eq!(base("Example.COM."), "example.com");
        assert_eq!(base("www.Example.com"), "example.com");
        assert_eq!(site("https://mail.google.com/inbox"), Some("google.com".to_owned()));
        assert_eq!(site("androidapp://com.slack"), None);
        assert_eq!(app("androidapp://com.Slack"), Some("com.slack".to_owned()));
        assert_eq!(host("https://user@www.Example.com:8443/path"), "example.com");
    }

    #[test]
    fn a_backslash_ends_the_authority_like_a_browser() {
        assert_eq!(site("https://\\@bank.com"), None);
        assert_eq!(site("https://user\\@bank.com"), Some("user".to_owned()));
        assert_eq!(site("https://evil.com\\@bank.com"), Some("evil.com".to_owned()));
        assert_eq!(site("https://bank.com\\.evil.com"), Some("bank.com".to_owned()));
        assert!(same_site(&host("https://evil.com\\@bank.com"), "evil.com"));
        assert!(!same_site(&host("https://evil.com\\@bank.com"), "bank.com"));
        assert_eq!(site("https://[bank.com"), None);
        assert_eq!(site("https://[::1]evil.com"), None);
        assert_eq!(site("https://bank.com:abc"), None);
        assert_eq!(site("https://bank.com:80"), Some("bank.com".to_owned()));
    }

    #[test]
    fn a_page_origin_is_exactly_what_a_browser_reports() {
        let page = |secure: bool, host: &str, port: Option<u16>| Some(Origin { secure, host: host.to_owned(), port });
        assert_eq!(origin("https://example.com"), page(true, "example.com", None));
        assert_eq!(origin("http://127.0.0.1:8000"), page(false, "127.0.0.1", Some(8000)));
        assert_eq!(origin("https://xn--80ak6aa92e.com:8443"), page(true, "xn--80ak6aa92e.com", Some(8443)));
        assert_eq!(origin("http://[::1]:8080"), page(false, "::1", Some(8080)));
        assert_eq!(origin("https://example.com:443"), page(true, "example.com", None));
        assert_eq!(origin("http://example.com:80"), page(false, "example.com", None));
        for refused in [
            "",
            "null",
            "example.com",
            "file:///etc/passwd",
            "moz-extension://abc",
            "chrome-extension://fmjicmdijbdlkanalofapibkigndflbh",
            "ftp://example.com",
            "HTTPS://example.com",
            "https://Example.com",
            "https://example.com/",
            "https://example.com/login",
            "https://example.com?x",
            "https://user@example.com",
            "https://evil.com\\@bank.com",
            "https://example.com.",
            "https://.example.com",
            "https://exa mple.com",
            "https://-example.com",
            "https://example.com:",
            "https://example.com:0",
            "https://example.com:080",
            "https://example.com:65536",
            "https://example.com:+80",
            "https://[::1",
            "https://[]",
            "https://[::1]x",
            "https://[::G]",
        ] {
            assert_eq!(origin(refused), None, "{refused}");
        }
        assert_eq!(origin(&format!("https://{}.com", "a".repeat(64))), None);
        assert_eq!(origin(&format!("https://{}com", "a.".repeat(130))), None);
    }

    #[test]
    fn a_saved_port_is_kept_unless_it_is_the_default_of_its_scheme() {
        assert_eq!(port("https://example.com"), None);
        assert_eq!(port("example.com"), None);
        assert_eq!(port("https://example.com:443/login"), None);
        assert_eq!(port("http://example.com:80"), None);
        assert_eq!(port("http://example.com:443"), Some(443));
        assert_eq!(port("example.com:8443"), Some(8443));
        assert_eq!(port("https://user:secret@example.com:8443/x"), Some(8443));
        assert_eq!(port("http://[::1]:8080/"), Some(8080));
        assert_eq!(port("http://[::1]/"), None);
        assert_eq!(port("https://example.com:+80"), None);
        assert_eq!(port("https://example.com:99999"), None);
    }
}
