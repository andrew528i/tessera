mod clipboard;
mod features;
mod fields;
mod output;
mod resolve;
mod tui;

use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use clap::{Args, Parser, Subcommand, ValueEnum};
use qrcode::QrCode;
use qrcode::render::unicode::Dense1x2;
use tessera_api::{
    ApiError, Client, Code, Created, DeviceView, Entry, ErrorCode, Exported, FieldInput, File, Generated, GroupView, HealthView,
    ImportReport, InviteView, ItemView, Request, Revealed, Secret, SmsCode, Status, Style, SyncReport, VersionView,
};
use tessera_core::item::{field, is_secret_field};
use tessera_core::protocol::{MAX_ATTACHMENT, MAX_DEVICE_NAME};
use tessera_core::totp::Totp;
use tessera_core::{Id, Kind};
use zeroize::Zeroizing;

#[derive(Parser)]
#[command(name = "tessera", version, about = "Tessera password manager")]
struct Cli {
    #[arg(long, global = true, env = "TESSERA_SOCKET", default_value = tessera_api::DEFAULT_SOCKET, hide_default_value = true)]
    socket: PathBuf,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    #[command(about = "Show whether the vault is set up, paired and synced")]
    Status,
    #[command(about = "Create a new vault on this device")]
    Init,
    #[command(about = "Join a vault using a link from `tessera device add` or from a phone")]
    Pair {
        link: String,
        #[arg(long, help = "Name shown in the device list, the host name by default")]
        name: Option<String>,
    },
    #[command(about = "List items, optionally filtered")]
    List {
        query: Option<String>,
        #[arg(long)]
        group: Option<String>,
        #[arg(long, help = "List the trash instead")]
        trash: bool,
        #[arg(long)]
        json: bool,
    },
    #[command(about = "Show one item")]
    Show {
        item: String,
        #[arg(long, help = "Show protected values too")]
        reveal: bool,
        #[arg(long)]
        json: bool,
    },
    #[command(about = "Print one value, the password by default; `totp` prints the current code")]
    Get { item: String, field: Option<String> },
    #[command(about = "Print the current one-time code")]
    Totp { item: String },
    #[command(about = "Print the newest code from an SMS your phone received in the last 5 minutes")]
    Sms {
        #[arg(long, help = "List every recent code with its sender")]
        all: bool,
    },
    #[command(about = "Add an item")]
    Add(AddArgs),
    #[command(about = "Change an item")]
    Edit(EditArgs),
    #[command(about = "Move an item to a group, or out of any group with -")]
    Mv { item: String, group: String },
    #[command(about = "Move an item to the trash")]
    Rm { item: String },
    #[command(about = "Bring an item back from the trash")]
    Restore { item: String },
    #[command(about = "Delete an item from the trash for good")]
    Purge {
        item: String,
        #[arg(long)]
        yes: bool,
    },
    #[command(about = "Manage groups")]
    Group {
        #[command(subcommand)]
        command: Option<GroupCommand>,
    },
    #[command(about = "Attach a file (up to 10 MiB) to an item", hide = !features::FILES)]
    Attach {
        item: String,
        file: PathBuf,
        #[arg(long)]
        name: Option<String>,
    },
    #[command(about = "Save an attached file", hide = !features::FILES)]
    Save {
        item: String,
        file: String,
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    #[command(about = "Remove an attached file", hide = !features::FILES)]
    Detach { item: String, file: String },
    #[command(about = "Show earlier versions of an item")]
    History {
        item: String,
        #[arg(long)]
        reveal: bool,
    },
    #[command(about = "Bring back version N from `tessera history`")]
    Revert { item: String, version: usize },
    #[command(about = "Generate a password")]
    Generate {
        #[arg(long, value_enum, default_value = "strong")]
        style: StyleArg,
        #[arg(long, help = LENGTH_HELP)]
        length: Option<usize>,
    },
    #[command(about = "List logins that share a password or have a weak one")]
    Health,
    #[command(about = "Change the master password on every device")]
    Passwd,
    #[command(about = "Sync with the other devices now")]
    Sync,
    #[command(about = "Bring back changes made on this device while the password was also changed elsewhere")]
    Recover,
    #[command(about = "Save an encrypted backup of the whole vault; it opens with the current master password")]
    Export { file: PathBuf },
    #[command(about = "Add the entries of a backup to this vault; entries already here are kept and merged")]
    Import { file: PathBuf },
    #[command(about = "Browse the vault in the terminal and copy values to the clipboard")]
    Tui,
    #[command(about = "Manage the devices that share this vault")]
    Device {
        #[command(subcommand)]
        command: Option<DeviceCommand>,
    },
}

#[derive(Subcommand)]
enum GroupCommand {
    #[command(about = "List groups")]
    List,
    #[command(about = "Create a group")]
    Add { name: String },
    #[command(about = "Rename a group")]
    Rename { group: String, name: String },
    #[command(about = "Move a group to another place in the list")]
    Move {
        group: String,
        #[arg(long, help = "Place in the list, 1 is the top")]
        to: usize,
    },
    #[command(about = "Delete a group; its items stay, without a group")]
    Rm { group: String },
}

#[derive(Subcommand)]
enum DeviceCommand {
    #[command(about = "List the devices that share this vault")]
    List,
    #[command(about = "Show a QR code and link that add a new device; any device of the vault can do it")]
    Add {
        #[arg(long, help = "Name for the device in this list, e.g. \"Pixel, work profile\"; by default the device names itself")]
        name: Option<String>,
    },
    #[command(about = "Rename a device")]
    Rename { device: String, name: String },
    #[command(about = "Remove a device for good; it can no longer sync")]
    Rm { device: String },
}

#[derive(Clone, Copy, ValueEnum)]
enum KindArg {
    Login,
    Note,
    Card,
    #[value(hide = !features::SSH_KEYS)]
    Ssh,
}

#[derive(Clone, Copy, ValueEnum)]
enum StyleArg {
    Strong,
    Letters,
    Symbols,
    Pin,
    Words,
}

const LENGTH_HELP: &str = "Number of characters, or of words with the words style";

#[derive(Args)]
struct AddArgs {
    #[arg(long, value_enum, default_value = "login")]
    kind: KindArg,
    #[arg(long)]
    title: String,
    #[arg(long)]
    username: Option<String>,
    #[arg(long = "url")]
    urls: Vec<String>,
    #[arg(long)]
    group: Option<String>,
    #[arg(long)]
    notes: Option<String>,
    #[arg(long, help = "otpauth:// link or base32 secret")]
    totp: Option<String>,
    #[arg(long, value_enum, num_args = 0..=1, default_missing_value = "strong", help = "Generate the password instead of asking")]
    generate: Option<StyleArg>,
    #[arg(long, help = LENGTH_HELP)]
    length: Option<usize>,
    #[arg(long, help = "Do not ask for a password")]
    no_password: bool,
    #[arg(long = "set", value_name = "FIELD=VALUE")]
    set: Vec<String>,
    #[arg(long = "secret", value_name = "FIELD", help = "Ask for a hidden value")]
    secret: Vec<String>,
    #[arg(long = "from-file", value_name = "FIELD=PATH", hide = !features::FILES)]
    from_file: Vec<String>,
}

#[derive(Args)]
struct EditArgs {
    item: String,
    #[arg(long)]
    title: Option<String>,
    #[arg(long)]
    username: Option<String>,
    #[arg(long = "url", help = "Replaces all URLs")]
    urls: Vec<String>,
    #[arg(long)]
    notes: Option<String>,
    #[arg(long)]
    totp: Option<String>,
    #[arg(long, help = "Ask for a new password")]
    password: bool,
    #[arg(long, value_enum, num_args = 0..=1, default_missing_value = "strong")]
    generate: Option<StyleArg>,
    #[arg(long, help = LENGTH_HELP)]
    length: Option<usize>,
    #[arg(long = "set", value_name = "FIELD=VALUE")]
    set: Vec<String>,
    #[arg(long = "secret", value_name = "FIELD")]
    secret: Vec<String>,
    #[arg(long = "from-file", value_name = "FIELD=PATH", hide = !features::FILES)]
    from_file: Vec<String>,
    #[arg(long = "clear", value_name = "FIELD")]
    clear: Vec<String>,
}

type Outcome = Result<(), String>;

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("tessera: {message}");
            ExitCode::FAILURE
        }
    }
}

