mod agent;
mod extensions;
mod features;
mod local;
mod legacy;
mod nearby;
mod passkeys;
mod push;
mod state;
#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod system;
#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod system;
mod views;

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use clap::Parser;
use tessera_net::{Event, Identity, legacy_devices};
use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::broadcast;

use crate::legacy::LegacyPeer;
use crate::push::Push;
use crate::nearby::Nearby;
use crate::state::{Listen, Shared};

const TAKEOVER: Duration = Duration::from_secs(10);

#[derive(Parser)]
#[command(name = "tesserad", version, about = "Tessera daemon: this device's replica, its peer server and the local socket")]
struct Args {
    #[arg(long, default_value_os_t = tessera_api::default_state())]
    state: PathBuf,
    #[arg(long, default_value_os_t = tessera_api::default_socket())]
    socket: PathBuf,
    #[arg(long, hide = !features::SSH_AGENT, help = "Also serve an ssh-agent with the vault's SSH keys on this socket while a session is unlocked")]
    agent: Option<PathBuf>,
    #[arg(long, help = "The only user, by name or id, allowed to talk to the daemon")]
    owner: String,
    #[arg(long, help = "Let the other devices sync with this one on this address, e.g. 0.0.0.0:7700")]
    listen: Option<SocketAddr>,
    #[arg(long, help = "Host name the other devices try first, e.g. desk.local; the address on the local network by default")]
    advertise: Option<String>,
    #[arg(long, help = "Name of this device in the device list, the host name by default")]
    name: Option<String>,
    #[arg(long, help = "Firebase service account JSON for waking the phones when the vault changes")]
    push_credentials: Option<PathBuf>,
    #[arg(long, default_value_t = 300, help = "Seconds between background syncs while unlocked")]
    interval: u64,
    #[arg(long, hide = true, help = "End when standard input closes, for the program that starts the daemon and must not outlive it")]
    with_parent: bool,
}

fn main() -> ExitCode {
    let args = Args::parse();
    if args.agent.is_some() && !features::SSH_AGENT {
        eprintln!("tesserad: the ssh-agent is not available in this version of Tessera");
        return ExitCode::FAILURE;
    }
    system::harden();
    let sockets: Vec<PathBuf> = std::iter::once(args.socket.clone()).chain(args.agent.clone()).collect();
    let result = run(args);
    if !matches!(&result, Err(error) if error.is::<AlreadyServed>()) {
        for socket in sockets {
            let _ = std::fs::remove_file(socket);
        }
    }
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("tesserad: {error}");
            ExitCode::FAILURE
        }
    }
}

fn uid(owner: &str) -> Result<u32, Box<dyn std::error::Error>> {
    if let Ok(uid) = owner.parse() {
        return Ok(uid);
    }
    let name = std::ffi::CString::new(owner)?;
    let mut entry: libc::passwd = unsafe { std::mem::zeroed() };
    let mut buffer = vec![0 as libc::c_char; 16 * 1024];
    let mut found = std::ptr::null_mut();
    let status = unsafe {
        libc::getpwnam_r(name.as_ptr(), &mut entry, buffer.as_mut_ptr(), buffer.len(), &mut found)
    };
    if status != 0 || found.is_null() {
        return Err(format!("no user named {owner}").into());
    }
    Ok(entry.pw_uid)
}

fn migrate(state: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let hub = state.join("hub.db");
    if hub.exists() {
        let imported = tessera_core::sync::import_hub(&state.join("replica.db"), &hub)?;
        let mut kept = hub.clone().into_os_string();
        kept.push(".imported");
        std::fs::rename(&hub, &kept)?;
        for suffix in ["-wal", "-shm"] {
            let mut side = hub.clone().into_os_string();
            side.push(suffix);
            let mut moved = kept.clone();
            moved.push(suffix);
            if Path::new(&side).exists() {
                std::fs::rename(&side, &moved)?;
            }
        }
        eprintln!("tesserad: the old hub is now part of this device's replica ({imported} entries)");
    }
    Ok(())
}

#[derive(Debug)]
struct AlreadyServed;

impl std::fmt::Display for AlreadyServed {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("another tesserad already serves this vault")
    }
}

impl std::error::Error for AlreadyServed {}

