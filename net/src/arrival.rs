use std::collections::BTreeMap;
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use tessera_core::clock::now_millis;
use tessera_core::crypto::fill_random;
use tessera_core::members::{DeviceKind, device_name};
use tessera_core::sync::{self, Replica};
use tessera_core::{Error, Result, files};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Semaphore;
use tokio::task::{JoinHandle, JoinSet};
use zeroize::Zeroizing;

use crate::client::PeerClient;
use crate::identity::Identity;
use crate::pairing::{JoinCode, MAX_ADDRESSES, Side, TOKEN_LEN, kind_text, proof, proven, tag};
use crate::pb::{GuestStage, HostAnswer, MeetReply, MeetRequest};
use crate::{DEFAULT_PORT, lan};

pub const CODE_LIFETIME: Duration = Duration::from_secs(5 * 60);
const SHOWN_FOR: Duration = Duration::from_secs(30 * 60);
const ANSWER_TIMEOUT: Duration = Duration::from_secs(10);
const DIAL_TIMEOUT: Duration = Duration::from_secs(3);
const REDIAL: Duration = Duration::from_secs(5);
const TICK: Duration = Duration::from_millis(500);
const RESUME: Duration = Duration::from_secs(15);
const CHECK_FOR: Duration = Duration::from_secs(10);
const MAX_CALLS: usize = 8;
const MARKER: &str = "joined";

pub type Settled = Arc<dyn Fn() -> Option<u16> + Send + Sync>;

