mod agent;
mod features;
mod local;
mod legacy;
mod nearby;
mod push;
mod state;
mod views;

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use clap::Parser;
use tessera_net::{Event, Identity, PeerService, legacy_devices, serve};
use tokio::net::TcpListener;
use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::broadcast;

use crate::legacy::LegacyPeer;
use crate::push::Push;
use crate::nearby::Nearby;
use crate::state::{Listen, Shared};

#[derive(Parser)]
#[command(name = "tesserad", about = "Tessera daemon: this device's replica, its peer server and the local socket")]
struct Args {
    #[arg(long, default_value = "/var/lib/tessera")]
    state: PathBuf,
    #[arg(long, default_value = tessera_api::DEFAULT_SOCKET)]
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
}

fn main() -> ExitCode {
    let args = Args::parse();
    if args.agent.is_some() && !features::SSH_AGENT {
        eprintln!("tesserad: the ssh-agent is not available in this version of Tessera");
        return ExitCode::FAILURE;
    }
    harden();
    let sockets: Vec<PathBuf> = std::iter::once(args.socket.clone()).chain(args.agent.clone()).collect();
    let result = run(args);
    for socket in sockets {
        let _ = std::fs::remove_file(socket);
    }
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("tesserad: {error}");
            ExitCode::FAILURE
        }
    }
}

fn harden() {
    unsafe {
        libc::umask(0o077);
        libc::prctl(libc::PR_SET_DUMPABLE, 0, 0, 0, 0);
        let limit = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
        libc::setrlimit(libc::RLIMIT_CORE, &limit);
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

fn host_name() -> String {
    std::fs::read_to_string("/proc/sys/kernel/hostname")
        .ok()
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "Desktop".into())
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

fn run(args: Args) -> Result<(), Box<dyn std::error::Error>> {
    std::fs::create_dir_all(&args.state)?;
    let identity = Identity::load_or_create(&args.state.join("identity.pk8"))?;
    migrate(&args.state)?;
    let legacy = legacy_devices(&args.state.join("devices.json"))?;
    let legacy_peer = LegacyPeer::load(&args.state.join("peer.json"))?;
    let listen = args.listen.map(|listen| Listen { host: args.advertise.clone(), port: listen.port() });
    let port = listen.as_ref().map(|listen| listen.port);
    let name = tessera_core::members::device_name(&args.name.unwrap_or_else(host_name))?;
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    let mut shared = Shared::new(args.state.clone(), identity, name, listen, legacy, legacy_peer, runtime.handle().clone())?;
    shared.nearby = Nearby::start(&shared.me, port).map_err(|error| eprintln!("tesserad: other devices cannot find this one by its key: {error}")).ok();
    let shared_for_push: Arc<std::sync::OnceLock<Arc<Shared>>> = Arc::new(std::sync::OnceLock::new());
    if let Some(credentials) = &args.push_credentials {
        let lookup = shared_for_push.clone();
        let targets: crate::push::Targets = Arc::new(move || lookup.get().map(|shared| shared.push_targets()).unwrap_or_default());
        shared.push = Some(Push::start(credentials, targets, runtime.handle())?);
    }
    let shared = Arc::new(shared);
    let _ = shared_for_push.set(shared.clone());
    let owner = uid(&args.owner)?;
    local::listen(shared.clone(), &args.socket, owner)?;
    if let Some(path) = &args.agent {
        agent::listen(shared.clone(), path, owner)?;
    }
    runtime.block_on(async move {
        let (events, mut changes) = broadcast::channel(64);
        if let Some(listen) = args.listen {
            let listener = TcpListener::bind(listen).await?;
            let service = PeerService::new(shared.server.clone(), shared.trust.clone(), shared.invites.clone(), shared.codes.clone(), events);
            let shared = shared.clone();
            tokio::spawn(async move {
                let stop = std::future::pending::<()>();
                if let Err(error) = serve(listener, &shared.identity, service, stop).await {
                    eprintln!("tesserad: {error}");
                }
            });
        } else {
            drop(events);
        }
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
        tokio::select! {
            _ = terminate.recv() => {}
            _ = interrupt.recv() => {}
        }
        Ok::<_, Box<dyn std::error::Error>>(())
    })?;
    Ok(())
}
