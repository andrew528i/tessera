use std::collections::BTreeSet;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tempfile::TempDir;
use tessera_core::crypto::KdfParams;
use tessera_core::item::field;
use tessera_core::members::{Claim, DeviceKind};
use tessera_core::sync::Replica;
use tessera_core::{Change, Kind, Vault};
use tessera_net::arrival::{self, ArrivalNote, CODE_LIFETIME};
use tessera_net::pairing::read;
use tessera_net::{
    Arrival, ArrivalOptions, ArrivalStage, ArrivalView, Codes, GuestState, Guests, Identity, Invites, JoinCode, PeerClient, PeerService, Scanned, Trust, reach, serve,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{broadcast, oneshot};

const PASSWORD: &[u8] = b"correct horse battery";
const PATIENCE: Duration = Duration::from_secs(30);

struct Host {
    _dir: TempDir,
    path: PathBuf,
    guests: Arc<Guests>,
    service: PeerService,
    identity: Arc<Identity>,
}

impl Host {
    fn new(name: &str) -> Self {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("replica.db");
        let identity = Arc::new(Identity::generate().unwrap());
        let kdf = KdfParams::with_cost(KdfParams::MIN_MEMORY_KIB, KdfParams::MIN_ITERATIONS, 1).unwrap();
        let mut vault = Vault::create(&path, PASSWORD, kdf).unwrap();
        let add = vault.sign_claim(Claim::Add { fingerprint: identity.fingerprint(), name: name.into(), kind: DeviceKind::Desktop }).unwrap();
        vault.add_statements(&[add]).unwrap();
        vault.create_item(Kind::Login, &[Change::set(field::TITLE, "Mail")]).unwrap();
        let guests = Arc::new(Guests::new(identity.clone()));
        let replica = Arc::new(Mutex::new(Replica::open(&path).unwrap()));
        let service = PeerService::new(replica, Arc::new(Trust::new(BTreeSet::new())), Arc::new(Invites::default()), Arc::new(Codes::default()), broadcast::channel(16).0)
            .with_guests(guests.clone());
        Self { _dir: dir, path, guests, service, identity }
    }

    fn expect(&self, code: JoinCode) -> u64 {
        self.guests.expect(code, None).unwrap()
    }

    fn scan(&self, code: JoinCode) {
        let id = self.expect(code);
        tokio::spawn(reach(self.service.clone(), id));
    }

    async fn admit(&self) {
        self.until(GuestState::Asking).await;
        let (header, keys) = Vault::unlock(&self.path, PASSWORD).unwrap().invite_keys().unwrap();
        self.guests.admit(header, &keys).unwrap();
    }

    async fn listen(&self) -> (SocketAddr, oneshot::Sender<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let (stop, stopped) = oneshot::channel::<()>();
        let (identity, service) = (self.identity.clone(), self.service.clone());
        tokio::spawn(async move {
            let stopped = async {
                let _ = stopped.await;
            };
            serve(listener, &identity, service, stopped, oneshot::channel().0).await.unwrap();
        });
        (address, stop)
    }

    async fn until(&self, wanted: GuestState) {
        wait(&format!("the host sees {wanted:?}"), || self.guests.view().is_some_and(|view| view.state == wanted)).await;
    }

    fn members(&self) -> usize {
        Replica::open(&self.path).unwrap().members().unwrap().devices.len()
    }
}

struct Newcomer {
    _dir: TempDir,
    path: PathBuf,
    identity: Arc<Identity>,
    arrival: Arrival,
}

impl Newcomer {
    async fn new(lifetime: Duration) -> Self {
        Self::settling(lifetime, None).await
    }

    async fn settling(lifetime: Duration, port: Option<u16>) -> Self {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("replica.db");
        let identity = Arc::new(Identity::generate().unwrap());
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let options = ArrivalOptions {
            replica: path.clone(),
            name: "New laptop".into(),
            kind: DeviceKind::Desktop,
            lifetime,
            addresses: |_| vec!["127.0.0.1".parse().unwrap()],
            neighbours: false,
            addresses: |_| vec!["127.0.0.1".parse().unwrap()],
            settled: Arc::new(move || port),
        };
        let arrival = Arrival::start(listener, identity.clone(), options).unwrap();
        Self { _dir: dir, path, identity, arrival }
    }

    fn view(&self) -> ArrivalView {
        self.arrival.view().unwrap()
    }

    fn code(&self) -> JoinCode {
        let link = self.view().link.expect("a code is on the screen");
        let Scanned::Join(mut code) = read(&link).unwrap() else { panic!("a new device shows a join code") };
        code.addresses = vec!["127.0.0.1".parse().unwrap()];
        code
    }

    async fn until(&self, wanted: ArrivalStage) {
        wait(&format!("the new device reaches {wanted:?}"), || self.view().stage == wanted).await;
    }

    fn titles(&self) -> usize {
        Vault::unlock(&self.path, PASSWORD).unwrap().entries().unwrap().len()
    }
}

async fn wait(what: &str, mut ready: impl FnMut() -> bool) {
    let deadline = tokio::time::Instant::now() + PATIENCE;
    while !ready() {
        assert!(tokio::time::Instant::now() < deadline, "{what}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

fn blocked(mut code: JoinCode) -> JoinCode {
    code.port = 9;
    code
}

#[tokio::test(flavor = "multi_thread")]
async fn the_host_reaches_the_new_device_asks_once_and_brings_the_vault() {
    let host = Host::new("Pixel");
    let laptop = Newcomer::new(CODE_LIFETIME).await;
    let (header, keys) = Vault::unlock(&host.path, PASSWORD).unwrap().invite_keys().unwrap();
    let id = host.expect(laptop.code());
    assert!(host.guests.view().unwrap().name.is_empty() && host.guests.admit(header, &keys).is_err(), "nobody is added before it has said who it is");
    tokio::spawn(reach(host.service.clone(), id));
    laptop.until(ArrivalStage::Confirm).await;
    host.until(GuestState::Asking).await;
    assert_eq!(laptop.view().host.as_deref(), Some("Pixel"));
    assert!(laptop.view().link.is_none(), "a code that was scanned leaves the screen");
    let asked = host.guests.view().unwrap();
    assert_eq!((asked.name.as_str(), asked.kind, asked.state), ("New laptop", Some(DeviceKind::Desktop), GuestState::Asking));
    assert_eq!(host.members(), 1, "nothing is added before the answer");
    assert!(!Vault::is_set_up(&laptop.path).unwrap());

    host.admit().await;
    laptop.until(ArrivalStage::Joined).await;
    assert!(laptop.view().complete);
    host.until(GuestState::Joined).await;
    assert_eq!(host.members(), 2);
    assert_eq!(laptop.titles(), 1);
    assert_eq!(arrival::joined_through(&laptop.path).as_deref(), Some("Pixel"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_device_behind_a_firewall_calls_the_host_itself() {
    let host = Host::new("Pixel");
    let laptop = Newcomer::new(CODE_LIFETIME).await;
    let (address, _stop) = host.listen().await;
    let code = laptop.code();
    assert!(laptop.arrival.tags().contains(&code.tag()), "the announcement of the host is recognised by its tag");
    host.scan(blocked(code));
    laptop.arrival.found(vec![address]);
    host.admit().await;
    laptop.until(ArrivalStage::Joined).await;
    host.until(GuestState::Joined).await;
    assert_eq!(laptop.titles(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn both_directions_at_once_still_add_the_device_once() {
    let host = Host::new("Pixel");
    let laptop = Newcomer::new(CODE_LIFETIME).await;
    let (address, _stop) = host.listen().await;
    host.scan(laptop.code());
    laptop.arrival.found(vec![address]);
    laptop.until(ArrivalStage::Confirm).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(host.guests.view().unwrap().state, GuestState::Asking);
    host.admit().await;
    laptop.until(ArrivalStage::Joined).await;
    assert_eq!(host.members(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn wrong_secrets_and_wrong_fingerprints_get_nowhere() {
    let laptop = Newcomer::new(CODE_LIFETIME).await;
    let thief = Host::new("Thief");
    let mut guessed = laptop.code();
    guessed.token = zeroize::Zeroizing::new(vec![0; 32]);
    thief.scan(guessed);

    let host = Host::new("Pixel");
    let mut foreign = laptop.code();
    foreign.peer = Identity::generate().unwrap().fingerprint();
    host.scan(foreign);
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(laptop.view().stage, ArrivalStage::Waiting);
    assert_eq!((thief.members(), host.members()), (1, 1));
    assert!(host.guests.view().is_some_and(|view| view.state == GuestState::Connecting), "a foreign key never counts as heard");

    let (address, _stop) = host.listen().await;
    let stranger = Identity::generate().unwrap();
    let mut client = PeerClient::connect(&address.to_string(), &host.identity.fingerprint(), &stranger).await.unwrap();
    assert!(client.enroll(&laptop.code().token, "Stranger", DeviceKind::Desktop).await.is_err());
    assert_eq!(host.members(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_first_of_two_scans_wins_and_the_other_is_told() {
    let laptop = Newcomer::new(CODE_LIFETIME).await;
    let code = laptop.code();
    let (first, second) = (Host::new("First"), Host::new("Second"));
    first.scan(code.clone());
    laptop.until(ArrivalStage::Confirm).await;
    second.scan(code);
    second.until(GuestState::Taken).await;
    assert_eq!(laptop.view().host.as_deref(), Some("First"));
    first.admit().await;
    laptop.until(ArrivalStage::Joined).await;
    assert_eq!((first.members(), second.members()), (2, 1));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_declined_device_is_told_and_its_code_is_spent() {
    let host = Host::new("Pixel");
    let laptop = Newcomer::new(CODE_LIFETIME).await;
    let code = laptop.code();
    host.scan(code.clone());
    laptop.until(ArrivalStage::Confirm).await;
    host.guests.decline();
    wait("the new device hears the refusal", || laptop.view().note == Some(ArrivalNote::Declined)).await;
    assert_eq!(laptop.view().stage, ArrivalStage::Waiting);
    assert_ne!(laptop.code(), code, "the next code is a new one");
    let late = Host::new("Late");
    late.scan(code);
    late.until(GuestState::Taken).await;
    assert_eq!(host.members(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn codes_renew_themselves_and_an_expired_one_is_ignored() {
    let laptop = Newcomer::new(Duration::from_secs(3)).await;
    let first = laptop.code();
    assert_eq!(laptop.code(), first, "a code stays while it is fresh");
    tokio::time::sleep(Duration::from_millis(2600)).await;
    let second = laptop.code();
    assert_ne!(second, first, "the screen moves on before the code expires");
    assert_eq!(laptop.arrival.tags().len(), 2, "a code that was just scanned still works");
    tokio::time::sleep(Duration::from_millis(600)).await;
    let host = Host::new("Pixel");
    host.scan(first);
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(laptop.view().host.is_none());
    assert_eq!(host.members(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_device_that_goes_back_tells_the_host() {
    let host = Host::new("Pixel");
    let laptop = Newcomer::new(CODE_LIFETIME).await;
    host.scan(laptop.code());
    laptop.until(ArrivalStage::Confirm).await;
    laptop.arrival.stop().await;
    host.until(GuestState::Cancelled).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_dropped_connection_is_picked_up_again() {
    let host = Host::new("Pixel");
    let laptop = Newcomer::new(CODE_LIFETIME).await;
    let code = laptop.code();
    let wire = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let detour = JoinCode { port: wire.local_addr().unwrap().port(), ..code.clone() };
    let (cut, _) = broadcast::channel::<()>(4);
    let cutter = cut.clone();
    tokio::spawn(async move {
        while let Ok((near, _)) = wire.accept().await {
            let far = TcpStream::connect(("127.0.0.1", code.port)).await.unwrap();
            let mut stop = cutter.subscribe();
            tokio::spawn(async move {
                let (mut near, mut far) = (near, far);
                tokio::select! {
                    _ = tokio::io::copy_bidirectional(&mut near, &mut far) => {}
                    _ = stop.recv() => {}
                }
            });
        }
    });
    host.scan(detour);
    laptop.until(ArrivalStage::Confirm).await;
    host.until(GuestState::Asking).await;
    cut.send(()).unwrap();
    tokio::time::sleep(Duration::from_secs(1)).await;
    host.admit().await;
    laptop.until(ArrivalStage::Joined).await;
    assert!(laptop.view().complete);
    assert_eq!(laptop.titles(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn after_joining_the_host_checks_that_it_can_reach_the_new_device() {
    let quiet = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = quiet.local_addr().unwrap().port();
    drop(quiet);
    let host = Host::new("Pixel");
    let laptop = Newcomer::settling(CODE_LIFETIME, Some(port)).await;
    host.scan(laptop.code());
    host.admit().await;
    laptop.until(ArrivalStage::Joined).await;
    wait("the result of the check", || laptop.view().reached == Some(false)).await;

    let open = Host::new("Pixel");
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let laptop = Newcomer::settling(CODE_LIFETIME, Some(listener.local_addr().unwrap().port())).await;
    let replica = Arc::new(Mutex::new(Replica::open(&laptop.path).unwrap()));
    let service = PeerService::new(replica, Arc::new(Trust::new(BTreeSet::new())), Arc::new(Invites::default()), Arc::new(Codes::default()), broadcast::channel(16).0);
    let identity = laptop.identity.clone();
    tokio::spawn(async move { serve(listener, &identity, service, std::future::pending(), oneshot::channel().0).await });
    open.scan(laptop.code());
    open.admit().await;
    wait("the result of the check", || laptop.view().reached == Some(true)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn starting_over_leaves_the_vault_until_it_was_opened() {
    let host = Host::new("Thief");
    let laptop = Newcomer::new(CODE_LIFETIME).await;
    host.scan(laptop.code());
    host.admit().await;
    laptop.until(ArrivalStage::Joined).await;
    let path = laptop.path.clone();
    laptop.arrival.stop().await;
    arrival::leave(&path).unwrap();
    assert!(!Vault::is_set_up(&path).unwrap());
    assert!(arrival::joined_through(&path).is_none());

    let own = Host::new("Pixel");
    arrival::settle(&own.path);
    assert!(arrival::leave(&own.path).is_err(), "a vault in use is never thrown away");
    assert!(Vault::is_set_up(&own.path).unwrap());
}

#[tokio::test(flavor = "multi_thread")]
async fn strangers_who_call_the_new_device_learn_nothing_and_do_not_block_it() {
    let laptop = Newcomer::new(CODE_LIFETIME).await;
    let port = laptop.code().port;
    let mut idle = Vec::new();
    for _ in 0..4 {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        stream.write_all(b"GET / HTTP/1.1\r\n\r\n").await.unwrap();
        idle.push(stream);
    }
    let mut answer = Vec::new();
    let mut probe = idle.remove(0);
    let _ = tokio::time::timeout(Duration::from_secs(5), probe.read_to_end(&mut answer)).await;
    let name = b"New laptop";
    assert!(!answer.windows(name.len()).any(|part| part == name));
    let host = Host::new("Pixel");
    host.scan(laptop.code());
    laptop.until(ArrivalStage::Confirm).await;
}
