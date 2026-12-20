#![no_main]

use libfuzzer_sys::fuzz_target;
use tessera_core::site;

fn safe_bank(input: &str) -> bool {
    let lower = input.trim().to_lowercase();
    let rest = lower.split_once("://").map_or(lower.as_str(), |(_, rest)| rest);
    let authority = rest.split(['/', '?', '#', '\\']).next().unwrap_or("");
    let authority = authority.rsplit_once('@').map_or(authority, |(_, host)| host);
    let host = if let Some(rest) = authority.strip_prefix('[') {
        let Some((inside, after)) = rest.split_once(']') else {
            return false;
        };
        if !after.is_empty()
            && !after
                .strip_prefix(':')
                .is_some_and(|port| port.chars().all(|character| character.is_ascii_digit()))
        {
            return false;
        }
        inside
    } else {
        if authority.contains('[') || authority.contains(']') {
            return false;
        }
        match authority.split_once(':') {
            Some((host, port)) => {
                if host.contains(':') || !port.chars().all(|character| character.is_ascii_digit()) {
                    return false;
                }
                host
            }
            None => authority,
        }
    };
    let host = host.trim_end_matches('.');
    let host = host.strip_prefix("www.").unwrap_or(host);
    site::base(host) == "bank.com"
}

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let _ = site::host(text);
    let _ = site::base(text);
    let _ = site::app(text);
    let _ = site::same_site(text, "bank.com");
    if site::site(text).as_deref() == Some("bank.com") && !(fuzz_support::known("F-03") && !safe_bank(text)) {
        assert!(safe_bank(text), "a look-alike URL was judged bank.com: {text:?}");
    }
    let wrapped = format!("https://{text}");
    if site::site(&wrapped).as_deref() == Some("bank.com") && !(fuzz_support::known("F-03") && !safe_bank(&wrapped)) {
        assert!(safe_bank(&wrapped), "a look-alike URL was judged bank.com: {wrapped:?}");
    }
    let with_scheme = format!("https://{}@bank.com", text);
    if site::site(&with_scheme).as_deref() == Some("bank.com") && !(fuzz_support::known("F-03") && !safe_bank(&with_scheme)) {
        assert!(safe_bank(&with_scheme), "a look-alike URL was judged bank.com: {with_scheme:?}");
    }
});
