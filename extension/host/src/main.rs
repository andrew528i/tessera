mod message;

use std::io::{BufReader, BufWriter};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde::Serialize;
use tessera_api::{ApiError, Client, ErrorCode, PageLogin, PageSecret, Request};

use crate::message::{Command, Filled, Refusal, Reply, Value};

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
        Command::Logins { origin } => send(output, logins(socket, origin)),
        Command::Fill { origin, id, form } => send(output, fill(socket, origin, id, &form)),
    }
}

fn send<T: Serialize>(output: &mut impl std::io::Write, result: Result<T, &'static str>) -> std::io::Result<()> {
    match result {
        Ok(value) => message::write(output, &Reply::Ok(value)),
        Err(code) => message::write(output, &Reply::<T>::Error(code)),
    }
}

fn logins(socket: &Path, origin: String) -> Result<Vec<PageLogin>, &'static str> {
    connect(socket)?.call(&Request::PageLogins { origin }).map_err(code)
}

fn fill(socket: &Path, origin: String, id: tessera_core::Id, form: &tessera_core::form::Input) -> Result<Filled, &'static str> {
    let mut client = connect(socket)?;
    let logins: Vec<PageLogin> = client.call(&Request::PageLogins { origin: origin.clone() }).map_err(code)?;
    let login = logins.iter().find(|login| login.id == id).ok_or("not_found")?;
    let targets = message::targets(form, login.username.as_deref());
    if targets.reason.is_some() {
        return Ok(Filled { values: Vec::new(), reason: targets.reason });
    }
    let secret: PageSecret = client.call(&Request::PageFill { origin, id }).map_err(code)?;
    let values = [("username", targets.username, secret.username), ("password", targets.password, secret.password)]
        .into_iter()
        .filter_map(|(kind, index, value)| Some(Value { index: index?, kind, value: value? }))
        .collect::<Vec<_>>();
    let reason = values.is_empty().then_some("nothing_saved");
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
