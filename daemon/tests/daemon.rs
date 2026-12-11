use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::Value;
use tempfile::TempDir;
use tessera_api::{
    ApiError, Client, Code, Created, DeviceView, Entry, ErrorCode, FieldInput, Generated, GeneratedView, InviteView, ItemView, Request,
    Revealed, SmsCode, Status, Style, SyncReport,
};
use tessera_core::Kind;
use tessera_core::item::field;
use zeroize::Zeroizing;

struct Daemon {
    child: Child,
    socket: PathBuf,
    agent: PathBuf,
    dir: TempDir,
}

impl Daemon {
    fn start(hub: Option<u16>) -> Self {
        let dir = TempDir::new().unwrap();
        let socket = dir.path().join("tessera.sock");
        let agent = dir.path().join("agent.sock");
        let mut command = Command::new(env!("CARGO_BIN_EXE_tesserad"));
        command
            .arg("--state")
            .arg(dir.path().join("state"))
            .arg("--socket")
            .arg(&socket)
            .arg("--agent")
            .arg(&agent)
            .arg("--owner")
            .arg(unsafe { libc::getuid() }.to_string())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit());
        if let Some(port) = hub {
            command.arg("--listen").arg(format!("127.0.0.1:{port}")).arg("--advertise").arg("127.0.0.1");
        }
        let child = command.spawn().unwrap();
        let started = Instant::now();
        while Client::connect(&socket).is_err() {
            assert!(started.elapsed() < Duration::from_secs(20), "the daemon did not start");
            std::thread::sleep(Duration::from_millis(50));
        }
        Self { child, socket, agent, dir }
    }

    fn client(&self) -> Client {
        Client::connect(&self.socket).unwrap()
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

fn secret(text: &str) -> Zeroizing<String> {
    Zeroizing::new(text.to_owned())
}

fn input(name: &str, value: &str) -> FieldInput {
    FieldInput { name: name.to_owned(), value: Some(secret(value)), protected: false }
}

fn unlock(client: &mut Client, password: &str) -> Result<(), ApiError> {
    client.call::<()>(&Request::Unlock { password: secret(password) })
}

fn titles(client: &mut Client) -> Vec<String> {
    client.call::<Vec<Entry>>(&Request::List).unwrap().into_iter().map(|entry| entry.title).collect()
}

#[test]
fn a_hub_and_a_paired_laptop_work_end_to_end() {
    let hub = Daemon::start(Some(free_port()));
    let mut desk = hub.client();
    let status: Status = desk.call(&Request::Status).unwrap();
    assert!(status.hub && !status.vault && !status.unlocked);
    assert_eq!(unlock(&mut desk, "whatever").unwrap_err().code, ErrorCode::NoVault);
    assert_eq!(desk.call::<()>(&Request::Init { password: secret("short") }).unwrap_err().code, ErrorCode::Invalid);
    desk.call::<()>(&Request::Init { password: secret("correct horse battery") }).unwrap();

    let created: Created = desk
        .call(&Request::Create {
            kind: Kind::Login,
            fields: vec![
                input(field::TITLE, "Mail"),
                input(field::USERNAME, "me@example.com"),
                input(field::PASSWORD, "hunter22"),
                input(field::TOTP, "JBSWY3DPEHPK3PXP"),
                input(field::URLS, "https://mail.example.com"),
            ],
            group: None,
        })
        .unwrap();
    let view: ItemView = desk.call(&Request::Item { id: created.id }).unwrap();
    let password = view.fields.iter().find(|field| field.name == field::PASSWORD).unwrap();
    assert!(password.protected && password.value.is_none());
    let revealed: Revealed = desk.call(&Request::Reveal { id: created.id, field: field::PASSWORD.into(), version: None }).unwrap();
    assert_eq!(revealed.value.as_str(), "hunter22");
    let code: Code = desk.call(&Request::Totp { id: created.id }).unwrap();
    assert_eq!(code.code.len(), 6);
    let generated: Generated = desk.call(&Request::Generate { style: Style::Strong }).unwrap();
    assert_eq!(generated.password.len(), 20);

    let mut stranger = hub.client();
    assert_eq!(stranger.call::<Vec<Entry>>(&Request::List).unwrap_err().code, ErrorCode::Locked);
    assert_eq!(unlock(&mut stranger, "wrong password").unwrap_err().code, ErrorCode::WrongPassword);

    let invite: InviteView = desk.call(&Request::Invite { name: Some("MacBook, work".into()) }).unwrap();
    let laptop = Daemon::start(None);
    let mut mbp = laptop.client();
    mbp.call::<()>(&Request::Pair { link: invite.link.clone(), name: "mbp".into() }).unwrap();
    assert_eq!(
        mbp.call::<()>(&Request::Pair { link: invite.link.clone(), name: "mbp".into() }).unwrap_err().code,
        ErrorCode::Invalid
    );
    let status: Status = mbp.call(&Request::Status).unwrap();
    assert!(status.paired && status.vault && !status.hub);
    unlock(&mut mbp, "correct horse battery").unwrap();
    assert_eq!(titles(&mut mbp), ["Mail"], "unlocking syncs first");
    let report: SyncReport = mbp.call(&Request::Sync).unwrap();
    assert_eq!(report, SyncReport::default());
    let devices: Vec<DeviceView> = desk.call(&Request::Devices).unwrap();
    assert_eq!(devices.iter().map(|device| device.name.as_str()).collect::<Vec<_>>(), ["MacBook, work"]);
    desk.call::<()>(&Request::RenameDevice { id: devices[0].id, name: "MacBook".into() }).unwrap();
    let devices: Vec<DeviceView> = desk.call(&Request::Devices).unwrap();
    assert_eq!(devices[0].name, "MacBook");

    let phone_invite: InviteView = desk.call(&Request::Invite { name: Some("Pixel, work".into()) }).unwrap();
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    runtime.block_on(async {
        let invite = tessera_net::Invite::parse(&phone_invite.link).unwrap();
        let identity = tessera_net::Identity::generate().unwrap();
        let mut phone = tessera_net::HubClient::connect(&invite.address(), &invite.hub, &identity).await.unwrap();
        phone.enroll(&invite.token, "Pixel 11 Pro XL").await.unwrap();
        phone.relay("482913", "Bank").await.unwrap();
        phone.relay("482913", "Bank").await.unwrap();
    });
    let codes: Vec<SmsCode> = desk.call(&Request::Codes).unwrap();
    assert_eq!(codes.len(), 1);
    assert_eq!((codes[0].code.as_str(), codes[0].sender.as_str(), codes[0].device.as_str()), ("482913", "Bank", "Pixel, work"));
    let codes: Vec<SmsCode> = mbp.call(&Request::Codes).unwrap();
    assert_eq!(codes.len(), 1, "a paired laptop reads codes from the hub");
    let mut locked = hub.client();
    assert_eq!(locked.call::<Vec<SmsCode>>(&Request::Codes).unwrap_err().code, ErrorCode::Locked);

    let mut quick = laptop.client();
    unlock(&mut quick, "correct horse battery").unwrap();
    quick.call::<()>(&Request::Update { id: created.id, fields: vec![input(field::TITLE, "Work mail")] }).unwrap();
    drop(quick);
    let started = std::time::Instant::now();
    while titles(&mut desk) != ["Work mail"] {
        assert!(started.elapsed() < Duration::from_secs(10), "a short session's change never reached the hub");
        std::thread::sleep(Duration::from_millis(100));
        desk.call::<SyncReport>(&Request::Sync).unwrap();
    }

    assert_eq!(
        mbp.call::<()>(&Request::ChangePassword { current: secret("not it"), new: secret("a new long password") })
            .unwrap_err()
            .code,
        ErrorCode::WrongPassword
    );
    mbp.call::<()>(&Request::ChangePassword { current: secret("correct horse battery"), new: secret("a new long password") })
        .unwrap();
    assert_eq!(titles(&mut mbp), ["Work mail"]);
    let rekeyed = desk.call::<SyncReport>(&Request::Sync).unwrap_err();
    assert_eq!(rekeyed.code, ErrorCode::Rekeyed);
    assert_eq!(unlock(&mut desk, "correct horse battery").unwrap_err().code, ErrorCode::WrongPassword);
    unlock(&mut desk, "a new long password").unwrap();
    desk.call::<SyncReport>(&Request::Sync).unwrap();
    assert_eq!(titles(&mut desk), ["Work mail"]);
}

#[test]
fn malformed_requests_get_an_error_not_a_dead_connection() {
    use std::io::{BufRead, BufReader, Write};
    let hub = Daemon::start(Some(free_port()));
    let mut stream = std::os::unix::net::UnixStream::connect(&hub.socket).unwrap();
    stream.write_all(b"{\"op\":\"nonsense\"}\n{\"op\":\"status\"}\n").unwrap();
    let mut reader = BufReader::new(stream);
    let mut first = String::new();
    reader.read_line(&mut first).unwrap();
    let first: Value = serde_json::from_str(&first).unwrap();
    assert_eq!(first["error"]["code"], "invalid");
    let mut second = String::new();
    reader.read_line(&mut second).unwrap();
    let second: Value = serde_json::from_str(&second).unwrap();
    assert_eq!(second["ok"]["hub"], true);
}

fn ssh(daemon: &Daemon, program: &str, arguments: &[&str]) -> std::process::Output {
    Command::new(program)
        .args(arguments)
        .current_dir(daemon.dir.path())
        .env("SSH_AUTH_SOCK", &daemon.agent)
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

#[test]
fn the_ssh_agent_signs_with_vault_keys_only_while_a_session_is_unlocked() {
    let daemon = Daemon::start(Some(free_port()));
    let generated = ssh(&daemon, "ssh-keygen", &["-q", "-t", "ed25519", "-N", "", "-C", "laptop", "-f", "key"]);
    assert!(generated.status.success(), "{}", String::from_utf8_lossy(&generated.stderr));
    let private = std::fs::read_to_string(daemon.dir.path().join("key")).unwrap();
    let public = std::fs::read_to_string(daemon.dir.path().join("key.pub")).unwrap();
    std::fs::rename(daemon.dir.path().join("key"), daemon.dir.path().join("moved")).unwrap();
    std::fs::write(daemon.dir.path().join("message"), "deploy").unwrap();

    let mut desk = daemon.client();
    desk.call::<()>(&Request::Init { password: secret("correct horse battery") }).unwrap();
    desk.call::<Created>(&Request::Create {
        kind: Kind::Ssh,
        fields: vec![input(field::TITLE, "Deploy key"), FieldInput {
            name: field::SSH_PRIVATE.to_owned(),
            value: Some(secret(&private)),
            protected: true,
        }],
        group: None,
    })
    .unwrap();

    let listed = ssh(&daemon, "ssh-add", &["-L"]);
    assert!(listed.status.success(), "{}", String::from_utf8_lossy(&listed.stderr));
    let listed = String::from_utf8(listed.stdout).unwrap();
    let key = public.split_whitespace().take(2).collect::<Vec<_>>().join(" ");
    assert_eq!(listed.trim(), format!("{key} Deploy key"));

    let signed = ssh(&daemon, "ssh-keygen", &["-Y", "sign", "-n", "file", "-f", "key.pub", "message"]);
    assert!(signed.status.success(), "{}", String::from_utf8_lossy(&signed.stderr));
    let checked = Command::new("sh")
        .args(["-c", "ssh-keygen -Y check-novalidate -n file -f key.pub -s message.sig < message"])
        .current_dir(daemon.dir.path())
        .output()
        .unwrap();
    assert!(checked.status.success(), "{}", String::from_utf8_lossy(&checked.stderr));

    desk.call::<()>(&Request::Lock).unwrap();
    let locked = ssh(&daemon, "ssh-add", &["-L"]);
    assert!(!locked.status.success());
    assert!(String::from_utf8_lossy(&locked.stdout).contains("no identities"));
    std::fs::remove_file(daemon.dir.path().join("message.sig")).unwrap();
    let refused = ssh(&daemon, "ssh-keygen", &["-Y", "sign", "-n", "file", "-f", "key.pub", "message"]);
    assert!(!refused.status.success());
}

#[test]
fn generated_passwords_are_kept_until_a_login_takes_them() {
    let daemon = Daemon::start(Some(free_port()));
    let mut desk = daemon.client();
    desk.call::<()>(&Request::Init { password: secret("correct horse battery") }).unwrap();
    let shop: Created = desk
        .call(&Request::KeepGenerated { password: secret("shop-secret-1"), place: Some("Firefox — Shop sign up".into()) })
        .unwrap();
    desk.call::<Created>(&Request::KeepGenerated { password: secret("bank-secret-2"), place: None }).unwrap();
    let kept: Vec<GeneratedView> = desk.call(&Request::Generated).unwrap();
    assert_eq!(kept.iter().map(|kept| kept.password.as_str()).collect::<Vec<_>>(), ["bank-secret-2", "shop-secret-1"]);
    assert_eq!(kept[1].id, shop.id);
    assert_eq!(kept[1].place.as_deref(), Some("Firefox — Shop sign up"));

    desk.call::<Created>(&Request::Create {
        kind: Kind::Login,
        fields: vec![input(field::TITLE, "Shop"), FieldInput {
            name: field::PASSWORD.to_owned(),
            value: Some(secret("shop-secret-1")),
            protected: true,
        }],
        group: None,
    })
    .unwrap();
    let kept: Vec<GeneratedView> = desk.call(&Request::Generated).unwrap();
    assert_eq!(kept.len(), 1);
    desk.call::<()>(&Request::ForgetGenerated { id: kept[0].id }).unwrap();
    assert!(desk.call::<Vec<GeneratedView>>(&Request::Generated).unwrap().is_empty());
    assert_eq!(desk.call::<()>(&Request::ForgetGenerated { id: shop.id }).unwrap_err().code, ErrorCode::NotFound);

    desk.call::<()>(&Request::Lock).unwrap();
    assert_eq!(desk.call::<Vec<GeneratedView>>(&Request::Generated).unwrap_err().code, ErrorCode::Locked);
}
