use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tessera_api::{ApiError, ErrorCode, SyncReport};
use tessera_core::clock::now_millis;
use tessera_core::members::{Claim, DeviceKind, Member, Members, sign_device};
use tessera_core::sync::{self, Replica, Report};
use tessera_core::{Error, Keys, Result, Vault};
use tessera_net::{Codes, Identity, Invites, LegacyDevice, PeerClient, RelayedCode, Trust};
use tokio::runtime::Handle;
use tokio::sync::Notify;

use crate::legacy::LegacyPeer;
use crate::nearby::{Nearby, lan_address};
use crate::push::Push;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(4);
const CODES_TIMEOUT: Duration = Duration::from_secs(4);

#[derive(Clone, Debug, Default)]
pub struct SyncStatus {
    pub last: Option<u64>,
    pub error: Option<String>,
}

#[derive(Default)]
struct KeyRing {
    next: u64,
    sessions: BTreeMap<u64, Keys>,
}

#[derive(Clone, Debug)]
pub struct Target {
    pub fingerprint: String,
    pub name: String,
    pub address: String,
}

pub struct Listen {
    pub host: Option<String>,
    pub port: u16,
}

pub struct Shared {
    pub replica: PathBuf,
    pub identity: Arc<Identity>,
    pub me: String,
    pub name: String,
    pub listen: Option<Listen>,
    pub nearby: Option<Nearby>,
    pub server: Arc<Mutex<Replica>>,
    pub trust: Arc<Trust>,
    pub invites: Arc<Invites>,
    pub codes: Arc<Codes>,
    pub legacy: Vec<LegacyDevice>,
    pub legacy_peer: Option<LegacyPeer>,
    pub handle: Handle,
    pub wake: Notify,
    pub push: Option<Push>,
    keys: Mutex<KeyRing>,
    status: Mutex<SyncStatus>,
    syncing: tokio::sync::Mutex<()>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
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
        let server = Arc::new(Mutex::new(Replica::open(&replica)?));
        let trust = Arc::new(Trust::new(tessera_net::legacy_fingerprints(&legacy)));
        Ok(Self {
            me: identity.fingerprint(),
            replica,
            identity: Arc::new(identity),
            name,
            listen,
            nearby: None,
            server,
            trust,
            invites: Arc::new(Invites::default()),
            codes: Arc::new(Codes::default()),
            legacy,
            legacy_peer,
            handle,
            wake: Notify::new(),
            push: None,
            keys: Mutex::new(KeyRing::default()),
            status: Mutex::new(SyncStatus::default()),
            syncing: tokio::sync::Mutex::new(()),
        })
    }

    pub fn status(&self) -> SyncStatus {
        lock(&self.status).clone()
    }

    pub fn register(&self, keys: Keys) -> u64 {
        let mut ring = lock(&self.keys);
        ring.next += 1;
        let id = ring.next;
        ring.sessions.insert(id, keys);
        id
    }

    pub fn replace(&self, id: u64, keys: Keys) {
        lock(&self.keys).sessions.insert(id, keys);
    }

    pub fn unregister(&self, id: u64) {
        lock(&self.keys).sessions.remove(&id);
    }

    pub fn keys(&self) -> Option<Keys> {
        lock(&self.keys).sessions.values().max_by_key(|keys| keys.epoch()).cloned()
    }

    pub fn members(&self) -> Result<Members> {
        self.trust.members(&lock(&self.server))
    }

    pub fn reachable_at(&self) -> Option<(String, u16)> {
        let listen = self.listen.as_ref()?;
        Some((listen.host.clone().or_else(lan_address)?, listen.port))
    }

    pub fn listening(&self) -> Option<String> {
        self.reachable_at().map(|(host, port)| address(&host, port))
    }

    pub fn targets(&self) -> Result<Vec<Target>> {
        let members = self.members()?;
        let mut targets: Vec<Target> = members
            .devices
            .values()
            .filter(|member| member.fingerprint != self.me && member.kind == DeviceKind::Desktop)
            .flat_map(|member| {
                let found = self.nearby.as_ref().map(|nearby| nearby.addresses(&member.fingerprint)).unwrap_or_default();
                let mut seen = std::collections::BTreeSet::new();
                let addresses: Vec<String> = found.into_iter().chain(member.addresses.iter().cloned()).filter(|address| seen.insert(address.clone())).collect();
                addresses.into_iter().map(|address| Target { fingerprint: member.fingerprint.clone(), name: member.name.clone(), address })
            })
            .collect();
        if let Some(peer) = &self.legacy_peer
            && !members.contains(&peer.hub)
        {
            targets.push(Target { fingerprint: peer.hub.clone(), name: "the old hub".into(), address: peer.address.clone() });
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
        if profile_matches(member, &addresses) {
            return Ok(false);
        }
        let claim = Claim::Profile { fingerprint: self.me.clone(), kind: DeviceKind::Desktop, addresses, push: None };
        let statement = sign_device(claim, now_millis(), self.identity.spki(), |message| self.identity.sign(message))?;
        drop(replica);
        lock(&self.server).add_statement(&statement)?;
        Ok(true)
    }

    pub fn recent_codes(&self) -> std::result::Result<Vec<RelayedCode>, ApiError> {
        let mut codes = self.codes.recent(now_millis());
        if codes.is_empty() {
            let targets = self.targets()?;
            let fetched = self.handle.block_on(async {
                for target in targets {
                    let found = tokio::time::timeout(CODES_TIMEOUT, async {
                        PeerClient::connect(&target.address, &target.fingerprint, &self.identity).await?.codes().await
                    })
                    .await;
                    if let Ok(Ok(found)) = found
                        && !found.is_empty()
                    {
                        return found;
                    }
                }
                Vec::new()
            });
            codes = fetched;
        }
        Ok(codes)
    }

    pub async fn sync_all(self: &Arc<Self>) -> std::result::Result<SyncReport, ApiError> {
        let _guard = self.syncing.lock().await;
        let shared = self.clone();
        let targets = tokio::task::spawn_blocking(move || {
            shared.invites.prune();
            if let Err(error) = shared.publish_profile() {
                eprintln!("tesserad: cannot publish this device's address: {error}");
            }
            shared.targets()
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
                        let mut client = tokio::time::timeout(CONNECT_TIMEOUT, PeerClient::connect(&target.address, &target.fingerprint, &identity))
                            .await
                            .map_err(|_| Error::Network(format!("{} did not answer", target.address)))??;
                        let mut replica = Replica::open(&replica)?;
                        sync::sync(&mut replica, &target.fingerprint, &mut client).await
                    })
                }),
            ));
        }
        let mut report = SyncReport::default();
        let mut reached = std::collections::BTreeSet::new();
        let mut failures = Vec::new();
        for (target, task) in tasks {
            match task.await.map_err(|_| Error::Invalid("the sync task failed".into())).and_then(|result| result) {
                Ok(done) => {
                    report.received += done.received;
                    report.sent += done.sent;
                    report.files += done.files;
                    reached.insert(target.fingerprint.clone());
                }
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
        if failures.is_empty() || report.peers > 0 {
            *status = SyncStatus { last: Some(now_millis()), error: (!failures.is_empty()).then(|| failures.join("; ")) };
        } else {
            status.error = Some(failures.join("; "));
        }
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

    pub fn self_claim(&self) -> Claim {
        Claim::Add { fingerprint: self.me.clone(), name: self.name.clone(), kind: DeviceKind::Desktop }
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

fn profile_matches(member: &Member, addresses: &[String]) -> bool {
    member.kind == DeviceKind::Desktop && member.addresses == addresses && member.push.is_none()
}

pub fn address(host: &str, port: u16) -> String {
    if host.contains(':') { format!("[{host}]:{port}") } else { format!("{host}:{port}") }
}

pub fn locked() -> ApiError {
    ApiError::new(ErrorCode::Locked, "the vault is locked")
}
