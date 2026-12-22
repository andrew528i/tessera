mod message;
mod plan;

use std::collections::BTreeMap;
use std::io::{BufReader, BufWriter};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde::Serialize;
use tessera_api::{ApiError, Client, ErrorCode, PageCardSecret, PageCardView, PageLogin, PageSecret, Request, Revealed, Secret, WebsiteIconView};
use tessera_core::Id;
use tessera_core::checkout::Card;
use zeroize::Zeroizing;

use crate::message::{Command, Filled, Judged, Page, Refusal, Reply, Value};

const FIREFOX_ID: &str = "tessera@panzer.dev";
const CHROMIUM_ORIGIN: &str = "chrome-extension://fmjicmdijbdlkanalofapibkigndflbh/";

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    if !called_by_tessera(&arguments) {
        eprintln!("tessera-browser-host: only the Tessera browser extension may start this program");
        return ExitCode::FAILURE;
    }
    let socket = std::env::var_os("TESSERA_SOCKET").map_or_else(|| PathBuf::from(tessera_api::DEFAULT_SOCKET), PathBuf::from);
    let mut input = BufReader::new(std::io::stdin().lock());
    let mut output = BufWriter::new(std::io::stdout().lock());
    loop {
        let sent = match message::read(&mut input) {
            Ok(None) => return ExitCode::SUCCESS,
            Ok(Some(bytes)) => match message::parse(&bytes) {
                Ok(command) => answer(&socket, command, &mut output),
                Err(_) => message::write(&mut output, &Reply::<()>::Error("invalid")),
            },
            Err(Refusal::TooLong) => {
                let _ = message::write(&mut output, &Reply::<()>::Error("invalid"));
                return ExitCode::FAILURE;
            }
            Err(_) => return ExitCode::FAILURE,
        };
        if sent.is_err() {
            return ExitCode::FAILURE;
        }
    }
}

fn called_by_tessera(arguments: &[String]) -> bool {
    arguments.iter().any(|argument| argument == FIREFOX_ID || argument == CHROMIUM_ORIGIN)
}

fn answer(socket: &Path, command: Command, output: &mut impl std::io::Write) -> std::io::Result<()> {
    match command {
        Command::State => send(output, call::<Vec<WebsiteIconView>>(socket, &Request::PageIcons { hosts: Vec::new() }).map(|_| "unlocked")),
        Command::Logins { origin } => send(output, call::<Vec<PageLogin>>(socket, &Request::PageLogins { origin })),
        Command::Search { query } => send(output, call::<Vec<PageLogin>>(socket, &Request::PageSearch { query })),
        Command::Value { id, field } => send(output, call::<Revealed>(socket, &Request::PageValue { id, field: field.name().to_owned() }).map(|revealed| revealed.value)),
        Command::Icons { hosts } => send(output, call::<Vec<WebsiteIconView>>(socket, &Request::PageIcons { hosts }).map(icons)),
        Command::Cards => send(output, call::<Vec<PageCardView>>(socket, &Request::PageCards)),
        Command::Judge { origin, page, previous } => send(output, Ok::<_, &str>(judge(&origin, &page, previous.as_deref()))),
        Command::Fill { origin, id, page, anchor } => send(output, fill(socket, origin, id, &page, anchor)),
        Command::FillCard { origin, id, page, anchor } => send(output, fill_card(socket, &origin, id, &page, anchor)),
    }
}

fn send<T: Serialize>(output: &mut impl std::io::Write, result: Result<T, &'static str>) -> std::io::Result<()> {
    match result {
        Ok(value) => message::write(output, &Reply::Ok(value)),
        Err(code) => message::write(output, &Reply::<T>::Error(code)),
    }
}

fn call<T: serde::de::DeserializeOwned>(socket: &Path, request: &Request) -> Result<T, &'static str> {
    connect(socket)?.call(request).map_err(code)
}

fn icons(found: Vec<WebsiteIconView>) -> BTreeMap<String, String> {
    found.into_iter().map(|icon| (icon.host, icon.icon)).collect()
}

fn judge(origin: &str, page: &Page, previous: Option<&str>) -> Judged {
    let continues = previous.is_some_and(|previous| {
        let host = |text: &str| tessera_core::site::origin(text).map(|origin| origin.host);
        matches!((host(origin), host(previous)), (Some(now), Some(before)) if tessera_core::site::same_site(&now, &before))
    });
    Judged { roles: plan::roles(page).into_iter().map(|role| role.map(|role| role.name())).collect(), continues }
}

