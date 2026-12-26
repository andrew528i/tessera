use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use tessera_api::{ApiError, ErrorCode, FirewallView, ListenView, SyncReport};
use tessera_core::clock::now_millis;
use tessera_core::members::{Claim, DeviceKind, Member, Members, sign_device};
use tessera_core::sync::{self, Replica, Report};
use tessera_core::{Error, Keys, Result, Space, Vault};
use tessera_net::{Arrival, Codes, Event, Guests, Identity, Invites, LegacyDevice, PeerClient, PeerService, RelayedCode, Trust, serve};
use tokio::net::TcpListener;
use tokio::runtime::Handle;
use tokio::sync::{Notify, broadcast};

use crate::extensions::Browsers;
use crate::joining;
use crate::legacy::LegacyPeer;
use crate::nearby::{Nearby, lan_address};
use crate::push::Push;
use crate::system;

const CODES_TIMEOUT: Duration = Duration::from_secs(4);
const CODES_FRESH: Duration = Duration::from_secs(10);
const CODES_RETRY: Duration = Duration::from_secs(30);
const CODES_IDLE: Duration = Duration::from_secs(60);
const LISTEN_CLOSE: Duration = Duration::from_secs(4);
pub const DEFAULT_LISTEN_PORT: u16 = 7700;
const LISTEN_FILE: &str = "listen.json";
const NAME_FILE: &str = "name";

#[derive(Clone, Debug, Default)]
pub struct SyncStatus {
    pub last: Option<u64>,
    pub error: Option<String>,
    pub offline: Vec<String>,
    pub waiting: Vec<String>,
}

#[derive(Default)]
struct KeyRing {
    next: u64,
    sessions: BTreeMap<u64, (Keys, Space)>,
}

#[derive(Clone, Debug)]
pub struct Target {
    pub fingerprint: String,
    pub name: String,
    pub addresses: Vec<String>,
}

#[derive(Default)]
struct CodeLink {
    client: Option<PeerClient>,
    codes: Vec<RelayedCode>,
    answered: Option<Instant>,
    failed: Option<Instant>,
    used: Option<Instant>,
    asking: bool,
}

pub struct Listen {
    pub host: Option<String>,
    pub bind: Option<String>,
    pub port: u16,
}

struct Listening {
    stop: tokio::sync::oneshot::Sender<()>,
    closed: tokio::sync::oneshot::Receiver<()>,
}

struct ListenState {
    configured: Option<Listen>,
    enabled: bool,
    port: u16,
    stop: Option<Listening>,
    temporary: Option<u64>,
}

#[derive(serde::Deserialize, serde::Serialize)]
struct StoredListen {
    #[serde(default)]
    enabled: bool,
    #[serde(default = "default_listen_port")]
    port: u16,
}

impl Default for StoredListen {
    fn default() -> Self {
        Self { enabled: false, port: DEFAULT_LISTEN_PORT }
    }
}

fn default_listen_port() -> u16 {
    DEFAULT_LISTEN_PORT
}

