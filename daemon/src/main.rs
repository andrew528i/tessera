mod agent;
mod local;
mod peer;
mod push;
mod state;
mod views;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use clap::Parser;
use tessera_core::Hub;
use tessera_net::{Devices, Event, HubService, Identity, serve};
use tokio::net::TcpListener;
use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::broadcast;

use crate::peer::Peer;
use crate::push::Push;
use crate::state::Shared;

#[derive(Parser)]
#[command(name = "tesserad", about = "Tessera daemon: the hub, this device's replica and the local socket")]
struct Args {
    #[arg(long, default_value = "/var/lib/tessera")]
    state: PathBuf,
    #[arg(long, default_value = tessera_api::DEFAULT_SOCKET)]
    socket: PathBuf,
    #[arg(long, help = "Also serve an ssh-agent with the vault's SSH keys on this socket while a session is unlocked")]
    agent: Option<PathBuf>,
    #[arg(long, help = "The only user, by name or id, allowed to talk to the daemon")]
    owner: String,
    #[arg(long, help = "Serve the hub on this address, e.g. 0.0.0.0:7700")]
    listen: Option<SocketAddr>,
    #[arg(long, help = "Host name phones and other devices use to reach the hub, e.g. panzer.local")]
    advertise: Option<String>,
    #[arg(long, help = "Firebase service account JSON for waking paired phones when the vault changes")]
    push_credentials: Option<PathBuf>,
    #[arg(long, default_value_t = 300, help = "Seconds between background syncs while unlocked")]
    interval: u64,
}

fn main() -> ExitCode {
    let args = Args::parse();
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

fn run(args: Args) -> Result<(), Box<dyn std::error::Error>> {
    std::fs::create_dir_all(&args.state)?;
    let identity = Identity::load_or_create(&args.state.join("identity.pk8"))?;
    let peer = Peer::load(&args.state.join("peer.json"))?;
    if args.listen.is_some() && peer.is_some() {
        return Err("this device is paired with another hub and cannot serve one".into());
    }
    let advertise = match (&args.listen, args.advertise) {
        (Some(listen), Some(host)) => Some((host, listen.port())),
        (Some(_), None) => return Err("--listen needs --advertise with the host name devices use".into()),
        (None, _) => None,
    };
    let hub = args.listen.map(|_| Hub::open(&args.state.join("hub.db"))).transpose()?.map(|hub| Arc::new(Mutex::new(hub)));
    let devices = args.listen.map(|_| Devices::open(&args.state.join("devices.json"))).transpose()?.map(Arc::new);
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    let push = match (&args.push_credentials, &devices) {
        (Some(credentials), Some(devices)) => Some(Push::start(credentials, devices.clone(), runtime.handle())?),
        (Some(_), None) => return Err("--push-credentials needs --listen: only the hub wakes phones".into()),
        (None, _) => None,
    };
    let mut shared = Shared::new(
        args.state.clone(),
        identity,
        hub.clone(),
        devices.clone(),
        advertise,
        peer,
        runtime.handle().clone(),
    );
    shared.push = push;
    let shared = Arc::new(shared);
    let owner = uid(&args.owner)?;
    local::listen(shared.clone(), &args.socket, owner)?;
    if let Some(path) = &args.agent {
        agent::listen(shared.clone(), path, owner)?;
    }
    runtime.block_on(async move {
        let (events, mut changes) = broadcast::channel(64);
        if let (Some(listen), Some(hub), Some(devices)) = (args.listen, hub, devices) {
            let listener = TcpListener::bind(listen).await?;
            let service = HubService::new(hub, devices, shared.codes.clone(), events);
            let shared = shared.clone();
            tokio::spawn(async move {
                let stop = std::future::pending::<()>();
                if let Err(error) = serve(listener, &shared.identity, service, stop).await {
                    eprintln!("tesserad: {error}");
                }
            });
        }
        let syncer = shared.clone();
        let interval = Duration::from_secs(args.interval.max(30));
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = syncer.wake.notified() => {}
                    change = changes.recv() => {
                        if matches!(change, Err(broadcast::error::RecvError::Closed)) {
                            std::future::pending::<()>().await;
                        }
                        if let (Ok(Event::Changed { device }), Some(push)) = (&change, &syncer.push) {
                            push.changed(Some(*device));
                        }
                        if !matches!(change, Ok(Event::Changed { .. }) | Err(broadcast::error::RecvError::Lagged(_))) {
                            continue;
                        }
                    }
                    _ = tokio::time::sleep(interval) => {}
                }
                tokio::time::sleep(Duration::from_millis(300)).await;
                syncer.background_sync().await;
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