fn describe(error: ApiError) -> String {
    match error.code {
        ErrorCode::Rekeyed => "the master password was changed on another device, use the new one".to_owned(),
        ErrorCode::NoVault => "this device holds no vault yet: run `tessera pair` with a link from another device, or `tessera init` for a new vault".to_owned(),
        _ => error.message,
    }
}

fn connect(socket: &Path) -> Result<Client, String> {
    Client::connect(socket).map_err(describe)
}

fn call<T: serde::de::DeserializeOwned>(client: &mut Client, request: &Request) -> Result<T, String> {
    client.call(request).map_err(describe)
}

fn submit<T: serde::de::DeserializeOwned>(client: &mut Client, request: &Request) -> Result<T, String> {
    match client.call(request) {
        Err(ApiError { code: ErrorCode::Duplicate { id }, .. }) => {
            let existing: ItemView = call(client, &Request::Item { id })?;
            Err(format!("this entry already exists as {}, change that one with `tessera edit {}`", named(id, &existing.entry.title), output::short(&id)))
        }
        result => result.map_err(describe),
    }
}

fn named(id: Id, title: &str) -> String {
    format!("\"{}\" ({})", output::fallback(title, "(untitled)"), output::short(&id))
}

fn prompt(text: &str) -> Result<Secret, String> {
    if std::fs::File::open("/dev/tty").is_ok() {
        return rpassword::prompt_password(text)
            .map(Zeroizing::new)
            .map_err(|error| format!("cannot read the password: {error}"));
    }
    let mut line = Zeroizing::new(String::new());
    std::io::stdin().read_line(&mut line).map_err(|error| format!("cannot read the password: {error}"))?;
    let trimmed = line.trim_end_matches(['\n', '\r']).len();
    line.truncate(trimmed);
    Ok(line)
}

fn prompt_twice(text: &str) -> Result<Secret, String> {
    let first = prompt(text)?;
    let second = prompt("Repeat it: ")?;
    if first != second {
        return Err("the two entries differ".to_owned());
    }
    Ok(first)
}

fn ready(socket: &Path, command: &Command) -> Result<Client, String> {
    check(command)?;
    let mut client = connect(socket)?;
    let status: Status = call(&mut client, &Request::Status)?;
    if !status.vault {
        return Err(describe(ApiError::new(ErrorCode::NoVault, "")));
    }
    Ok(client)
}

fn unlocked(socket: &Path, command: &Command) -> Result<Client, String> {
    let mut client = ready(socket, command)?;
    let password = prompt("Master password: ")?;
    call::<()>(&mut client, &Request::Unlock { password })?;
    Ok(client)
}

