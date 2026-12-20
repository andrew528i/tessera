const SECOND_LEVEL: [&str; 10] = ["co", "com", "org", "net", "gov", "ac", "edu", "or", "ne", "go"];

const SHARED_HOSTING: [&str; 17] = [
    "github.io",
    "gitlab.io",
    "vercel.app",
    "netlify.app",
    "pages.dev",
    "herokuapp.com",
    "blogspot.com",
    "web.app",
    "firebaseapp.com",
    "azurewebsites.net",
    "cloudfront.net",
    "appspot.com",
    "onrender.com",
    "fly.dev",
    "notion.site",
    "surge.sh",
    "glitch.me",
];

pub fn base(host: &str) -> String {
    if address(host) {
        return host.to_owned();
    }
    let lower = host.to_lowercase();
    let labels: Vec<&str> = lower.trim_matches('.').split('.').filter(|label| !label.is_empty()).collect();
    if labels.len() <= 2 {
        return labels.join(".");
    }
    let last = labels.len() - 1;
    let suffix = format!("{}.{}", labels[last - 1], labels[last]);
    let keep = if SHARED_HOSTING.contains(&suffix.as_str())
        || (labels[last].len() == 2 && SECOND_LEVEL.contains(&labels[last - 1]))
    {
        3
    } else {
        2
    };
    if labels.len() <= keep {
        return labels.join(".");
    }
    labels[labels.len() - keep..].join(".")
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
}
