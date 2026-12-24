use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use tessera_core::clock::now_millis;
use tessera_core::members::{Claim, DeviceKind, device_name, sign_vault};
use tessera_core::{Error, Header, Keys, Result};

use crate::identity::Identity;
use crate::lan;
use crate::obstacle::{Network, Obstacle};
use crate::pairing::{JoinCode, Side, kind_from, proof, proven};
use crate::pb::{GuestStage, HostAnswer, MeetReply, MeetRequest};

pub const GUEST_LIFETIME: Duration = Duration::from_secs(5 * 60);
const SILENT: Duration = Duration::from_secs(12);
const FOUND_WITHIN: Duration = Duration::from_secs(7);
const LINGER: Duration = Duration::from_secs(30);

enum Decision {
    Asked,
    Admitted(Box<(Vec<u8>, Header)>),
    Declined,
}

struct Guest {
    id: u64,
    code: JoinCode,
    who: Option<(String, DeviceKind)>,
    known: Option<String>,
    decision: Decision,
    decided: Instant,
    scanned: Instant,
    heard: Option<Instant>,
    stage: GuestStage,
    reached: Option<bool>,
    checking: bool,
    reaches_me: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuestState {
    Asking,
    Connecting,
    Unreachable,
    Copying,
    Joined,
    Declined,
    Taken,
    Cancelled,
    Lost,
    Expired,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuestView {
    pub fingerprint: String,
    pub name: String,
    pub kind: Option<DeviceKind>,
    pub known: bool,
    pub state: GuestState,
    pub reached: Option<bool>,
    pub reaches_me: Option<bool>,
}

pub struct Guests {
    identity: Arc<Identity>,
    me: String,
    current: Mutex<Option<Guest>>,
    next: AtomicU64,
    inbound: AtomicBool,
}

impl Guests {
    pub fn new(identity: Arc<Identity>) -> Self {
        Self { me: identity.fingerprint(), identity, current: Mutex::default(), next: AtomicU64::new(1), inbound: AtomicBool::new(false) }
    }

    pub fn expect(&self, code: JoinCode, known: Option<String>) -> Result<u64> {
        if code.peer == self.me {
            return Err(Error::Invalid("this is the code of this device, scan the code of the other one".into()));
        }
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let now = Instant::now();
        *self.lock() = Some(Guest {
            id,
            code,
            who: None,
            known,
            decision: Decision::Asked,
            decided: now,
            scanned: now,
            heard: None,
            stage: GuestStage::GuestHere,
            reached: None,
            checking: false,
            reaches_me: None,
        });
        Ok(id)
    }

    pub fn admit(&self, header: Header, keys: &Keys) -> Result<()> {
        let mut current = self.lock();
        let guest = current.as_mut().filter(|guest| !guest.expired()).ok_or_else(|| Error::Invalid("the pairing code is wrong or expired".into()))?;
        if matches!(guest.decision, Decision::Asked) {
            let (name, kind) = guest.who.clone().ok_or_else(|| Error::Network("the new device has not answered yet".into()))?;
            let claim = Claim::Add { fingerprint: guest.code.peer.clone(), name, kind };
            let statement = sign_vault(claim, now_millis(), &header, keys)?;
            guest.decision = Decision::Admitted(Box::new((statement, header)));
            guest.decided = Instant::now();
        }
        Ok(())
    }

    pub fn decline(&self) {
        if let Some(guest) = self.lock().as_mut().filter(|guest| matches!(guest.decision, Decision::Asked)) {
            guest.decision = Decision::Declined;
            guest.decided = Instant::now();
        }
    }

    pub fn current(&self) -> Option<u64> {
        self.lock().as_ref().map(|guest| guest.id)
    }

    pub fn close(&self, id: u64) -> bool {
        self.lock().take_if(|guest| guest.id == id).is_some()
    }

    pub fn view(&self) -> Option<GuestView> {
        self.lock().as_ref().map(|guest| GuestView {
            fingerprint: guest.code.peer.clone(),
            name: guest.who.as_ref().map(|(name, _)| name.clone()).or_else(|| guest.known.clone()).unwrap_or_default(),
            kind: guest.who.as_ref().map(|(_, kind)| *kind),
            known: guest.known.is_some(),
            state: guest.state(),
            reached: guest.reached,
            reaches_me: guest.reaches_me,
        })
    }

    pub fn take_inbound(&self) -> bool {
        self.inbound.swap(false, Ordering::Relaxed)
    }

    pub(crate) fn note_inbound(&self) {
        self.inbound.store(true, Ordering::Relaxed);
    }

    pub fn obstacle(&self, network: Network) -> Option<Obstacle> {
        let current = self.lock();
        let guest = current.as_ref().filter(|guest| matches!(guest.state(), GuestState::Connecting | GuestState::Unreachable | GuestState::Lost))?;
        let silent = guest.heard.is_none_or(|heard| heard.elapsed() > SILENT);
        silent.then(|| network.obstacle(&guest.code.addresses, guest.scanned.elapsed() > FOUND_WITHIN)).flatten()
    }

    pub(crate) fn identity(&self) -> Arc<Identity> {
        self.identity.clone()
    }

    pub(crate) fn targets(&self, id: u64) -> Option<(String, Vec<SocketAddr>)> {
        let current = self.lock();
        let guest = current.as_ref().filter(|guest| guest.id == id && guest.wanted())?;
        if guest.heard.is_some_and(|heard| heard.elapsed() < SILENT / 3) {
            return Some((guest.code.peer.clone(), Vec::new()));
        }
        let online = !lan::own_addresses(1).is_empty();
        let near = guest.code.addresses.iter().filter(|ip| ip.is_loopback() || online && lan::is_near(**ip)).map(|ip| SocketAddr::new(*ip, guest.code.port)).collect();
        Some((guest.code.peer.clone(), near))
    }

    pub(crate) fn meet(&self, caller: &str, request: &MeetRequest, name: String) -> Option<MeetReply> {
        let mut current = self.lock();
        let guest = current.as_mut().filter(|guest| guest.code.peer == caller && !guest.expired())?;
        guest.heard = Some(Instant::now());
        guest.stage = request.stage();
        if guest.who.is_none()
            && let (Ok(name), Some(kind)) = (device_name(&request.name), kind_from(&request.kind))
        {
            guest.who = Some((name, kind));
        }
        guest.reaches_me = request.reached.or(guest.reaches_me);
        Some(MeetReply {
            proof: proof(&guest.code.token, Side::Host, &self.me, caller),
            name,
            answer: match guest.decision {
                Decision::Asked => HostAnswer::HostWaiting,
                Decision::Admitted(_) => HostAnswer::HostAdmitted,
                Decision::Declined => HostAnswer::HostDeclined,
            }
            .into(),
            reached: guest.reached,
        })
    }

    pub(crate) fn redeem(&self, caller: &str, token: &[u8]) -> Option<(Vec<u8>, Header)> {
        let current = self.lock();
        let guest = current.as_ref().filter(|guest| guest.code.peer == caller && !guest.expired())?;
        let Decision::Admitted(admission) = &guest.decision else {
            return None;
        };
        proven(&guest.code.token, Side::Guest, &self.me, caller, token).then(|| (**admission).clone())
    }

    pub(crate) fn to_check(&self, caller: &str, from: IpAddr) -> Option<(u64, Vec<IpAddr>)> {
        let mut current = self.lock();
        let guest = current.as_mut().filter(|guest| guest.code.peer == caller && !guest.checking && guest.reached.is_none())?;
        guest.checking = true;
        let mut addresses = vec![from.to_canonical()];
        addresses.extend(guest.code.addresses.iter().filter(|ip| lan::is_near(**ip) && **ip != from.to_canonical()));
        Some((guest.id, addresses))
    }

    pub(crate) fn checked(&self, id: u64, reached: bool) {
        if let Some(guest) = self.lock().as_mut().filter(|guest| guest.id == id) {
            guest.reached = Some(reached);
        }
    }

    fn lock(&self) -> MutexGuard<'_, Option<Guest>> {
        self.current.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Guest {
    fn expired(&self) -> bool {
        self.scanned.elapsed() > GUEST_LIFETIME && self.heard.is_none_or(|heard| heard.elapsed() > SILENT)
    }

    fn ended(&self) -> bool {
        matches!(self.stage, GuestStage::GuestDone | GuestStage::GuestTaken | GuestStage::GuestCancelled) || matches!(self.decision, Decision::Declined)
    }

    fn wanted(&self) -> bool {
        !self.expired() && (!self.ended() || self.heard.unwrap_or(self.decided).elapsed() < LINGER && self.decided.elapsed() < GUEST_LIFETIME)
    }

    fn state(&self) -> GuestState {
        match (&self.decision, self.stage) {
            (_, GuestStage::GuestDone) => return GuestState::Joined,
            (_, GuestStage::GuestTaken) => return GuestState::Taken,
            (_, GuestStage::GuestCancelled) => return GuestState::Cancelled,
            (Decision::Declined, _) => return GuestState::Declined,
            _ if self.expired() => return GuestState::Expired,
            (Decision::Asked, _) if self.who.is_some() && self.heard.is_some_and(|heard| heard.elapsed() <= SILENT) => return GuestState::Asking,
            _ => {}
        }
        match self.heard {
            None if self.scanned.elapsed() > FOUND_WITHIN => GuestState::Unreachable,
            None => GuestState::Connecting,
            Some(heard) if heard.elapsed() > SILENT => GuestState::Lost,
            Some(_) if self.stage == GuestStage::GuestCopying => GuestState::Copying,
            Some(_) => GuestState::Connecting,
        }
    }
}
