use std::net::SocketAddr;
use std::path::Path;
use std::sync::{Arc, Mutex};

use rustls::pki_types::ServerName;
use tempfile::TempDir;
use tessera_core::crypto::KdfParams;
use tessera_core::item::field;
use tessera_core::sync::{self, Remote};
use tessera_core::{Change, Error, Hub, Kind, Vault};
use tessera_net::{Codes, Devices, Event, HubClient, HubService, Identity, serve, tls};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{broadcast, oneshot};
use tokio_rustls::TlsConnector;

fn kdf() -> KdfParams {
    KdfParams::with_cost(KdfParams::MIN_MEMORY_KIB, KdfParams::MIN_ITERATIONS, 1).unwrap()
}

struct Server {
    dir: TempDir,
    address: SocketAddr,
    fingerprint: String,
    devices: Arc<Devices>,
    events: broadcast::Receiver<Event>,
    stop: Option<oneshot::Sender<()>>,
}

impl Server {
    async fn start() -> Self {
        let dir = TempDir::new().unwrap();
        let hub = Arc::new(Mutex::new(Hub::open(&dir.path().join("hub.db")).unwrap()));
        let devices = Arc::new(Devices::open(&dir.path().join("devices.json")).unwrap());
        let identity = Identity::generate().unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let (sender, events) = broadcast::channel(64);
        let service = HubService::new(hub, devices.clone(), Arc::new(Codes::default()), sender);
        let (stop, stopped) = oneshot::channel();
        let fingerprint = identity.fingerprint();
        tokio::spawn(async move {
            serve(listener, &identity, service, async {
                let _ = stopped.await;
            })
            .await
            .unwrap();
        });
        Self { dir, address, fingerprint, devices, events, stop: Some(stop) }
    }

    async fn enroll(&self, name: &str) -> (Identity, HubClient) {
        let identity = Identity::generate().unwrap();
        let mut client = HubClient::connect(&self.address.to_string(), &self.fingerprint, &identity).await.unwrap();
        let token = self.devices.invite(None).unwrap();
        client.enroll(&token, name).await.unwrap();
        (identity, client)
    }

    fn path(&self, name: &str) -> std::path::PathBuf {
        self.dir.path().join(format!("{name}.db"))
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
    }
}

async fn join(path: &Path, client: &mut HubClient, password: &[u8]) -> Vault {
    sync::join(path, client).await.unwrap();
    let mut vault = Vault::unlock(path, password).unwrap();
    sync::sync(&mut vault, client).await.unwrap();
    vault
}