fn run(cli: Cli) -> Outcome {
    let socket = cli.socket.as_path();
    match cli.command {
        Command::Status => status(socket),
        Command::Init => init(socket),
        Command::Pair { link, name } => pair(socket, link, name),
        Command::Generate { style, length } => {
            let mut client = connect(socket)?;
            let generated: Generated = call(&mut client, &Request::Generate { style: style_of(style, length) })?;
            println!("{}", generated.password.as_str());
            Ok(())
        }
        Command::Tui => {
            let mut client = ready(socket, &Command::Tui)?;
            if tui::unlock(&mut client)? { tui::run(&mut client) } else { Ok(()) }
        }
        Command::Export { file } => {
            let mut client = ready(socket, &Command::Export { file: file.clone() })?;
            let password = prompt("Master password: ")?;
            call::<()>(&mut client, &Request::Unlock { password: password.clone() })?;
            let exported: Exported = call(&mut client, &Request::Export { password })?;
            let bytes = Zeroizing::new(STANDARD.decode(exported.data.as_bytes()).map_err(|error| error.to_string())?);
            tessera_core::files::write_private(&file, &bytes).map_err(|error| error.to_string())?;
            println!("Saved an encrypted backup to {}; it opens with the current master password", file.display());
            Ok(())
        }
        Command::Passwd => {
            let mut client = ready(socket, &Command::Passwd)?;
            let current = prompt("Current master password: ")?;
            call::<()>(&mut client, &Request::Unlock { password: current.clone() })?;
            let new = prompt_twice("New master password: ")?;
            call::<()>(&mut client, &Request::ChangePassword { current, new })?;
            println!("The master password is changed; other devices will ask for the new one");
            Ok(())
        }
        command => {
            let mut client = unlocked(socket, &command)?;
            unlocked_command(&mut client, command)
        }
    }
}

fn unlocked_command(client: &mut Client, command: Command) -> Outcome {
    match command {
        Command::List { query, group, trash, json } => list(client, query, group, trash, json),
        Command::Show { item, reveal, json } => show(client, &item, reveal, json),
        Command::Get { item, field } => get(client, &item, field.as_deref()),
        Command::Totp { item } => get(client, &item, Some("totp")),
        Command::Sms { all } => sms(client, all),
        Command::Add(args) => add(client, args),
        Command::Edit(args) => edit(client, args),
        Command::Mv { item, group } => {
            let entry = find(client, &item)?;
            let target = if group == "-" { None } else { Some(find_group(client, &group)?) };
            call::<()>(client, &Request::Move { id: entry.id, group: target.as_ref().map(|group| group.id) })?;
            match target {
                Some(group) => println!("Moved \"{}\" to {}", entry.title, group.name),
                None => println!("\"{}\" is in no group now", entry.title),
            }
            Ok(())
        }
        Command::Rm { item } => {
            let entry = find(client, &item)?;
            call::<()>(client, &Request::Trash { id: entry.id })?;
            println!("Moved \"{}\" to the trash", entry.title);
            Ok(())
        }
        Command::Restore { item } => {
            let entry = find_in(client, &item, true)?;
            submit::<()>(client, &Request::Restore { id: entry.id })?;
            println!("Restored \"{}\"", entry.title);
            Ok(())
        }
        Command::Purge { item, yes } => {
            let entry = find_in(client, &item, true)?;
            if !yes && !confirm(&format!("Delete \"{}\" for good?", entry.title))? {
                return Ok(());
            }
            call::<()>(client, &Request::Purge { id: entry.id })?;
            println!("Deleted \"{}\" for good", entry.title);
            Ok(())
        }
        Command::Group { command } => group(client, command.unwrap_or(GroupCommand::List)),
        Command::Attach { item, file, name } => attach(client, &item, &file, name),
        Command::Save { item, file, output } => save(client, &item, &file, output),
        Command::Detach { item, file } => {
            let entry = find(client, &item)?;
            let view: ItemView = call(client, &Request::Item { id: entry.id })?;
            let attachment = view.attachments.iter().find(|candidate| candidate.name == file).ok_or("no such file")?;
            call::<()>(client, &Request::Detach { id: entry.id, attachment: attachment.id })?;
            println!("Removed {file} from \"{}\"", entry.title);
            Ok(())
        }
        Command::History { item, reveal } => history(client, &item, reveal),
        Command::Health => health(client),
        Command::Revert { item, version } => {
            let entry = find(client, &item)?;
            let versions: Vec<VersionView> = call(client, &Request::History { id: entry.id })?;
            let chosen = version.checked_sub(1).and_then(|index| versions.get(index)).ok_or("no such version")?;
            call::<()>(client, &Request::Revert { id: entry.id, version: chosen.version })?;
            println!("\"{}\" is back to the version from {}", entry.title, output::date(chosen.at));
            Ok(())
        }
        Command::Sync => {
            let report: SyncReport = call(client, &Request::Sync)?;
            let files = if features::FILES { format!(", {} files", report.files) } else { String::new() };
            println!(
                "Synced with {} {}: {} received, {} sent{files}",
                report.peers,
                if report.peers == 1 { "device" } else { "devices" },
                report.received,
                report.sent
            );
            Ok(())
        }
        Command::Recover => {
            let password = prompt("The other master password: ")?;
            let recovered: usize = call(client, &Request::Recover { password })?;
            println!("Recovered {recovered} {}", if recovered == 1 { "entry" } else { "entries" });
            Ok(())
        }
        Command::Device { command } => device(client, command.unwrap_or(DeviceCommand::List)),
        Command::Import { file } => {
            let bytes = std::fs::read(&file).map_err(|error| format!("cannot read {}: {error}", file.display()))?;
            let password = prompt("Master password the backup was made with: ")?;
            let data = Zeroizing::new(STANDARD.encode(&bytes));
            let report: ImportReport = call(client, &Request::Import { data, password })?;
            println!("{}", output::imported(&report));
            Ok(())
        }
        Command::Status
        | Command::Init
        | Command::Pair { .. }
        | Command::Generate { .. }
        | Command::Passwd
        | Command::Tui
        | Command::Export { .. } => {
            unreachable!("handled before unlocking")
        }
    }
}

