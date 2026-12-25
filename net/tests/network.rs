use std::collections::BTreeSet;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use tempfile::TempDir;
use tessera_core::crypto::KdfParams;
use tessera_core::item::field;
use tessera_core::members::{Claim, DeviceKind};
use tessera_core::sync::{self, Replica};
use tessera_core::{Change, Kind, Vault};
use tessera_net::{Codes, Event, Identity, Invites, PeerClient, PeerService, Trust, serve};
use tokio::net::TcpListener;

use tokio::sync::{broadcast, oneshot};

const PASSWORD: &[u8] = b"correct horse battery";

fn kdf() -> KdfParams {
    KdfParams::with_cost(KdfParams::MIN_MEMORY_KIB, KdfParams::MIN_ITERATIONS, 1).unwrap()
}

struct Node {
    _dir: TempDir,
    path: PathBuf,
    identity: Arc<Identity>,
    invites: Arc<Invites>,
    codes: Arc<Codes>,
    address: Option<SocketAddr>,
    events: Option<broadcast::Receiver<Event>>,
    stop: Option<oneshot::Sender<()>>,
}

impl Node {
    fn new() -> Self {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("replica.db");
        Self {
            _dir: dir,
            path,
            identity: Arc::new(Identity::generate().unwrap()),
            invites: Arc::new(Invites::default()),
            codes: Arc::new(Codes::default()),
            address: None,
            events: None,
            stop: None,
        }
    }

    fn founder(name: &str) -> Self {
        let node = Self::new();
        let mut vault = Vault::create(&node.path, PASSWORD, kdf()).unwrap();
        let add = vault.sign_claim(Claim::Add { fingerprint: node.fingerprint(), name: name.into(), kind: DeviceKind::Desktop }).unwrap();
        vault.add_statements(&[add]).unwrap();
        node
    }

    fn fingerprint(&self) -> String {
        self.identity.fingerprint()
    }

    async fn serve(&mut self, legacy: BTreeSet<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        self.address = Some(listener.local_addr().unwrap());
        let (sender, events) = broadcast::channel(64);
        self.events = Some(events);
        let replica = Arc::new(Mutex::new(Replica::open(&self.path).unwrap()));
        let service = PeerService::new(replica, Arc::new(Trust::new(legacy)), self.invites.clone(), self.codes.clone(), sender);
        let (stop, stopped) = oneshot::channel();
        self.stop = Some(stop);
        let identity = self.identity.clone();
        tokio::spawn(async move {
            serve(
                listener,
                &identity,
                service,
                async {
                    let _ = stopped.await;
                },
                oneshot::channel().0,
            )
            .await
            .unwrap();
        });
    }

    fn invite(&self, name: Option<&str>) -> Vec<u8> {
        let vault = Vault::unlock(&self.path, PASSWORD).unwrap();
        self.invites.create(name, vault.header().unwrap(), vault.keys().clone()).unwrap().to_vec()
    }

    async fn client(&self, of: &Node) -> PeerClient {
        PeerClient::connect(&of.address.unwrap().to_string(), &of.fingerprint(), &self.identity).await.unwrap()
    }

    async fn sync_with(&self, server: &Node) -> tessera_core::Result<sync::Report> {
        let mut client = PeerClient::connect(&server.address.unwrap().to_string(), &server.fingerprint(), &self.identity).await?;
        let mut replica = Replica::open(&self.path).unwrap();
        sync::sync(&mut replica, &server.fingerprint(), &mut client).await
    }
}

impl Drop for Node {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
    }
}

