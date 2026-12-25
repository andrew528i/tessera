mod message;
mod plan;
#[cfg(test)]
mod scenario;

use std::collections::BTreeMap;
use std::io::{BufReader, BufWriter};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use serde::Serialize;
use tessera_api::{
    ApiError, BrowserPairing, Client, Code, ErrorCode, Generated, PageCardSecret, PageCardView, PageEditView, PageEdited, PageLogin, PagePasskeys, PageSaveMatch, PageSaved, PageSecret, PasskeyCreated, PasskeySigned, Request, Revealed, Secret, Style, WebsiteIconView,
};
use tessera_core::Id;
use tessera_core::checkout::{self, Card};
use tessera_core::webauthn::Reason;
use zeroize::Zeroizing;

use crate::message::{Command, CopiedCard, Filled, Judged, Page, Refusal, Reply, Value};

const FIREFOX_ID: &str = "tessera@panzer.dev";
const CHROMIUM_ORIGIN: &str = "chrome-extension://fmjicmdijbdlkanalofapibkigndflbh/";
const DESKTOP: &str = "dev.panzer.tessera.Desktop";
const DESKTOP_PATH: &str = "/Desktop";
const EXPIRING_SECONDS: u64 = 3;
const PORTAL: &str = "xdg-desktop-portal";
const BROWSERS: [&str; 10] = ["firefox", "librewolf", "waterfox", "floorp", "brave", "chrome", "chromium", "vivaldi", "msedge", "opera"];

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    if !called_by_tessera(&arguments) || !started_by_browser() {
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

fn started_by_browser() -> bool {
    let parent = std::os::unix::process::parent_id();
    std::fs::read_link(format!("/proc/{parent}/exe")).is_ok_and(|path| browser_program(&path))
}

fn browser_program(path: &Path) -> bool {
    let name = path.file_name().map(|name| name.to_string_lossy().to_lowercase()).unwrap_or_default();
    name == PORTAL || BROWSERS.iter().any(|browser| name.contains(browser))
}

fn answer(socket: &Path, command: Command, output: &mut impl std::io::Write) -> std::io::Result<()> {
    match command {
        Command::Pair { name, token } => send(output, call::<BrowserPairing>(socket, &Request::BrowserPair { name, token })),
        Command::State { token } => send(output, call::<()>(socket, &Request::PageState { token }).map(|()| "unlocked")),
        Command::Unlock { token } => send(output, unlock(socket, token)),
        Command::Logins { token, origin } => send(output, call::<Vec<PageLogin>>(socket, &Request::PageLogins { token, origin })),
        Command::Search { token, query } => send(output, call::<Vec<PageLogin>>(socket, &Request::PageSearch { token, query })),
        Command::Value { token, id, field } => {
            send(output, call::<Revealed>(socket, &Request::PageValue { token, id, field: field.name().to_owned() }).map(|revealed| revealed.value))
        }
        Command::Icons { token, hosts } => send(output, call::<Vec<WebsiteIconView>>(socket, &Request::PageIcons { token, hosts }).map(icons)),
        Command::Cards { token } => send(output, call::<Vec<PageCardView>>(socket, &Request::PageCards { token })),
        Command::Used { token, id } => send(output, call::<()>(socket, &Request::PageUsed { token, id })),
        Command::SaveCheck { token, origin, save } => send(output, call::<PageSaveMatch>(socket, &Request::PageSaveCheck { token, origin, save })),
        Command::Save { token, origin, save, update, as_new } => send(output, call::<PageSaved>(socket, &Request::PageSave { token, origin, save, update, as_new })),
        Command::Unsave { token, id } => send(output, call::<()>(socket, &Request::PageUnsave { token, id })),
        Command::Editable { token, id } => send(output, call::<PageEditView>(socket, &Request::PageEditable { token, id })),
        Command::Edit { token, id, changes } => send(output, call::<PageEdited>(socket, &Request::PageEdit { token, id, changes })),
        Command::Generate { token } => send(output, generate(socket, token)),
        Command::Rested { token, visit } => send(output, call::<()>(socket, &Request::PageRested { token, visit })),
        Command::KeepGenerated { token, origin, password } => send(output, call::<()>(socket, &Request::PageKeepGenerated { token, origin, password })),
        Command::Judge { origin, page, previous } => send(output, Ok::<_, &str>(judge(&origin, &page, previous.as_deref()))),
        Command::Fill { token, origin, id, page, anchor, code } => send(output, fill(socket, token, origin, id, &page, anchor, code)),
        Command::FillCard { token, origin, id, page, anchor } => send(output, fill_card(socket, token, &origin, id, &page, anchor)),
        Command::CardValue { token, id, field } => send(output, card_value(socket, token, id, field)),
        Command::Passkeys { token, origin, request, create, top_origin, related } => send(output, call::<PagePasskeys>(socket, &Request::PagePasskeys { token, origin, request, create, top_origin, related })),
        Command::PasskeySign { token, origin, id, request, top_origin, credential, related } => {
            send(output, call::<PasskeySigned>(socket, &Request::PagePasskeySign { token, origin, id, request, top_origin, credential, related }).map(|signed| signed.credential))
        }
        Command::PasskeyCreate { token, origin, request, top_origin, related } => send(output, call::<PasskeyCreated>(socket, &Request::PagePasskeyCreate { token, origin, request, top_origin, related })),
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

fn unlock(socket: &Path, token: Secret) -> Result<&'static str, &'static str> {
    match call::<()>(socket, &Request::PageState { token }) {
        Ok(()) => Ok("unlocked"),
        Err("locked") => show_desktop_unlock().map(|()| "opened"),
        Err(code) => Err(code),
    }
}

fn show_desktop_unlock() -> Result<(), &'static str> {
    zbus::block_on(async { zbus::Connection::session().await?.call_method(Some(DESKTOP), DESKTOP_PATH, Some(DESKTOP), "quick", &()).await })
        .map(drop)
        .map_err(|error| {
            eprintln!("tessera-browser-host: Tessera Desktop did not open: {error}");
            "no_desktop"
        })
}

fn icons(found: Vec<WebsiteIconView>) -> BTreeMap<String, String> {
    found.into_iter().map(|icon| (icon.host, icon.icon)).collect()
}

fn judge(origin: &str, page: &Page, previous: Option<&str>) -> Judged {
    let continues = previous.is_some_and(|previous| {
        let host = |text: &str| tessera_core::site::origin(text).map(|origin| origin.host);
        matches!((host(origin), host(previous)), (Some(now), Some(before)) if tessera_core::site::same_site(&now, &before))
    });
    let (roles, sign_ups) = tessera_core::browser::judge_with_sign_ups(&page.input, &page.groups, &page.buttons, &page.sections);
    let sure_code = plan::sure_code(page, &roles);
    Judged { roles: roles.into_iter().map(|role| role.map(|role| role.name())).collect(), continues, sure_code, sign_ups }
}

fn fill(socket: &Path, token: Secret, origin: String, id: Id, page: &Page, anchor: Option<usize>, with_code: bool) -> Result<Filled, &'static str> {
    let roles = plan::roles(page);
    let targets = plan::login_targets(page, &roles, anchor);
    if targets.reason.is_some() {
        return Ok(Filled { values: Vec::new(), reason: targets.reason });
    }
    let mut client = connect(socket)?;
    let secret: PageSecret = client.call(&Request::PageFill { token: token.clone(), origin, id }).map_err(code)?;
    let code_value = match targets.codes.first() {
        Some(_) if with_code => match fresh_code(&mut client, token, id) {
            Ok(code) => Some(code),
            Err(error) if matches!(error.code, ErrorCode::NotFound | ErrorCode::Invalid) => None,
            Err(error) => return Err(code(error)),
        },
        _ => None,
    };
    let boxes = targets.codes.len() > 1 && code_value.as_ref().is_some_and(|code| code.chars().count() == targets.codes.len());
    let code_values: Vec<(Option<usize>, Option<Secret>)> = match code_value {
        Some(code) if boxes => targets.codes.iter().zip(code.chars()).map(|(index, digit)| (Some(*index), Some(Zeroizing::new(digit.to_string())))).collect(),
        code => vec![(targets.codes.first().copied(), code)],
    };
    let mut values: Vec<Value> = [("text", targets.username, secret.username), ("password", targets.password, secret.password)]
        .into_iter()
        .chain(code_values.into_iter().map(|(index, value)| ("text", index, value)))
        .filter_map(|(kind, index, value)| Some(Value { index: index?, role: None, kind, value: value?, prefix: None, first: false, code: None, national: None }))
        .collect();
    if let Some(username) = values.iter_mut().find(|value| Some(value.index) == targets.username) {
        let dial = page.dials[username.index].as_ref();
        if let Some(national) = checkout::phone_for_field(&username.value, dial.map(|(dial, _)| dial.as_str())) {
            username.prefix = dial.filter(|(_, beside)| !beside).map(|(dial, _)| dial.clone());
            username.value = Zeroizing::new(national);
        }
    }
    let reason = values.is_empty().then_some("nothing_saved");
    Ok(Filled { values, reason })
}

fn generate(socket: &Path, token: Secret) -> Result<Secret, &'static str> {
    let mut client = connect(socket)?;
    client.call::<()>(&Request::PageState { token }).map_err(code)?;
    client.call::<Generated>(&Request::Generate { style: Style::Strong }).map(|generated| generated.password).map_err(code)
}