fn status(socket: &Path) -> Outcome {
    let mut client = connect(socket)?;
    let status: Status = call(&mut client, &Request::Status)?;
    println!("Vault:     {}", if status.vault { "set up" } else { "not set up" });
    println!("Devices:   {}", status.devices);
    match &status.listening {
        Some(address) => println!("Listening: {address}"),
        None => println!("Listening: no, this device only reaches out to the others"),
    }
    match (status.last_sync, &status.sync_error) {
        (_, Some(error)) => println!("Last sync: failed: {error}"),
        (Some(last), None) => println!("Last sync: {}", output::date(last)),
        (None, None) => println!("Last sync: not since the daemon started"),
    }
    if status.recovery {
        println!("Some changes were made under another master password at the same time: run tessera recover");
    }
    Ok(())
}

fn init(socket: &Path) -> Outcome {
    let mut client = connect(socket)?;
    eprintln!("The master password protects everything. There is no way to recover it.");
    let password = prompt_twice("New master password: ")?;
    call::<()>(&mut client, &Request::Init { password })?;
    println!("The vault is ready. Pair other devices with `tessera device add`.");
    Ok(())
}

fn pair(socket: &Path, link: String, name: Option<String>) -> Outcome {
    let mut client = connect(socket)?;
    let name = name.or_else(hostname).unwrap_or_else(|| "computer".to_owned());
    call::<()>(&mut client, &Request::Pair { link: Zeroizing::new(link), name })?;
    println!("Paired. Unlock with your master password, e.g. `tessera list`.");
    Ok(())
}

fn hostname() -> Option<String> {
    std::fs::read_to_string("/proc/sys/kernel/hostname").ok().map(|name| name.trim().to_owned()).filter(|name| !name.is_empty())
}

fn entries(client: &mut Client, trash: bool) -> Result<Vec<Entry>, String> {
    call(client, if trash { &Request::Trashed } else { &Request::List }).map(features::entries)
}

fn find(client: &mut Client, query: &str) -> Result<Entry, String> {
    find_in(client, query, false)
}

fn find_in(client: &mut Client, query: &str, trash: bool) -> Result<Entry, String> {
    let entries = entries(client, trash)?;
    resolve::resolve(&entries, query).cloned()
}

fn find_group(client: &mut Client, name: &str) -> Result<GroupView, String> {
    let groups: Vec<GroupView> = call(client, &Request::Groups)?;
    groups
        .into_iter()
        .find(|group| group.name.eq_ignore_ascii_case(name.trim()))
        .ok_or_else(|| format!("no group named \"{name}\", create it with `tessera group add`"))
}

fn list(client: &mut Client, query: Option<String>, group: Option<String>, trash: bool, json: bool) -> Outcome {
    let mut entries = entries(client, trash)?;
    if let Some(query) = &query {
        entries.retain(|entry| resolve::matches(entry, query));
    }
    if let Some(group) = &group {
        entries.retain(|entry| entry.group.as_ref().is_some_and(|candidate| candidate.name.eq_ignore_ascii_case(group)));
    }
    if json {
        println!("{}", serde_json::to_string_pretty(&entries).expect("entries serialize"));
    } else if entries.is_empty() {
        eprintln!("Nothing here");
    } else {
        println!("{}", output::table(&entries));
    }
    Ok(())
}

fn reveal(client: &mut Client, id: Id, name: &str) -> Result<Secret, String> {
    if name == field::TOTP {
        let code: Code = call(client, &Request::Totp { id })?;
        return Ok(code.code);
    }
    let revealed: Revealed = call(client, &Request::Reveal { id, field: name.to_owned(), version: None })?;
    Ok(revealed.value)
}

fn show(client: &mut Client, query: &str, show_secrets: bool, json: bool) -> Outcome {
    let entry = find(client, query)?;
    let view = features::item(call(client, &Request::Item { id: entry.id })?);
    if json {
        println!("{}", serde_json::to_string_pretty(&view).expect("items serialize"));
        return Ok(());
    }
    println!("{}", output::fallback(&view.entry.title, "(untitled)"));
    println!("  {:<14} {}", "Kind", output::kind(view.entry.kind));
    if let Some(group) = &view.entry.group {
        println!("  {:<14} {}", "Group", group.name);
    }
    for field in view.fields.iter().filter(|field| field.name != field::TITLE) {
        let value = match (&field.value, show_secrets) {
            (Some(value), _) => Zeroizing::new(value.clone()),
            (None, true) => reveal(client, entry.id, &field.name)?,
            (None, false) => Zeroizing::new("••••••••".to_owned()),
        };
        let label = fields::label(&field.name);
        let mut lines = value.lines();
        println!("  {:<14} {}", label, lines.next().unwrap_or_default());
        for line in lines {
            println!("  {:<14} {line}", "");
        }
    }
    for attachment in &view.attachments {
        println!("  {:<14} {} ({})", "File", attachment.name, output::size(attachment.size));
    }
    println!("  {:<14} {}", "Modified", output::date(view.entry.modified));
    println!("  {:<14} {}", "Id", view.entry.id);
    if view.history > 0 {
        println!("  {:<14} {} earlier version{}", "History", view.history, if view.history == 1 { "" } else { "s" });
    }
    Ok(())
}

fn get(client: &mut Client, query: &str, name: Option<&str>) -> Outcome {
    let entry = find(client, query)?;
    let name = fields::name(name.unwrap_or("password"));
    let value = reveal(client, entry.id, &name)?;
    let mut stdout = std::io::stdout();
    let newline = if stdout.is_terminal() { "\n" } else { "" };
    write!(stdout, "{}{newline}", value.as_str()).and_then(|()| stdout.flush()).map_err(|error| error.to_string())?;
    let _ = client.call::<()>(&Request::Used { id: entry.id });
    Ok(())
}

