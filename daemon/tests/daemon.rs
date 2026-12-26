use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::Value;
use tempfile::TempDir;
use tessera_api::{
    ApiError, BrowserPairing, BrowserPendingView, BrowserView, Client, Code, Created, DeviceView, Entry, EntryRef, ErrorCode, Exported, ExportedPasskey, FieldInput, FieldView, Generated, GeneratedView, GroupView, GuestView, HealthView,
    HiddenDeleted, ImportReport, InviteView, ItemView, JoinView, ListenView, MoveRef, Moved, PageCardSecret, PageCardView, PageEditView, PageEdited, PageFieldChange, PageLogin, PagePasskeys, PageSaveInput, PageSaveMatch, PageSaved, PageSecret, PasskeyCreated, PasskeySigned, Request, Revealed, SearchCandidate, SmsCode, Status, Style, SyncReport, WebsiteIconView,
};
use tessera_core::Kind;
use tessera_core::members::DeviceKind;
use tessera_core::item::field;
use tessera_core::webauthn::{PasskeySaved, Reason};
use zeroize::Zeroizing;

struct Daemon {
    child: Child,
    socket: PathBuf,
    agent: PathBuf,
    dir: TempDir,
}

impl Daemon {
    fn start(listen: Option<u16>) -> Self {
        Self::launch(listen, true, false)
    }

    fn launch(listen: Option<u16>, named: bool, serves_agent: bool) -> Self {
        let dir = TempDir::new().unwrap();
        let socket = dir.path().join("tessera.sock");
        let agent = dir.path().join("agent.sock");
        let mut command = Command::new(env!("CARGO_BIN_EXE_tesserad"));
        command
            .arg("--state")
            .arg(dir.path().join("state"))
            .arg("--socket")
            .arg(&socket)
            .args(owner())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit());
        if serves_agent {
            command.arg("--agent").arg(&agent);
        }
        if let Some(port) = listen {
            command.arg("--listen").arg(format!("127.0.0.1:{port}"));
            if named {
                command.arg("--advertise").arg("127.0.0.1");
            }
        }
        let mut child = command.spawn().unwrap();
        wait_until_serving(&mut child, &socket, "start");
        Self { child, socket, agent, dir }
    }

    fn client(&self) -> Client {
        Client::connect(&self.socket).unwrap()
    }

    fn restart(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_file(&self.socket);
        let _ = std::fs::remove_file(&self.agent);
        let mut command = Command::new(env!("CARGO_BIN_EXE_tesserad"));
        command
            .arg("--state")
            .arg(self.dir.path().join("state"))
            .arg("--socket")
            .arg(&self.socket)
            .args(owner())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit());
        self.child = command.spawn().unwrap();
        wait_until_serving(&mut self.child, &self.socket, "restart");
    }
}

#[cfg(unix)]
fn owner() -> [String; 2] {
    ["--owner".to_owned(), unsafe { libc::getuid() }.to_string()]
}

#[cfg(windows)]
fn owner() -> [String; 0] {
    []
}