fn fresh_code(client: &mut Client, token: Secret, id: Id) -> Result<Secret, ApiError> {
    let timed: Code = client.call(&Request::PageCode { token: token.clone(), id })?;
    if timed.remaining > EXPIRING_SECONDS {
        return Ok(timed.code);
    }
    std::thread::sleep(Duration::from_secs(timed.remaining) + Duration::from_millis(200));
    Ok(client.call::<Code>(&Request::PageCode { token, id })?.code)
}

fn fill_card(socket: &Path, token: Secret, origin: &str, id: Id, page: &Page, anchor: Option<usize>) -> Result<Filled, &'static str> {
    let secure = tessera_core::site::origin(origin).is_some_and(|page| page.secure || matches!(page.host.as_str(), "localhost" | "127.0.0.1" | "::1"));
    if !secure {
        return Ok(Filled { values: Vec::new(), reason: Some("insecure") });
    }
    let secret: PageCardSecret = call(socket, &Request::PageCard { token, id })?;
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
        .map(|found| Value {
            index: found.index,
            role: Some(found.role),
            kind: found.kind,
            value: Zeroizing::new(found.value),
            prefix: found.prefix,
            first: found.first,
            code: found.code,
            national: found.national.map(Zeroizing::new),
        })
        .collect();
    let reason = values.is_empty().then_some("no_form");
    Ok(Filled { values, reason })
}