fn sms(client: &mut Client, all: bool) -> Outcome {
    let codes: Vec<SmsCode> = call(client, &Request::Codes)?;
    let newest = codes.first().ok_or("no SMS codes in the last 5 minutes")?;
    let mut stdout = std::io::stdout();
    if !stdout.is_terminal() && !all {
        return write!(stdout, "{}", newest.code.as_str()).and_then(|()| stdout.flush()).map_err(|error| error.to_string());
    }
    let now = tessera_core::clock::now_millis();
    for code in if all { &codes[..] } else { &codes[..1] } {
        println!("{}  {}  {}, from {}", code.code.as_str(), code.sender, output::ago(code.received, now), code.device);
    }
    Ok(())
}

fn style_of(style: StyleArg, length: Option<usize>) -> Style {
    match style {
        StyleArg::Strong => Style::Strong,
        StyleArg::Letters => Style::Letters { length: length.unwrap_or(20) },
        StyleArg::Symbols => Style::Symbols { length: length.unwrap_or(24) },
        StyleArg::Pin => Style::Pin { length: length.unwrap_or(6) },
        StyleArg::Words => Style::Words { count: length.unwrap_or(tessera_core::generator::DEFAULT_WORDS) },
    }
}

fn input(name: &str, value: Option<Secret>) -> FieldInput {
    let protected = is_secret_field(name);
    FieldInput { name: name.to_owned(), value, protected }
}

fn plain(name: &str, value: &str) -> FieldInput {
    input(name, Some(Zeroizing::new(value.to_owned())))
}

fn extra_fields(set: &[String], secret: &[String], from_file: &[String]) -> Result<Vec<FieldInput>, String> {
    let mut inputs = Vec::new();
    for pair in set {
        let (name, value) = pair.split_once('=').ok_or_else(|| format!("expected FIELD=VALUE, got \"{pair}\""))?;
        inputs.push(plain(&fields::name(name), value));
    }
    for name in secret {
        let stored = fields::name(name);
        let value = prompt(&format!("{}: ", fields::label(&stored)))?;
        inputs.push(FieldInput { name: stored, value: Some(value), protected: true });
    }
    for pair in from_file {
        let (name, path) = pair.split_once('=').ok_or_else(|| format!("expected FIELD=PATH, got \"{pair}\""))?;
        let text = Zeroizing::new(
            std::fs::read_to_string(path).map_err(|error| format!("cannot read {path}: {error}"))?,
        );
        let stored = fields::name(name);
        let protected = is_secret_field(&stored);
        inputs.push(FieldInput { name: stored, value: Some(Zeroizing::new(text.trim_end().to_owned())), protected });
    }
    Ok(inputs)
}

fn new_password(client: &mut Client, generate: Option<StyleArg>, length: Option<usize>, label: &str) -> Result<Option<Secret>, String> {
    if let Some(style) = generate {
        let generated: Generated = call(client, &Request::Generate { style: style_of(style, length) })?;
        return Ok(Some(generated.password));
    }
    let password = prompt_twice(&format!("Password for {label} (empty for none): "))?;
    Ok(Some(password).filter(|password| !password.is_empty()))
}

fn add(client: &mut Client, args: AddArgs) -> Outcome {
    let kind = match args.kind {
        KindArg::Login => Kind::Login,
        KindArg::Note => Kind::Note,
        KindArg::Card => Kind::Card,
        KindArg::Ssh => Kind::Ssh,
    };
    let group = args.group.as_deref().map(|name| find_group(client, name)).transpose()?.map(|group| group.id);
    let mut inputs = vec![plain(field::TITLE, &args.title)];
    if let Some(username) = &args.username {
        inputs.push(plain(field::USERNAME, username));
    }
    if !args.urls.is_empty() {
        inputs.push(plain(field::URLS, &args.urls.join("\n")));
    }
    if let Some(notes) = &args.notes {
        inputs.push(plain(field::NOTES, notes));
    }
    if let Some(totp) = &args.totp {
        inputs.push(plain(field::TOTP, totp));
    }
    inputs.extend(extra_fields(&args.set, &args.secret, &args.from_file)?);
    let wants_password = kind == Kind::Login && !args.no_password && !inputs.iter().any(|input| input.name == field::PASSWORD);
    if wants_password && let Some(password) = new_password(client, args.generate, args.length, &args.title)? {
        inputs.push(input(field::PASSWORD, Some(password)));
    }
    let created: Created = submit(client, &Request::Create { kind, fields: inputs, group })?;
    println!("Added \"{}\" ({})", args.title, output::short(&created.id));
    Ok(())
}

fn edit(client: &mut Client, args: EditArgs) -> Outcome {
    let entry = find(client, &args.item)?;
    let mut inputs = Vec::new();
    if let Some(title) = &args.title {
        inputs.push(plain(field::TITLE, title));
    }
    if let Some(username) = &args.username {
        inputs.push(plain(field::USERNAME, username));
    }
    if !args.urls.is_empty() {
        inputs.push(plain(field::URLS, &args.urls.join("\n")));
    }
    if let Some(notes) = &args.notes {
        inputs.push(plain(field::NOTES, notes));
    }
    if let Some(totp) = &args.totp {
        inputs.push(plain(field::TOTP, totp));
    }
    if args.password || args.generate.is_some() {
        let password = new_password(client, args.generate, args.length, &entry.title)?;
        inputs.push(input(field::PASSWORD, password));
    }
    inputs.extend(extra_fields(&args.set, &args.secret, &args.from_file)?);
    inputs.extend(args.clear.iter().map(|name| input(&fields::name(name), None)));
    submit::<()>(client, &Request::Update { id: entry.id, fields: inputs })?;
    println!("Updated \"{}\"", entry.title);
    Ok(())
}