#[tokio::test(flavor = "multi_thread")]
async fn devices_sync_over_post_quantum_tls() {
    let mut server = Server::start().await;
    let (_, mut laptop_client) = server.enroll("laptop").await;
    let mut laptop = Vault::create(&server.path("laptop"), b"pw", kdf()).unwrap();
    let id = laptop
        .create_item(Kind::Login, &[Change::set(field::TITLE, "Mail"), Change::secret(field::PASSWORD, "one")])
        .unwrap();
    let big: Vec<u8> = (0..3 * 1024 * 1024 + 17).map(|index| (index % 251) as u8).collect();
    let file = laptop.attach(id, "big.bin", &big).unwrap();
    sync::sync(&mut laptop, &mut laptop_client).await.unwrap();
    assert!(matches!(server.events.recv().await.unwrap(), Event::Enrolled { .. }));

    let (_, mut phone_client) = server.enroll("phone").await;
    let mut phone = join(&server.path("phone"), &mut phone_client, b"pw").await;
    assert_eq!(phone.item(id).unwrap().value(field::PASSWORD), Some("one"));
    assert_eq!(phone.attachment(id, file).unwrap().as_slice(), big.as_slice());

    phone.update(id, &[Change::secret(field::PASSWORD, "two")]).unwrap();
    sync::sync(&mut phone, &mut phone_client).await.unwrap();
    sync::change_password(&mut laptop, &mut laptop_client, b"new", kdf()).await.unwrap();
    assert!(matches!(sync::sync(&mut phone, &mut phone_client).await, Err(Error::Rekeyed)));
    drop(phone);
    let mut phone = Vault::unlock(&server.path("phone"), b"new").unwrap();
    sync::sync(&mut phone, &mut phone_client).await.unwrap();
    assert_eq!(laptop.item(id).unwrap().value(field::PASSWORD), Some("two"));
    assert_eq!(phone.attachment(id, file).unwrap().as_slice(), big.as_slice());
    assert_eq!(server.devices.list().len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn strangers_wrong_hubs_and_removed_devices_are_turned_away() {
    let server = Server::start().await;
    let stranger = Identity::generate().unwrap();
    let mut client = HubClient::connect(&server.address.to_string(), &server.fingerprint, &stranger).await.unwrap();
    assert!(matches!(client.pull(0).await, Err(Error::Invalid(message)) if message.contains("not paired")));
    assert!(matches!(client.enroll(&[0; 32], "guess").await, Err(Error::Invalid(_))));

    let token = server.devices.invite(None).unwrap();
    client.enroll(&token, "phone").await.unwrap();
    assert!(client.pull(0).await.is_ok());
    let other = Identity::generate().unwrap();
    let mut reuse = HubClient::connect(&server.address.to_string(), &server.fingerprint, &other).await.unwrap();
    assert!(matches!(reuse.enroll(&token, "again").await, Err(Error::Invalid(_))));

    let device = server.devices.list().remove(0);
    server.devices.remove(device.id).unwrap();
    assert!(matches!(client.pull(0).await, Err(Error::Invalid(_))));

    let impostor_pin = Identity::generate().unwrap().fingerprint();
    let result = HubClient::connect(&server.address.to_string(), &impostor_pin, &stranger).await;
    assert!(matches!(result, Err(Error::Network(_))));
}

#[tokio::test(flavor = "multi_thread")]
async fn phones_relay_sms_codes_that_paired_devices_read_once() {
    let server = Server::start().await;
    let (_, mut owner) = server.enroll("Pixel, owner").await;
    let (_, mut work) = server.enroll("Pixel, work").await;
    let (_, mut laptop) = server.enroll("MacBook").await;
    owner.relay("482913", "Bank").await.unwrap();
    work.relay("482913", "Bank").await.unwrap();
    assert!(matches!(work.relay("12ab", "Bank").await, Err(Error::Invalid(_))));
    let codes = laptop.codes().await.unwrap();
    assert_eq!(codes.len(), 1);
    assert_eq!((codes[0].code.as_str(), codes[0].sender.as_str(), codes[0].device.as_str()), ("482913", "Bank", "Pixel, owner"));

    let stranger = Identity::generate().unwrap();
    let mut outsider = HubClient::connect(&server.address.to_string(), &server.fingerprint, &stranger).await.unwrap();
    assert!(matches!(outsider.relay("111111", "Bank").await, Err(Error::Invalid(message)) if message.contains("not paired")));
    assert!(matches!(outsider.codes().await, Err(Error::Invalid(_))));
}

#[tokio::test(flavor = "multi_thread")]
async fn classical_tls_clients_cannot_even_finish_the_handshake() {
    let server = Server::start().await;
    let classical = rustls::ClientConfig::builder_with_provider(Arc::new(rustls::crypto::aws_lc_rs::default_provider()))
        .with_safe_default_protocol_versions()
        .unwrap()
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(AcceptAnything))
        .with_no_client_auth();
    let tcp = TcpStream::connect(server.address).await.unwrap();
    let name = ServerName::try_from("hub.tessera").unwrap();
    assert!(TlsConnector::from(Arc::new(classical)).connect(name.clone(), tcp).await.is_err());

    let ours_without_identity = rustls::ClientConfig::builder_with_provider(tls::provider())
        .with_protocol_versions(&[&rustls::version::TLS13])
        .unwrap()
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(AcceptAnything))
        .with_no_client_auth();
    let tcp = TcpStream::connect(server.address).await.unwrap();
    let handshake = TlsConnector::from(Arc::new(ours_without_identity)).connect(name, tcp).await;
    if let Ok(mut stream) = handshake {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let _ = stream.write_all(b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n").await;
        let mut buffer = [0u8; 16];
        assert!(matches!(stream.read(&mut buffer).await, Ok(0) | Err(_)));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_handshake_is_post_quantum_only() {
    let server = Server::start().await;
    let identity = Identity::generate().unwrap();
    let config = tls::client_config(&identity, &server.fingerprint).unwrap();
    let tcp = TcpStream::connect(server.address).await.unwrap();
    let stream = TlsConnector::from(Arc::new(config))
        .connect(ServerName::try_from("hub.tessera").unwrap(), tcp)
        .await
        .unwrap();
    let connection = stream.get_ref().1;
    assert_eq!(connection.protocol_version(), Some(rustls::ProtocolVersion::TLSv1_3));
    assert_eq!(connection.negotiated_key_exchange_group().unwrap().name(), rustls::NamedGroup::MLKEM1024);
    assert_eq!(
        connection.negotiated_cipher_suite().unwrap().suite(),
        rustls::CipherSuite::TLS13_AES_256_GCM_SHA384
    );
    assert_eq!(
        tessera_net::identity::fingerprint(connection.peer_certificates().unwrap()[0].as_ref()),
        server.fingerprint
    );
}

#[derive(Debug)]
struct AcceptAnything;

impl rustls::client::danger::ServerCertVerifier for AcceptAnything {
    fn verify_server_cert(
        &self,
        _end_entity: &rustls::pki_types::CertificateDer<'_>,
        _intermediates: &[rustls::pki_types::CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: rustls::pki_types::UnixTime,
    ) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
        Ok(rustls::client::danger::ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &rustls::pki_types::CertificateDer<'_>,
        _dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        Ok(rustls::client::danger::HandshakeSignatureValid::assertion())
    }

    fn verify_tls13_signature(
        &self,
        _message: &[u8],
        _cert: &rustls::pki_types::CertificateDer<'_>,
        _dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        Ok(rustls::client::danger::HandshakeSignatureValid::assertion())
    }

    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        vec![rustls::SignatureScheme::ML_DSA_87, rustls::SignatureScheme::ED25519, rustls::SignatureScheme::ECDSA_NISTP256_SHA256]
    }

    fn requires_raw_public_keys(&self) -> bool {
        true
    }
}