fn card_value(socket: &Path, token: Secret, id: Id, field: CopiedCard) -> Result<Secret, &'static str> {
    let secret: PageCardSecret = call(socket, &Request::PageCard { token, id })?;
    match field {
        CopiedCard::Number => secret.number.map(|number| Zeroizing::new(number.chars().filter(|character| !character.is_whitespace()).collect())),
        CopiedCard::Expiry => secret.expiry,
        CopiedCard::Code => secret.code,
    }
    .filter(|value| !value.trim().is_empty())
    .ok_or("not_found")
}

fn connect(socket: &Path) -> Result<Client, &'static str> {
    Client::connect(socket).map_err(|_| "not_running")
}

fn code(error: ApiError) -> &'static str {
    match error.code {
        ErrorCode::Locked => "locked",
        ErrorCode::NoVault => "no_vault",
        ErrorCode::NotFound => "not_found",
        ErrorCode::Conflict => "changed_meanwhile",
        ErrorCode::Unpaired => "unpaired",
        ErrorCode::Throttled { .. } => "busy",
        ErrorCode::Invalid if error.message.contains("unknown variant") => "outdated",
        ErrorCode::Invalid => "invalid",
        ErrorCode::Refused { reason: Reason::NotAllowed } => "not_allowed",
        ErrorCode::Refused { reason: Reason::InvalidState } => "invalid_state",
        ErrorCode::Refused { reason: Reason::NotSupported } => "not_supported",
        ErrorCode::Refused { reason: Reason::Security } => "security",
        ErrorCode::Refused { reason: Reason::Data } => "data",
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
    fn only_a_browser_program_may_be_the_parent() {
        for browser in ["/usr/lib64/firefox/firefox", "/nix/store/x-firefox/bin/.firefox-wrapped", "/opt/brave.com/brave/brave", "/usr/lib/chromium/chromium", "/opt/google/chrome/chrome", "/usr/libexec/xdg-desktop-portal"] {
            assert!(browser_program(Path::new(browser)), "{browser}");
        }
        for other in ["/usr/bin/python3.13", "/usr/bin/bash", "/usr/bin/node", "/home/alex/.local/bin/stealer", "/home/alex/xdg-desktop-portal-stealer"] {
            assert!(!browser_program(Path::new(other)), "{other}");
        }
    }

    #[test]
    fn daemon_errors_reach_the_browser_only_as_short_codes() {
        let code_of = |kind: ErrorCode| code(ApiError::new(kind, "/run/tessera/tessera.sock: details"));
        assert_eq!(code_of(ErrorCode::Locked), "locked");
        assert_eq!(code_of(ErrorCode::NoVault), "no_vault");
        assert_eq!(code_of(ErrorCode::NotFound), "not_found");
        assert_eq!(code_of(ErrorCode::Invalid), "invalid");
        assert_eq!(code_of(ErrorCode::Unpaired), "unpaired");
        assert_eq!(code(ApiError::new(ErrorCode::Invalid, "unreadable request: unknown variant `page_state`")), "outdated", "an older daemon asks for an update");
        assert_eq!(code_of(ErrorCode::Internal), "failed");
        assert_eq!(code_of(ErrorCode::Corrupt), "failed");
        assert_eq!(code_of(ErrorCode::Refused { reason: Reason::InvalidState }), "invalid_state", "a passkey refusal names the DOM error the page gets");
        assert_eq!(code_of(ErrorCode::Refused { reason: Reason::Security }), "security");
        assert_eq!(connect(Path::new("/nonexistent/tessera.sock")).err(), Some("not_running"));
    }
}