fn health(client: &mut Client) -> Outcome {
    let health: HealthView = call(client, &Request::Health)?;
    if health.reused.is_empty() && health.weak.is_empty() {
        println!("No reused or weak passwords");
        return Ok(());
    }
    if !health.reused.is_empty() {
        println!("Reused passwords, each line shares one:");
        for group in &health.reused {
            println!("  {}", group.iter().map(|entry| named(entry.id, &entry.title)).collect::<Vec<_>>().join(", "));
        }
    }
    if !health.weak.is_empty() {
        println!("Weak passwords:");
        for weak in &health.weak {
            println!("  {}  strength {} of 4", named(weak.id, &weak.title), weak.score);
        }
    }
    Ok(())
}

fn confirm(question: &str) -> Result<bool, String> {
    eprint!("{question} [y/N] ");
    let mut answer = String::new();
    std::io::stdin().read_line(&mut answer).map_err(|error| error.to_string())?;
    Ok(matches!(answer.trim(), "y" | "Y" | "yes"))
}

fn group(client: &mut Client, command: GroupCommand) -> Outcome {
    match command {
        GroupCommand::List => {
            let listed: Vec<Entry> = call(client, &Request::List)?;
            let groups = features::groups(call(client, &Request::Groups)?, &listed);
            if groups.is_empty() {
                eprintln!("No groups");
            }
            for group in groups {
                println!("{}  ({})", group.name, group.count);
            }
            Ok(())
        }
        GroupCommand::Add { name } => {
            call::<Created>(client, &Request::CreateGroup { name: name.clone() })?;
            println!("Created the group {}", name.trim());
            Ok(())
        }
        GroupCommand::Rename { group, name } => {
            let found = find_group(client, &group)?;
            call::<()>(client, &Request::RenameGroup { id: found.id, name: name.clone() })?;
            println!("Renamed {} to {}", found.name, name.trim());
            Ok(())
        }
        GroupCommand::Move { group, to } => {
            let found = find_group(client, &group)?;
            call::<()>(client, &Request::MoveGroup { id: found.id, index: to - 1 })?;
            println!("Moved {} to place {to}", found.name);
            Ok(())
        }
        GroupCommand::Rm { group } => {
            let found = find_group(client, &group)?;
            call::<()>(client, &Request::DeleteGroup { id: found.id })?;
            println!("Deleted the group {}; its {} item{} stay without a group", found.name, found.count, if found.count == 1 { "" } else { "s" });
            Ok(())
        }
    }
}

fn attach(client: &mut Client, query: &str, path: &Path, name: Option<String>) -> Outcome {
    let entry = find(client, query)?;
    let bytes = Zeroizing::new(std::fs::read(path).map_err(|error| format!("cannot read {}: {error}", path.display()))?);
    let name = name
        .or_else(|| path.file_name().map(|name| name.to_string_lossy().into_owned()))
        .ok_or("the file needs a name")?;
    let data = Zeroizing::new(STANDARD.encode(&*bytes));
    call::<Created>(client, &Request::Attach { id: entry.id, name: name.clone(), data })?;
    println!("Attached {name} to \"{}\"", entry.title);
    Ok(())
}

fn save(client: &mut Client, query: &str, file: &str, target: Option<PathBuf>) -> Outcome {
    let entry = find(client, query)?;
    let view: ItemView = call(client, &Request::Item { id: entry.id })?;
    let attachment = view.attachments.iter().find(|candidate| candidate.name == file).ok_or("no such file")?;
    let downloaded: File = call(client, &Request::Attachment { id: entry.id, attachment: attachment.id })?;
    let bytes = Zeroizing::new(STANDARD.decode(downloaded.data.as_bytes()).map_err(|error| error.to_string())?);
    let target = target.unwrap_or_else(|| PathBuf::from(&downloaded.name));
    if target.exists() {
        return Err(format!("{} already exists", target.display()));
    }
    tessera_core::files::write_private(&target, &bytes).map_err(|error| error.to_string())?;
    println!("Saved {}", target.display());
    Ok(())
}

fn history(client: &mut Client, query: &str, show_secrets: bool) -> Outcome {
    let entry = find(client, query)?;
    let versions: Vec<VersionView> = call(client, &Request::History { id: entry.id })?;
    if versions.is_empty() {
        eprintln!("No earlier versions");
    }
    for (index, version) in versions.iter().enumerate() {
        println!("{}. {}", index + 1, output::date(version.at));
        for field in &version.fields {
            let value = match (&field.value, show_secrets) {
                (Some(value), _) => Zeroizing::new(value.clone()),
                (None, true) => {
                    let revealed: Revealed = call(
                        client,
                        &Request::Reveal { id: entry.id, field: field.name.clone(), version: Some(version.version) },
                    )?;
                    revealed.value
                }
                (None, false) => Zeroizing::new("••••••••".to_owned()),
            };
            println!("   {:<14} {}", fields::label(&field.name), value.lines().next().unwrap_or_default());
        }
    }
    Ok(())
}

