use std::sync::Arc;
use std::time::Duration;

use hyper_util::rt::TokioIo;
use rustls::pki_types::ServerName;
use tessera_core::members::DeviceKind;
use tessera_core::protocol::{Blob, Hello, MAX_BLOB, Page, Welcome};
use tessera_core::sync::{Applied, Remote};
use tessera_core::{Error, Header, Id, Result};
use tokio::net::TcpStream;
use tokio::task::JoinSet;
use tokio_rustls::TlsConnector;
use tonic::transport::{Channel, Endpoint, Uri};

use crate::convert::{self, Assembler, error};
use crate::codes::RelayedCode;
use crate::identity::{Identity, fingerprint};
use crate::pairing::kind_text;
use crate::pb;
use crate::pb::peer_client::PeerClient as Grpc;
use crate::{MAX_MESSAGE, tls};

pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const NEXT_ADDRESS: Duration = Duration::from_millis(250);
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(120);
const SERVER_NAME: &str = "peer.tessera";

#[derive(Clone)]
pub struct PeerClient {
    grpc: Grpc<Channel>,
}

impl PeerClient {
    pub async fn connect(address: &str, peer: &str, identity: &Identity) -> Result<Self> {
        let config = Arc::new(tls::client_config(identity, peer)?);
        let target = address.to_owned();
        let connector = tower::service_fn(move |_: Uri| {
            let config = config.clone();
            let target = target.clone();
            async move {
                let tcp = TcpStream::connect(&target).await?;
                tcp.set_nodelay(true)?;
                let name = ServerName::try_from(SERVER_NAME).expect("a valid server name");
                let tls = TlsConnector::from(config).connect(name, tcp).await?;
                Ok::<_, std::io::Error>(TokioIo::new(tls))
            }
        });
        let channel = endpoint()
            .connect_with_connector(connector)
            .await
            .map_err(|failure| Error::Network(format!("{address} is not reachable: {}", describe(&failure))))?;
        Ok(Self::over(channel))
    }

    pub async fn connect_any(addresses: &[String], peer: &str, identity: &Arc<Identity>) -> Result<Self> {
        let mut attempts = JoinSet::new();
        for (address, turn) in addresses.iter().cloned().zip(0..) {
            let (peer, identity) = (peer.to_owned(), identity.clone());
            attempts.spawn(async move {
                tokio::time::sleep(NEXT_ADDRESS * turn).await;
                tokio::time::timeout(CONNECT_TIMEOUT, Self::connect(&address, &peer, &identity))
                    .await
                    .unwrap_or_else(|_| Err(Error::Network(format!("{address} did not answer"))))
            });
        }
        let mut failure = Error::Network("the device has no known address".into());
        while let Some(attempt) = attempts.join_next().await {
            match attempt {
                Ok(Ok(client)) => return Ok(client),
                Ok(Err(error)) => failure = error,
                Err(_) => {}
            }
        }
        Err(failure)
    }

    pub(crate) async fn unproven(tcp: TcpStream, identity: &Identity) -> Result<(Self, String)> {
        let failed = |failure: std::io::Error| Error::Network(failure.to_string());
        tcp.set_nodelay(true).map_err(failed)?;
        let config = Arc::new(tls::unproven_client_config(identity)?);
        let name = ServerName::try_from(SERVER_NAME).expect("a valid server name");
        let tls = TlsConnector::from(config).connect(name, tcp).await.map_err(failed)?;
        let peer = tls.get_ref().1.peer_certificates().and_then(|keys| keys.first()).map(|key| fingerprint(key)).ok_or(Error::Crypto)?;
        let mut stream = Some(TokioIo::new(tls));
        let connector = tower::service_fn(move |_: Uri| std::future::ready(stream.take().ok_or_else(|| std::io::Error::from(std::io::ErrorKind::NotConnected))));
        let channel = endpoint().connect_with_connector(connector).await.map_err(|failure| Error::Network(describe(&failure)))?;
        Ok((Self::over(channel), peer))
    }

    fn over(channel: Channel) -> Self {
        Self { grpc: Grpc::new(channel).max_decoding_message_size(MAX_MESSAGE).max_encoding_message_size(MAX_MESSAGE) }
    }