fn only_daemon(state: &Path) -> Result<std::fs::File, Box<dyn std::error::Error>> {
    let lock = std::fs::OpenOptions::new().write(true).create(true).truncate(false).open(state.join("tesserad.lock"))?;
    let deadline = std::time::Instant::now() + TAKEOVER;
    loop {
        match lock.try_lock() {
            Ok(()) => return Ok(lock),
            Err(std::fs::TryLockError::WouldBlock) if std::time::Instant::now() < deadline => std::thread::sleep(Duration::from_millis(50)),
            Err(std::fs::TryLockError::WouldBlock) => return Err(AlreadyServed.into()),
            Err(std::fs::TryLockError::Error(error)) => return Err(error.into()),
        }
    }
}

fn parent_gone() -> tokio::sync::oneshot::Receiver<()> {
    let (gone, waiting) = tokio::sync::oneshot::channel();
    std::thread::spawn(move || {
        let _ = std::io::copy(&mut std::io::stdin().lock(), &mut std::io::sink());
        let _ = gone.send(());
    });
    waiting
}

fn run(args: Args) -> Result<(), Box<dyn std::error::Error>> {
    std::fs::create_dir_all(&args.state)?;
    let _lock = if args.with_parent { Some(only_daemon(&args.state)?) } else { None };
    let identity = Identity::load_or_create(&args.state.join("identity.pk8"))?;
    migrate(&args.state)?;
    let legacy = legacy_devices(&args.state.join("devices.json"))?;
    let legacy_peer = LegacyPeer::load(&args.state.join("peer.json"))?;
    let listen = args.listen.map(|listen| Listen { host: args.advertise.clone(), bind: Some(listen.ip().to_string()), port: listen.port() });
    let name = tessera_core::members::device_name(&args.name.unwrap_or_else(|| system::host_name().unwrap_or_else(|| "Desktop".into())))?;
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    let mut shared = Shared::new(args.state.clone(), identity, name, listen, legacy, legacy_peer, runtime.handle().clone())?;
    shared.nearby = Nearby::start(&shared.me, None).map_err(|error| eprintln!("tesserad: other devices cannot find this one by its key: {error}")).ok();
    let shared_for_push: Arc<std::sync::OnceLock<Arc<Shared>>> = Arc::new(std::sync::OnceLock::new());
    if let Some(credentials) = &args.push_credentials {
        let lookup = shared_for_push.clone();
        let targets: crate::push::Targets = Arc::new(move || lookup.get().map(|shared| shared.push_targets()).unwrap_or_default());
        shared.push = Some(Push::start(credentials, targets, runtime.handle())?);
    }
    let shared = Arc::new(shared);
    let _ = shared_for_push.set(shared.clone());
    shared.start_configured_listen().map_err(|error| format!("the daemon cannot listen for other devices: {}", error.message))?;
    let owner = uid(&args.owner)?;
    local::listen(shared.clone(), &args.socket, owner)?;
    if let Some(path) = &args.agent {
        agent::listen(shared.clone(), path, owner)?;
    }
    runtime.block_on(async move {
        let mut changes = shared.changes.subscribe();
        let syncer = shared.clone();
        let interval = Duration::from_secs(args.interval.max(30));
        tokio::spawn(async move {
            let _ = syncer.sync_all().await;
            let mut listening = true;
            loop {
                tokio::select! {
                    _ = syncer.wake.notified() => {}
                    change = changes.recv(), if listening => {
                        match change {
                            Ok(Event::Changed { peer }) => {
                                if let Some(push) = &syncer.push {
                                    push.changed(Some(peer));
                                }
                                let settler = syncer.clone();
                                let _ = tokio::task::spawn_blocking(move || settler.settle()).await;
                            }
                            Err(broadcast::error::RecvError::Closed) => listening = false,
                            Ok(Event::Enrolled { .. }) | Err(broadcast::error::RecvError::Lagged(_)) => {}
                        }
                    }
                    _ = tokio::time::sleep(interval) => {}
                }
                tokio::time::sleep(Duration::from_millis(300)).await;
                let _ = syncer.sync_all().await;
            }
        });
        let mut terminate = signal(SignalKind::terminate())?;
        let mut interrupt = signal(SignalKind::interrupt())?;
        let parent = args.with_parent.then(parent_gone);
        let orphaned = async {
            match parent {
                Some(gone) => drop(gone.await),
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            _ = terminate.recv() => {}
            _ = interrupt.recv() => {}
            _ = orphaned => {}
        }
        Ok::<_, Box<dyn std::error::Error>>(())
    })?;
    Ok(())
}