fn device(client: &mut Client, command: DeviceCommand) -> Outcome {
    match command {
        DeviceCommand::List => {
            let devices: Vec<DeviceView> = call(client, &Request::Devices)?;
            for device in devices {
                let seen = match (device.this, device.seen) {
                    (true, _) => "this device".to_owned(),
                    (false, Some(seen)) => format!("synced {}", output::date(seen)),
                    (false, None) => "not synced with this one yet".to_owned(),
                };
                println!("{}  {:<7}  {}  {seen}", &device.fingerprint[..8], device.kind, device.name);
            }
            Ok(())
        }
        DeviceCommand::Add { name } => {
            let invite: InviteView = call(client, &Request::Invite { name })?;
            let code = QrCode::new(invite.link.as_bytes()).map_err(|error| error.to_string())?;
            let image = code.render::<Dense1x2>().dark_color(Dense1x2::Light).light_color(Dense1x2::Dark).build();
            println!("{image}");
            println!("Scan it in Tessera on a phone, or run on a computer:");
            println!("  tessera pair '{}'", invite.link.as_str());
            println!("The code works once, until {}.", output::date(invite.expires));
            Ok(())
        }
        DeviceCommand::Rename { device, name } => {
            let devices: Vec<DeviceView> = call(client, &Request::Devices)?;
            let found = find_device(&devices, &device)?;
            call::<()>(client, &Request::RenameDevice { fingerprint: found.fingerprint.clone(), name: name.clone() })?;
            println!("Renamed {} to {}", found.name, name.trim());
            Ok(())
        }
        DeviceCommand::Rm { device } => {
            let devices: Vec<DeviceView> = call(client, &Request::Devices)?;
            let found = find_device(&devices, &device)?;
            call::<()>(client, &Request::RemoveDevice { fingerprint: found.fingerprint.clone() })?;
            println!("Removed {}; it can no longer sync with the other devices", found.name);
            Ok(())
        }
    }
}

fn find_device<'a>(devices: &'a [DeviceView], query: &str) -> Result<&'a DeviceView, String> {
    let query = query.trim();
    let lowered = query.to_lowercase();
    let by_name: Vec<&DeviceView> = devices.iter().filter(|device| device.name.to_lowercase() == lowered).collect();
    let found = if by_name.is_empty() && query.len() >= 4 {
        devices.iter().filter(|device| device.fingerprint.starts_with(query)).collect()
    } else {
        by_name
    };
    match found.as_slice() {
        [] => Err(format!("no device \"{query}\", see `tessera device list`")),
        [single] => Ok(single),
        many => Err(format!(
            "several devices match \"{query}\", use the start of the fingerprint:\n{}",
            many.iter().map(|device| format!("  {}  {}", &device.fingerprint[..8], device.name)).collect::<Vec<_>>().join("\n")
        )),
    }
}