async fn enroll(node: &Node, server: &Node, name: &str, kind: DeviceKind) {
    let token = server.invite(None);
    let mut client = node.client(server).await;
    let (header, statements) = client.enroll(&token, name, kind).await.unwrap();
    Replica::open(&node.path).unwrap().join(&header, &statements).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_device_joins_by_invite_and_syncs_over_post_quantum_tls() {
    let mut desk = Node::founder("desk");
    desk.serve(BTreeSet::new()).await;
    let mut vault = Vault::unlock(&desk.path, PASSWORD).unwrap();
    let id = vault.create_item(Kind::Login, &[Change::set(field::TITLE, "Mail"), Change::secret(field::PASSWORD, "pw")]).unwrap();
    let file = vault.attach(id, "note.txt", b"attached").unwrap();

    let phone = Node::new();
    enroll(&phone, &desk, "Pixel", DeviceKind::Mobile).await;
    assert!(matches!(desk.events.as_mut().unwrap().recv().await.unwrap(), Event::Enrolled { peer } if peer == phone.fingerprint()));
    let report = phone.sync_with(&desk).await.unwrap();
    let desk_rows = Replica::open(&desk.path).unwrap().version_count().unwrap();
    assert_eq!(Replica::open(&phone.path).unwrap().version_count().unwrap(), desk_rows, "every row arrives from the desk and nothing is invented");
    assert_eq!(report.files, 1);
    assert!(report.received >= desk_rows, "the new device received its rows: {report:?}");
    let members = Replica::open(&phone.path).unwrap().members().unwrap();
    assert_eq!(members.get(&phone.fingerprint()).unwrap().name, "Pixel");
    assert!(members.contains(&desk.fingerprint()));
    assert!(desk.events.as_mut().unwrap().try_recv().is_err(), "device statements alone wake no phone");

    let mut mine = Vault::unlock(&phone.path, PASSWORD).unwrap();
    assert_eq!(mine.attachment(id, file).unwrap().as_slice(), b"attached");
    mine.update(id, &[Change::set(field::USERNAME, "me@phone")]).unwrap();
    let report = phone.sync_with(&desk).await.unwrap();
    assert!(report.sent >= 1, "the phone sends its change: {report:?}");
    assert!(matches!(desk.events.as_mut().unwrap().recv().await.unwrap(), Event::Changed { peer } if peer == phone.fingerprint()));
    assert_eq!(vault.item(id).unwrap().value(field::USERNAME), Some("me@phone"));
    assert_eq!(phone.sync_with(&desk).await.unwrap(), sync::Report::default());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_device_with_many_addresses_is_reached_over_one_of_them() {
    let mut desk = Node::founder("desk");
    desk.serve(BTreeSet::new()).await;
    let laptop = Node::new();
    enroll(&laptop, &desk, "laptop", DeviceKind::Desktop).await;
    let closed = TcpListener::bind("127.0.0.1:0").await.unwrap().local_addr().unwrap().to_string();
    let silent = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let spare = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addresses = [closed.clone(), silent.local_addr().unwrap().to_string(), desk.address.unwrap().to_string(), spare.local_addr().unwrap().to_string()];
    let mut client = PeerClient::connect_any(&addresses, &desk.fingerprint(), &laptop.identity).await.unwrap();
    assert!(client.codes().await.unwrap().is_empty());
    assert!(tokio::time::timeout(std::time::Duration::from_secs(1), spare.accept()).await.is_err(), "the addresses after the one that answers are left alone");
    assert!(PeerClient::connect_any(&[closed], &desk.fingerprint(), &laptop.identity).await.is_err());
    assert!(PeerClient::connect_any(&[], &desk.fingerprint(), &laptop.identity).await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn strangers_and_removed_devices_are_turned_away() {
    let mut desk = Node::founder("desk");
    desk.serve(BTreeSet::new()).await;
    let stranger = Node::new();
    Replica::open(&stranger.path).unwrap();
    let refused = stranger.sync_with(&desk).await.unwrap_err();
    assert!(refused.to_string().contains("does not know"), "{refused}");
    let mut client = stranger.client(&desk).await;
    assert!(client.enroll(&[0; 32], "Fake", DeviceKind::Mobile).await.is_err());

    let phone = Node::new();
    enroll(&phone, &desk, "Pixel", DeviceKind::Mobile).await;
    phone.sync_with(&desk).await.unwrap();
    let mut vault = Vault::unlock(&desk.path, PASSWORD).unwrap();
    let removal = vault.sign_claim(Claim::Remove { fingerprint: phone.fingerprint() }).unwrap();
    vault.add_statements(&[removal]).unwrap();
    assert!(phone.sync_with(&desk).await.is_err());

    let wrong = Node::new();
    let pinned = PeerClient::connect(&desk.address.unwrap().to_string(), &stranger.fingerprint(), &wrong.identity).await;
    assert!(pinned.is_err(), "a device only talks to the key it expects");
}

#[tokio::test(flavor = "multi_thread")]
async fn devices_of_the_old_hub_are_trusted_until_the_vault_signs_them_in() {
    let mut desk = Node::new();
    Vault::create(&desk.path, PASSWORD, kdf()).unwrap();
    let phone = Node::new();
    let source = Replica::open(&desk.path).unwrap();
    Replica::open(&phone.path).unwrap().join(&source.header().unwrap().unwrap(), &[]).unwrap();
    drop(source);
    desk.serve([phone.fingerprint()].into_iter().collect()).await;
    let refused = phone.sync_with(&desk).await;
    assert!(refused.is_err(), "a new vault has a signing key, so the old list means nothing");

    let legacy_header = tessera_core::Header::from_bytes(
        br#"{"format":1,"vault":"01010101010101010101010101010101","epoch":1,"kdf":{"memory_kib":65536,"iterations":2,"parallelism":1,"salt":"AAAAAAAAAAAAAAAAAAAAAA=="},"wrapped":"AAAA"}"#,
    )
    .unwrap();
    let mut legacy = Node::new();
    let old = Node::new();
    let stranger = Node::new();
    for node in [&legacy, &old, &stranger] {
        Replica::open(&node.path).unwrap().join(&legacy_header, &[]).unwrap();
    }
    legacy.serve([old.fingerprint()].into_iter().collect()).await;
    old.sync_with(&legacy).await.unwrap();
    assert!(stranger.sync_with(&legacy).await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn sms_codes_are_relayed_to_desktops() {
    let mut desk = Node::founder("desk");
    desk.serve(BTreeSet::new()).await;
    let phone = Node::new();
    enroll(&phone, &desk, "Pixel", DeviceKind::Mobile).await;
    let mut client = phone.client(&desk).await;
    client.relay("482913", "Bank").await.unwrap();
    client.relay("734250", "Gmail").await.unwrap();
    let codes = client.codes().await.unwrap();
    assert_eq!(codes.len(), 2);
    assert_eq!((codes[0].code.as_str(), codes[0].sender.as_str(), codes[0].device.as_str()), ("734250", "Gmail", "Pixel"));
    assert_eq!((codes[1].code.as_str(), codes[1].sender.as_str(), codes[1].device.as_str()), ("482913", "Bank", "Pixel"));
    assert_eq!(desk.codes.recent(tessera_core::clock::now_millis()).len(), 2);
}
