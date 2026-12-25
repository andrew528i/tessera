use std::io::ErrorKind;
use std::net::{Ipv6Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};

use socket2::{Domain, Socket, Type};
use tessera_api::{ApiError, ErrorCode, FirewallView, GuestView, JoinView};
use tessera_core::members::DeviceKind;
use tessera_core::sync::Replica;
use tessera_core::{Header, Keys, Vault};
use tessera_net::arrival::{self, ArrivalNote, CODE_LIFETIME};
use tessera_net::pairing::{self, kind_text};
use tessera_net::{Arrival, ArrivalOptions, ArrivalStage, GuestState, Network, Obstacle, Scanned, reach};
use tokio::net::TcpListener;

use crate::state::{Shared, lock};

const FIREWALL_FILE: &str = "firewall";
const BACKLOG: i32 = 1024;
const FAREWELL: std::time::Duration = std::time::Duration::from_secs(4);

type Outcome<T> = Result<T, ApiError>;

fn invalid(message: &str) -> ApiError {
    ApiError::new(ErrorCode::Invalid, message)
}

pub fn start(shared: &Arc<Shared>) -> Outcome<JoinView> {
    let mut current = lock(&shared.arrival);
    if current.is_none() {
        if Vault::is_set_up(&shared.replica)? {
            return Err(invalid("this device already holds a vault"));
        }
        shared.pause_listen();
        let port = shared.sync_port();
        let weak = Arc::downgrade(shared);
        let options = ArrivalOptions {
            replica: shared.replica.clone(),
            name: shared.name(),
            kind: DeviceKind::Desktop,
            lifetime: CODE_LIFETIME,
            addresses: tessera_net::lan::own_addresses,
            neighbours: true,
            settled: Arc::new(move || settled(&weak)),
        };
        let identity = shared.identity.clone();
        let started = shared.handle.block_on(async move { Arrival::start(bind(port).await?, identity, options).map_err(ApiError::from) });
        match started {
            Ok(arrival) => *current = Some(arrival),
            Err(error) => {
                drop(current);
                shared.resume_listen();
                return Err(error);
            }
        }
    }
    drop(current);
    status(shared)
}

async fn bind(port: u16) -> Outcome<TcpListener> {
    match both_protocols(port) {
        Ok(listener) => return Ok(listener),
        Err(error) if matches!(error.kind(), ErrorKind::AddrInUse | ErrorKind::PermissionDenied) => {
            if let Ok(listener) = both_protocols(0) {
                return Ok(listener);
            }
        }
        Err(_) => {
            if let Ok(listener) = TcpListener::bind(("0.0.0.0", port)).await {
                return Ok(listener);
            }
        }
    }
    TcpListener::bind("0.0.0.0:0").await.map_err(|error| ApiError::new(ErrorCode::Network, format!("cannot wait for the other device: {error}")))
}

fn both_protocols(port: u16) -> std::io::Result<TcpListener> {
    let socket = Socket::new(Domain::IPV6, Type::STREAM, None)?;
    socket.set_only_v6(false)?;
    #[cfg(unix)]
    socket.set_reuse_address(true)?;
    socket.set_nonblocking(true)?;
    socket.bind(&SocketAddr::from((Ipv6Addr::UNSPECIFIED, port)).into())?;
    socket.listen(BACKLOG)?;
    TcpListener::from_std(socket.into())
}

fn settled(shared: &Weak<Shared>) -> Option<u16> {
    let shared = shared.upgrade()?;
    shared.keep_listening();
    if let Err(error) = shared.publish_profile() {
        eprintln!("tesserad: cannot publish this device's address: {error}");
    }
    shared.wake.notify_one();
    shared.listens().then(|| shared.sync_port())
}