fn check(command: &Command) -> Outcome {
    available(command)?;
    match command {
        Command::Add(args) => {
            check_inputs(&args.set, &args.from_file)?;
            check_totp(args.totp.as_deref())
        }
        Command::Edit(args) => {
            check_inputs(&args.set, &args.from_file)?;
            check_totp(args.totp.as_deref())?;
            let changes = args.title.is_some()
                || args.username.is_some()
                || !args.urls.is_empty()
                || args.notes.is_some()
                || args.totp.is_some()
                || args.password
                || args.generate.is_some()
                || !args.set.is_empty()
                || !args.secret.is_empty()
                || !args.from_file.is_empty()
                || !args.clear.is_empty();
            if changes { Ok(()) } else { Err("nothing to change, see `tessera edit --help`".to_owned()) }
        }
        Command::Attach { file, .. } => {
            let size = readable(file)?;
            if size > MAX_ATTACHMENT as u64 {
                return Err(format!("{} is {}, files can be up to {}", file.display(), output::size(size), output::size(MAX_ATTACHMENT as u64)));
            }
            Ok(())
        }
        Command::Save { output: Some(target), .. } if target.exists() => Err(format!("{} already exists", target.display())),
        Command::Export { file } if file.exists() => Err(format!("{} already exists", file.display())),
        Command::Import { file } => readable(file).map(drop),
        Command::Revert { version: 0, .. } => Err("versions are counted from 1, see `tessera history`".to_owned()),
        Command::Group { command: Some(GroupCommand::Move { to: 0, .. }) } => Err("places are counted from 1, see `tessera group list`".to_owned()),
        Command::Device { command: Some(DeviceCommand::Add { name: Some(name) } | DeviceCommand::Rename { name, .. }) } => {
            let length = name.trim().chars().count();
            if length == 0 || length > MAX_DEVICE_NAME {
                return Err(format!("device names have 1 to {MAX_DEVICE_NAME} characters"));
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

fn available(command: &Command) -> Outcome {
    match command {
        Command::Attach { .. } | Command::Save { .. } | Command::Detach { .. } if !features::FILES => {
            Err("attached files are not available in this version of Tessera".to_owned())
        }
        Command::Add(AddArgs { kind: KindArg::Ssh, .. }) if !features::SSH_KEYS => {
            Err("SSH keys are not available in this version of Tessera".to_owned())
        }
        Command::Add(AddArgs { from_file, .. }) | Command::Edit(EditArgs { from_file, .. }) if !features::FILES && !from_file.is_empty() => {
            Err("--from-file is not available in this version of Tessera".to_owned())
        }
        _ => Ok(()),
    }
}

fn check_inputs(set: &[String], from_file: &[String]) -> Outcome {
    for pair in set {
        match pair.split_once('=') {
            Some((name, _)) if !name.trim().is_empty() => {}
            _ => return Err(format!("expected FIELD=VALUE, got \"{pair}\"")),
        }
    }
    for pair in from_file {
        match pair.split_once('=') {
            Some((name, path)) if !name.trim().is_empty() => {
                readable(Path::new(path))?;
            }
            _ => return Err(format!("expected FIELD=PATH, got \"{pair}\"")),
        }
    }
    Ok(())
}

fn readable(path: &Path) -> Result<u64, String> {
    let metadata = std::fs::metadata(path).map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    if !metadata.is_file() {
        return Err(format!("{} is not a file", path.display()));
    }
    Ok(metadata.len())
}

fn check_totp(value: Option<&str>) -> Outcome {
    match value.map(str::trim).filter(|value| !value.is_empty()) {
        Some(value) => Totp::parse(value).map(|_| ()).map_err(|error| format!("the one-time code cannot be read: {error}")),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    use super::*;

    fn checked(arguments: &[&str]) -> Outcome {
        let cli = Cli::try_parse_from(["tessera"].iter().chain(arguments)).expect("arguments parse");
        check(&cli.command)
    }

    fn device(id: char, name: &str) -> DeviceView {
        DeviceView {
            fingerprint: id.to_string().repeat(43),
            name: name.into(),
            kind: "mobile".into(),
            this: false,
            added: 0,
            seen: None,
            addresses: Vec::new(),
        }
    }

    #[test]
    fn mistakes_are_found_before_the_password_is_asked() {
        for (arguments, problem) in [
            (vec!["edit", "Mail"], "nothing to change"),
            (vec!["add", "--title", "Mail", "--set", "no-equals"], "expected FIELD=VALUE"),
            (vec!["add", "--title", "Mail", "--set", "=value"], "expected FIELD=VALUE"),
            (vec!["add", "--title", "Mail", "--totp", "otpauth://hotp/x?secret=JBSWY3DPEHPK3PXP"], "one-time code cannot be read"),
            (vec!["revert", "Mail", "0"], "counted from 1"),
            (vec!["group", "move", "Work", "--to", "0"], "counted from 1"),
            (vec!["device", "add", "--name", "  "], "1 to 64 characters"),
            (vec!["device", "rename", "Pixel", &"x".repeat(65)], "1 to 64 characters"),
        ] {
            let error = checked(&arguments).expect_err(&format!("{arguments:?} should fail"));
            assert!(error.contains(problem), "{arguments:?}: {error}");
        }
        for arguments in [
            vec!["edit", "Mail", "--clear", "notes"],
            vec!["add", "--title", "Mail", "--totp", "JBSWY3DPEHPK3PXP"],
            vec!["device", "add", "--name", "Pixel, work profile"],
            vec!["group", "move", "Work", "--to", "1"],
            vec!["list"],
        ] {
            checked(&arguments).unwrap_or_else(|error| panic!("{arguments:?}: {error}"));
        }
    }

    #[test]
    #[ignore = "files and SSH keys are hidden for now"]
    fn file_mistakes_are_found_before_the_password_is_asked() {
        let directory = tempfile::TempDir::new().unwrap();
        let file = directory.path().join("key");
        std::fs::write(&file, "secret").unwrap();
        let file = file.to_str().unwrap();
        let large = directory.path().join("large");
        std::fs::File::create(&large).unwrap().set_len(MAX_ATTACHMENT as u64 + 1).unwrap();

        for (arguments, problem) in [
            (vec!["edit", "Mail", "--from-file", "notes=/nonexistent/file"], "cannot read /nonexistent/file"),
            (vec!["edit", "Mail", "--from-file", "notes=/"], "/ is not a file"),
            (vec!["attach", "Mail", large.to_str().unwrap()], "files can be up to 10.0 MiB"),
            (vec!["save", "Mail", "key", "-o", file], "already exists"),
        ] {
            let error = checked(&arguments).expect_err(&format!("{arguments:?} should fail"));
            assert!(error.contains(problem), "{arguments:?}: {error}");
        }
        for arguments in [
            vec!["add", "--title", "Mail", "--totp", "JBSWY3DPEHPK3PXP", "--from-file", &format!("notes={file}")],
            vec!["attach", "Mail", file],
        ] {
            checked(&arguments).unwrap_or_else(|error| panic!("{arguments:?}: {error}"));
        }
    }

    #[test]
    fn hidden_features_are_left_out_of_the_help_and_refused() {
        let mut cli = Cli::command();
        assert_eq!(cli.render_long_help().to_string().contains("attach"), features::FILES);
        let add = cli.find_subcommand_mut("add").expect("an add command").render_long_help().to_string();
        assert_eq!(add.contains("--from-file"), features::FILES);
        assert_eq!(add.contains("ssh"), features::SSH_KEYS);
        for (arguments, shown) in [
            (vec!["attach", "Mail", "/nonexistent/file"], features::FILES),
            (vec!["save", "Mail", "key"], features::FILES),
            (vec!["detach", "Mail", "key"], features::FILES),
            (vec!["edit", "Mail", "--from-file", "notes=/nonexistent/file"], features::FILES),
            (vec!["add", "--title", "Deploy key", "--kind", "ssh"], features::SSH_KEYS),
        ] {
            let refused = checked(&arguments).is_err_and(|error| error.contains("not available in this version"));
            assert_eq!(refused, !shown, "{arguments:?}");
        }
    }

    #[test]
    fn devices_are_found_by_id_or_exact_name_and_ambiguity_is_refused() {
        let devices = [device('a', "Pixel 11 Pro XL"), device('b', "Pixel 11 Pro XL"), device('c', "MacBook")];
        assert_eq!(find_device(&devices, "macbook").unwrap().fingerprint, "c".repeat(43));
        assert_eq!(find_device(&devices, "bbbb").unwrap().fingerprint, "b".repeat(43));
        assert!(find_device(&devices, "bbb").unwrap_err().contains("no device"), "too short to be a fingerprint");
        let ambiguous = find_device(&devices, "Pixel 11 Pro XL").unwrap_err();
        assert!(ambiguous.contains("fingerprint") && ambiguous.contains("aaaaaaaa") && ambiguous.contains("bbbbbbbb"), "{ambiguous}");
        assert!(find_device(&devices, "Pixel").unwrap_err().contains("no device"));
    }
}