fn stored_listen(state: &Path) -> StoredListen {
    std::fs::read(state.join(LISTEN_FILE))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn store_listen(state: &Path, enabled: bool, port: u16) {
    let stored = StoredListen { enabled, port };
    if let Ok(bytes) = serde_json::to_vec(&stored)
        && let Err(error) = std::fs::write(state.join(LISTEN_FILE), bytes)
    {
        eprintln!("tesserad: cannot store the listening setting: {error}");
    }
}

fn stored_name(state: &Path) -> Option<String> {
    let name = std::fs::read_to_string(state.join(NAME_FILE)).ok()?;
    let name = name.trim();
    tessera_core::members::device_name(name).ok()
}

fn store_name(state: &Path, name: &str) {
    if let Err(error) = std::fs::write(state.join(NAME_FILE), name) {
        eprintln!("tesserad: cannot store the device name: {error}");
    }
}

pub struct Shared {
    pub replica: PathBuf,
    pub identity: Arc<Identity>,
    pub me: String,
    name: Mutex<String>,
    listen: Mutex<ListenState>,
    listen_change: Mutex<()>,
    pub next_session: std::sync::atomic::AtomicU64,
    pub changes: broadcast::Sender<Event>,
    nearby: OnceLock<Option<Nearby>>,
    pub server: Arc<Mutex<Replica>>,
    pub trust: Arc<Trust>,
    pub invites: Arc<Invites>,
    pub codes: Arc<Codes>,
    code_links: Mutex<BTreeMap<String, CodeLink>>,
    pub legacy: Vec<LegacyDevice>,
    pub legacy_peer: Option<LegacyPeer>,
    pub handle: Handle,
    pub wake: Arc<Notify>,
    pub push: Option<Push>,
    keys: Mutex<KeyRing>,
    browser_vault: Mutex<Option<(u64, Vault)>>,
    pub browsers: Browsers,
    status: Mutex<SyncStatus>,
    pub syncing: tokio::sync::Mutex<()>,
    pub arrival: Mutex<Option<Arrival>>,
    pub guests: Arc<Guests>,
}

pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Shared {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        state: PathBuf,
        identity: Identity,
        name: String,
        listen: Option<Listen>,
        legacy: Vec<LegacyDevice>,
        legacy_peer: Option<LegacyPeer>,
        handle: Handle,
    ) -> Result<Self> {
        let replica = state.join("replica.db");
        let name = stored_name(&state).unwrap_or(name);
        let server = Arc::new(Mutex::new(Replica::open(&replica)?));
        let trust = Arc::new(Trust::new(tessera_net::legacy_fingerprints(&legacy)));
        let stored = stored_listen(&state);
        let (changes, _) = broadcast::channel(64);
        let identity = Arc::new(identity);
        let guests = Arc::new(Guests::new(identity.clone()));
        Ok(Self {
            me: identity.fingerprint(),
            replica,
            identity,
            name: Mutex::new(name),
            next_session: std::sync::atomic::AtomicU64::new(0),
            listen_change: Mutex::new(()),
            listen: Mutex::new(ListenState {
                configured: listen,
                enabled: stored.enabled,
                port: stored.port,
                stop: None,
                temporary: None,
            }),
            changes,
            nearby: OnceLock::new(),
            server,
            trust,
            invites: Arc::new(Invites::default()),
            codes: Arc::new(Codes::default()),
            code_links: Mutex::default(),
            legacy,
            legacy_peer,
            handle,
            wake: Arc::default(),
            push: None,
            keys: Mutex::new(KeyRing::default()),
            browser_vault: Mutex::new(None),
            browsers: Browsers::load(&state),
            status: Mutex::new(SyncStatus::default()),
            syncing: tokio::sync::Mutex::new(()),
            arrival: Mutex::default(),
            guests,
        })
    }

    pub fn status(&self) -> SyncStatus {
        lock(&self.status).clone()
    }

    pub fn register(&self, keys: Keys, space: Space) -> u64 {
        let mut ring = lock(&self.keys);
        ring.next += 1;
        let id = ring.next;
        ring.sessions.insert(id, (keys, space));
        id
    }

    pub fn replace(&self, id: u64, keys: Keys, space: Space) {
        lock(&self.keys).sessions.insert(id, (keys, space));
    }

    pub fn unregister(&self, id: u64) {
        lock(&self.keys).sessions.remove(&id);
        let mut cached = lock(&self.browser_vault);
        if cached.as_ref().is_some_and(|(ring, _)| *ring == id) {
            *cached = None;
        }
    }

    pub fn keys(&self) -> Option<Keys> {
        self.ordinary_session().map(|(_, keys)| keys)
    }

    pub fn is_open(&self) -> bool {
        !lock(&self.keys).sessions.is_empty()
    }

    fn ordinary_session(&self) -> Option<(u64, Keys)> {
        lock(&self.keys)
            .sessions
            .iter()
            .filter(|(_, (_, space))| *space == Space::Ordinary)
            .max_by_key(|(_, (keys, _))| keys.epoch())
            .map(|(id, (keys, _))| (*id, keys.clone()))
    }

    pub fn with_browser_vault<T>(&self, run: impl FnOnce(&mut Vault) -> std::result::Result<T, ApiError>) -> std::result::Result<T, ApiError> {
        let (ring, keys) = self.ordinary_session().ok_or_else(locked)?;
        let mut cached = lock(&self.browser_vault);
        if cached.as_ref().is_none_or(|(id, _)| *id != ring) {
            *cached = None;
            *cached = Some((ring, Vault::with_keys_read(&self.replica, keys)?));
        }
        let Some((_, vault)) = cached.as_mut() else {
            return Err(locked());
        };
        let reply = run(vault);
        if reply.as_ref().is_err_and(|error| error.code == ErrorCode::Rekeyed) {
            *cached = None;
        }
        reply
    }

    pub fn reopen_replica(&self) -> Result<()> {
        *lock(&self.server) = Replica::open(&self.replica)?;
        Ok(())
    }

    pub fn found_vault(&self, create: impl FnOnce(&Path) -> Result<Vault>) -> Result<Vault> {
        lock(&self.server).close()?;
        let created = create(&self.replica);
        self.reopen_replica()?;
        created
    }

    pub fn forget_replica(&self) {
        if let Err(error) = lock(&self.server).close() {
            eprintln!("tesserad: cannot let go of the vault file: {error}");
        }
        Vault::discard(&self.replica);
        if let Err(error) = self.reopen_replica() {
            eprintln!("tesserad: cannot start the vault file again: {error}");
        }
    }

    pub fn seen(&self) -> Result<BTreeMap<String, u64>> {
        Ok(lock(&self.server).seen()?.into_iter().collect())
    }

    pub fn nearby(&self) -> Option<&Nearby> {
        self.nearby
            .get_or_init(|| {
                let wake = self.wake.clone();
                Nearby::start(move || wake.notify_one()).map_err(|error| eprintln!("tesserad: other devices cannot find this one by its key: {error}")).ok()
            })
            .as_ref()
    }

    pub fn started_nearby(&self) -> Option<&Nearby> {
        self.nearby.get().and_then(Option::as_ref)
    }

    pub fn has_other_devices(&self) -> bool {
        self.members().is_ok_and(|members| members.devices.keys().any(|fingerprint| *fingerprint != self.me))
    }

    pub fn members(&self) -> Result<Members> {
        self.trust.members(&lock(&self.server))
    }

    fn active_listen(&self) -> Option<Listen> {
        let listen = lock(&self.listen);
        if let Some(configured) = &listen.configured {
            return Some(Listen { host: configured.host.clone(), bind: configured.bind.clone(), port: configured.port });
        }
        listen.enabled.then(|| Listen { host: None, bind: None, port: listen.port })
    }

    fn listen_port(&self) -> u16 {
        lock(&self.listen).port
    }

    pub fn reachable_at(&self) -> Option<(String, u16)> {
        let listen = self.active_listen()?;
        Some((listen.host.or_else(lan_address)?, listen.port))
    }

    pub fn listening(&self) -> Option<String> {
        self.reachable_at().map(|(host, port)| address(&host, port))
    }

    pub fn listens(&self) -> bool {
        self.active_listen().is_some()
    }

    pub fn listen_view(&self) -> ListenView {
        let managed = lock(&self.listen).configured.is_some();
        ListenView { enabled: self.active_listen().is_some(), managed, address: self.listening(), port: self.listen_port(), firewall: self.firewall(), permission: system::network_permission().map(str::to_owned) }
    }

    pub fn set_listen(self: &Arc<Self>, enabled: bool, port: Option<u16>, temporary: bool, session: Option<u64>) -> std::result::Result<ListenView, ApiError> {
        if lock(&self.listen).configured.is_some() {
            return Err(ApiError::new(ErrorCode::Invalid, "listening for other devices is set by the system configuration"));
        }
        self.apply_listen(enabled, port, temporary, session)?;
        Ok(self.listen_view())
    }

    fn apply_listen(self: &Arc<Self>, enabled: bool, port: Option<u16>, temporary: bool, session: Option<u64>) -> std::result::Result<(), ApiError> {
        let _change = lock(&self.listen_change);
        if let Some(port) = port && port != 0 {
            lock(&self.listen).port = port;
        }
        let (current, owner) = {
            let listen = lock(&self.listen);
            (listen.enabled, listen.temporary)
        };
        if temporary && !enabled && owner.is_none_or(|owner| session.is_some_and(|session| session != owner)) {
            return Ok(());
        }
        if enabled == current {
            if !temporary && enabled && lock(&self.listen).temporary.take().is_some() {
                let state = self.replica.parent().map(Path::to_path_buf).unwrap_or_default();
                store_listen(&state, true, self.listen_port());
            }
            return Ok(());
        }
        if enabled {
            let port = lock(&self.listen).port;
            let bound = self.spawn_listen(Listen { host: None, bind: None, port })?;
            let mut listen = lock(&self.listen);
            listen.stop = Some(bound);
            listen.enabled = true;
            listen.temporary = if temporary { session } else { None };
            if let Some(nearby) = self.nearby() {
                let _ = nearby.advertise(&self.me, port);
            }
        } else {
            let listening = lock(&self.listen).stop.take();
            if let Some(listening) = listening {
                self.close_listen(listening);
            }
            let mut listen = lock(&self.listen);
            if let Some(nearby) = self.started_nearby() {
                nearby.unadvertise();
            }
            listen.enabled = false;
            listen.temporary = None;
        }
        if !temporary {
            let state = self.replica.parent().map(Path::to_path_buf).unwrap_or_default();
            store_listen(&state, enabled, self.listen_port());
        }
        if let Err(error) = self.publish_profile() {
            eprintln!("tesserad: cannot publish this device's address: {error}");
        }
        let shared = self.clone();
        self.handle.spawn(async move {
            let _ = shared.sync_all().await;
        });
        Ok(())
    }

    pub fn release_temporary(self: &Arc<Self>, session: u64) {
        let _ = self.apply_listen(false, None, true, Some(session));
    }

    pub fn start_configured_listen(self: &Arc<Self>) -> std::result::Result<(), ApiError> {
        let configured = {
            let listen = lock(&self.listen);
            if let Some(configured) = &listen.configured {
                Some(Listen { host: configured.host.clone(), bind: configured.bind.clone(), port: configured.port })
            } else if listen.enabled {
                Some(Listen { host: None, bind: None, port: listen.port })
            } else {
                None
            }
        };
        if let Some(listen) = configured {
            let port = listen.port;
            let stop = self.spawn_listen(listen)?;
            lock(&self.listen).stop = Some(stop);
            if let Some(nearby) = self.nearby() {
                let _ = nearby.advertise(&self.me, port);
            }
        }
        Ok(())
    }

    pub fn service(&self) -> PeerService {
        PeerService::new(self.server.clone(), self.trust.clone(), self.invites.clone(), self.codes.clone(), self.changes.clone())
            .with_guests(self.guests.clone())
    }

    pub fn sync_port(&self) -> u16 {
        self.active_listen().map_or_else(|| self.listen_port(), |listen| listen.port)
    }

    pub fn pause_listen(&self) {
        let _change = lock(&self.listen_change);
        let listening = lock(&self.listen).stop.take();
        if let Some(listening) = listening {
            self.close_listen(listening);
        }
    }

    pub fn resume_listen(self: &Arc<Self>) {
        let _change = lock(&self.listen_change);
        if lock(&self.listen).stop.is_none()
            && let Err(error) = self.start_configured_listen()
        {
            eprintln!("tesserad: {}", error.message);
        }
    }

    pub fn keep_listening(self: &Arc<Self>) {
        self.resume_listen();
        if lock(&self.listen).configured.is_none()
            && let Err(error) = self.apply_listen(true, None, false, None)
        {
            eprintln!("tesserad: {}", error.message);
        }
    }

    pub fn stop_kept_listening(self: &Arc<Self>) {
        if lock(&self.listen).configured.is_none() {
            let _ = self.apply_listen(false, None, false, None);
        }
    }

    pub fn listen_for_guest(self: &Arc<Self>, session: u64) {
        if lock(&self.listen).configured.is_none()
            && let Err(error) = self.apply_listen(true, None, true, Some(session))
        {
            eprintln!("tesserad: {}", error.message);
        }
    }

    fn state(&self) -> PathBuf {
        self.replica.parent().map(Path::to_path_buf).unwrap_or_default()
    }

    pub fn note_firewall(&self) {
        let file = joining::firewall_file(&self.state());
        if !file.exists()
            && let Err(error) = std::fs::write(file, b"")
        {
            eprintln!("tesserad: cannot remember the firewall note: {error}");
        }
    }

    pub fn forget_firewall(&self) {
        let _ = std::fs::remove_file(joining::firewall_file(&self.state()));
    }

    fn firewall(&self) -> Option<FirewallView> {
        joining::settle_firewall(self);
        if self.guests.take_inbound() {
            self.forget_firewall();
        }
        joining::firewall_file(&self.state()).exists().then(|| joining::firewall(self.sync_port()))
    }

    fn close_listen(&self, listening: Listening) {
        let _ = listening.stop.send(());
        let closed = listening.closed;
        let _ = self.handle.block_on(async move { tokio::time::timeout(LISTEN_CLOSE, closed).await });
    }

    fn spawn_listen(self: &Arc<Self>, listen: Listen) -> std::result::Result<Listening, ApiError> {
        let (stop, stopped) = tokio::sync::oneshot::channel();
        let (done, closed) = tokio::sync::oneshot::channel();
        let shared = self.clone();
        let bound = self.handle.block_on(async move {
            let listener = TcpListener::bind((listen.bind.as_deref().unwrap_or("0.0.0.0"), listen.port))
                .await
                .map_err(|error| ApiError::new(ErrorCode::Network, format!("cannot listen on port {}: {error}", listen.port)))?;
            let service = shared.service();
            let boot = shared.clone();
            tokio::spawn(async move {
                let shutdown = async move {
                    let _ = stopped.await;
                };
                if let Err(error) = serve(listener, &boot.identity, service, shutdown, done).await {
                    eprintln!("tesserad: {error}");
                }
            });
            Ok::<(), ApiError>(())
        });
        bound.map(|()| Listening { stop, closed })
    }

    pub fn targets(&self) -> Result<Vec<Target>> {
        let members = self.members()?;
        let mut targets: Vec<Target> = members
            .devices
            .values()
            .filter(|member| member.fingerprint != self.me && member.kind == DeviceKind::Desktop)
            .map(|member| {
                let found = self.nearby().map(|nearby| nearby.addresses(&member.fingerprint)).unwrap_or_default();
                let mut seen = std::collections::BTreeSet::new();
                let addresses = found.into_iter().chain(member.addresses.iter().cloned()).filter(|address| seen.insert(address.clone())).collect();
                Target { fingerprint: member.fingerprint.clone(), name: member.name.clone(), addresses }
            })
            .filter(|target| !target.addresses.is_empty())
            .collect();
        if let Some(peer) = &self.legacy_peer
            && !members.contains(&peer.hub)
        {
            targets.push(Target { fingerprint: peer.hub.clone(), name: "the old hub".into(), addresses: vec![peer.address.clone()] });
        }
        Ok(targets)
    }

    pub fn push_targets(&self) -> Vec<(String, String)> {
        self.members()
            .map(|members| {
                members
                    .devices
                    .values()
                    .filter(|member| member.kind == DeviceKind::Mobile)
                    .filter_map(|member| member.push.clone().map(|token| (member.fingerprint.clone(), token)))
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn publish_profile(&self) -> Result<bool> {
        let replica = lock(&self.server);
        let members = self.trust.members(&replica)?;
        let Some(member) = members.get(&self.me) else {
            return Ok(false);
        };
        let addresses: Vec<String> = self.listening().into_iter().collect();
        if profile_matches(member, &addresses, now_millis()) {
            return Ok(false);
        }
        let claim = Claim::Profile { fingerprint: self.me.clone(), kind: DeviceKind::Desktop, addresses, push: None, version: tessera_core::members::APP_VERSION, release: Some(tessera_core::RELEASE.to_owned()) };
        let statement = sign_device(claim, now_millis(), self.identity.spki(), |message| self.identity.sign(message))?;
        drop(replica);
        lock(&self.server).add_statement(&statement)?;
        Ok(true)
    }

    pub fn recent_codes(self: &Arc<Self>) -> Vec<RelayedCode> {
        let codes = self.codes.recent(now_millis());
        if !codes.is_empty() {
            return codes;
        }
        let shared = self.clone();
        self.handle.spawn(async move {
            let known = shared.clone();
            if let Ok(Ok(targets)) = tokio::task::spawn_blocking(move || known.targets()).await {
                shared.ask_for_codes(targets);
            }
        });
        let mut found: Vec<RelayedCode> = Vec::new();
        for code in lock(&self.code_links).values().filter(|link| link.answered.is_some_and(|answered| answered.elapsed() < CODES_FRESH)).flat_map(|link| &link.codes) {
            if !found.iter().any(|known| known.code == code.code && known.sender == code.sender) {
                found.push(code.clone());
            }
        }
        found.sort_by_key(|code| std::cmp::Reverse(code.received));
        found
    }

    fn ask_for_codes(self: &Arc<Self>, targets: Vec<Target>) {
        let mut links = lock(&self.code_links);
        links.retain(|fingerprint, _| targets.iter().any(|target| target.fingerprint == *fingerprint));
        for target in targets {
            let link = links.entry(target.fingerprint.clone()).or_default();
            link.used = Some(Instant::now());
            if link.asking || link.failed.is_some_and(|failed| failed.elapsed() < CODES_RETRY) {
                continue;
            }
            link.asking = true;
            let (shared, known) = (self.clone(), link.client.take());
            self.handle.spawn(async move { shared.ask_one_for_codes(target, known).await });
        }
    }

    async fn ask_one_for_codes(&self, target: Target, known: Option<PeerClient>) {
        let kept = known.is_some();
        let asked = tokio::time::timeout(CODES_TIMEOUT, async {
            let mut client = match known {
                Some(client) => client,
                None => PeerClient::connect_any(&target.addresses, &target.fingerprint, &self.identity).await?,
            };
            let codes = client.codes().await?;
            Result::Ok((client, codes))
        })
        .await;
        let mut links = lock(&self.code_links);
        let Some(link) = links.get_mut(&target.fingerprint) else { return };
        link.asking = false;
        match asked {
            Ok(Ok((client, codes))) => {
                (link.client, link.codes) = (Some(client), codes);
                (link.answered, link.failed) = (Some(Instant::now()), None);
            }
            _ => link.failed = (!kept).then(Instant::now),
        }
    }

    pub async fn sync_now(self: &Arc<Self>) -> std::result::Result<SyncReport, ApiError> {
        let report = self.sync_all().await;
        if !self.status().waiting.is_empty() {
            self.wake.notify_one();
        }
        report
    }

    pub async fn sync_all(self: &Arc<Self>) -> std::result::Result<SyncReport, ApiError> {
        let _guard = self.syncing.lock().await;
        lock(&self.code_links).retain(|_, link| link.asking || link.used.is_some_and(|used| used.elapsed() < CODES_IDLE));
        let shared = self.clone();
        let (targets, newcomer) = tokio::task::spawn_blocking(move || {
            shared.invites.prune();
            if let Err(error) = shared.publish_profile() {
                eprintln!("tesserad: cannot publish this device's address: {error}");
            }
            let newcomer = shared.members()?.is_newcomer(&shared.me, now_millis());
            Ok::<_, Error>((shared.targets()?, newcomer))
        })
        .await
        .map_err(|_| Error::Invalid("the sync task failed".into()))??;
        let mut tasks = Vec::new();
        for target in targets {
            let replica = self.replica.clone();
            let identity = self.identity.clone();
            let handle = self.handle.clone();
            tasks.push((
                target.clone(),
                tokio::task::spawn_blocking(move || -> Result<Report> {
                    handle.block_on(async {
                        let mut client = PeerClient::connect_any(&target.addresses, &target.fingerprint, &identity).await?;
                        let mut replica = Replica::open(&replica)?;
                        sync::sync(&mut replica, &target.fingerprint, &mut client).await
                    })
                }),
            ));
        }
        let mut report = SyncReport::default();
        let mut reached = std::collections::BTreeSet::new();
        let mut failures = Vec::new();
        let mut offline = Vec::new();
        let mut waiting = Vec::new();
        for (target, task) in tasks {
            match task.await.map_err(|_| Error::Invalid("the sync task failed".into())).and_then(|result| result) {
                Ok(done) => {
                    report.received += done.received;
                    report.sent += done.sent;
                    report.files += done.files;
                    reached.insert(target.fingerprint.clone());
                }
                Err(Error::Network(reason)) => {
                    eprintln!("sync with {} failed: {reason}", target.name);
                    offline.push(target.name.clone());
                }
                Err(Error::Unknown) if newcomer => waiting.push(target.name.clone()),
                Err(error) => failures.push(format!("{}: {error}", target.name)),
            }
        }
        report.peers = reached.len();
        let shared = self.clone();
        let _ = tokio::task::spawn_blocking(move || shared.settle()).await;
        if let Some(push) = &self.push
            && report.received > 0
        {
            push.changed(None);
        }
        let mut status = lock(&self.status);
        let last = if report.peers > 0 { Some(now_millis()) } else { status.last };
        *status = SyncStatus { last, error: (!failures.is_empty()).then(|| failures.join("; ")), offline, waiting };
        Ok(report)
    }

    pub fn settle(&self) {
        let Some(keys) = self.keys() else {
            return;
        };
        if let Ok(mut vault) = Vault::with_keys(&self.replica, keys) {
            let _ = vault.tidy();
        }
    }

    pub fn name(&self) -> String {
        lock(&self.name).clone()
    }

    pub fn set_name(&self, name: String) {
        *lock(&self.name) = name.clone();
        if let Some(state) = self.replica.parent() {
            store_name(state, &name);
        }
    }

    pub fn self_claim(&self) -> Claim {
        Claim::Add { fingerprint: self.me.clone(), name: self.name(), kind: DeviceKind::Desktop }
    }

    pub fn legacy_claims(&self) -> Vec<Claim> {
        std::iter::once(self.self_claim())
            .chain(self.legacy.iter().filter(|device| device.fingerprint != self.me).map(|device| Claim::Add {
                fingerprint: device.fingerprint.clone(),
                name: tessera_core::members::device_name(&device.name).unwrap_or_else(|_| "Device".into()),
                kind: DeviceKind::Mobile,
            }))
            .collect()
    }
}

fn profile_matches(member: &Member, addresses: &[String], now: u64) -> bool {
    member.kind == DeviceKind::Desktop && member.addresses == addresses && member.push.is_none() && member.profile_current(now)
}

pub fn address(host: &str, port: u16) -> String {
    if host.contains(':') { format!("[{host}]:{port}") } else { format!("{host}:{port}") }
}

pub fn locked() -> ApiError {
    ApiError::new(ErrorCode::Locked, "the vault is locked")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_computer_without_other_devices_never_looks_around_the_network() {
        let directory = tempfile::TempDir::new().unwrap();
        let identity = Identity::load_or_create(&directory.path().join("identity.pk8")).unwrap();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let shared = Shared::new(directory.path().to_path_buf(), identity, "Desk".into(), None, Vec::new(), None, runtime.handle().clone()).unwrap();
        assert!(!shared.has_other_devices());
        assert!(shared.targets().unwrap().is_empty());
        assert!(shared.nearby.get().is_none());
    }
}
