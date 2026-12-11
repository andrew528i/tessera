use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tessera_api::{ApiError, ErrorCode, SyncReport};
use tessera_core::clock::now_millis;
use tessera_core::crypto::KdfParams;
use tessera_core::protocol::{Blob, Outcome, Pull, Record, Rekey, RekeyOutcome};
use tessera_core::sync::{self, Remote, Report};
use tessera_core::{Error, Header, Hub, Id, Keys, Result, Vault};
use tessera_net::{Codes, Devices, HubClient, Identity, RelayedCode};
use tokio::runtime::Handle;
use tokio::sync::Notify;
use zeroize::Zeroizing;

use crate::peer::Peer;
use crate::push::Push;

const CODES_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(4);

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

pub struct Shared {
    pub state: PathBuf,
    pub replica: PathBuf,
    pub identity: Identity,
    pub hub: Option<Arc<Mutex<Hub>>>,
    pub devices: Option<Arc<Devices>>,
    pub advertise: Option<(String, u16)>,
    pub handle: Handle,
    pub wake: Notify,
    pub push: Option<Push>,
    pub codes: Arc<Codes>,
    peer: Mutex<Option<Peer>>,
    keys: Mutex<KeyRing>,
    status: Mutex<SyncStatus>,
    syncing: tokio::sync::Mutex<()>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Shared {
    pub fn new(
        state: PathBuf,
        identity: Identity,
        hub: Option<Arc<Mutex<Hub>>>,
        devices: Option<Arc<Devices>>,
        advertise: Option<(String, u16)>,
        peer: Option<Peer>,
        handle: Handle,
    ) -> Self {
        Self {
            replica: state.join("replica.db"),
            state,
            identity,
            hub,
            devices,
            advertise,
            handle,
            wake: Notify::new(),
            push: None,
            codes: Arc::new(Codes::default()),
            peer: Mutex::new(peer),
            keys: Mutex::new(KeyRing::default()),
            status: Mutex::new(SyncStatus::default()),
            syncing: tokio::sync::Mutex::new(()),
        }
    }

    pub fn peer(&self) -> Option<Peer> {
        lock(&self.peer).clone()
    }

    pub fn set_peer(&self, peer: Peer) -> Result<()> {
        peer.save(&self.state.join("peer.json"))?;
        *lock(&self.peer) = Some(peer);
        Ok(())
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

    pub fn recent_codes(&self) -> std::result::Result<Vec<RelayedCode>, ApiError> {
        if self.hub.is_some() {
            return Ok(self.codes.recent(now_millis()));
        }
        let peer = self.peer().ok_or_else(|| ApiError::new(ErrorCode::Invalid, "this device is not paired with a hub yet"))?;
        let fetched = self.handle.block_on(async {
            tokio::time::timeout(CODES_TIMEOUT, async {
                HubClient::connect(&peer.address, &peer.hub, &self.identity).await?.codes().await
            })
            .await
        });
        fetched
            .map_err(|_| ApiError::new(ErrorCode::Network, "the hub did not answer in time"))?
            .map_err(ApiError::from)
    }

    pub fn keys(&self) -> Option<Keys> {
        lock(&self.keys).sessions.values().max_by_key(|keys| keys.epoch()).cloned()
    }

    pub async fn background_sync(&self) {
        let Some(keys) = self.keys() else {
            return;
        };
        if self.hub.is_none() && self.peer().is_none() {
            return;
        }
        let _ = self.sync_with(keys).await;
    }

    pub async fn sync_with(&self, keys: Keys) -> std::result::Result<SyncReport, ApiError> {
        let _guard = self.syncing.lock().await;
        let replica = self.replica.clone();
        let result = self
            .with_remote(move |mut remote, handle| {
                let mut vault = Vault::with_keys(&replica, keys)?;
                handle.block_on(sync::sync(&mut vault, &mut remote))
            })
            .await;
        if let (Ok(report), Some(push)) = (&result, &self.push)
            && report.sent > 0
        {
            push.changed(None);
        }
        let mut status = lock(&self.status);
        match &result {
            Ok(_) => *status = SyncStatus { last: Some(now_millis()), error: None },
            Err(error) => status.error = Some(error.to_string()),
        }
        drop(status);
        result.map(report).map_err(ApiError::from)
    }

    pub async fn change_password(&self, mut vault: Vault, password: Zeroizing<Vec<u8>>) -> std::result::Result<Vault, ApiError> {
        let _guard = self.syncing.lock().await;
        self.with_remote(move |mut remote, handle| {
            handle.block_on(sync::change_password(&mut vault, &mut remote, &password, KdfParams::recommended()?))?;
            Ok(vault)
        })
        .await
        .inspect(|_| {
            if let Some(push) = &self.push {
                push.changed(None);
            }
        })
        .map_err(ApiError::from)
    }

    async fn with_remote<T: Send + 'static>(
        &self,
        work: impl FnOnce(AnyRemote, Handle) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let remote = match (&self.hub, self.peer()) {
            (Some(hub), _) => AnyRemote::Local(LocalHub(hub.clone())),
            (None, Some(peer)) => AnyRemote::Network(HubClient::connect(&peer.address, &peer.hub, &self.identity).await?),
            (None, None) => return Err(Error::Invalid("this device is not paired with a hub yet".into())),
        };
        let handle = self.handle.clone();
        tokio::task::spawn_blocking(move || work(remote, handle))
            .await
            .map_err(|_| Error::Invalid("the sync task failed".into()))?
    }
}

fn report(report: Report) -> SyncReport {
    SyncReport { received: report.received, sent: report.sent, merged: report.merged }
}

pub fn locked() -> ApiError {
    ApiError::new(ErrorCode::Locked, "the vault is locked")
}

pub enum AnyRemote {
    Local(LocalHub),
    Network(HubClient),
}

impl Remote for AnyRemote {
    async fn pull(&mut self, since: u64) -> Result<Pull> {
        match self {
            Self::Local(hub) => hub.pull(since).await,
            Self::Network(client) => client.pull(since).await,
        }
    }