pub fn status(shared: &Arc<Shared>) -> Outcome<JoinView> {
    let current = lock(&shared.arrival);
    let arrival = current.as_ref().ok_or_else(|| ApiError::new(ErrorCode::NotFound, "this device is not waiting to join a vault"))?;
    if let Some(nearby) = shared.nearby() {
        arrival.found(nearby.hosts(&arrival.tags()));
    }
    let view = arrival.view()?;
    let (note, detail) = match view.note {
        None => (None, None),
        Some(ArrivalNote::Declined) => (Some("declined"), None),
        Some(ArrivalNote::Lost) => (Some("lost"), None),
        Some(ArrivalNote::Failed(reason)) => (Some("failed"), Some(reason)),
    };
    let stage = match view.stage {
        ArrivalStage::Waiting => "waiting",
        ArrivalStage::NoNetwork => "no-network",
        ArrivalStage::Expired => "expired",
        ArrivalStage::Confirm => "confirm",
        ArrivalStage::Copying => "copying",
        ArrivalStage::Joined => "joined",
    };
    Ok(JoinView {
        stage: stage.into(),
        link: view.link,
        expires: view.expires,
        host: view.host,
        note: note.map(str::to_owned),
        detail,
        complete: view.complete,
        reached: view.reached,
    })
}

pub fn settle_firewall(shared: &Shared) {
    let mut current = lock(&shared.arrival);
    let reached = current.as_ref().and_then(|arrival| arrival.view().ok()).and_then(|view| view.reached);
    if let Some(reached) = reached {
        *current = None;
        drop(current);
        if let Some(nearby) = shared.started_nearby() {
            nearby.stop_hosts();
        }
        if !reached {
            shared.note_firewall();
        }
    }
}

pub fn renew(shared: &Arc<Shared>) -> Outcome<JoinView> {
    if let Some(arrival) = lock(&shared.arrival).as_ref() {
        arrival.renew();
    }
    status(shared)
}

pub fn waiting(shared: &Shared) -> bool {
    lock(&shared.arrival).is_some()
}

pub fn stop(shared: &Arc<Shared>) {
    let joined = lock(&shared.arrival).as_ref().and_then(|arrival| arrival.view().ok()).is_some_and(|view| view.stage == ArrivalStage::Joined);
    if !joined {
        end(shared);
    }
}

fn end(shared: &Arc<Shared>) {
    let arrival = lock(&shared.arrival).take();
    if let Some(arrival) = arrival {
        shared.handle.block_on(arrival.stop());
        if let Some(nearby) = shared.started_nearby() {
            nearby.stop_hosts();
        }
        shared.resume_listen();
    }
}

pub fn leave(shared: &Arc<Shared>) -> Outcome<()> {
    if shared.keys().is_some() {
        return Err(invalid("this vault is already in use on this device"));
    }
    end(shared);
    let _syncing = shared.handle.block_on(shared.syncing.lock());
    let mut server = lock(&shared.server);
    server.close()?;
    let left = arrival::leave(&shared.replica);
    *server = Replica::open(&shared.replica)?;
    drop(server);
    left?;
    shared.stop_kept_listening();
    shared.forget_firewall();
    Ok(())
}

pub fn expect(shared: &Arc<Shared>, vault: &Vault, link: &str, session: u64) -> Outcome<GuestView> {
    vault.invite_keys()?;
    let code = match pairing::read(link)? {
        Scanned::Join(code) => code,
        Scanned::Pair(_) => return Err(invalid("this is the code of a device that already has a vault, scan the code of the new device")),
    };
    let members = shared.members()?;
    if members.removed.contains(&code.peer) {
        return Err(invalid("this device was removed from the vault and cannot join it again"));
    }
    let known = members.get(&code.peer).map(|member| member.name.clone());
    let tag = code.tag();
    let guest = shared.guests.expect(code, known)?;
    shared.listen_for_guest(session);
    if shared.listens()
        && let Some(nearby) = shared.nearby()
        && let Err(error) = nearby.host(&tag, shared.sync_port())
    {
        eprintln!("tesserad: the new device cannot find this one by itself: {error}");
    }
    shared.handle.spawn(reach(shared.service(), guest));
    guest_status(shared)?.ok_or_else(|| invalid("the pairing code is wrong or expired"))
}

pub fn answer(shared: &Arc<Shared>, admission: Option<(Header, Keys)>) -> Outcome<Option<GuestView>> {
    match admission {
        Some((header, keys)) => shared.guests.admit(header, &keys)?,
        None => shared.guests.decline(),
    }
    guest_status(shared)
}