pub struct ArrivalOptions {
    pub replica: PathBuf,
    pub name: String,
    pub kind: DeviceKind,
    pub lifetime: Duration,
    pub addresses: fn(usize) -> Vec<IpAddr>,
    pub neighbours: bool,
    pub addresses: fn(usize) -> Vec<IpAddr>,
    pub settled: Settled,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ArrivalStage {
    Waiting,
    NoNetwork,
    Expired,
    Confirm,
    Copying,
    Joined,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ArrivalNote {
    Declined,
    Lost,
    Failed(String),
}

#[derive(Clone, Debug)]
pub struct ArrivalView {
    pub stage: ArrivalStage,
    pub link: Option<Zeroizing<String>>,
    pub expires: u64,
    pub host: Option<String>,
    pub note: Option<ArrivalNote>,
    pub complete: bool,
    pub reached: Option<bool>,
}

struct Live {
    token: Zeroizing<Vec<u8>>,
    made: Instant,
    until: u64,
    used: bool,
    by: Option<String>,
}

struct Host {
    fingerprint: String,
    name: String,
    token: Zeroizing<Vec<u8>>,
    connected: bool,
    lost: Instant,
    admitted: bool,
    joined: bool,
}

struct State {
    opened: Instant,
    codes: Vec<Live>,
    host: Option<Host>,
    note: Option<ArrivalNote>,
    dialled: BTreeMap<SocketAddr, Instant>,
    found: Vec<SocketAddr>,
    finished: bool,
    complete: bool,
    cancelled: bool,
    reached: Option<bool>,
}

struct Inner {
    identity: Arc<Identity>,
    me: String,
    options: ArrivalOptions,
    port: u16,
    state: Mutex<State>,
    calls: Arc<Semaphore>,
}

pub struct Arrival {
    inner: Arc<Inner>,
    task: JoinHandle<()>,
}

enum Claimed {
    Mine,
    Twin,
    Taken,
    Unknown,
}

enum End {
    Joined,
    Declined,
    Cancelled,
    Refused(String),
    Forgotten,
    Broken,
}

impl Arrival {
    pub fn start(listener: TcpListener, identity: Arc<Identity>, options: ArrivalOptions) -> Result<Self> {
        let port = listener.local_addr().map_err(|error| Error::Network(error.to_string()))?.port();
        let options = ArrivalOptions { name: device_name(&options.name)?, ..options };
        let inner = Arc::new(Inner {
            me: identity.fingerprint(),
            identity,
            options,
            port,
            state: Mutex::new(State {
                opened: Instant::now(),
                codes: Vec::new(),
                host: None,
                note: None,
                dialled: BTreeMap::new(),
                found: Vec::new(),
                finished: false,
                complete: false,
                cancelled: false,
                reached: None,
            }),
            calls: Arc::new(Semaphore::new(MAX_CALLS)),
        });
        let task = tokio::spawn(inner.clone().run(listener));
        Ok(Self { inner, task })
    }

    pub fn view(&self) -> Result<ArrivalView> {
        self.inner.view()
    }

    pub fn tags(&self) -> Vec<String> {
        self.inner.lock().codes.iter().map(|code| tag(&code.token)).collect()
    }

    pub fn found(&self, addresses: Vec<SocketAddr>) {
        self.inner.lock().found = addresses.into_iter().filter(|address| lan::is_near(address.ip())).take(MAX_CALLS).collect();
    }

    pub fn renew(&self) {
        let mut state = self.inner.lock();
        if state.host.is_none() {
            state.opened = Instant::now();
            state.note = None;
            state.codes.iter_mut().for_each(|code| code.used = true);
        }
    }

    pub async fn stop(mut self) {
        self.inner.lock().cancelled = true;
        let deadline = Instant::now() + 3 * TICK;
        while self.inner.lock().host.as_ref().is_some_and(|host| host.connected) && !self.inner.lock().finished && Instant::now() < deadline {
            tokio::time::sleep(TICK / 5).await;
        }
        self.task.abort();
        let _ = (&mut self.task).await;
    }
}

impl Drop for Arrival {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Inner {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn view(&self) -> Result<ArrivalView> {
        let addresses = (self.options.addresses)(MAX_ADDRESSES);
        let mut state = self.lock();
        let mut view = ArrivalView {
            stage: ArrivalStage::Waiting,
            link: None,
            expires: 0,
            host: state.host.as_ref().map(|host| host.name.clone()),
            note: state.note.clone(),
            complete: state.complete,
            reached: state.reached,
        };
        if let Some(host) = &state.host {
            view.stage = if state.finished {
                ArrivalStage::Joined
            } else if host.admitted {
                ArrivalStage::Copying
            } else {
                ArrivalStage::Confirm
            };
            return Ok(view);
        }
        if state.opened.elapsed() > SHOWN_FOR {
            view.stage = ArrivalStage::Expired;
            return Ok(view);
        }
        if addresses.is_empty() {
            view.stage = ArrivalStage::NoNetwork;
            return Ok(view);
        }
        let lifetime = self.options.lifetime;
        state.codes.retain(|code| code.made.elapsed() < lifetime);
        let fresh = lifetime - lifetime / 5;
        if !state.codes.last().is_some_and(|code| !code.used && code.made.elapsed() < fresh) {
            let mut token = Zeroizing::new(vec![0u8; TOKEN_LEN]);
            fill_random(&mut token)?;
            state.codes.push(Live { token, made: Instant::now(), until: now_millis() + lifetime.as_millis() as u64, used: false, by: None });
        }
        if let Some(code) = state.codes.last() {
            view.expires = code.until;
            let shown = JoinCode {
                peer: self.me.clone(),
                token: code.token.clone(),
                port: self.port,
                addresses,
            };
            view.link = Some(Zeroizing::new(shown.uri()));
        }
        Ok(view)
    }

    async fn run(self: Arc<Self>, listener: TcpListener) {
        let mut calls = JoinSet::new();
        let mut tick = tokio::time::interval(TICK);
        let mut listener = Some(listener);
        loop {
            tokio::select! {
                accepted = async { match &listener { Some(listener) => listener.accept().await, None => std::future::pending().await } } => {
                    match accepted {
                        Ok((tcp, _)) => {
                            if let Ok(permit) = self.calls.clone().try_acquire_owned() {
                                let inner = self.clone();
                                calls.spawn(async move {
                                    inner.approach(tcp).await;
                                    drop(permit);
                                });
                            }
                        }
                        Err(_) => tokio::time::sleep(TICK).await,
                    }
                }
                _ = tick.tick() => {
                    self.expire();
                    if self.lock().host.as_ref().is_some_and(|host| host.joined) && self.lock().finished {
                        listener = None;
                    }
                    for address in self.candidates() {
                        if let Ok(permit) = self.calls.clone().try_acquire_owned() {
                            let inner = self.clone();
                            calls.spawn(async move {
                                if let Ok(Ok(tcp)) = tokio::time::timeout(DIAL_TIMEOUT, TcpStream::connect(address)).await {
                                    inner.approach(tcp).await;
                                }
                                drop(permit);
                            });
                        }
                    }
                }
                Some(_) = calls.join_next() => {}
            }
        }
    }

    fn expire(&self) {
        let mut state = self.lock();
        let lifetime = self.options.lifetime;
        state.codes.retain(|code| code.made.elapsed() < lifetime);
        let Some(host) = &state.host else {
            return;
        };
        if state.finished || host.connected || host.lost.elapsed() < RESUME {
            return;
        }
        if host.joined {
            state.finished = true;
        } else {
            state.host = None;
            state.note = Some(ArrivalNote::Lost);
        }
    }

    fn candidates(&self) -> Vec<SocketAddr> {
        let mut state = self.lock();
        let wanted = !state.finished && !state.cancelled && state.host.as_ref().map_or(!state.codes.is_empty(), |host| !host.connected);
        if !wanted {
            return Vec::new();
        }
        let mut addresses = state.found.clone();
        if self.options.neighbours {
            addresses.extend(lan::neighbours().into_iter().map(|ip| SocketAddr::new(ip, DEFAULT_PORT)));
        }
        state.dialled.retain(|_, at| at.elapsed() < REDIAL);
        addresses.retain(|address| !state.dialled.contains_key(address));
        addresses.sort();
        addresses.dedup();
        addresses.truncate(self.calls.available_permits());
        for address in &addresses {
            state.dialled.insert(*address, Instant::now());
        }
        addresses
    }

    async fn approach(&self, tcp: TcpStream) {
        let greeted = tokio::time::timeout(ANSWER_TIMEOUT, async {
            let (mut client, host) = PeerClient::unproven(tcp, &self.identity).await?;
            let reply = client.meet(stage(GuestStage::GuestHere)).await?;
            Ok::<_, Error>((client, host, reply))
        });
        let Ok(Ok((mut client, host, reply))) = greeted.await else {
            return;
        };
        match self.claim(&host, &reply) {
            Claimed::Unknown | Claimed::Twin => {}
            Claimed::Taken => {
                let _ = tokio::time::timeout(ANSWER_TIMEOUT, client.meet(stage(GuestStage::GuestTaken))).await;
            }
            Claimed::Mine => {
                let end = self.settle(&mut client, &host, reply).await;
                self.ended(end);
                if self.lock().finished {
                    self.check(&mut client, &host).await;
                }
            }
        }
    }

    fn claim(&self, host: &str, reply: &MeetReply) -> Claimed {
        let mut state = self.lock();
        let known = |token: &[u8]| proven(token, Side::Host, host, &self.me, &reply.proof);
        if let Some(current) = &mut state.host
            && current.fingerprint == host
            && known(&current.token)
        {
            if current.connected {
                return Claimed::Twin;
            }
            current.connected = true;
            return Claimed::Mine;
        }
        let lifetime = self.options.lifetime;
        let Some(code) = state.codes.iter().find(|code| code.made.elapsed() < lifetime && known(&code.token)) else {
            return Claimed::Unknown;
        };
        let back = code.by.as_deref() == Some(host) && state.note == Some(ArrivalNote::Lost);
        if (code.used && !back) || state.host.is_some() || state.cancelled {
            return Claimed::Taken;
        }
        let token = code.token.clone();
        let Ok(name) = device_name(&reply.name) else {
            return Claimed::Unknown;
        };
        for code in &mut state.codes {
            code.used = true;
            if code.token == token {
                code.by = Some(host.to_owned());
            }
        }
        state.note = None;
        state.host = Some(Host { fingerprint: host.to_owned(), name, token, connected: true, lost: Instant::now(), admitted: false, joined: false });
        Claimed::Mine
    }

    fn ended(&self, end: End) {
        let mut state = self.lock();
        let note = match end {
            End::Joined => {
                state.finished = true;
                state.complete = true;
                return;
            }
            End::Broken => {
                if let Some(host) = &mut state.host {
                    host.connected = false;
                    host.lost = Instant::now();
                }
                return;
            }
            End::Forgotten if state.host.as_ref().is_some_and(|host| host.joined) => {
                state.finished = true;
                return;
            }
            End::Cancelled => None,
            End::Declined => Some(ArrivalNote::Declined),
            End::Forgotten => Some(ArrivalNote::Lost),
            End::Refused(reason) => Some(ArrivalNote::Failed(reason)),
        };
        state.host = None;
        state.note = note;
    }

    async fn settle(&self, client: &mut PeerClient, host: &str, mut reply: MeetReply) -> End {
        let mut introduced = false;
        while reply.answer() == HostAnswer::HostWaiting {
            if std::mem::replace(&mut introduced, true) {
                tokio::time::sleep(TICK).await;
            }
            if self.lock().cancelled {
                let _ = client.meet(stage(GuestStage::GuestCancelled)).await;
                return End::Cancelled;
            }
            reply = match tokio::time::timeout(ANSWER_TIMEOUT, client.meet(self.introduction())).await {
                Ok(Ok(reply)) => reply,
                Ok(Err(Error::Invalid(_))) => return End::Forgotten,
                _ => return End::Broken,
            };
        }
        if reply.answer() == HostAnswer::HostDeclined {
            return End::Declined;
        }
        let token = {
            let mut state = self.lock();
            let Some(current) = &mut state.host else {
                return End::Broken;
            };
            current.admitted = true;
            (!current.joined).then(|| current.token.clone())
        };
        if let Some(token) = token {
            let token = proof(&token, Side::Guest, host, &self.me);
            let enrolled = client.enroll(&token, &self.options.name, self.options.kind).await;
            let (header, statements) = match enrolled {
                Ok(enrolled) => enrolled,
                Err(Error::Network(_)) => return End::Broken,
                Err(error) => return End::Refused(error.to_string()),
            };
            if let Err(error) = self.join(&header, &statements) {
                return End::Refused(error.to_string());
            }
        }
        self.copy(client.clone(), host.to_owned()).await
    }

    fn introduction(&self) -> MeetRequest {
        MeetRequest { name: self.options.name.clone(), kind: kind_text(self.options.kind).to_owned(), ..stage(GuestStage::GuestHere) }
    }

    fn join(&self, header: &tessera_core::Header, statements: &[Vec<u8>]) -> Result<()> {
        let mut state = self.lock();
        let Some(host) = &mut state.host else {
            return Err(Error::Invalid("the pairing code is wrong or expired".into()));
        };
        files::write_private(&marker(&self.options.replica), host.name.as_bytes())?;
        if let Err(error) = Replica::open(&self.options.replica)?.join(header, statements) {
            settle(&self.options.replica);
            return Err(error);
        }
        host.joined = true;
        Ok(())
    }

    async fn copy(&self, mut client: PeerClient, host: String) -> End {
        let mut beacon = client.clone();
        let telling = tokio::spawn(async move {
            while beacon.meet(stage(GuestStage::GuestCopying)).await.is_ok() {
                tokio::time::sleep(4 * TICK).await;
            }
        });
        let path = self.options.replica.clone();
        let handle = tokio::runtime::Handle::current();
        let copied = tokio::task::spawn_blocking(move || {
            handle.block_on(async {
                let mut replica = Replica::open(&path)?;
                sync::sync(&mut replica, &host, &mut client).await
            })
        })
        .await;
        telling.abort();
        match copied {
            Ok(Ok(_)) => End::Joined,
            _ => End::Broken,
        }
    }

    async fn check(&self, client: &mut PeerClient, host: &str) {
        let _ = client.meet(stage(GuestStage::GuestDone)).await;
        tokio::time::sleep(3 * TICK).await;
        let settled = self.options.settled.clone();
        let port = tokio::task::spawn_blocking(move || settled()).await.ok().flatten().unwrap_or(0);
        let reached = self.reaches(host).await;
        let deadline = Instant::now() + CHECK_FOR;
        while Instant::now() < deadline {
            let request = MeetRequest { port: port.into(), reached, ..stage(GuestStage::GuestDone) };
            let Ok(reply) = client.meet(request).await else {
                return;
            };
            if port == 0 {
                return;
            }
            if reply.reached.is_some() {
                self.lock().reached = reply.reached;
                return;
            }
            tokio::time::sleep(TICK).await;
        }
    }

    async fn reaches(&self, host: &str) -> Option<bool> {
        let addresses = Replica::open(&self.options.replica).ok()?.members().ok()?.get(host).filter(|member| member.kind == DeviceKind::Desktop)?.addresses.clone();
        for address in &addresses {
            if let Ok(Ok(_)) = tokio::time::timeout(DIAL_TIMEOUT, PeerClient::connect(address, host, &self.identity)).await {
                return Some(true);
            }
        }
        (!addresses.is_empty()).then_some(false)
    }
}

fn stage(stage: GuestStage) -> MeetRequest {
    MeetRequest { stage: stage.into(), ..Default::default() }
}

fn marker(replica: &Path) -> PathBuf {
    replica.with_file_name(MARKER)
}

pub fn joined_through(replica: &Path) -> Option<String> {
    let name = files::read_optional(&marker(replica)).ok()??;
    device_name(&String::from_utf8(name).ok()?).ok()
}

pub fn settle(replica: &Path) {
    let _ = std::fs::remove_file(marker(replica));
}

pub fn leave(replica: &Path) -> Result<()> {
    if joined_through(replica).is_none() {
        return Err(Error::Invalid("this vault is already in use on this device".into()));
    }
    for suffix in ["", "-wal", "-shm", "-journal", ".attempts"] {
        let mut path = replica.as_os_str().to_owned();
        path.push(suffix);
        match std::fs::remove_file(PathBuf::from(path)) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(Error::Invalid(format!("the vault cannot be removed: {error}"))),
            _ => {}
        }
    }
    settle(replica);
    Ok(())
}