    pub(crate) async fn meet(&mut self, request: pb::MeetRequest) -> Result<pb::MeetReply> {
        Ok(self.grpc.meet(request).await.map_err(error)?.into_inner())
    }

    pub async fn enroll(&mut self, token: &[u8], name: &str, kind: DeviceKind) -> Result<(Header, Vec<Vec<u8>>)> {
        let reply = self
            .grpc
            .enroll(pb::EnrollRequest { token: token.to_vec(), name: name.to_owned(), kind: kind_text(kind).to_owned() })
            .await
            .map_err(error)?
            .into_inner();
        let header = convert::header_from(&reply.header.ok_or(Error::Corrupt)?)?;
        Ok((header, reply.statements))
    }

    pub async fn relay(&mut self, code: &str, sender: &str) -> Result<()> {
        let request = pb::RelayRequest { code: code.to_owned(), sender: sender.to_owned() };
        self.grpc.relay(request).await.map_err(error)?;
        Ok(())
    }

    pub async fn codes(&mut self) -> Result<Vec<RelayedCode>> {
        let reply = self.grpc.codes(pb::Empty {}).await.map_err(error)?.into_inner();
        Ok(reply
            .codes
            .into_iter()
            .map(|known| RelayedCode {
                code: zeroize::Zeroizing::new(known.code),
                sender: known.sender,
                received: known.received,
                device: known.device,
            })
            .collect())
    }
}

fn endpoint() -> Endpoint {
    Endpoint::from_static("http://peer.tessera")
        .connect_timeout(CONNECT_TIMEOUT)
        .timeout(REQUEST_TIMEOUT)
        .http2_keep_alive_interval(Duration::from_secs(20))
        .keep_alive_timeout(Duration::from_secs(10))
}

fn describe(failure: &dyn std::error::Error) -> String {
    let mut text = failure.to_string();
    let mut source = failure.source();
    while let Some(cause) = source {
        text.push_str(": ");
        text.push_str(&cause.to_string());
        source = cause.source();
    }
    text
}

impl Remote for PeerClient {
    async fn hello(&mut self, hello: Hello) -> Result<Welcome> {
        let reply = self.grpc.hello(convert::hello_to(&hello)).await.map_err(error)?;
        convert::welcome_from(reply.into_inner())
    }

    async fn statements(&mut self, header: Option<Header>, statements: Vec<Vec<u8>>) -> Result<()> {
        self.grpc.statements(pb::StatementList { statements, header: header.as_ref().map(convert::header_to) }).await.map_err(error)?;
        Ok(())
    }

    async fn pull(&mut self, since: u64) -> Result<Page> {
        let reply = self.grpc.pull(pb::PullRequest { since }).await.map_err(error)?;
        convert::page_from(reply.into_inner())
    }

    async fn push(&mut self, log: Id, page: Page) -> Result<Applied> {
        let request = pb::PushRequest { log: log.as_bytes().to_vec(), page: Some(convert::page_to(&page)) };
        let reply = self.grpc.push(request).await.map_err(error)?;
        Ok(convert::applied_from(reply.into_inner()))
    }

    async fn blob(&mut self, id: Id) -> Result<Option<Blob>> {
        let mut stream = match self.grpc.get_blob(pb::BlobId { id: id.as_bytes().to_vec() }).await {
            Ok(reply) => reply.into_inner(),
            Err(status) if status.code() == tonic::Code::NotFound => return Ok(None),
            Err(status) => return Err(error(status)),
        };
        let mut assembler = Assembler::new(MAX_BLOB);
        while let Some(chunk) = stream.message().await.map_err(error)? {
            if let Some(blob) = assembler.add(chunk)? {
                if blob.id != id {
                    return Err(Error::Corrupt);
                }
                return Ok(Some(blob));
            }
        }
        Err(Error::Network("the file download ended early".into()))
    }

    async fn put_blob(&mut self, blob: Blob) -> Result<()> {
        self.grpc.put_blob(tokio_stream::iter(convert::chunks(&blob))).await.map_err(error)?;
        Ok(())
    }

    async fn missing(&mut self) -> Result<Vec<Id>> {
        let reply = self.grpc.missing(pb::Empty {}).await.map_err(error)?;
        reply.into_inner().ids.iter().map(|id| convert::id(id)).collect()
    }
}