pub fn guest_status(shared: &Arc<Shared>) -> Outcome<Option<GuestView>> {
    let Some(view) = shared.guests.view() else {
        return Ok(None);
    };
    if view.state == GuestState::Joined {
        shared.keep_listening();
        if view.reaches_me == Some(false) {
            shared.note_firewall();
        }
    }
    let network = Network::of_this_computer();
    let obstacle = shared.guests.obstacle(network).map(|obstacle| match obstacle {
        Obstacle::NotAllowed => "not-allowed",
        Obstacle::MobileData => "mobile-data",
        Obstacle::NoNetwork => "no-network",
        Obstacle::OtherNetwork => "other-network",
        Obstacle::NoAnswer => "no-answer",
    });
    let state = match view.state {
        GuestState::Asking => "asking",
        GuestState::Connecting => "connecting",
        GuestState::Unreachable => "unreachable",
        GuestState::Copying => "copying",
        GuestState::Joined => "joined",
        GuestState::Declined => "declined",
        GuestState::Taken => "taken",
        GuestState::Cancelled => "cancelled",
        GuestState::Lost => "lost",
        GuestState::Expired => "expired",
    };
    Ok(Some(GuestView { fingerprint: view.fingerprint, name: view.name, kind: view.kind.map(kind_text).unwrap_or_default().into(), known: view.known, state: state.into(), reached: view.reached, obstacle: obstacle.map(str::to_owned), vpn: network.vpn }))
}

pub fn guest_stop(shared: &Arc<Shared>, session: u64) {
    let _ = guest_status(shared);
    shared.guests.decline();
    if let Some(nearby) = shared.started_nearby() {
        nearby.unhost();
    }
    let guest = shared.guests.current();
    let later = shared.clone();
    shared.handle.spawn(async move {
        tokio::time::sleep(FAREWELL).await;
        if guest.is_some_and(|guest| later.guests.close(guest)) {
            let _ = tokio::task::spawn_blocking(move || later.release_temporary(session)).await;
        }
    });
}

pub fn firewall_file(state: &Path) -> PathBuf {
    state.join(FIREWALL_FILE)
}

pub fn firewall(port: u16) -> FirewallView {
    let read = |path: &str| std::fs::read_to_string(path).unwrap_or_default();
    let (system, command) = if cfg!(windows) {
        ("windows", None)
    } else if Path::new("/etc/NIXOS").exists() {
        ("nixos", Some("services.tessera.listen.enable = true;".to_owned()))
    } else if Path::new("/usr/sbin/firewalld").exists() {
        ("firewalld", Some(format!("sudo firewall-cmd --permanent --add-port={port}/tcp && sudo firewall-cmd --permanent --add-service=mdns && sudo firewall-cmd --reload")))
    } else if read("/etc/ufw/ufw.conf").lines().any(|line| line.trim() == "ENABLED=yes") {
        ("ufw", Some(format!("sudo ufw allow {port}/tcp && sudo ufw allow 5353/udp")))
    } else {
        ("other", None)
    };
    FirewallView { system: system.into(), command, port }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn reached(listener: &TcpListener, host: &str) -> bool {
        let port = listener.local_addr().unwrap().port();
        tokio::net::TcpStream::connect((host, port)).await.is_ok()
    }

    #[tokio::test]
    async fn a_waiting_computer_hears_ipv4_and_ipv6() {
        let listener = bind(0).await.unwrap();
        assert!(reached(&listener, "127.0.0.1").await, "IPv4, the address in the code");
        if TcpListener::bind("[::1]:0").await.is_ok() {
            assert!(reached(&listener, "::1").await, "IPv6 on a network that has nothing else");
        }
    }

    #[tokio::test]
    async fn a_waiting_computer_takes_another_port_when_its_own_is_busy() {
        let busy = bind(0).await.unwrap();
        let port = busy.local_addr().unwrap().port();
        let listener = bind(port).await.unwrap();
        assert_ne!(listener.local_addr().unwrap().port(), port);
        assert!(reached(&listener, "127.0.0.1").await);
    }
}