fn fill(socket: &Path, origin: String, id: Id, page: &Page, anchor: Option<usize>) -> Result<Filled, &'static str> {
    let roles = plan::roles(page);
    let targets = plan::login_targets(page, &roles, anchor);
    if targets.reason.is_some() {
        return Ok(Filled { values: Vec::new(), reason: targets.reason });
    }
    let mut client = connect(socket)?;
    let secret: PageSecret = client.call(&Request::PageFill { origin, id }).map_err(code)?;
    let code_value = match targets.code {
        Some(_) => Some(client.call::<Revealed>(&Request::PageValue { id, field: "code".into() }).map_err(code)?.value),
        None => None,
    };
    let values: Vec<Value> = [("text", targets.username, secret.username), ("password", targets.password, secret.password), ("text", targets.code, code_value)]
        .into_iter()
        .filter_map(|(kind, index, value)| Some(Value { index: index?, kind, value: value? }))
        .collect();
    let reason = values.is_empty().then_some("nothing_saved");
    Ok(Filled { values, reason })
}

fn fill_card(socket: &Path, origin: &str, id: Id, page: &Page, anchor: Option<usize>) -> Result<Filled, &'static str> {
    let secure = tessera_core::site::origin(origin).is_some_and(|page| page.secure || matches!(page.host.as_str(), "localhost" | "127.0.0.1" | "::1"));
    if !secure {
        return Ok(Filled { values: Vec::new(), reason: Some("insecure") });
    }
    let secret: PageCardSecret = call(socket, &Request::PageCard { id })?;
    let plain = |value: Option<Secret>| value.map(|value| value.as_str().to_owned());
    let card = Zeroizing::new(Card {
        number: plain(secret.number),
        holder: plain(secret.holder),
        expiry: plain(secret.expiry),
        code: plain(secret.code),
        name: plain(secret.name),
        email: plain(secret.email),
        phone: plain(secret.phone),
        line1: plain(secret.line1),
        line2: plain(secret.line2),
        city: plain(secret.city),
        region: plain(secret.region),
        postal: plain(secret.postal),
        country: plain(secret.country),
    });
    let roles = plan::roles(page);
    let values: Vec<Value> = plan::card_values(page, &roles, anchor, &card)
        .into_iter()
        .map(|(index, kind, value)| Value { index, kind, value: Zeroizing::new(value) })
        .collect();
    let reason = values.is_empty().then_some("no_form");
    Ok(Filled { values, reason })
}

fn connect(socket: &Path) -> Result<Client, &'static str> {
    Client::connect(socket).map_err(|_| "not_running")
}

fn code(error: ApiError) -> &'static str {
    match error.code {
        ErrorCode::Locked => "locked",
        ErrorCode::NoVault => "no_vault",
        ErrorCode::NotFound => "not_found",
        ErrorCode::Invalid => "invalid",
        _ => "failed",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_tessera_extension_ids_may_start_the_host() {
        let call = |arguments: &[&str]| called_by_tessera(&arguments.iter().map(|argument| argument.to_string()).collect::<Vec<_>>());
        assert!(call(&["chrome-extension://fmjicmdijbdlkanalofapibkigndflbh/"]));
        assert!(call(&["chrome-extension://fmjicmdijbdlkanalofapibkigndflbh/", "--parent-window=0"]));
        assert!(call(&["/home/alex/.mozilla/native-messaging-hosts/dev.panzer.tessera.json", "tessera@panzer.dev"]));
        assert!(!call(&[]));
        assert!(!call(&["chrome-extension://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/"]));
        assert!(!call(&["chrome-extension://fmjicmdijbdlkanalofapibkigndflbh"]));
        assert!(!call(&["/home/alex/.mozilla/native-messaging-hosts/dev.panzer.tessera.json", "other@example.com"]));
    }

    #[test]
    fn daemon_errors_reach_the_browser_only_as_short_codes() {
        let code_of = |kind: ErrorCode| code(ApiError::new(kind, "/run/tessera/tessera.sock: details"));
        assert_eq!(code_of(ErrorCode::Locked), "locked");
        assert_eq!(code_of(ErrorCode::NoVault), "no_vault");
        assert_eq!(code_of(ErrorCode::NotFound), "not_found");
        assert_eq!(code_of(ErrorCode::Invalid), "invalid");
        assert_eq!(code_of(ErrorCode::Internal), "failed");
        assert_eq!(code_of(ErrorCode::Corrupt), "failed");
        assert_eq!(connect(Path::new("/nonexistent/tessera.sock")).err(), Some("not_running"));
    }
}