    async fn init(&mut self, header: Header) -> Result<()> {
        match self {
            Self::Local(hub) => hub.init(header).await,
            Self::Network(client) => client.init(header).await,
        }
    }

    async fn push(&mut self, epoch: u32, records: Vec<Record>) -> Result<Vec<Outcome>> {
        match self {
            Self::Local(hub) => hub.push(epoch, records).await,
            Self::Network(client) => client.push(epoch, records).await,
        }
    }

    async fn put_blob(&mut self, blob: Blob) -> Result<()> {
        match self {
            Self::Local(hub) => hub.put_blob(blob).await,
            Self::Network(client) => client.put_blob(blob).await,
        }
    }

    async fn drop_blobs(&mut self, ids: Vec<Id>) -> Result<()> {
        match self {
            Self::Local(hub) => hub.drop_blobs(ids).await,
            Self::Network(client) => client.drop_blobs(ids).await,
        }
    }

    async fn blob(&mut self, id: Id) -> Result<Option<Blob>> {
        match self {
            Self::Local(hub) => hub.blob(id).await,
            Self::Network(client) => client.blob(id).await,
        }
    }

    async fn rekey(&mut self, rekey: Rekey) -> Result<RekeyOutcome> {
        match self {
            Self::Local(hub) => hub.rekey(rekey).await,
            Self::Network(client) => client.rekey(rekey).await,
        }
    }
}

pub struct LocalHub(pub Arc<Mutex<Hub>>);

impl Remote for LocalHub {
    async fn pull(&mut self, since: u64) -> Result<Pull> {
        lock(&self.0).pull(since)
    }

    async fn init(&mut self, header: Header) -> Result<()> {
        lock(&self.0).init(&header)
    }

    async fn push(&mut self, epoch: u32, records: Vec<Record>) -> Result<Vec<Outcome>> {
        lock(&self.0).push(epoch, &records)
    }

    async fn put_blob(&mut self, blob: Blob) -> Result<()> {
        lock(&self.0).put_blob(&blob)
    }

    async fn drop_blobs(&mut self, ids: Vec<Id>) -> Result<()> {
        lock(&self.0).drop_blobs(&ids)
    }

    async fn blob(&mut self, id: Id) -> Result<Option<Blob>> {
        lock(&self.0).blob(id)
    }

    async fn rekey(&mut self, rekey: Rekey) -> Result<RekeyOutcome> {
        lock(&self.0).rekey(&rekey)
    }
}