fn wait_until_serving(child: &mut Child, socket: &Path, what: &str) {
    let started = Instant::now();
    while Client::connect(socket).is_err() {
        if let Some(status) = child.try_wait().unwrap() {
            panic!("the daemon exited during {what}: {status}");
        }
        assert!(started.elapsed() < Duration::from_secs(120), "the daemon did not {what} in two minutes");
        std::thread::sleep(Duration::from_millis(50));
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

fn wait_for(client: &mut Client, expected: &[&str]) {
    let started = Instant::now();
    loop {
        client.call::<SyncReport>(&Request::Sync).unwrap();
        if titles(client) == expected {
            return;
        }
        assert!(started.elapsed() < Duration::from_secs(15), "{:?} never became {expected:?}", titles(client));
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn desktops_form_a_mesh_that_survives_the_device_that_started_it() {
    let founder = Daemon::start(Some(free_port()));
    let mut desk = founder.client();
    let status: Status = desk.call(&Request::Status).unwrap();
    assert!(!status.vault && !status.unlocked && status.listening.is_some());
    assert_eq!(unlock(&mut desk, "whatever").unwrap_err().code, ErrorCode::NoVault);
    assert_eq!(desk.call::<()>(&Request::Init { password: secret("short"), name: None }).unwrap_err().code, ErrorCode::Invalid);
    desk.call::<()>(&Request::Init { password: secret("correct horse battery"), name: None }).unwrap();
    assert_eq!(desk.call::<()>(&Request::Init { password: secret("correct horse battery"), name: None }).unwrap_err().code, ErrorCode::Invalid);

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

    let mut stranger = founder.client();
    assert_eq!(stranger.call::<Vec<Entry>>(&Request::List).unwrap_err().code, ErrorCode::Locked);
    assert_eq!(unlock(&mut stranger, "wrong password").unwrap_err().code, ErrorCode::WrongPassword);
    assert_eq!(stranger.call::<InviteView>(&Request::Invite { name: None }).unwrap_err().code, ErrorCode::Locked);

    let invite: InviteView = {
        let mut session = founder.client();
        unlock(&mut session, "correct horse battery").unwrap();
        session.call(&Request::Invite { name: Some("MacBook, work".into()) }).unwrap()
    };
    let laptop = Daemon::start(Some(free_port()));
    let mut mbp = laptop.client();
    mbp.call::<()>(&Request::Pair { link: invite.link.clone(), name: "mbp".into() }).unwrap();
    assert_eq!(mbp.call::<()>(&Request::Pair { link: invite.link.clone(), name: "mbp".into() }).unwrap_err().code, ErrorCode::Invalid);
    let status: Status = mbp.call(&Request::Status).unwrap();
    assert!(status.vault && status.devices >= 2);
    unlock(&mut mbp, "correct horse battery").unwrap();
    wait_for(&mut mbp, &["Mail"]);
    let devices: Vec<DeviceView> = desk.call(&Request::Devices).unwrap();
    assert_eq!(devices.len(), 2);

    assert!(mbp.call::<Vec<Entry>>(&Request::List).unwrap()[0].used.is_none());
    desk.call::<()>(&Request::Used { id: created.id }).unwrap();
    assert!(desk.call::<Vec<Entry>>(&Request::List).unwrap()[0].used.is_some());
    let started = Instant::now();
    while mbp.call::<Vec<Entry>>(&Request::List).unwrap()[0].used.is_none() {
        assert!(started.elapsed() < Duration::from_secs(15), "the use on one desktop never reached the other");
        mbp.call::<SyncReport>(&Request::Sync).unwrap();
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(titles(&mut mbp), ["Mail"], "the usage record never shows up as an entry");
    assert!(devices[0].this && devices[0].kind == "desktop");
    let macbook = devices.iter().find(|device| device.name == "MacBook, work").unwrap().fingerprint.clone();
    desk.call::<()>(&Request::RenameDevice { fingerprint: macbook.clone(), name: "MacBook".into() }).unwrap();
    let taken = devices[0].name.to_uppercase();
    assert_eq!(desk.call::<()>(&Request::RenameDevice { fingerprint: macbook.clone(), name: taken }).unwrap_err().code, ErrorCode::Invalid);
    let me = devices[0].fingerprint.clone();
    assert_eq!(desk.call::<()>(&Request::RemoveDevice { fingerprint: me }).unwrap_err().code, ErrorCode::Invalid);

    let studio_invite: InviteView = mbp.call(&Request::Invite { name: Some("Studio".into()) }).unwrap();
    let third = Daemon::start(Some(free_port()));
    let mut studio = third.client();
    studio.call::<()>(&Request::Pair { link: studio_invite.link.clone(), name: "studio".into() }).unwrap();
    unlock(&mut studio, "correct horse battery").unwrap();
    wait_for(&mut studio, &["Mail"]);

    let phone_invite: InviteView = desk.call(&Request::Invite { name: Some("Pixel, work".into()) }).unwrap();
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let phone = runtime.block_on(async {
        let invite = tessera_net::Invite::parse(&phone_invite.link).unwrap();
        let identity = tessera_net::Identity::generate().unwrap();
        let mut phone = tessera_net::PeerClient::connect(&invite.address(), &invite.peer, &identity).await.unwrap();
        phone.enroll(&invite.token, "Pixel 11 Pro XL", DeviceKind::Mobile).await.unwrap();
        phone.relay("482913", "Bank").await.unwrap();
        phone.relay("482913", "Bank").await.unwrap();
        identity.fingerprint()
    });
    let codes: Vec<SmsCode> = desk.call(&Request::Codes).unwrap();
    assert_eq!(codes.len(), 1);
    assert_eq!((codes[0].code.as_str(), codes[0].sender.as_str(), codes[0].device.as_str()), ("482913", "Bank", "Pixel, work"));
    let asked = Instant::now();
    while mbp.call::<Vec<SmsCode>>(&Request::Codes).unwrap().len() != 1 {
        assert!(asked.elapsed() < Duration::from_secs(5), "another desktop reads the codes a phone relayed elsewhere");
        std::thread::sleep(Duration::from_millis(50));
    }
    let mut locked = founder.client();
    assert_eq!(locked.call::<Vec<SmsCode>>(&Request::Codes).unwrap_err().code, ErrorCode::Locked);

    let mut quick = laptop.client();
    unlock(&mut quick, "correct horse battery").unwrap();
    quick.call::<()>(&Request::Update { id: created.id, fields: vec![input(field::TITLE, "Work mail")], revision: None }).unwrap();
    drop(quick);
    wait_for(&mut desk, &["Work mail"]);

    for name in ["Bank", "Travel"] {
        desk.call::<Created>(&Request::CreateGroup { name: name.into() }).unwrap();
    }
    let groups: Vec<GroupView> = desk.call(&Request::Groups).unwrap();
    desk.call::<()>(&Request::MoveGroup { id: groups[1].id, index: 0 }).unwrap();
    let group_names = |client: &mut Client| client.call::<Vec<GroupView>>(&Request::Groups).unwrap().into_iter().map(|group| group.name).collect::<Vec<_>>();
    assert_eq!(group_names(&mut desk), ["Travel", "Bank"]);
    let started = Instant::now();
    while group_names(&mut mbp) != ["Travel", "Bank"] {
        assert!(started.elapsed() < Duration::from_secs(15), "the group order never reached the other desktop");
        mbp.call::<SyncReport>(&Request::Sync).unwrap();
        std::thread::sleep(Duration::from_millis(100));
    }

    mbp.call::<SyncReport>(&Request::Sync).unwrap();
    let devices: Vec<DeviceView> = mbp.call(&Request::Devices).unwrap();
    assert!(devices.iter().any(|device| device.fingerprint == phone && device.name == "Pixel, work" && device.kind == "mobile"));
    mbp.call::<()>(&Request::RemoveDevice { fingerprint: phone.clone() }).unwrap();
    let devices: Vec<DeviceView> = mbp.call(&Request::Devices).unwrap();
    assert!(devices.iter().all(|device| device.fingerprint != phone));
    assert_eq!(mbp.call::<()>(&Request::RemoveDevice { fingerprint: phone }).unwrap_err().code, ErrorCode::NotFound);

    drop(desk);
    drop(stranger);
    drop(locked);
    drop(founder);
    studio.call::<()>(&Request::Update { id: created.id, fields: vec![input(field::TITLE, "Mail from the studio")], revision: None }).unwrap();
    wait_for(&mut mbp, &["Mail from the studio"]);

    assert_eq!(
        mbp.call::<()>(&Request::ChangePassword { current: secret("not it"), new: secret("a new long password") }).unwrap_err().code,
        ErrorCode::WrongPassword
    );
    mbp.call::<()>(&Request::ChangePassword { current: secret("correct horse battery"), new: secret("a new long password") }).unwrap();
    assert_eq!(titles(&mut mbp), ["Mail from the studio"]);
    let started = Instant::now();
    loop {
        studio.call::<SyncReport>(&Request::Sync).unwrap();
        match studio.call::<Vec<Entry>>(&Request::List) {
            Err(error) if error.code == ErrorCode::Rekeyed => break,
            _ => assert!(started.elapsed() < Duration::from_secs(15), "the new password never reached the studio"),
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(unlock(&mut studio, "correct horse battery").unwrap_err().code, ErrorCode::WrongPassword);
    unlock(&mut studio, "a new long password").unwrap();
    assert_eq!(titles(&mut studio), ["Mail from the studio"]);
}

#[test]
fn a_hidden_space_is_created_later_without_changing_the_master_password() {
    let daemon = Daemon::start(Some(free_port()));
    let mut desk = daemon.client();
    desk.call::<()>(&Request::Init { password: secret("correct horse battery"), name: None }).unwrap();
    desk.call::<Created>(&Request::Create { kind: Kind::Login, fields: vec![input(field::TITLE, "Mail")], group: None }).unwrap();
    let create = |current: &str, hidden: &str| Request::CreateHiddenSpace { current: secret(current), hidden: secret(hidden) };

    assert_eq!(desk.call::<()>(&create("not it", "quiet hidden room")).unwrap_err().code, ErrorCode::WrongPassword);
    assert_eq!(desk.call::<()>(&create("correct horse battery", "short")).unwrap_err().code, ErrorCode::Invalid);
    assert_eq!(desk.call::<()>(&create("correct horse battery", "correct horse battery")).unwrap_err().code, ErrorCode::Invalid);
    desk.call::<()>(&create("correct horse battery", "quiet hidden room")).unwrap();
    assert_eq!(titles(&mut desk), ["Mail"]);

    desk.call::<()>(&Request::Lock).unwrap();
    unlock(&mut desk, "quiet hidden room").unwrap();
    assert!(desk.call::<Status>(&Request::Status).unwrap().hidden);
    assert!(titles(&mut desk).is_empty());
    desk.call::<()>(&Request::Lock).unwrap();
    unlock(&mut desk, "correct horse battery").unwrap();
    assert!(!desk.call::<Status>(&Request::Status).unwrap().hidden);
    assert_eq!(titles(&mut desk), ["Mail"]);
}

#[test]
fn a_hidden_space_is_created_and_deleted_from_the_open_vault_without_the_master_password() {
    let daemon = Daemon::start(None);
    let mut desk = daemon.client();
    desk.call::<()>(&Request::Init { password: secret("correct horse battery"), name: None }).unwrap();
    desk.call::<Created>(&Request::Create { kind: Kind::Login, fields: vec![input(field::TITLE, "Mail")], group: None }).unwrap();
    let create = |hidden: &str| Request::CreateHiddenSpaceOpen { hidden: secret(hidden) };
    let delete = |password: &str| Request::DeleteHiddenSpace { password: secret(password) };

    let short = desk.call::<()>(&create("short")).unwrap_err();
    assert_eq!(short.code, ErrorCode::Invalid);
    assert!(short.message.contains("hidden password"), "{}", short.message);
    assert_eq!(desk.call::<()>(&create("correct horse battery")).unwrap_err().code, ErrorCode::Invalid);
    desk.call::<()>(&create("quiet hidden room")).unwrap();
    assert_eq!(desk.call::<()>(&create("quiet hidden room")).unwrap_err().code, ErrorCode::Invalid);
    desk.call::<()>(&Request::Lock).unwrap();
    unlock(&mut desk, "quiet hidden room").unwrap();
    desk.call::<Created>(&Request::Create { kind: Kind::Login, fields: vec![input(field::TITLE, "Quiet")], group: None }).unwrap();
    desk.call::<()>(&Request::Lock).unwrap();
    unlock(&mut desk, "correct horse battery").unwrap();

    assert_eq!(desk.call::<HiddenDeleted>(&delete("not the space")).unwrap_err().code, ErrorCode::WrongPassword);
    assert_eq!(desk.call::<HiddenDeleted>(&delete("correct horse battery")).unwrap_err().code, ErrorCode::WrongPassword);
    assert_eq!(desk.call::<HiddenDeleted>(&delete("quiet hidden room")).unwrap(), HiddenDeleted { closed: false });
    let status: Status = desk.call(&Request::Status).unwrap();
    assert!(status.unlocked && !status.hidden, "the ordinary vault stays open");
    assert_eq!(titles(&mut desk), ["Mail"]);
    desk.call::<()>(&Request::Lock).unwrap();
    assert_eq!(unlock(&mut desk, "quiet hidden room").unwrap_err().code, ErrorCode::WrongPassword);
}

#[test]
fn deleting_the_open_hidden_space_locks_the_session_without_a_message() {
    let daemon = Daemon::start(None);
    let mut desk = daemon.client();
    desk.call::<()>(&Request::InitWithHidden { password: secret("correct horse battery"), hidden: secret("quiet hidden room"), name: None }).unwrap();
    desk.call::<Created>(&Request::Create { kind: Kind::Login, fields: vec![input(field::TITLE, "Mail")], group: None }).unwrap();
    desk.call::<()>(&Request::Lock).unwrap();
    unlock(&mut desk, "quiet hidden room").unwrap();
    desk.call::<Created>(&Request::Create { kind: Kind::Login, fields: vec![input(field::TITLE, "Quiet")], group: None }).unwrap();

    let wrong = desk.call::<HiddenDeleted>(&Request::DeleteHiddenSpace { password: secret("correct horse battery") }).unwrap_err();
    assert_eq!(wrong.code, ErrorCode::WrongPassword, "only this space's password deletes it");
    assert_eq!(titles(&mut desk), ["Quiet"], "a wrong password leaves the space open");
    let deleted = desk.call::<HiddenDeleted>(&Request::DeleteHiddenSpace { password: secret("quiet hidden room") }).unwrap();
    assert_eq!(deleted, HiddenDeleted { closed: true });
    assert!(!desk.call::<Status>(&Request::Status).unwrap().unlocked);
    assert_eq!(desk.call::<Vec<Entry>>(&Request::List).unwrap_err().code, ErrorCode::Locked);
    assert_eq!(unlock(&mut desk, "quiet hidden room").unwrap_err().code, ErrorCode::WrongPassword);
    unlock(&mut desk, "correct horse battery").unwrap();
    assert_eq!(titles(&mut desk), ["Mail"]);
}

#[test]
fn a_hidden_space_deleted_from_another_session_locks_the_open_one_as_locked_not_rekeyed() {
    let daemon = Daemon::start(None);
    let mut inside = daemon.client();
    let mut outside = daemon.client();
    inside.call::<()>(&Request::InitWithHidden { password: secret("correct horse battery"), hidden: secret("quiet hidden room"), name: None }).unwrap();
    inside.call::<()>(&Request::Lock).unwrap();
    unlock(&mut inside, "quiet hidden room").unwrap();
    inside.call::<Created>(&Request::Create { kind: Kind::Login, fields: vec![input(field::TITLE, "Quiet")], group: None }).unwrap();
    unlock(&mut outside, "correct horse battery").unwrap();

    assert_eq!(outside.call::<HiddenDeleted>(&Request::DeleteHiddenSpace { password: secret("quiet hidden room") }).unwrap(), HiddenDeleted { closed: false });
    let closed = inside.call::<Vec<Entry>>(&Request::List).unwrap_err();
    assert_eq!(closed.code, ErrorCode::Locked, "{}", closed.message);
    assert!(!closed.message.contains("password"), "{}", closed.message);
    assert!(!inside.call::<Status>(&Request::Status).unwrap().unlocked);
}

#[test]
fn a_status_check_also_locks_a_hidden_session_whose_space_was_deleted_elsewhere() {
    let daemon = Daemon::start(None);
    let mut inside = daemon.client();
    let mut outside = daemon.client();
    inside.call::<()>(&Request::InitWithHidden { password: secret("correct horse battery"), hidden: secret("quiet hidden room"), name: None }).unwrap();
    inside.call::<()>(&Request::Lock).unwrap();
    unlock(&mut inside, "quiet hidden room").unwrap();
    assert!(inside.call::<Status>(&Request::Status).unwrap().hidden);
    unlock(&mut outside, "correct horse battery").unwrap();
    outside.call::<HiddenDeleted>(&Request::DeleteHiddenSpace { password: secret("quiet hidden room") }).unwrap();

    let closed = inside.call::<Status>(&Request::Status).unwrap_err();
    assert_eq!(closed.code, ErrorCode::Locked, "the status must not report an open but empty space: {}", closed.message);
    let status: Status = inside.call(&Request::Status).unwrap();
    assert!(!status.unlocked && !status.hidden, "{status:?}");
}

#[test]
fn a_password_change_elsewhere_reaches_a_hidden_session_as_rekeyed_not_as_a_silent_lock() {
    let daemon = Daemon::start(None);
    let mut inside = daemon.client();
    let mut outside = daemon.client();
    inside.call::<()>(&Request::InitWithHidden { password: secret("correct horse battery"), hidden: secret("quiet hidden room"), name: None }).unwrap();
    inside.call::<()>(&Request::Lock).unwrap();
    unlock(&mut inside, "quiet hidden room").unwrap();
    unlock(&mut outside, "correct horse battery").unwrap();
    outside.call::<()>(&Request::ChangePassword { current: secret("correct horse battery"), new: secret("a new long password") }).unwrap();

    assert_eq!(inside.call::<Vec<Entry>>(&Request::List).unwrap_err().code, ErrorCode::Rekeyed, "only a deleted space locks silently");
}

#[test]
fn inside_a_hidden_space_the_password_check_wants_that_space_password() {
    let daemon = Daemon::start(None);
    let mut desk = daemon.client();
    desk.call::<()>(&Request::InitWithHidden { password: secret("correct horse battery"), hidden: secret("quiet hidden room"), name: None }).unwrap();
    desk.call::<()>(&Request::Lock).unwrap();
    unlock(&mut desk, "quiet hidden room").unwrap();
    desk.call::<()>(&Request::VerifyPassword { password: secret("quiet hidden room") }).unwrap();
    assert_eq!(desk.call::<()>(&Request::VerifyPassword { password: secret("correct horse battery") }).unwrap_err().code, ErrorCode::WrongPassword, "the master password is not this space's password");
}

#[test]
fn guessing_hidden_passwords_through_create_is_throttled() {
    let daemon = Daemon::start(None);
    let mut desk = daemon.client();
    desk.call::<()>(&Request::InitWithHidden { password: secret("correct horse battery"), hidden: secret("quiet hidden room"), name: None }).unwrap();
    let create = || Request::CreateHiddenSpaceOpen { hidden: secret("quiet hidden room") };
    let codes: Vec<ErrorCode> = (0..3).map(|_| desk.call::<()>(&create()).unwrap_err().code).collect();
    assert_eq!(codes[..2], [ErrorCode::Invalid, ErrorCode::Invalid]);
    assert!(matches!(codes[2], ErrorCode::Throttled { .. }), "{codes:?}");
    assert!(matches!(desk.call::<()>(&Request::CreateHiddenSpaceOpen { hidden: secret("another quiet room") }).unwrap_err().code, ErrorCode::Throttled { .. }), "the wait covers every guess");
}

#[test]
fn adding_a_device_is_refused_inside_a_hidden_space_with_a_plain_reason() {
    let daemon = Daemon::start(Some(free_port()));
    let mut desk = daemon.client();
    desk.call::<()>(&Request::InitWithHidden { password: secret("correct horse battery"), hidden: secret("quiet hidden room"), name: None }).unwrap();
    desk.call::<()>(&Request::Lock).unwrap();
    unlock(&mut desk, "quiet hidden room").unwrap();
    let refused = desk.call::<InviteView>(&Request::Invite { name: None }).unwrap_err();
    assert_eq!(refused.code, ErrorCode::Invalid);
    assert_eq!(refused.message, "Open the vault with the master password to add a device");
    let scanned = desk.call::<GuestView>(&Request::GuestExpect { link: secret("TESSERA://JOIN/AE") }).unwrap_err();
    assert_eq!(scanned.message, refused.message, "a scanned code is refused before it is even read");
    assert_eq!(desk.call::<Option<GuestView>>(&Request::GuestStatus).unwrap(), None);
    assert!(desk.call::<Status>(&Request::Status).unwrap().unlocked, "the space stays open");
}

#[test]
fn wrong_hidden_space_passwords_on_delete_are_throttled_like_every_password_check() {
    let daemon = Daemon::start(None);
    let mut desk = daemon.client();
    desk.call::<()>(&Request::InitWithHidden { password: secret("correct horse battery"), hidden: secret("quiet hidden room"), name: None }).unwrap();
    let delete = |password: &str| Request::DeleteHiddenSpace { password: secret(password) };
    let mut codes = Vec::new();
    for _ in 0..3 {
        codes.push(desk.call::<HiddenDeleted>(&delete("not the space")).unwrap_err().code);
    }
    assert_eq!(codes[..2], [ErrorCode::WrongPassword, ErrorCode::WrongPassword]);
    assert!(matches!(codes[2], ErrorCode::Throttled { .. }), "{:?}", codes[2]);
    assert!(matches!(desk.call::<HiddenDeleted>(&delete("quiet hidden room")).unwrap_err().code, ErrorCode::Throttled { .. }));
    desk.call::<()>(&Request::Lock).unwrap();
    assert!(matches!(unlock(&mut desk, "quiet hidden room").unwrap_err().code, ErrorCode::Throttled { .. }), "the unlock shares the throttle");
}

#[test]
fn a_sync_while_the_hidden_space_is_open_leaves_the_ordinary_vault_clean() {
    let daemon = Daemon::start(None);
    let mut desk = daemon.client();
    desk.call::<()>(&Request::InitWithHidden { password: secret("correct horse battery"), hidden: secret("quiet hidden room"), name: None }).unwrap();
    desk.call::<Created>(&Request::Create { kind: Kind::Login, fields: vec![input(field::TITLE, "Mail")], group: None }).unwrap();
    desk.call::<()>(&Request::Lock).unwrap();
    let replica = tessera_core::sync::Replica::open(&daemon.dir.path().join("state").join("replica.db")).unwrap();
    let aux = tessera_core::hidden::aux_id(replica.header().unwrap().unwrap().vault);
    let settings = || {
        let page = replica.serve_pull("test", 0).unwrap();
        assert!(!page.more);
        page.versions.into_iter().filter(|version| version.id == aux).collect::<Vec<_>>()
    };
    let before = settings();
    assert_eq!(before.len(), 1);
    unlock(&mut desk, "quiet hidden room").unwrap();
    desk.call::<Created>(&Request::Create { kind: Kind::Login, fields: vec![input(field::TITLE, "Quiet")], group: None }).unwrap();
    desk.call::<SyncReport>(&Request::Sync).unwrap();
    desk.call::<()>(&Request::Lock).unwrap();
    assert_eq!(settings(), before, "the hidden keys never write the ordinary settings row");
    unlock(&mut desk, "correct horse battery").unwrap();
    let status: Status = desk.call(&Request::Status).unwrap();
    assert!(!status.recovery && !status.newer_format && !status.hidden, "{status:?}");
    assert_eq!(titles(&mut desk), ["Mail"]);
}

#[test]
fn a_desktop_listens_without_a_host_name_and_offers_only_a_reachable_address() {
    let daemon = Daemon::launch(Some(free_port()), false, false);
    let mut desk = daemon.client();
    let status: Status = desk.call(&Request::Status).unwrap();
    if let Some(listening) = &status.listening {
        assert!(!listening.starts_with("127.") && !listening.starts_with("[::1]"), "{listening} reaches no other device");
    }
    desk.call::<()>(&Request::Init { password: secret("correct horse battery"), name: None }).unwrap();
    match desk.call::<InviteView>(&Request::Invite { name: None }) {
        Ok(invite) => assert!(status.listening.is_some() && !invite.link.is_empty()),
        Err(error) => assert!(status.listening.is_none() && error.message.contains("no network address"), "{}", error.message),
    }
}

#[test]
fn a_link_joins_too_while_the_code_is_on_the_screen_and_a_new_vault_ends_the_waiting() {
    let desk = Daemon::start(Some(free_port()));
    let mut host = desk.client();
    host.call::<()>(&Request::Init { password: secret("correct horse battery"), name: Some("desk".into()) }).unwrap();
    let laptop = Daemon::start(None);
    let mut newcomer = laptop.client();
    newcomer.call::<ListenView>(&Request::SetListen { enabled: false, port: Some(free_port()), temporary: false }).unwrap();
    newcomer.call::<JoinView>(&Request::JoinStart).unwrap();
    let link = host.call::<InviteView>(&Request::Invite { name: None }).unwrap().link;
    newcomer.call::<()>(&Request::Pair { link, name: String::new() }).unwrap();
    assert!(newcomer.call::<JoinView>(&Request::JoinStatus).is_err(), "the code is taken off the screen");
    assert!(newcomer.call::<ListenView>(&Request::Listen).unwrap().enabled, "the others can come back to sync");

    let own = Daemon::start(None);
    let mut founder = own.client();
    founder.call::<ListenView>(&Request::SetListen { enabled: false, port: Some(free_port()), temporary: false }).unwrap();
    founder.call::<JoinView>(&Request::JoinStart).unwrap();
    founder.call::<()>(&Request::Init { password: secret("correct horse battery"), name: None }).unwrap();
    assert!(founder.call::<JoinView>(&Request::JoinStatus).is_err());
    assert!(founder.call::<ListenView>(&Request::SetListen { enabled: true, port: None, temporary: false }).unwrap().enabled, "the port is free again");
}

fn join_stage(client: &mut Client, wanted: &str) -> JoinView {
    let started = Instant::now();
    loop {
        let view = client.call::<JoinView>(&Request::JoinStatus).unwrap();
        if view.stage == wanted {
            return view;
        }
        assert!(started.elapsed() < Duration::from_secs(30), "{view:?} never became {wanted}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn let_in(newcomer: &mut Client, host: &mut Client, link: Zeroizing<String>) -> GuestView {
    host.call::<GuestView>(&Request::GuestExpect { link }).unwrap();
    assert_eq!(join_stage(newcomer, "confirm").host.as_deref(), Some("desk"));
    let started = Instant::now();
    let asked = loop {
        let guest = host.call::<Option<GuestView>>(&Request::GuestStatus).unwrap().unwrap();
        if guest.state == "asking" {
            break guest;
        }
        assert!(started.elapsed() < Duration::from_secs(20), "{guest:?} was never asked about");
        std::thread::sleep(Duration::from_millis(100));
    };
    assert_eq!(asked.kind, "desktop");
    host.call::<Option<GuestView>>(&Request::GuestAnswer { allow: true }).unwrap();
    assert!(join_stage(newcomer, "joined").complete);
    asked
}

#[test]
fn a_new_computer_shows_a_code_joins_may_start_over_and_then_opens_the_vault() {
    let desk = Daemon::start(Some(free_port()));
    let mut host = desk.client();
    host.call::<()>(&Request::Init { password: secret("correct horse battery"), name: Some("desk".into()) }).unwrap();
    host.call::<Created>(&Request::Create { kind: Kind::Login, fields: vec![input(field::TITLE, "Mail")], group: None }).unwrap();

    let laptop = Daemon::start(None);
    let mut newcomer = laptop.client();
    newcomer.call::<ListenView>(&Request::SetListen { enabled: false, port: Some(free_port()), temporary: false }).unwrap();
    assert!(newcomer.call::<JoinView>(&Request::JoinStatus).is_err(), "nothing waits before it is asked to");
    let shown = newcomer.call::<JoinView>(&Request::JoinStart).unwrap();
    let Some(link) = shown.link else {
        assert_eq!(shown.stage, "no-network", "a computer without a network says so");
        return;
    };
    let refused = newcomer.call::<GuestView>(&Request::GuestExpect { link: link.clone() }).unwrap_err();
    assert_eq!(refused.code, ErrorCode::Locked);
    let old = host.call::<InviteView>(&Request::Invite { name: None }).unwrap().link;
    let refused = host.call::<GuestView>(&Request::GuestExpect { link: old }).unwrap_err();
    assert!(refused.message.contains("already has a vault"), "{refused}");

    assert!(!let_in(&mut newcomer, &mut host, link).known);
    let status = newcomer.call::<Status>(&Request::Status).unwrap();
    assert!(status.vault && !status.unlocked);
    assert_eq!(status.joined_through.as_deref(), Some("desk"));
    assert_eq!(unlock(&mut newcomer, "some other password").unwrap_err().code, ErrorCode::WrongPassword);

    newcomer.call::<()>(&Request::JoinLeave).unwrap();
    let status = newcomer.call::<Status>(&Request::Status).unwrap();
    assert!(!status.vault && status.joined_through.is_none(), "starting over leaves nothing behind");
    assert!(!newcomer.call::<ListenView>(&Request::Listen).unwrap().enabled);

    let link = newcomer.call::<JoinView>(&Request::JoinStart).unwrap().link.unwrap();
    assert!(let_in(&mut newcomer, &mut host, link).known, "the host remembers a device it added before");
    unlock(&mut newcomer, "correct horse battery").unwrap();
    assert_eq!(titles(&mut newcomer), ["Mail"]);
    assert!(newcomer.call::<Status>(&Request::Status).unwrap().joined_through.is_none());
    assert!(newcomer.call::<()>(&Request::JoinLeave).is_err(), "an opened vault stays");
    let started = Instant::now();
    while newcomer.call::<JoinView>(&Request::JoinStatus).unwrap().reached.is_none() {
        assert!(started.elapsed() < Duration::from_secs(20), "the host never checked the way back");
        std::thread::sleep(Duration::from_millis(200));
    }
    let listen = newcomer.call::<ListenView>(&Request::Listen).unwrap();
    assert!(listen.enabled && listen.firewall.is_none(), "{listen:?}");
    newcomer.call::<()>(&Request::JoinStop).unwrap();
    assert!(newcomer.call::<ListenView>(&Request::Listen).unwrap().enabled, "the computer goes on accepting its own devices");
    assert_eq!(host.call::<Vec<DeviceView>>(&Request::Devices).unwrap().len(), 2);
}

fn device_names(client: &mut Client) -> Vec<String> {
    let mut names: Vec<String> = client.call::<Vec<DeviceView>>(&Request::Devices).unwrap().into_iter().map(|device| device.name).collect();
    names.sort();
    names
}

fn eventually(what: &str, mut ready: impl FnMut() -> bool) {
    let started = Instant::now();
    while !ready() {
        assert!(started.elapsed() < Duration::from_secs(20), "{what}");
        std::thread::sleep(Duration::from_millis(200));
    }
}

#[test]
fn computers_that_never_answer_keep_nobody_waiting() {
    let founder = Daemon::start(Some(free_port()));
    let mut desk = founder.client();
    desk.call::<()>(&Request::Init { password: secret("correct horse battery"), name: Some("desk".into()) }).unwrap();
    let fields = vec![input(field::TITLE, "Mail"), input(field::PASSWORD, "hunter22")];
    let id = desk.call::<Created>(&Request::Create { kind: Kind::Login, fields, group: None }).unwrap().id;
    let mut silent = Vec::new();
    for name in ["laptop", "tower"] {
        let port = free_port();
        let mut other = Daemon::start(Some(port));
        let link = desk.call::<InviteView>(&Request::Invite { name: Some(name.into()) }).unwrap().link;
        other.client().call::<()>(&Request::Pair { link, name: name.into() }).unwrap();
        eventually("the desk knows where the other computer is", || {
            desk.call::<Vec<DeviceView>>(&Request::Devices).unwrap().iter().any(|device| device.name == name && !device.addresses.is_empty())
        });
        let _ = other.child.kill();
        let _ = other.child.wait();
        silent.push(TcpListener::bind(("127.0.0.1", port)).unwrap());
    }
    let mut person = founder.client();
    unlock(&mut person, "correct horse battery").unwrap();
    let mut busy = founder.client();
    let syncing = std::thread::spawn(move || busy.call::<SyncReport>(&Request::Sync));
    let quick = |what: &str, asked: Instant| assert!(asked.elapsed() < Duration::from_millis(200), "{what} took {:?}", asked.elapsed());
    for _ in 0..3 {
        let asked = Instant::now();
        assert!(person.call::<Vec<SmsCode>>(&Request::Codes).unwrap().is_empty());
        quick("the codes", asked);
        let asked = Instant::now();
        assert_eq!(titles(&mut person), ["Mail"]);
        quick("the list", asked);
        let asked = Instant::now();
        person.call::<ItemView>(&Request::Item { id }).unwrap();
        quick("the details", asked);
        let asked = Instant::now();
        assert_eq!(person.call::<Revealed>(&Request::Reveal { id, field: field::PASSWORD.into(), version: None }).unwrap().value.as_str(), "hunter22");
        quick("the value", asked);
    }
    assert!(!syncing.is_finished(), "the other computers were still being asked");
    let _ = syncing.join().unwrap();
}

#[test]
fn a_third_device_hears_of_a_new_one_at_once_and_until_then_the_new_one_waits_calmly() {
    let listening = |name: &str| {
        let daemon = Daemon::start(None);
        let mut client = daemon.client();
        client.call::<ListenView>(&Request::SetListen { enabled: true, port: Some(free_port()), temporary: false }).unwrap();
        (daemon, client, name.to_owned())
    };
    let (mut desk, mut host, name) = listening("desk");
    host.call::<()>(&Request::Init { password: secret("correct horse battery"), name: Some(name) }).unwrap();
    let join = |host: &mut Client, client: &mut Client, name: &str| -> bool {
        let Ok(invite) = host.call::<InviteView>(&Request::Invite { name: None }) else {
            return false;
        };
        client.call::<()>(&Request::Pair { link: invite.link, name: name.to_owned() }).unwrap();
        true
    };
    let (mut tower, mut third, name) = listening("tower");
    if !join(&mut host, &mut third, &name) {
        return;
    }
    unlock(&mut third, "correct horse battery").unwrap();
    eventually("both know where the other one is", || {
        host.call::<Vec<DeviceView>>(&Request::Devices).unwrap().iter().all(|device| device.this || !device.addresses.is_empty())
    });

    let (laptop, mut newcomer, name) = listening("laptop");
    assert!(join(&mut host, &mut newcomer, &name));
    eventually("the third device hears of it without asking", || device_names(&mut third) == ["desk", "laptop", "tower"]);
    drop(laptop);

    let _ = tower.child.kill();
    let _ = tower.child.wait();
    let (_late, mut latecomer, name) = listening("tablet");
    assert!(join(&mut host, &mut latecomer, &name));
    unlock(&mut latecomer, "correct horse battery").unwrap();
    let _ = desk.child.kill();
    let _ = desk.child.wait();
    tower.restart();
    let mut third = tower.client();
    unlock(&mut third, "correct horse battery").unwrap();
    assert_eq!(device_names(&mut third), ["desk", "laptop", "tower"]);
    latecomer.call::<SyncReport>(&Request::Sync).unwrap();
    eventually("the newcomer says who has not heard of it", || {
        let status = latecomer.call::<Status>(&Request::Status).unwrap();
        assert_eq!(status.sync_error, None, "waiting is no failure");
        status.waiting == ["tower"]
    });
    desk.restart();
    eventually("the third device learns of it", || device_names(&mut third) == ["desk", "laptop", "tablet", "tower"]);
    eventually("the newcomer tries again by itself", || latecomer.call::<Status>(&Request::Status).unwrap().waiting.is_empty());
}

#[test]
fn malformed_requests_get_an_error_not_a_dead_connection() {
    use std::io::{BufRead, BufReader, Write};
    let hub = Daemon::start(Some(free_port()));
    let mut stream = tessera_api::local::Stream::connect(&hub.socket).unwrap();
    stream.write_all(b"{\"op\":\"nonsense\"}\n{\"op\":\"status\"}\n").unwrap();
    let mut reader = BufReader::new(stream);
    let mut first = String::new();
    reader.read_line(&mut first).unwrap();
    let first: Value = serde_json::from_str(&first).unwrap();
    assert_eq!(first["error"]["code"], "invalid");
    let mut second = String::new();
    reader.read_line(&mut second).unwrap();
    let second: Value = serde_json::from_str(&second).unwrap();
    assert!(second["ok"]["listening"].is_string());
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
#[ignore = "files and SSH keys are hidden for now"]
fn the_ssh_agent_signs_with_vault_keys_only_while_a_session_is_unlocked() {
    let daemon = Daemon::launch(Some(free_port()), true, true);
    let generated = ssh(&daemon, "ssh-keygen", &["-q", "-t", "ed25519", "-N", "", "-C", "laptop", "-f", "key"]);
    assert!(generated.status.success(), "{}", String::from_utf8_lossy(&generated.stderr));
    let private = std::fs::read_to_string(daemon.dir.path().join("key")).unwrap();
    let public = std::fs::read_to_string(daemon.dir.path().join("key.pub")).unwrap();
    std::fs::rename(daemon.dir.path().join("key"), daemon.dir.path().join("moved")).unwrap();
    std::fs::write(daemon.dir.path().join("message"), "deploy").unwrap();

    let mut desk = daemon.client();
    desk.call::<()>(&Request::Init { password: secret("correct horse battery"), name: None }).unwrap();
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
    desk.call::<()>(&Request::Init { password: secret("correct horse battery"), name: None }).unwrap();
    let shop: Created = desk
        .call(&Request::KeepGenerated { password: secret("shop-secret-1"), place: Some("Firefox — Shop sign up".into()) })
        .unwrap();
    desk.call::<Created>(&Request::KeepGenerated { password: secret("bank-secret-2"), place: None }).unwrap();
    let kept: Vec<GeneratedView> = desk.call(&Request::Generated).unwrap();
    assert_eq!(kept.iter().map(|kept| kept.password.as_str()).collect::<Vec<_>>(), ["bank-secret-2", "shop-secret-1"]);
    assert_eq!(kept[1].id, shop.id);
    assert_eq!(kept[1].place.as_deref(), Some("Firefox — Shop sign up"));

    let login = |title: &str| Request::Create {
        kind: Kind::Login,
        fields: vec![input(field::TITLE, title), FieldInput {
            name: field::PASSWORD.to_owned(),
            value: Some(secret("shop-secret-1")),
            protected: true,
        }],
        group: None,
    };
    let saved: Created = desk.call(&login("Shop")).unwrap();
    let kept: Vec<GeneratedView> = desk.call(&Request::Generated).unwrap();
    assert_eq!(kept.len(), 1);
    desk.call::<()>(&Request::ForgetGenerated { id: kept[0].id }).unwrap();
    assert!(desk.call::<Vec<GeneratedView>>(&Request::Generated).unwrap().is_empty());
    assert_eq!(desk.call::<()>(&Request::ForgetGenerated { id: shop.id }).unwrap_err().code, ErrorCode::NotFound);

    assert_eq!(desk.call::<Created>(&login(" SHOP")).unwrap_err().code, ErrorCode::Duplicate { id: saved.id });
    let outlet: Created = desk.call(&login("Outlet")).unwrap();
    let fields = vec![input(field::TITLE, "Router"), input(field::PASSWORD, "password1")];
    let router: Created = desk.call(&Request::Create { kind: Kind::Login, fields, group: None }).unwrap();
    let health: HealthView = desk.call(&Request::Health).unwrap();
    let entries = vec![EntryRef { id: outlet.id, title: "Outlet".into() }, EntryRef { id: saved.id, title: "Shop".into() }];
    assert_eq!(health.reused, [entries]);
    assert_eq!(health.weak.iter().map(|weak| (weak.id, weak.title.as_str())).collect::<Vec<_>>(), [(router.id, "Router")]);
    let words: Generated = desk.call(&Request::Generate { style: Style::Words { count: 5 } }).unwrap();
    assert!(words.password.split('-').count() == 6 && words.password.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-'));
    assert_eq!(desk.call::<Generated>(&Request::Generate { style: Style::Words { count: 3 } }).unwrap_err().code, ErrorCode::Invalid);

    desk.call::<()>(&Request::Lock).unwrap();
    assert_eq!(desk.call::<Vec<GeneratedView>>(&Request::Generated).unwrap_err().code, ErrorCode::Locked);
}

#[test]
fn a_backup_from_one_desktop_merges_into_another_once() {
    let first = Daemon::start(None);
    let mut desk = first.client();
    desk.call::<()>(&Request::Init { password: secret("correct horse battery"), name: None }).unwrap();
    desk.call::<Created>(&Request::Create { kind: Kind::Note, fields: vec![input(field::TITLE, "Recovery codes")], group: None }).unwrap();
    let wrong = desk.call::<Exported>(&Request::Export { password: secret("wrong horse battery") }).unwrap_err();
    assert_eq!(wrong.code, ErrorCode::WrongPassword);
    let exported: Exported = desk.call(&Request::Export { password: secret("correct horse battery") }).unwrap();
    let keyed = vec![input(field::TITLE, "Keyed"), input(field::PASSKEY_RP, "shop.test"), input(field::PASSKEY_ID, "AAEC"), input(field::PASSKEY_KEY, "AQID")];
    let passkey: Created = desk.call(&Request::Create { kind: Kind::Login, fields: keyed, group: None }).unwrap();
    let refused = desk.call::<ExportedPasskey>(&Request::ExportPasskey { id: passkey.id, password: secret("wrong horse battery"), credential: None }).unwrap_err();
    assert_eq!(refused.code, ErrorCode::WrongPassword, "a passkey leaves only with the master password");
    let file: ExportedPasskey = desk.call(&Request::ExportPasskey { id: passkey.id, password: secret("correct horse battery"), credential: None }).unwrap();
    assert!(file.file.contains("\"relyingParty\": \"shop.test\""));

    let second = Daemon::start(None);
    let mut laptop = second.client();
    laptop.call::<()>(&Request::Init { password: secret("another master password"), name: None }).unwrap();
    laptop.call::<Created>(&Request::Create { kind: Kind::Note, fields: vec![input(field::TITLE, "Shopping")], group: None }).unwrap();
    let refused = laptop
        .call::<ImportReport>(&Request::Import { data: exported.data.clone(), password: secret("another master password") })
        .unwrap_err();
    assert_eq!(refused.code, ErrorCode::WrongPassword, "a backup opens with the password it was made with");
    let broken = laptop.call::<ImportReport>(&Request::Import { data: secret("not base64!"), password: secret("x") }).unwrap_err();
    assert_eq!(broken.code, ErrorCode::Invalid);
    let report: ImportReport =
        laptop.call(&Request::Import { data: exported.data.clone(), password: secret("correct horse battery") }).unwrap();
    assert_eq!(report, ImportReport { added: 1, merged: 0, skipped: 0 });
    let again: ImportReport = laptop.call(&Request::Import { data: exported.data, password: secret("correct horse battery") }).unwrap();
    assert_eq!(again.added, 0);
    assert_eq!(titles(&mut laptop), ["Recovery codes", "Shopping"]);
}

#[test]
fn a_keepass_export_imports_exports_and_undoes_through_the_daemon() {
    use std::fs;
    use tessera_api::{ActivityView, ExportedFile, FileImportReport, ImportChoices, ImportPreviewView, Placement, UndoPreviewView, Undone};
    let daemon = Daemon::start(None);
    let mut client = daemon.client();
    client.call::<()>(&Request::Init { password: secret("correct horse battery"), name: None }).unwrap();
    let xml = fs::canonicalize(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures/keepassxc.xml")).unwrap();
    let xml = xml.to_string_lossy().into_owned();
    let preview: ImportPreviewView = client
        .call(&Request::ImportPreview { path: xml.clone(), password: None, key_file: None })
        .unwrap();
    assert_eq!((preview.total, preview.passkeys), (20, 1));
    let report: FileImportReport = client
        .call(&Request::ImportFile {
            path: xml.clone(),
            password: None,
            key_file: None,
            placement: Placement::Group { name: "KeePassXC".into() },
            choices: ImportChoices::default(),
        })
        .unwrap();
    assert_eq!(report.added, 19);
    assert_eq!(titles(&mut client).len(), 19);
    let activity: Vec<ActivityView> = client.call(&Request::Activity).unwrap();
    assert_eq!(activity[0].id, report.activity);
    assert_eq!(activity[0].action, "import");
    assert_eq!(activity[0].placement, "group KeePassXC");
    let preview: UndoPreviewView = client.call(&Request::UndoPreview { activity: report.activity }).unwrap();
    assert_eq!((preview.entries, preview.edited, preview.restored, preview.undone), (19, 0, 0, false));
    let undone: Undone = client.call(&Request::UndoImport { activity: report.activity }).unwrap();
    assert_eq!(undone.trashed, 19);
    assert!(titles(&mut client).is_empty());
    let activity: Vec<ActivityView> = client.call(&Request::Activity).unwrap();
    assert!(activity[0].undone.is_some());

    let report: FileImportReport = client
        .call(&Request::ImportFile {
            path: xml.clone(),
            password: None,
            key_file: None,
            placement: Placement::KeepFolders,
            choices: ImportChoices::default(),
        })
        .unwrap();
    assert_eq!(report.added, 19);
    let directory = TempDir::new().unwrap();
    let backup = directory.path().join("backup.tessera");
    let backup_path = backup.to_string_lossy().into_owned();
    let outcome: ExportedFile = client
        .call(&Request::ExportFile {
            password: secret("correct horse battery"),
            path: backup_path.clone(),
            overwrite: false,
        })
        .unwrap();
    assert!(!outcome.activity.to_string().is_empty());
    assert!(fs::metadata(&backup).unwrap().len() > 0);
    #[cfg(unix)]
    assert_eq!(std::os::unix::fs::PermissionsExt::mode(&fs::metadata(&backup).unwrap().permissions()) & 0o777, 0o600, "only the owner reads the export");
    let refused = client
        .call::<ExportedFile>(&Request::ExportFile {
            password: secret("correct horse battery"),
            path: backup_path.clone(),
            overwrite: false,
        })
        .unwrap_err();
    assert!(refused.message.contains("already exists"), "{}", refused.message);
    client
        .call::<ExportedFile>(&Request::ExportFile {
            password: secret("correct horse battery"),
            path: backup_path,
            overwrite: true,
        })
        .unwrap();
    let kdbx = fs::canonicalize(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures/keepassxc-keyfile-argon2id.kdbx")).unwrap();
    let kdbx = kdbx.to_string_lossy().into_owned();
    let keyfile = fs::canonicalize(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures/keepassxc-keyfile.key")).unwrap();
    let keyfile = keyfile.to_string_lossy().into_owned();
    let preview: ImportPreviewView = client
        .call(&Request::ImportPreview { path: kdbx.clone(), password: Some(secret("probe-pass")), key_file: Some(keyfile.clone()) })
        .unwrap();
    assert_eq!(preview.total, 20);
    let wrong = client
        .call::<ImportPreviewView>(&Request::ImportPreview { path: kdbx, password: Some(secret("wrong-pass")), key_file: Some(keyfile) })
        .unwrap_err();
    assert_eq!(wrong.code, ErrorCode::WrongPassword);
}

#[test]
fn import_paths_fail_clearly_for_missing_directories_and_large_files() {
    let daemon = Daemon::start(None);
    let mut client = daemon.client();
    client.call::<()>(&Request::Init { password: secret("correct horse battery"), name: None }).unwrap();
    let nowhere = std::env::temp_dir().join("definitely/not/here.xml").to_string_lossy().into_owned();
    let missing = client
        .call::<tessera_api::ImportPreviewView>(&Request::ImportPreview { path: nowhere.clone(), password: None, key_file: None })
        .unwrap_err();
    assert!(missing.message.contains("cannot read") && missing.message.contains(&nowhere), "{}", missing.message);
    let directory = TempDir::new().unwrap();
    let path = directory.path().to_path_buf();
    let directory_error = client
        .call::<tessera_api::ImportPreviewView>(&Request::ImportPreview { path: path.to_string_lossy().into_owned(), password: None, key_file: None })
        .unwrap_err();
    assert!(directory_error.message.contains("not a file"), "{}", directory_error.message);
    let large = directory.path().join("huge.xml");
    std::fs::File::create(&large).unwrap().set_len(tessera_core::import::MAX_FILE as u64 + 1).unwrap();
    let too_large = client
        .call::<tessera_api::ImportPreviewView>(&Request::ImportPreview { path: large.to_string_lossy().into_owned(), password: None, key_file: None })
        .unwrap_err();
    assert!(too_large.message.contains("larger than"), "{}", too_large.message);
    let relative = client
        .call::<tessera_api::ImportPreviewView>(&Request::ImportPreview { path: "relative.xml".into(), password: None, key_file: None })
        .unwrap_err();
    assert!(relative.message.contains("absolute"), "{}", relative.message);
    let key_error = client
        .call::<tessera_api::ImportPreviewView>(&Request::ImportPreview {
            path: std::fs::canonicalize(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures/keepassxc.xml"))
                .unwrap()
                .to_string_lossy()
                .into_owned(),
            password: None,
            key_file: Some(std::env::temp_dir().join("missing.key").to_string_lossy().into_owned()),
        })
        .unwrap_err();
    assert!(key_error.message.contains("cannot read"), "{}", key_error.message);
    let profile = std::fs::canonicalize(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures/firefox-profile"))
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let preview: tessera_api::ImportPreviewView = client
        .call(&Request::ImportPreview { path: profile, password: None, key_file: None })
        .unwrap();
    assert_eq!((preview.format, preview.source.as_str(), preview.total), (tessera_api::ImportFormat::FirefoxCsv, "firefox", 5));
}

#[test]
fn import_review_rows_choices_changed_file_and_undo_replace_through_the_daemon() {
    use tessera_api::{
        ConflictChoice, FileImportReport, ImportChoices, ImportPreviewView, Placement, PreviewRowView, Revealed, RowStatusView,
        UndoPreviewView, Undone,
    };
    let daemon = Daemon::start(None);
    let mut client = daemon.client();
    client.call::<()>(&Request::Init { password: secret("correct horse battery"), name: None }).unwrap();
    let mail: Created = client
        .call(&Request::Create {
            kind: Kind::Login,
            fields: vec![
                input(field::TITLE, "Mail"),
                input(field::USERNAME, "me@example.com"),
                FieldInput { name: field::PASSWORD.to_owned(), value: Some(secret("old-secret")), protected: true },
            ],
            group: None,
        })
        .unwrap();
    let directory = TempDir::new().unwrap();
    let file = directory.path().join("review.xml");
    let xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<KeePassFile><Meta><DatabaseName>Review</DatabaseName></Meta><Root><Group><UUID>F69os494TDK6douojK65vQ==</UUID><Name>Passwords</Name>
<Entry><UUID>AAECAwQFBgcICQoLDA0ODw==</UUID><String><Key>Title</Key><Value>Mail</Value></String><String><Key>UserName</Key><Value>me@example.com</Value></String><String><Key>Password</Key><Protected>True</Protected><Value>new-secret</Value></String></Entry>
<Entry><UUID>AQEBAQEBAQEBAQEBAQEBAQ==</UUID><String><Key>Title</Key><Value>Fresh</Value></String><String><Key>UserName</Key><Value>fresh@example.com</Value></String><String><Key>Password</Key><Protected>True</Protected><Value>fresh-secret</Value></String></Entry>
</Group></Root></KeePassFile>"#;
    std::fs::write(&file, xml).unwrap();
    let path = file.to_string_lossy().into_owned();
    let preview: ImportPreviewView = client.call(&Request::ImportPreview { path: path.clone(), password: None, key_file: None }).unwrap();
    assert_eq!(preview.rows.len(), 2);
    let conflict = preview.rows.iter().find(|row| row.title == "Mail").unwrap();
    let fresh = preview.rows.iter().find(|row| row.title == "Fresh").unwrap();
    assert!(matches!(conflict.status, RowStatusView::Conflict { existing_id, ref changed_fields, .. } if existing_id == mail.id && changed_fields.iter().any(|name| name == "password")));
    assert!(fresh.checked_by_default && matches!(fresh.status, RowStatusView::New));
    let serialized = serde_json::to_string(&preview).unwrap();
    assert!(!serialized.contains("old-secret") && !serialized.contains("new-secret") && !serialized.contains("fresh-secret"), "preview never carries secret values");
    let changed_fields = match &conflict.status {
        RowStatusView::Conflict { changed_fields, .. } => changed_fields.clone(),
        _ => Vec::new(),
    };
    assert!(!changed_fields.iter().any(|name| name.contains("secret")));

    let report: FileImportReport = client
        .call(&Request::ImportFile {
            path: path.clone(),
            password: None,
            key_file: None,
            placement: Placement::General,
            choices: ImportChoices { keys: Some(vec![fresh.key.clone()]), conflicts: Default::default(), default_conflict: ConflictChoice::KeepBoth },
        })
        .unwrap();
    assert_eq!((report.added, report.replaced), (1, 0));
    assert_eq!(titles(&mut client), ["Fresh", "Mail"]);

    let mut conflicts = std::collections::BTreeMap::new();
    conflicts.insert(conflict.key.clone(), ConflictChoice::Replace);
    let report: FileImportReport = client
        .call(&Request::ImportFile {
            path: path.clone(),
            password: None,
            key_file: None,
            placement: Placement::General,
            choices: ImportChoices { keys: Some(vec![conflict.key.clone()]), conflicts, default_conflict: ConflictChoice::KeepBoth },
        })
        .unwrap();
    assert_eq!((report.added, report.replaced, report.copied), (0, 1, 0));
    let revealed: Revealed = client.call(&Request::Reveal { id: mail.id, field: field::PASSWORD.to_owned(), version: None }).unwrap();
    assert_eq!(&*revealed.value, "new-secret");
    let undo: UndoPreviewView = client.call(&Request::UndoPreview { activity: report.activity }).unwrap();
    assert_eq!((undo.entries, undo.edited, undo.restored, undo.undone), (0, 0, 1, false));
    let undone: Undone = client.call(&Request::UndoImport { activity: report.activity }).unwrap();
    assert_eq!(undone.trashed, 0);
    let revealed: Revealed = client.call(&Request::Reveal { id: mail.id, field: field::PASSWORD.to_owned(), version: None }).unwrap();
    assert_eq!(&*revealed.value, "old-secret");

    let changed = xml.replace("<Entry><UUID>AAECAwQFBgcICQoLDA0ODw==</UUID><String><Key>Title</Key><Value>Mail</Value></String><String><Key>UserName</Key><Value>me@example.com</Value></String><String><Key>Password</Key><Protected>True</Protected><Value>new-secret</Value></String></Entry>", "");
    std::fs::write(&file, changed).unwrap();
    let error = client
        .call::<FileImportReport>(&Request::ImportFile {
            path,
            password: None,
            key_file: None,
            placement: Placement::General,
            choices: ImportChoices { keys: Some(vec![conflict.key.clone()]), conflicts: Default::default(), default_conflict: ConflictChoice::KeepBoth },
        })
        .unwrap_err();
    assert_eq!(error.message, "The file changed since it was read; read it again");
    let _: Option<PreviewRowView> = None;
}

#[test]
fn a_computer_that_reached_nobody_does_not_claim_a_sync() {
    let desk = Daemon::start(Some(free_port()));
    let mut client = desk.client();
    client.call::<()>(&Request::Init { password: secret("correct horse battery"), name: None }).unwrap();
    unlock(&mut client, "correct horse battery").unwrap();
    assert_eq!(client.call::<SyncReport>(&Request::Sync).unwrap().peers, 0);
    assert_eq!(client.call::<Status>(&Request::Status).unwrap().last_sync, None);
}

#[test]
fn a_laptop_restores_a_backup_as_its_own_vault() {
    let founder = Daemon::start(None);
    let mut desk = founder.client();
    desk.call::<()>(&Request::Init { password: secret("correct horse battery"), name: None }).unwrap();
    desk.call::<Created>(&Request::Create { kind: Kind::Login, fields: vec![input(field::TITLE, "Mail"), input(field::PASSWORD, "hunter22")], group: None }).unwrap();
    let exported: Exported = desk.call(&Request::Export { password: secret("correct horse battery") }).unwrap();

    let laptop = Daemon::start(None);
    let mut fresh = laptop.client();
    let status: Status = fresh.call(&Request::Status).unwrap();
    assert!(!status.vault);
    let broken = fresh.call::<ImportReport>(&Request::RestoreBackup { data: secret("not base64!"), password: secret("x"), name: "Laptop".into() }).unwrap_err();
    assert_eq!(broken.code, ErrorCode::Invalid);
    let wrong = fresh
        .call::<ImportReport>(&Request::RestoreBackup { data: exported.data.clone(), password: secret("wrong horse battery"), name: "Laptop".into() })
        .unwrap_err();
    assert_eq!(wrong.code, ErrorCode::WrongPassword);
    let status: Status = fresh.call(&Request::Status).unwrap();
    assert!(!status.vault, "a refused restore leaves the computer without a vault");
    let report: ImportReport =
        fresh.call(&Request::RestoreBackup { data: exported.data.clone(), password: secret("correct horse battery"), name: "Laptop".into() }).unwrap();
    assert_eq!(report, ImportReport { added: 1, merged: 0, skipped: 0 });
    let status: Status = fresh.call(&Request::Status).unwrap();
    assert!(status.vault && status.unlocked, "the restored vault is open at once");
    assert_eq!(titles(&mut fresh), ["Mail"]);
    let devices: Vec<DeviceView> = fresh.call(&Request::Devices).unwrap();
    let me = devices.iter().find(|device| device.this).unwrap();
    assert_eq!((me.name.as_str(), me.kind.as_str()), ("Laptop", "desktop"));
    let again = fresh.call::<ImportReport>(&Request::RestoreBackup { data: exported.data, password: secret("correct horse battery"), name: "Again".into() }).unwrap_err();
    assert_eq!(again.code, ErrorCode::Invalid);
}

#[test]
fn a_restored_backup_keeps_the_hidden_space() {
    let founder = Daemon::start(None);
    let mut desk = founder.client();
    desk.call::<()>(&Request::InitWithHidden { password: secret("correct horse battery"), hidden: secret("quiet hidden room"), name: None }).unwrap();
    desk.call::<Created>(&Request::Create { kind: Kind::Login, fields: vec![input(field::TITLE, "Mail")], group: None }).unwrap();
    desk.call::<()>(&Request::Lock).unwrap();
    unlock(&mut desk, "quiet hidden room").unwrap();
    desk.call::<Created>(&Request::Create { kind: Kind::Login, fields: vec![input(field::TITLE, "Quiet")], group: None }).unwrap();
    desk.call::<()>(&Request::Lock).unwrap();
    unlock(&mut desk, "correct horse battery").unwrap();
    let exported: Exported = desk.call(&Request::Export { password: secret("correct horse battery") }).unwrap();

    let laptop = Daemon::start(None);
    let mut fresh = laptop.client();
    fresh.call::<ImportReport>(&Request::RestoreBackup { data: exported.data, password: secret("correct horse battery"), name: "Laptop".into() }).unwrap();
    assert_eq!(titles(&mut fresh), ["Mail"]);
    fresh.call::<()>(&Request::Lock).unwrap();
    unlock(&mut fresh, "quiet hidden room").unwrap();
    assert!(fresh.call::<Status>(&Request::Status).unwrap().hidden, "the hidden password opens the restored hidden space");
    assert_eq!(titles(&mut fresh), ["Quiet"]);
}

#[test]
fn listening_can_be_changed_without_a_restart_and_the_flag_wins() {
    let daemon = Daemon::start(None);
    let mut client = daemon.client();
    let view: ListenView = client.call(&Request::Listen).unwrap();
    assert!(!view.enabled && !view.managed);
    assert_eq!(client.call::<InviteView>(&Request::Invite { name: None }).unwrap_err().code, ErrorCode::Locked);
    client.call::<()>(&Request::Init { password: secret("correct horse battery"), name: None }).unwrap();
    let refused = client.call::<InviteView>(&Request::Invite { name: None }).unwrap_err();
    assert_eq!(refused.code, ErrorCode::Invalid, "the daemon does not listen yet");

    let port = free_port();
    let view: ListenView = client.call(&Request::SetListen { enabled: true, port: Some(port), temporary: false }).unwrap();
    assert!(view.enabled && !view.managed);
    if let Some(address) = &view.address {
        assert!(address.ends_with(&format!(":{port}")));
        let invite: InviteView = client.call(&Request::Invite { name: Some("Phone".into()) }).unwrap();
        assert!(!invite.link.is_empty());
    } else {
        let refused = client.call::<InviteView>(&Request::Invite { name: Some("Phone".into()) }).unwrap_err();
        assert!(refused.message.contains("no network address"), "{}", refused.message);
    }
    let status: Status = client.call(&Request::Status).unwrap();
    assert_eq!(status.listening, view.address);

    let view: ListenView = client.call(&Request::SetListen { enabled: false, port: None, temporary: false }).unwrap();
    assert!(!view.enabled && view.address.is_none());
    let status: Status = client.call(&Request::Status).unwrap();
    assert!(status.listening.is_none());
    assert_eq!(client.call::<InviteView>(&Request::Invite { name: None }).unwrap_err().code, ErrorCode::Invalid);

    let started = Instant::now();
    let view: ListenView = loop {
        match client.call::<ListenView>(&Request::SetListen { enabled: true, port: Some(port), temporary: false }) {
            Ok(view) => break view,
            Err(error) if started.elapsed() < Duration::from_secs(10) => {
                assert_eq!(error.code, ErrorCode::Network, "{}", error.message);
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(error) => panic!("the listener did not come back: {}", error.message),
        }
    };
    assert!(view.enabled);

    let managed = Daemon::start(Some(free_port()));
    let mut client = managed.client();
    let view: ListenView = client.call(&Request::Listen).unwrap();
    assert!(view.enabled && view.managed && view.address.is_some());
    let refused = client.call::<ListenView>(&Request::SetListen { enabled: false, port: None, temporary: false }).unwrap_err();
    assert_eq!(refused.code, ErrorCode::Invalid);
    let status: Status = client.call(&Request::Status).unwrap();
    assert!(status.listening.is_some());
}

#[test]
fn many_entries_move_in_one_request() {
    let daemon = Daemon::start(None);
    let mut client = daemon.client();
    client.call::<()>(&Request::Init { password: secret("correct horse battery"), name: None }).unwrap();
    let group: Created = client.call(&Request::CreateGroup { name: "Work".into() }).unwrap();
    let first: Created = client.call(&Request::Create { kind: Kind::Login, fields: vec![input(field::TITLE, "GitHub")], group: None }).unwrap();
    let second: Created = client.call(&Request::Create { kind: Kind::Login, fields: vec![input(field::TITLE, "GitLab")], group: None }).unwrap();
    let moved: Moved = client
        .call(&Request::MoveMany {
            moves: vec![
                MoveRef { id: first.id, group: Some(group.id) },
                MoveRef { id: second.id, group: Some(group.id) },
            ],
        })
        .unwrap();
    assert_eq!(moved.moved, 2);
    let entries: Vec<Entry> = client.call(&Request::List).unwrap();
    assert!(entries.iter().all(|entry| entry.group.as_ref().is_some_and(|group| group.name == "Work")));
    let moved: Moved = client.call(&Request::MoveMany { moves: vec![MoveRef { id: first.id, group: None }] }).unwrap();
    assert_eq!(moved.moved, 1);
    let entries: Vec<Entry> = client.call(&Request::List).unwrap();
    assert_eq!(entries.iter().filter(|entry| entry.group.is_none()).map(|entry| entry.title.as_str()).collect::<Vec<_>>(), ["GitHub"]);
    let missing = client
        .call::<Moved>(&Request::MoveMany { moves: vec![MoveRef { id: second.id, group: Some(tessera_core::Id([9; 16])) }] })
        .unwrap_err();
    assert_eq!(missing.code, ErrorCode::NotFound);
}

#[test]
fn the_device_name_typed_when_creating_a_vault_is_kept() {
    let mut daemon = Daemon::start(None);
    let mut client = daemon.client();
    client.call::<()>(&Request::Init { password: secret("correct horse battery"), name: Some("Desk by the window".into()) }).unwrap();
    let devices: Vec<DeviceView> = client.call(&Request::Devices).unwrap();
    let me = devices.iter().find(|device| device.this).unwrap();
    assert_eq!(me.name, "Desk by the window");
    assert_eq!((me.release.as_deref(), me.protocol), (Some(tessera_core::RELEASE), tessera_core::members::APP_VERSION), "the daemon publishes its release in its profile");
    assert!(me.last_seen.is_some() && !me.behind && !me.outdated && !me.silent, "{me:?}");
    drop(client);

    daemon.restart();
    let mut client = daemon.client();
    client.call::<()>(&Request::Unlock { password: secret("correct horse battery") }).unwrap();
    let devices: Vec<DeviceView> = client.call(&Request::Devices).unwrap();
    let me = devices.iter().find(|device| device.this).unwrap();
    assert_eq!(me.name, "Desk by the window", "the chosen device name survives a daemon restart");
    let exported: Exported = client.call(&Request::Export { password: secret("correct horse battery") }).unwrap();
    assert!(!exported.data.is_empty());
    let activity: Vec<tessera_api::ActivityView> = client.call(&Request::Activity).unwrap();
    assert_eq!(activity[0].device, "Desk by the window", "the journal keeps the chosen name");
}

#[test]
fn notes_are_found_by_their_text_and_say_whether_they_are_formatted() {
    let daemon = Daemon::start(None);
    let mut client = daemon.client();
    client.call::<()>(&Request::Init { password: secret("correct horse battery"), name: None }).unwrap();
    let create = |client: &mut Client, kind: Kind, fields: Vec<FieldInput>| client.call::<Created>(&Request::Create { kind, fields, group: None }).unwrap().id;
    let trip = create(&mut client, Kind::Note, vec![input(field::TITLE, "Trip"), input(field::NOTES, "# Rome\n- Book the Colosseum tour")]);
    let diary = create(&mut client, Kind::Note, vec![input(field::TITLE, "Diary"), FieldInput { name: field::NOTES.into(), value: Some(secret("Colosseum at night")), protected: true }]);
    let plain = create(&mut client, Kind::Note, vec![input(field::TITLE, "Shopping"), input(field::NOTES, "milk and bread")]);
    let mail = create(&mut client, Kind::Login, vec![input(field::TITLE, "Rome mail"), input(field::USERNAME, "me@example.com")]);

    let view: ItemView = client.call(&Request::Item { id: trip }).unwrap();
    assert!(view.markdown, "a note written in Markdown is shown formatted");
    let view: ItemView = client.call(&Request::Item { id: plain }).unwrap();
    assert!(!view.markdown, "a plain note stays plain");

    let candidate = |id, title: &str| SearchCandidate { id: Some(id), title: title.into(), ..SearchCandidate::default() };
    let candidates = vec![candidate(mail, "Rome mail"), candidate(diary, "Diary"), candidate(trip, "Trip"), candidate(plain, "Shopping")];
    let search = |client: &mut Client, query: &str| client.call::<Vec<usize>>(&Request::Search { query: query.into(), candidates: candidates.clone() }).unwrap();
    assert_eq!(search(&mut client, "colosseum"), [2], "the note text is searched, a protected note is not");
    assert_eq!(search(&mut client, "rome colosseum"), [2], "every word of the query is found in the same entry");
    assert_eq!(search(&mut client, "rome").len(), 2, "a title match and a note text match are both found");
    assert!(search(&mut client, "night").is_empty(), "words of a protected note never show up in search");
    let blank = SearchCandidate { title: "Trip".into(), ..SearchCandidate::default() };
    let found: Vec<usize> = client.call(&Request::Search { query: "colosseum".into(), candidates: vec![blank] }).unwrap();
    assert!(found.is_empty(), "a candidate without an id ranks by what it carries");

    let mut stranger = daemon.client();
    assert_eq!(stranger.call::<Vec<usize>>(&Request::Search { query: "rome".into(), candidates }).unwrap_err().code, ErrorCode::Locked);
}

#[test]
fn a_temporary_listener_belongs_to_the_session_that_started_it() {
    let daemon = Daemon::start(None);
    let mut owner = daemon.client();
    owner.call::<()>(&Request::Init { password: secret("correct horse battery"), name: None }).unwrap();
    let mut other = daemon.client();
    let port = free_port();
    let view: ListenView = owner.call(&Request::SetListen { enabled: true, port: Some(port), temporary: true }).unwrap();
    assert!(view.enabled);
    drop(owner);
    let started = Instant::now();
    loop {
        let view: ListenView = other.call(&Request::Listen).unwrap();
        if !view.enabled {
            break;
        }
        assert!(started.elapsed() < Duration::from_secs(10), "the temporary listener ends with the dialog's session, not the last one");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn a_temporary_request_cannot_take_over_a_permanent_listener() {
    let daemon = Daemon::start(None);
    let mut client = daemon.client();
    client.call::<()>(&Request::Init { password: secret("correct horse battery"), name: None }).unwrap();
    let port = free_port();
    let view: ListenView = client.call(&Request::SetListen { enabled: true, port: Some(port), temporary: false }).unwrap();
    assert!(view.enabled);
    let mut guest = daemon.client();
    let view: ListenView = guest.call(&Request::SetListen { enabled: true, port: Some(port), temporary: true }).unwrap();
    assert!(view.enabled);
    drop(guest);
    std::thread::sleep(Duration::from_millis(200));
    let view: ListenView = client.call(&Request::Listen).unwrap();
    assert!(view.enabled, "the user's permanent listener stays on");
}

#[test]
fn a_temporary_listener_adopted_as_permanent_outlives_its_release() {
    let mut daemon = Daemon::start(None);
    let mut owner = daemon.client();
    owner.call::<()>(&Request::Init { password: secret("correct horse battery"), name: None }).unwrap();
    let port = free_port();
    let view: ListenView = owner.call(&Request::SetListen { enabled: true, port: Some(port), temporary: true }).unwrap();
    assert!(view.enabled);
    let mut settings = daemon.client();
    let view: ListenView = settings.call(&Request::SetListen { enabled: true, port: Some(port), temporary: false }).unwrap();
    assert!(view.enabled);
    let view: ListenView = owner.call(&Request::SetListen { enabled: false, port: None, temporary: true }).unwrap();
    assert!(view.enabled, "releasing the dialog's listener leaves the one the user turned on");
    drop(owner);
    std::thread::sleep(Duration::from_millis(200));
    let view: ListenView = settings.call(&Request::Listen).unwrap();
    assert!(view.enabled, "the end of the dialog's session leaves it too");
    drop(settings);
    daemon.restart();
    let mut client = daemon.client();
    let view: ListenView = client.call(&Request::Listen).unwrap();
    assert!(view.enabled, "the user's choice is stored");
}

#[test]
fn a_temporary_listener_is_not_stored_and_ends_with_the_session() {
    let mut daemon = Daemon::start(None);
    let mut client = daemon.client();
    client.call::<()>(&Request::Init { password: secret("correct horse battery"), name: None }).unwrap();
    let port = free_port();
    let view: ListenView = client.call(&Request::SetListen { enabled: true, port: Some(port), temporary: true }).unwrap();
    assert!(view.enabled);
    drop(client);
    let started = Instant::now();
    loop {
        let mut probe = daemon.client();
        let view: ListenView = probe.call(&Request::Listen).unwrap();
        if !view.enabled {
            break;
        }
        assert!(started.elapsed() < Duration::from_secs(10), "the temporary listener ends when the session closes");
        std::thread::sleep(Duration::from_millis(50));
    }
    daemon.restart();
    let mut client = daemon.client();
    let view: ListenView = client.call(&Request::Listen).unwrap();
    assert!(!view.enabled, "a temporary listener is not stored as the user's setting");
    let view: ListenView = client.call(&Request::SetListen { enabled: true, port: Some(port), temporary: true }).unwrap();
    assert!(view.enabled);
    drop(client);
    std::thread::sleep(Duration::from_millis(200));
    daemon.restart();
    let mut client = daemon.client();
    let view: ListenView = client.call(&Request::Listen).unwrap();
    assert!(!view.enabled, "a temporary listener is not left listening after a restart");
}

const BROWSER: &str = "f3Kq9vXn2LmP8sTzR4wYb7cJh1dGe6uA0oNiVkEx5yQ";

fn pair(browser: &mut Client, desk: &mut Client) {
    let pairing: BrowserPairing = browser.call(&Request::BrowserPair { name: "Firefox".into(), token: secret(BROWSER) }).unwrap();
    let code = pairing.code.expect("a code to confirm");
    desk.call::<()>(&Request::BrowserAnswer { code, allow: true }).unwrap();
}

#[test]
fn a_browser_reaches_the_vault_only_after_the_user_pairs_it_in_an_unlocked_app() {
    let daemon = Daemon::start(None);
    let mut desk = daemon.client();
    desk.call::<()>(&Request::Init { password: secret("correct horse battery"), name: None }).unwrap();
    let fields = vec![input(field::TITLE, "GitHub"), input(field::PASSWORD, "GitHub secret"), input(field::URLS, "https://github.com")];
    desk.call::<Created>(&Request::Create { kind: Kind::Login, fields, group: None }).unwrap();
    let mut browser = daemon.client();
    let state = |client: &mut Client| client.call::<()>(&Request::PageState { token: secret(BROWSER) });
    let search = |client: &mut Client| client.call::<Vec<PageLogin>>(&Request::PageSearch { token: secret(BROWSER), query: "git".into() });
    assert_eq!(state(&mut browser).unwrap_err().code, ErrorCode::Unpaired);
    assert_eq!(search(&mut browser).unwrap_err().code, ErrorCode::Unpaired, "an unpaired program gets nothing while the app is unlocked");

    let pairing: BrowserPairing = browser.call(&Request::BrowserPair { name: "Brave".into(), token: secret(BROWSER) }).unwrap();
    let code = pairing.code.clone().expect("a code");
    assert!(!pairing.paired);
    assert_eq!(browser.call::<Vec<BrowserPendingView>>(&Request::BrowserPending).unwrap_err().code, ErrorCode::Locked, "only an unlocked app sees the request");
    assert_eq!(browser.call::<()>(&Request::BrowserAnswer { code: code.clone(), allow: true }).unwrap_err().code, ErrorCode::Locked, "a browser cannot approve itself");
    let pending: Vec<BrowserPendingView> = desk.call(&Request::BrowserPending).unwrap();
    assert_eq!(pending, [BrowserPendingView { code: code.clone(), name: "Brave".into() }]);
    assert_eq!(state(&mut browser).unwrap_err().code, ErrorCode::Unpaired, "waiting is not paired");
    desk.call::<()>(&Request::BrowserAnswer { code, allow: true }).unwrap();
    state(&mut browser).unwrap();
    assert_eq!(search(&mut browser).unwrap().len(), 1);
    let again: BrowserPairing = browser.call(&Request::BrowserPair { name: "Brave".into(), token: secret(BROWSER) }).unwrap();
    assert!(again.paired && again.code.is_none());

    let listed: Vec<BrowserView> = desk.call(&Request::Browsers).unwrap();
    assert_eq!(listed.iter().map(|view| view.name.as_str()).collect::<Vec<_>>(), ["Brave"]);
    desk.call::<()>(&Request::RemoveBrowser { id: listed[0].id.clone() }).unwrap();
    assert_eq!(search(&mut browser).unwrap_err().code, ErrorCode::Unpaired, "a removed browser is refused at once");

    let pairing: BrowserPairing = browser.call(&Request::BrowserPair { name: "Brave".into(), token: secret(BROWSER) }).unwrap();
    desk.call::<()>(&Request::BrowserAnswer { code: pairing.code.unwrap(), allow: false }).unwrap();
    assert_eq!(state(&mut browser).unwrap_err().code, ErrorCode::Unpaired, "a refused browser stays out");
    desk.call::<()>(&Request::Lock).unwrap();
    assert_eq!(desk.call::<Vec<BrowserView>>(&Request::Browsers).unwrap_err().code, ErrorCode::Locked);
}

#[test]
fn a_browser_page_gets_only_its_own_logins_while_a_session_is_unlocked() {
    let daemon = Daemon::start(None);
    let mut browser = daemon.client();
    let logins = |client: &mut Client, origin: &str| client.call::<Vec<PageLogin>>(&Request::PageLogins { token: secret(BROWSER), origin: origin.into() });
    assert_eq!(logins(&mut browser, "https://github.com").unwrap_err().code, ErrorCode::Unpaired);

    let mut desk = daemon.client();
    desk.call::<()>(&Request::Init { password: secret("correct horse battery"), name: None }).unwrap();
    pair(&mut browser, &mut desk);
    let create = |client: &mut Client, kind: Kind, title: &str, urls: &str| {
        let fields = vec![input(field::TITLE, title), input(field::USERNAME, &format!("{title}@example.com")), input(field::PASSWORD, &format!("{title} secret")), input(field::URLS, urls)];
        client.call::<Created>(&Request::Create { kind, fields, group: None }).unwrap().id
    };
    let gist = create(&mut desk, Kind::Login, "Gist", "https://gist.github.com");
    let github = create(&mut desk, Kind::Login, "GitHub", "https://github.com/login\nandroidapp://com.github.android");
    let lookalike = create(&mut desk, Kind::Login, "Lookalike", "https://github.com.evil.net");
    let note = create(&mut desk, Kind::Note, "Recovery codes", "https://github.com");
    let trashed = create(&mut desk, Kind::Login, "Old GitHub", "https://github.com");
    desk.call::<()>(&Request::Trash { id: trashed }).unwrap();

    let found = logins(&mut browser, "https://github.com").unwrap();
    assert_eq!(found.iter().map(|login| login.id).collect::<Vec<_>>(), [github, gist], "the exact host first, then the same site; no look-alikes, notes or trash");
    assert_eq!(found[0].title, "GitHub");
    assert_eq!(found[0].username.as_deref(), Some("GitHub@example.com"));
    assert!(logins(&mut browser, "http://github.com").unwrap().is_empty(), "an https login never fills a page without TLS");
    assert!(logins(&mut browser, "https://github.com:8443").unwrap().is_empty(), "another port is another origin");
    assert_eq!(logins(&mut browser, "https://github.com/login").unwrap_err().code, ErrorCode::Invalid);
    assert_eq!(logins(&mut browser, "moz-extension://abc").unwrap_err().code, ErrorCode::Invalid);

    let fill = |client: &mut Client, origin: &str, id| client.call::<PageSecret>(&Request::PageFill { token: secret(BROWSER), origin: origin.into(), id });
    let secret_of = fill(&mut browser, "https://github.com", github).unwrap();
    assert_eq!(secret_of.username.as_deref().map(String::as_str), Some("GitHub@example.com"));
    assert_eq!(secret_of.password.as_deref().map(String::as_str), Some("GitHub secret"));
    for (origin, id) in [("https://evil.net", github), ("https://github.com", lookalike), ("https://github.com", note), ("https://github.com", trashed)] {
        assert_eq!(fill(&mut browser, origin, id).unwrap_err().code, ErrorCode::NotFound, "{origin}");
    }
    assert_eq!((found[0].host.as_deref(), found[0].password, found[0].totp, found[0].fills), (Some("github.com"), true, false, true));

    let search = |client: &mut Client, query: &str| client.call::<Vec<PageLogin>>(&Request::PageSearch { token: secret(BROWSER), query: query.into() });
    let titles_of = |found: Vec<PageLogin>| found.into_iter().map(|login| login.title).collect::<Vec<_>>();
    let mut searched = titles_of(search(&mut browser, "git").unwrap());
    searched.sort();
    assert_eq!(searched, ["Gist", "GitHub", "Lookalike"], "search covers every login, never notes or trash");
    assert!(search(&mut browser, "gist").unwrap().iter().all(|login| !login.fills), "a search result is not tied to the page");
    assert_eq!(search(&mut browser, " ").unwrap_err().code, ErrorCode::Invalid);
    assert_eq!(search(&mut browser, &"a".repeat(201)).unwrap_err().code, ErrorCode::Invalid);

    let value = |client: &mut Client, id, field: &str| client.call::<Revealed>(&Request::PageValue { token: secret(BROWSER), id, field: field.into() });
    assert_eq!(value(&mut browser, lookalike, "password").unwrap().value.as_str(), "Lookalike secret", "copying works for any login");
    assert_eq!(value(&mut browser, github, "username").unwrap().value.as_str(), "GitHub@example.com");
    assert_eq!(value(&mut browser, github, "code").unwrap_err().code, ErrorCode::NotFound);
    assert_eq!(value(&mut browser, github, "notes").unwrap_err().code, ErrorCode::Invalid);
    assert_eq!(value(&mut browser, note, "password").unwrap_err().code, ErrorCode::NotFound);
    let fields = vec![input(field::TITLE, "Codes"), input(field::TOTP, "otpauth://totp/Codes?secret=JBSWY3DPEHPK3PXP")];
    let codes = desk.call::<Created>(&Request::Create { kind: Kind::Login, fields, group: None }).unwrap().id;
    let code = value(&mut browser, codes, "code").unwrap();
    assert!(code.value.len() == 6 && code.value.chars().all(|digit| digit.is_ascii_digit()), "{}", code.value.as_str());
    let timed = |client: &mut Client, id| client.call::<Code>(&Request::PageCode { token: secret(BROWSER), id });
    let timed_code = timed(&mut browser, codes).unwrap();
    assert!(timed_code.code.len() == 6 && (1..=timed_code.period).contains(&timed_code.remaining), "a code comes with the seconds it has left");
    assert_eq!(timed(&mut browser, github).unwrap_err().code, ErrorCode::NotFound);
    assert_eq!(timed(&mut browser, note).unwrap_err().code, ErrorCode::NotFound);
    desk.call::<()>(&Request::Update { id: github, fields: vec![input(field::TOTP, "otpauth://totp/GitHub?secret=JBSWY3DPEHPK3PXP")], revision: None }).unwrap();
    assert!(logins(&mut browser, "https://github.com").unwrap()[0].totp, "a code added in the app reaches the open page at once");
    assert_eq!(value(&mut browser, github, "code").unwrap().value.len(), 6);

    let fields = vec![input(field::TITLE, "Visa"), input(field::CARD_HOLDER, "Alex Doe"), input(field::CARD_NUMBER, "4111 1111 1111 1111"), input(field::CARD_EXPIRY, "08/29"), input(field::CARD_CVV, "123")];
    let visa = desk.call::<Created>(&Request::Create { kind: Kind::Card, fields, group: None }).unwrap().id;
    let cards: Vec<PageCardView> = browser.call(&Request::PageCards { token: secret(BROWSER) }).unwrap();
    assert_eq!(cards.iter().map(|card| (card.title.as_str(), card.last.as_deref())).collect::<Vec<_>>(), [("Visa", Some("1111"))], "the list shows only the last digits");
    let card: PageCardSecret = browser.call(&Request::PageCard { token: secret(BROWSER), id: visa }).unwrap();
    assert_eq!((card.number.as_deref().map(String::as_str), card.code.as_deref().map(String::as_str)), (Some("4111 1111 1111 1111"), Some("123")));
    assert_eq!(browser.call::<PageCardSecret>(&Request::PageCard { token: secret(BROWSER), id: github }).unwrap_err().code, ErrorCode::NotFound, "a login is not a card");

    let used_of = |client: &mut Client, id| client.call::<Vec<Entry>>(&Request::List).unwrap().into_iter().find(|entry| entry.id == id).and_then(|entry| entry.used);
    assert_eq!((used_of(&mut desk, github), used_of(&mut desk, visa)), (None, None), "filling, searching, listing and copying read nothing into the recent list");
    let used = |client: &mut Client, id| client.call::<()>(&Request::PageUsed { token: secret(BROWSER), id });
    used(&mut browser, github).unwrap();
    used(&mut browser, visa).unwrap();
    assert!(used_of(&mut desk, github).is_some() && used_of(&mut desk, visa).is_some(), "a fill the page confirmed lifts the login and the card to the top on every client");
    assert_eq!(used(&mut browser, note).unwrap_err().code, ErrorCode::NotFound, "only logins and cards the extension can fill");
    assert_eq!(used(&mut browser, trashed).unwrap_err().code, ErrorCode::NotFound);
    assert_eq!(browser.call::<()>(&Request::PageUsed { token: secret("someone else"), id: github }).unwrap_err().code, ErrorCode::Unpaired);

    let icons = |client: &mut Client, hosts: Vec<String>| client.call::<Vec<WebsiteIconView>>(&Request::PageIcons { token: secret(BROWSER), hosts });
    assert!(icons(&mut browser, vec!["github.com".into()]).unwrap().is_empty());
    assert_eq!(icons(&mut browser, vec!["github.com".into(); 51]).unwrap_err().code, ErrorCode::Invalid);
    assert!(!browser.call::<Status>(&Request::Status).unwrap().unlocked, "the browser's own connection stays locked");
    assert_eq!(browser.call::<Vec<Entry>>(&Request::List).unwrap_err().code, ErrorCode::Locked, "only the narrow page requests work without a password");

    desk.call::<()>(&Request::Lock).unwrap();
    assert_eq!(logins(&mut browser, "https://github.com").unwrap_err().code, ErrorCode::Locked);
    assert_eq!(fill(&mut browser, "https://github.com", github).unwrap_err().code, ErrorCode::Locked);
    assert_eq!(search(&mut browser, "git").unwrap_err().code, ErrorCode::Locked);
    assert_eq!(value(&mut browser, github, "password").unwrap_err().code, ErrorCode::Locked);
    assert_eq!(browser.call::<Vec<PageCardView>>(&Request::PageCards { token: secret(BROWSER) }).unwrap_err().code, ErrorCode::Locked);
    assert_eq!(used(&mut browser, github).unwrap_err().code, ErrorCode::Locked, "nothing is marked while Tessera is locked");
    unlock(&mut desk, "correct horse battery").unwrap();
    assert_eq!(logins(&mut browser, "https://github.com").unwrap().len(), 2);
    drop(desk);
    let started = Instant::now();
    while logins(&mut browser, "https://github.com").is_ok() {
        assert!(started.elapsed() < Duration::from_secs(5), "closing the unlocked app locks the browser too");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn a_browser_page_saves_a_sign_up_and_only_asks_before_it_changes_a_login() {
    let daemon = Daemon::start(None);
    let mut desk = daemon.client();
    desk.call::<()>(&Request::Init { password: secret("correct horse battery"), name: None }).unwrap();
    let mut browser = daemon.client();
    pair(&mut browser, &mut desk);
    let input = |username: Option<&str>, password: &str, signup: bool| PageSaveInput { username: username.map(str::to_owned), password: secret(password), signup, ..PageSaveInput::default() };
    let check = |client: &mut Client, origin: &str, save: PageSaveInput| client.call::<PageSaveMatch>(&Request::PageSaveCheck { token: secret(BROWSER), origin: origin.into(), save });
    let save = |client: &mut Client, origin: &str, save: PageSaveInput, update| client.call::<PageSaved>(&Request::PageSave { token: secret(BROWSER), origin: origin.into(), save, update, as_new: false, unless_known: false });
    let save_new = |client: &mut Client, save: PageSaveInput| {
        client.call::<PageSaved>(&Request::PageSave { token: secret(BROWSER), origin: "https://github.com".into(), save, update: None, as_new: true, unless_known: true })
    };
    let password_on = |client: &mut Client, origin: &str, id| client.call::<PageSecret>(&Request::PageFill { token: secret(BROWSER), origin: origin.into(), id }).unwrap().password.map(|value| value.to_string());

    assert_eq!(check(&mut browser, "https://github.com", input(Some("alex"), "first-Secret-1", true)).unwrap().entry, None, "a sign-up for a site Tessera does not know");
    let saved = save(&mut browser, "https://github.com", input(Some("alex"), "first-Secret-1", true), None).unwrap();
    assert_eq!((saved.outcome.as_str(), saved.title.as_str()), ("created", "github.com"));
    assert_eq!(password_on(&mut browser, "https://github.com", saved.id).as_deref(), Some("first-Secret-1"), "the new login fills the site it was saved on");

    let same = check(&mut browser, "https://github.com", input(Some("alex"), "first-Secret-1", false)).unwrap();
    assert_eq!((same.entry, same.same, same.username.as_deref()), (Some(saved.id), true, Some("alex")), "the same login and password need nothing");
    let again = save_new(&mut browser, input(Some("alex"), "first-Secret-1", false)).unwrap();
    assert_eq!((again.id, again.outcome.as_str()), (saved.id, "unchanged"), "the login another tab has just saved is not saved twice");
    assert_eq!(save_new(&mut browser, input(Some("alex"), "second-Secret-2", false)).unwrap_err().code, ErrorCode::Conflict, "a login that arrived meanwhile with another password is neither doubled nor replaced");
    assert_eq!(password_on(&mut browser, "https://github.com", saved.id).as_deref(), Some("first-Secret-1"));
    let changed = check(&mut browser, "https://github.com", input(Some("alex"), "second-Secret-2", false)).unwrap();
    assert_eq!((changed.entry, changed.same), (Some(saved.id), false));
    assert_eq!(password_on(&mut browser, "https://github.com", saved.id).as_deref(), Some("first-Secret-1"), "checking never changes the login");
    let updated = save(&mut browser, "https://github.com", input(Some("alex"), "second-Secret-2", false), Some(saved.id)).unwrap();
    assert_eq!((updated.id, updated.outcome.as_str()), (saved.id, "updated"));
    assert_eq!(password_on(&mut browser, "https://github.com", saved.id).as_deref(), Some("second-Secret-2"));
    let item: ItemView = desk.call(&Request::Item { id: saved.id }).unwrap();
    assert!(item.history > 0, "the old password stays in History");
    assert_eq!(check(&mut browser, "https://github.com", input(Some("sam"), "third-Secret-3", false)).unwrap().entry, None, "another account of the same site is a new login");
    assert_eq!(save_new(&mut browser, input(Some("sam"), "third-Secret-3", false)).unwrap().outcome, "created");

    let editable: PageEditView = browser.call(&Request::PageEditable { token: secret(BROWSER), id: saved.id }).unwrap();
    assert_eq!((editable.username.as_str(), editable.password.as_str(), editable.website.as_str()), ("alex", "second-Secret-2", "https://github.com"));
    let change = |field: &str, before: &str, after: &str| PageFieldChange { field: field.into(), before: secret(before), after: secret(after) };
    let edit = |client: &mut Client, id, changes: Vec<PageFieldChange>| client.call::<PageEdited>(&Request::PageEdit { token: secret(BROWSER), id, changes });
    let reveal = |client: &mut Client, name: &str| client.call::<Revealed>(&Request::Reveal { id: saved.id, field: name.into(), version: None }).unwrap().value.to_string();
    desk.call::<()>(&Request::Update { id: saved.id, fields: vec![FieldInput { name: field::PASSWORD.into(), value: Some(secret("phone-Secret-6")), protected: true }], revision: None }).unwrap();
    let edited = edit(&mut browser, saved.id, vec![change("title", "github.com", "GitHub")]).unwrap();
    assert_eq!((edited.title.as_str(), edited.changed.as_slice()), ("GitHub", ["title".to_owned()].as_slice()), "the outcome names the field that changed");
    assert_eq!(reveal(&mut desk, field::PASSWORD), "phone-Secret-6", "a title edit never writes back the password that changed on another device");
    assert_eq!(edit(&mut browser, saved.id, vec![change("password", "second-Secret-2", "browser-Secret-7")]).unwrap_err().code, ErrorCode::Conflict, "a field changed on both sides is not overwritten");
    assert_eq!(reveal(&mut desk, field::PASSWORD), "phone-Secret-6");
    desk.call::<()>(&Request::Update { id: saved.id, fields: vec![FieldInput { name: field::URLS.into(), value: Some(secret("https://github.com\nhttps://gist.github.com")), protected: false }], revision: None }).unwrap();
    edit(&mut browser, saved.id, vec![change("website", "https://gist.github.com", "gist.github.com/alex")]).unwrap();
    assert_eq!(reveal(&mut desk, field::URLS), "https://github.com\nhttps://gist.github.com/alex", "only the edited website line changes, a bare domain becomes a web address");
    assert_eq!(edit(&mut browser, saved.id, vec![change("website", "https://github.com", "not a website")]).unwrap_err().code, ErrorCode::Invalid);
    assert_eq!(edit(&mut browser, saved.id, vec![change("website", "https://github.com", "https://a.example"), change("website", "", "https://b.example")]).unwrap_err().code, ErrorCode::Invalid);
    assert_eq!(edit(&mut browser, saved.id, vec![change("title", "GitHub", " ")]).unwrap_err().code, ErrorCode::Invalid, "a login keeps a title");
    let history = desk.call::<ItemView>(&Request::Item { id: saved.id }).unwrap().history;
    assert!(edit(&mut browser, saved.id, vec![change("title", "GitHub", "GitHub")]).unwrap().changed.is_empty());
    assert_eq!(desk.call::<ItemView>(&Request::Item { id: saved.id }).unwrap().history, history, "saving without changes writes nothing");
    let gone = save(&mut browser, "https://gone.example.com", input(Some("gone"), "gone-Secret-8", true), None).unwrap().id;
    desk.call::<()>(&Request::Trash { id: gone }).unwrap();
    assert_eq!(edit(&mut browser, gone, vec![change("title", "gone.example.com", "Gone")]).unwrap_err().code, ErrorCode::NotFound, "a login trashed meanwhile is not edited");
    desk.call::<()>(&Request::Restore { id: gone }).unwrap();
    assert_eq!(desk.call::<()>(&Request::Purge { id: gone }).unwrap_err().code, ErrorCode::NotFound, "an entry restored meanwhile is not deleted for good");
    desk.call::<()>(&Request::Trash { id: gone }).unwrap();
    desk.call::<()>(&Request::Purge { id: gone }).unwrap();
    assert_eq!(desk.call::<()>(&Request::Purge { id: gone }).unwrap_err().code, ErrorCode::NotFound);

    let local = save(&mut browser, "http://127.0.0.1:8770", input(Some("dev"), "local-Secret-4", true), None).unwrap();
    assert_eq!(password_on(&mut browser, "http://127.0.0.1:8770", local.id).as_deref(), Some("local-Secret-4"), "a page without TLS keeps its own origin");
    browser.call::<()>(&Request::PageUnsave { token: secret(BROWSER), id: local.id }).unwrap();
    assert!(browser.call::<Vec<PageLogin>>(&Request::PageLogins { token: secret(BROWSER), origin: "http://127.0.0.1:8770".into() }).unwrap().is_empty(), "Undo takes a fresh save back");
    assert_eq!(browser.call::<()>(&Request::PageUnsave { token: secret("someone else"), id: saved.id }).unwrap_err().code, ErrorCode::Unpaired);

    let keep = |client: &mut Client, password: &str| client.call::<()>(&Request::PageKeepGenerated { token: secret(BROWSER), origin: "https://github.com".into(), password: secret(password) });
    let recent = |client: &mut Client| client.call::<Vec<GeneratedView>>(&Request::Generated).unwrap().into_iter().map(|kept| (kept.password.to_string(), kept.place)).collect::<Vec<_>>();
    keep(&mut browser, "made-Secret-8").unwrap();
    assert_eq!(recent(&mut desk), [("made-Secret-8".to_owned(), Some("github.com".to_owned()))], "a password made for a page is found among the recent ones while its question is open");
    save(&mut browser, "https://github.com", input(Some("alex"), "made-Secret-8", false), Some(saved.id)).unwrap();
    assert!(recent(&mut desk).is_empty(), "once it is stored the recent list lets it go");

    desk.call::<()>(&Request::Lock).unwrap();
    assert_eq!(keep(&mut browser, "locked-Secret-9").unwrap_err().code, ErrorCode::Locked);
    assert_eq!(save(&mut browser, "https://github.com", input(Some("alex"), "fourth-Secret-5", false), Some(saved.id)).unwrap_err().code, ErrorCode::Locked, "nothing is saved while Tessera is locked");
    assert_eq!(edit(&mut browser, saved.id, vec![change("title", "GitHub", "Locked")]).unwrap_err().code, ErrorCode::Locked, "nothing is edited while Tessera is locked");
}

#[test]
fn a_browser_page_never_sees_a_hidden_space() {
    let daemon = Daemon::start(None);
    let mut desk = daemon.client();
    desk.call::<()>(&Request::InitWithHidden { password: secret("correct horse battery"), hidden: secret("quiet hidden room"), name: None }).unwrap();
    let login = |title: &str| vec![input(field::TITLE, title), input(field::PASSWORD, &format!("{title} secret")), input(field::URLS, "https://mail.example.com")];
    let ordinary = desk.call::<Created>(&Request::Create { kind: Kind::Login, fields: login("Mail"), group: None }).unwrap().id;
    desk.call::<()>(&Request::Lock).unwrap();
    unlock(&mut desk, "quiet hidden room").unwrap();
    let hidden = desk.call::<Created>(&Request::Create { kind: Kind::Login, fields: login("Secret mail"), group: None }).unwrap().id;

    let mut browser = daemon.client();
    pair(&mut browser, &mut desk);
    let logins = |client: &mut Client| client.call::<Vec<PageLogin>>(&Request::PageLogins { token: secret(BROWSER), origin: "https://mail.example.com".into() });
    let fill = |client: &mut Client, id| client.call::<PageSecret>(&Request::PageFill { token: secret(BROWSER), origin: "https://mail.example.com".into(), id });
    assert_eq!(logins(&mut browser).unwrap_err().code, ErrorCode::Locked, "an open hidden space looks like a locked vault to the browser");
    assert_eq!(fill(&mut browser, hidden).unwrap_err().code, ErrorCode::Locked);
    let typed = PageSaveInput { username: Some("me@example.com".into()), password: secret("typed-Secret-1"), signup: true, ..PageSaveInput::default() };
    let saving = Request::PageSave { token: secret(BROWSER), origin: "https://mail.example.com".into(), save: typed, update: None, as_new: false, unless_known: false };
    assert_eq!(browser.call::<PageSaved>(&saving).unwrap_err().code, ErrorCode::Locked, "nothing is saved into an open hidden space");

    let mut other = daemon.client();
    unlock(&mut other, "correct horse battery").unwrap();
    let found = logins(&mut browser).unwrap();
    assert_eq!(found.iter().map(|login| login.id).collect::<Vec<_>>(), [ordinary], "only the ordinary space is ever searched");
    assert_eq!(fill(&mut browser, hidden).unwrap_err().code, ErrorCode::NotFound);
    let searched: Vec<PageLogin> = browser.call(&Request::PageSearch { token: secret(BROWSER), query: "mail".into() }).unwrap();
    assert_eq!(searched.iter().map(|login| login.id).collect::<Vec<_>>(), [ordinary], "search never reaches the hidden space");
    let copied = browser.call::<Revealed>(&Request::PageValue { token: secret(BROWSER), id: hidden, field: "password".into() }).unwrap_err();
    assert_eq!(copied.code, ErrorCode::NotFound);
    assert_eq!(fill(&mut browser, ordinary).unwrap().password.as_deref().map(String::as_str), Some("Mail secret"));
}

fn passkey_request(rp_id: &str, user: &str, excluded: &[&str]) -> String {
    serde_json::json!({
        "rp": { "id": rp_id, "name": "Example" },
        "user": { "id": "dXNlcg", "name": user, "displayName": user },
        "challenge": "Y3JlYXRl",
        "pubKeyCredParams": [{ "type": "public-key", "alg": -7 }],
        "excludeCredentials": excluded.iter().map(|id| serde_json::json!({ "type": "public-key", "id": id })).collect::<Vec<_>>(),
    })
    .to_string()
}

fn sign_request(rp_id: &str, allowed: &[&str]) -> String {
    serde_json::json!({ "rpId": rp_id, "challenge": "c2lnbg", "allowCredentials": allowed.iter().map(|id| serde_json::json!({ "type": "public-key", "id": id })).collect::<Vec<_>>() }).to_string()
}

fn base64url(text: &str) -> Vec<u8> {
    use base64::Engine;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(text).unwrap()
}

#[test]
fn a_browser_creates_and_uses_passkeys_that_never_leave_the_daemon() {
    let daemon = Daemon::start(None);
    let mut browser = daemon.client();
    let origin = "https://login.example.com";
    let listed = |client: &mut Client, request: String, create: bool| client.call::<PagePasskeys>(&Request::PagePasskeys { token: secret(BROWSER), origin: origin.into(), request, create, top_origin: None, related: None });
    let made = |client: &mut Client, request: String| client.call::<PasskeyCreated>(&Request::PagePasskeyCreate { token: secret(BROWSER), origin: origin.into(), request, top_origin: None, related: None });
    let signed = |client: &mut Client, id, request: String| client.call::<PasskeySigned>(&Request::PagePasskeySign { token: secret(BROWSER), origin: origin.into(), id, request, top_origin: None, credential: None, related: None });
    assert_eq!(made(&mut browser, passkey_request("example.com", "jane@example.com", &[])).unwrap_err().code, ErrorCode::Unpaired);

    let mut desk = daemon.client();
    desk.call::<()>(&Request::Init { password: secret("correct horse battery"), name: None }).unwrap();
    pair(&mut browser, &mut desk);
    let fields = vec![input(field::TITLE, "Example"), input(field::USERNAME, "Jane@example.com"), input(field::PASSWORD, "old secret"), input(field::URLS, "https://example.com")];
    let login = desk.call::<Created>(&Request::Create { kind: Kind::Login, fields, group: None }).unwrap().id;

    let created = made(&mut browser, passkey_request("example.com", "jane@example.com", &[])).unwrap();
    assert_eq!((created.id, created.title.as_str(), created.saved), (login, "Example", PasskeySaved::Added), "the passkey joins the login of the same account");
    let key = desk.call::<Revealed>(&Request::Reveal { id: login, field: field::PASSKEY_KEY.into(), version: None }).unwrap().value;
    assert!(!created.credential.contains(key.as_str()), "the private key stays in the vault");
    let item: ItemView = desk.call(&Request::Item { id: login }).unwrap();
    let value = |name: &str| item.fields.iter().find(|found| found.name == name).and_then(|found| found.value.clone());
    assert_eq!(value(field::PASSKEY_RP).as_deref(), Some("example.com"));
    assert_eq!(value(field::PASSKEY_NAME).as_deref(), Some("jane@example.com"));
    let password = desk.call::<Revealed>(&Request::Reveal { id: login, field: field::PASSWORD.into(), version: None }).unwrap().value;
    assert_eq!(password.as_str(), "old secret", "the password is kept");
    assert_eq!(item.history, 1, "the login before the passkey stays in its history");
    let credential: Value = serde_json::from_str(&created.credential).unwrap();
    let credential_id = credential["id"].as_str().unwrap().to_owned();
    let public_key = base64url(credential["response"]["publicKey"].as_str().unwrap());

    let found = listed(&mut browser, sign_request("example.com", &[]), false).unwrap();
    assert_eq!(found.rp_id, "example.com");
    assert_eq!(found.passkeys.iter().map(|passkey| (passkey.id, passkey.title.as_str(), passkey.user_name.as_str())).collect::<Vec<_>>(), [(login, "Example", "jane@example.com")]);
    assert!(listed(&mut browser, sign_request("example.com", &["AAAA"]), false).unwrap().passkeys.is_empty(), "the site's allow list filters");
    assert_eq!(listed(&mut browser, sign_request("evil.com", &[]), false).unwrap_err().code, ErrorCode::Refused { reason: Reason::Security });
    assert_eq!(listed(&mut browser, passkey_request("example.com", "bob", &[]), true).unwrap().rp_id, "example.com");
    let rsa = passkey_request("example.com", "bob", &[]).replace("-7", "-257");
    assert_eq!(listed(&mut browser, rsa, true).unwrap_err().code, ErrorCode::Refused { reason: Reason::NotSupported }, "the browser hands a key type Tessera does not make to the security key");

    let assertion: Value = serde_json::from_str(&signed(&mut browser, login, sign_request("example.com", &[&credential_id])).unwrap().credential).unwrap();
    let response = &assertion["response"];
    let client_data = base64url(response["clientDataJSON"].as_str().unwrap());
    let client: Value = serde_json::from_slice(&client_data).unwrap();
    assert_eq!((client["type"].as_str(), client["origin"].as_str()), (Some("webauthn.get"), Some(origin)));
    let hash = aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, &client_data);
    let message = [base64url(response["authenticatorData"].as_str().unwrap()), hash.as_ref().to_vec()].concat();
    let verified = aws_lc_rs::signature::UnparsedPublicKey::new(&aws_lc_rs::signature::ECDSA_P256_SHA256_ASN1, &public_key[26..]).verify(&message, &base64url(response["signature"].as_str().unwrap()));
    assert!(verified.is_ok(), "the daemon signs for the key it created");
    assert_eq!(signed(&mut browser, login, sign_request("other.example.com", &[])).unwrap_err().code, ErrorCode::Refused { reason: Reason::Security });
    assert_eq!(signed(&mut browser, login, sign_request("example.com", &["AAAA"])).unwrap_err().code, ErrorCode::Refused { reason: Reason::NotAllowed });

    assert_eq!(made(&mut browser, passkey_request("example.com", "jane@example.com", &[&credential_id])).unwrap_err().code, ErrorCode::Refused { reason: Reason::InvalidState });
    let second = made(&mut browser, passkey_request("example.com", "bob@example.com", &[])).unwrap();
    assert_eq!((second.title.as_str(), second.saved), ("Example", PasskeySaved::Created), "another account gets a new login");
    assert!(titles(&mut desk).iter().filter(|title| *title == "Example").count() == 2, "the app sees the new login at once");
    assert_eq!(listed(&mut browser, sign_request("example.com", &[]), false).unwrap().passkeys.len(), 2);

    desk.call::<()>(&Request::Lock).unwrap();
    assert_eq!(made(&mut browser, passkey_request("example.com", "carol@example.com", &[])).unwrap_err().code, ErrorCode::Locked);
    assert_eq!(signed(&mut browser, login, sign_request("example.com", &[])).unwrap_err().code, ErrorCode::Locked);
}

#[test]
fn a_browser_never_signs_with_a_hidden_space_passkey() {
    let daemon = Daemon::start(None);
    let mut desk = daemon.client();
    desk.call::<()>(&Request::InitWithHidden { password: secret("correct horse battery"), hidden: secret("quiet hidden room"), name: None }).unwrap();
    desk.call::<()>(&Request::Lock).unwrap();
    unlock(&mut desk, "quiet hidden room").unwrap();
    let mut browser = daemon.client();
    pair(&mut browser, &mut desk);
    let made = browser.call::<PasskeyCreated>(&Request::PagePasskeyCreate { token: secret(BROWSER), origin: "https://example.com".into(), request: passkey_request("example.com", "jane", &[]), top_origin: None, related: None });
    assert_eq!(made.unwrap_err().code, ErrorCode::Locked, "an open hidden space looks locked, nothing is saved into it");
    let mut other = daemon.client();
    unlock(&mut other, "correct horse battery").unwrap();
    let created = browser.call::<PasskeyCreated>(&Request::PagePasskeyCreate { token: secret(BROWSER), origin: "https://example.com".into(), request: passkey_request("example.com", "jane", &[]), top_origin: None, related: None }).unwrap();
    assert!(titles(&mut desk).is_empty(), "the hidden space did not get the passkey");
    let listed: PagePasskeys = browser.call(&Request::PagePasskeys { token: secret(BROWSER), origin: "https://example.com".into(), request: sign_request("example.com", &[]), create: false, top_origin: None, related: None }).unwrap();
    assert_eq!(listed.passkeys.iter().map(|passkey| passkey.id).collect::<Vec<_>>(), [created.id]);
}

#[test]
fn a_frame_of_another_site_and_a_second_step_key_are_answered_by_the_spec() {
    let daemon = Daemon::start(None);
    let mut desk = daemon.client();
    desk.call::<()>(&Request::Init { password: secret("correct horse battery"), name: None }).unwrap();
    let mut browser = daemon.client();
    pair(&mut browser, &mut desk);
    let origin = "https://login.example.com";
    let second: serde_json::Value = serde_json::from_str(&passkey_request("example.com", "jane", &[])).unwrap();
    let mut second = second;
    second["authenticatorSelection"] = serde_json::json!({ "residentKey": "discouraged" });
    let planned: PagePasskeys = browser.call(&Request::PagePasskeys { token: secret(BROWSER), origin: origin.into(), request: second.to_string(), create: true, top_origin: None, related: None }).unwrap();
    assert!(planned.second_step, "the save sheet learns the site keeps it for the second step");
    let kept = browser.call::<PasskeyCreated>(&Request::PagePasskeyCreate { token: secret(BROWSER), origin: origin.into(), request: second.to_string(), top_origin: None, related: None }).unwrap();
    let login = browser.call::<PasskeyCreated>(&Request::PagePasskeyCreate { token: secret(BROWSER), origin: origin.into(), request: passkey_request("example.com", "jane", &[]), top_origin: None, related: None }).unwrap();
    assert_eq!((kept.id, login.saved), (login.id, PasskeySaved::Added), "a sign-in key joins the entry of the second-step key and never replaces it");
    let kept_id = serde_json::from_str::<Value>(&kept.credential).unwrap()["id"].as_str().unwrap().to_owned();
    let mut listed = |request: String| browser.call::<PagePasskeys>(&Request::PagePasskeys { token: secret(BROWSER), origin: origin.into(), request, create: false, top_origin: None, related: None }).unwrap().passkeys;
    let open = listed(sign_request("example.com", &[]));
    assert_eq!(open.iter().map(|passkey| passkey.id).collect::<Vec<_>>(), [login.id], "a sign-in without a list offers only the sign-in key");
    assert!(open[0].discoverable && open[0].added > 0);
    let named = listed(sign_request("example.com", &[&kept_id]));
    assert_eq!((named.len(), named[0].discoverable), (1, false));

    let framed = browser.call::<PasskeySigned>(&Request::PagePasskeySign { token: secret(BROWSER), origin: origin.into(), id: login.id, request: sign_request("example.com", &[]), top_origin: Some("https://shop.test".into()), credential: None, related: None }).unwrap();
    let response = &serde_json::from_str::<Value>(&framed.credential).unwrap()["response"];
    let client: Value = serde_json::from_slice(&base64url(response["clientDataJSON"].as_str().unwrap())).unwrap();
    assert_eq!((client["origin"].as_str(), client["crossOrigin"].as_bool(), client["topOrigin"].as_str()), (Some(origin), Some(true), Some("https://shop.test")));
    let foreign = browser.call::<PasskeySigned>(&Request::PagePasskeySign { token: secret(BROWSER), origin: "https://shop.test".into(), id: login.id, request: sign_request("example.com", &[]), top_origin: Some(origin.into()), credential: None, related: None });
    assert_eq!(foreign.unwrap_err().code, ErrorCode::Refused { reason: Reason::Security }, "the rpId is checked against the frame's own origin");
    let bad = browser.call::<PagePasskeys>(&Request::PagePasskeys { token: secret(BROWSER), origin: origin.into(), request: sign_request("example.com", &[]), create: false, top_origin: Some("javascript:1".into()), related: None });
    assert_eq!(bad.unwrap_err().code, ErrorCode::Invalid);
    let related = serde_json::json!({ "origins": ["https://login.example.org"] }).to_string();
    let elsewhere = |browser: &mut Client, related: Option<String>| {
        browser.call::<PagePasskeys>(&Request::PagePasskeys { token: secret(BROWSER), origin: "https://login.example.org".into(), request: sign_request("example.com", &[]), create: false, top_origin: None, related })
    };
    assert_eq!(elsewhere(&mut browser, None).unwrap_err().code, ErrorCode::Refused { reason: Reason::Security }, "another site needs the relying party's well-known file");
    assert_eq!(elsewhere(&mut browser, Some(related.clone())).unwrap().rp_id, "example.com", "a site listed in it may use its passkeys");
    let listed_sign = browser.call::<PasskeySigned>(&Request::PagePasskeySign { token: secret(BROWSER), origin: "https://login.example.org".into(), id: login.id, request: sign_request("example.com", &[]), top_origin: None, credential: None, related: Some(related) }).unwrap();
    let client: Value = serde_json::from_slice(&base64url(serde_json::from_str::<Value>(&listed_sign.credential).unwrap()["response"]["clientDataJSON"].as_str().unwrap())).unwrap();
    assert_eq!(client["origin"], "https://login.example.org", "the client data names the page's own origin");

    let login_id = serde_json::from_str::<Value>(&login.credential).unwrap()["id"].as_str().unwrap().to_owned();
    let both = sign_request("example.com", &[&kept_id, &login_id]);
    let sign = |browser: &mut Client, credential: &str| {
        browser.call::<PasskeySigned>(&Request::PagePasskeySign { token: secret(BROWSER), origin: origin.into(), id: login.id, request: both.clone(), top_origin: None, credential: Some(credential.into()), related: None })
    };
    let signed = sign(&mut browser, &kept_id).unwrap();
    assert_eq!(serde_json::from_str::<Value>(&signed.credential).unwrap()["id"].as_str(), Some(kept_id.as_str()), "the chosen key of the entry signs");
    let listed = browser.call::<PagePasskeys>(&Request::PagePasskeys { token: secret(BROWSER), origin: origin.into(), request: both.clone(), create: false, top_origin: None, related: None }).unwrap().passkeys;
    assert_eq!(listed.iter().map(|passkey| passkey.credential.as_str()).collect::<Vec<_>>(), [kept_id.as_str(), login_id.as_str()], "the key used last comes first");
    assert_eq!(sign(&mut browser, "AAAA").unwrap_err().code, ErrorCode::Refused { reason: Reason::NotAllowed }, "an unknown key never falls back to another one");
    desk.call::<()>(&Request::NamePasskey { id: login.id, credential: login_id.clone(), label: "Laptop".into() }).unwrap();
    let view = desk.call::<ItemView>(&Request::Item { id: login.id }).unwrap();
    assert_eq!(view.passkeys.iter().map(|passkey| (passkey.credential.as_str(), passkey.label.as_str(), passkey.discoverable)).collect::<Vec<_>>(), [(kept_id.as_str(), "", false), (login_id.as_str(), "Laptop", true)]);
    let keys: Vec<&FieldView> = view.fields.iter().filter(|field| field.name.ends_with(".key")).collect();
    assert!(keys.len() == 3 && keys.iter().all(|field| field.protected && field.value.is_none()), "no private key reaches the item view: {keys:?}");
    assert!(!serde_json::to_string(&view).unwrap().contains(&format!("passkey.{login_id}.key\",\"value\":\"")));
    assert_eq!(desk.call::<()>(&Request::RemovePasskey { id: login.id, credential: "not base64!".into() }).unwrap_err().code, ErrorCode::Invalid);
    desk.call::<()>(&Request::RemovePasskey { id: login.id, credential: kept_id.clone() }).unwrap();
    let left = browser.call::<PagePasskeys>(&Request::PagePasskeys { token: secret(BROWSER), origin: origin.into(), request: both.clone(), create: false, top_origin: None, related: None }).unwrap().passkeys;
    assert_eq!(left.iter().map(|passkey| (passkey.credential.as_str(), passkey.label.as_str())).collect::<Vec<_>>(), [(login_id.as_str(), "Laptop")]);
}
