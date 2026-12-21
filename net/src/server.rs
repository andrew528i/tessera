use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;
use std::io;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll};
use std::time::Duration;

use tessera_core::clock::now_millis;
use tessera_core::members::{DeviceKind, Members, digest_of, fingerprint};
use tessera_core::protocol::MAX_BLOB;
use tessera_core::sync::Replica;
use tessera_core::{Error, Header};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{broadcast, mpsc};
use tokio_rustls::TlsAcceptor;
use tokio_rustls::server::TlsStream;
use tokio_stream::Stream;
use tokio_stream::wrappers::ReceiverStream;
use tonic::transport::Server;
use tonic::transport::server::Connected;
use tonic::{Request, Response, Status, Streaming};

use crate::codes::Codes;
use crate::convert::{self, Assembler, status};
use crate::identity::Identity;
use crate::invites::Invites;
use crate::pb::peer_server::{Peer as PeerApi, PeerServer};
use crate::{MAX_MESSAGE, pb, tls};

const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(300);

#[derive(Clone, Debug)]
pub struct Caller {
    pub key: Arc<Vec<u8>>,
    pub address: SocketAddr,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Changed { peer: String },
    Enrolled { peer: String },
}

#[derive(Default)]
struct Cached {
    key: Vec<u8>,
    members: Members,
}

pub struct Trust {
    legacy: BTreeSet<String>,
    cached: Mutex<Cached>,
}

impl Trust {
    pub fn new(legacy: BTreeSet<String>) -> Self {
        Self { legacy, cached: Mutex::new(Cached::default()) }
    }

    pub fn members(&self, replica: &Replica) -> tessera_core::Result<Members> {
        let header = replica.header()?;
        let statements = replica.statements()?;
        let mut key = header.as_ref().map(Header::digest).unwrap_or_default();
        key.extend(digest_of(&statements));
        let mut cached = self.cached.lock().unwrap_or_else(PoisonError::into_inner);
        if cached.key != key {
            *cached = Cached { members: Members::compute(header.as_ref(), &statements), key };
        }
        Ok(cached.members.clone())
    }

    pub fn allows(&self, replica: &Replica, fingerprint: &str) -> tessera_core::Result<bool> {
        if self.members(replica)?.contains(fingerprint) {
            return Ok(true);
        }
        Ok(self.legacy.contains(fingerprint) && replica.header()?.is_none_or(|header| header.is_legacy()))
    }
}

#[derive(Clone)]
pub struct PeerService {
    replica: Arc<Mutex<Replica>>,
    trust: Arc<Trust>,
    invites: Arc<Invites>,
    codes: Arc<Codes>,
    events: broadcast::Sender<Event>,
    offered: Arc<Mutex<BTreeMap<String, Header>>>,
}

impl PeerService {
    pub fn new(
        replica: Arc<Mutex<Replica>>,
        trust: Arc<Trust>,
        invites: Arc<Invites>,
        codes: Arc<Codes>,
        events: broadcast::Sender<Event>,
    ) -> Self {
        Self { replica, trust, invites, codes, events, offered: Arc::default() }
    }

    async fn blocking<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Replica) -> tessera_core::Result<T> + Send + 'static,
    ) -> Result<T, Status> {
        let replica = self.replica.clone();
        tokio::task::spawn_blocking(move || work(&mut replica.lock().unwrap_or_else(PoisonError::into_inner)))
            .await
            .map_err(|_| Status::internal("the device failed"))?
            .map_err(status)
    }

    async fn member<T>(&self, request: &Request<T>) -> Result<String, Status> {
        let caller = request.extensions().get::<Caller>().ok_or_else(|| Status::unauthenticated("no device key"))?;
        let device = fingerprint(&caller.key);
        let trust = self.trust.clone();
        let checked = device.clone();
        if self.blocking(move |replica| trust.allows(replica, &checked)).await? {
            Ok(device)
        } else {
            Err(Status::unauthenticated("this device is not part of the vault"))
        }
    }

    fn changed(&self, peer: &str) {
        let _ = self.events.send(Event::Changed { peer: peer.to_owned() });
    }

    async fn note(&self, message: String) {
        let _ = self.blocking(move |replica| {
            replica.note("sync", &message);
            Ok(())
        }).await;
    }
}

fn invalid(error: Error) -> Status {
    Status::invalid_argument(error.to_string())
}

type ChunkStream = Pin<Box<dyn Stream<Item = Result<pb::BlobChunk, Status>> + Send>>;

#[tonic::async_trait]
impl PeerApi for PeerService {
    async fn hello(&self, request: Request<pb::HelloRequest>) -> Result<Response<pb::Welcome>, Status> {
        let peer = self.member(&request).await?;
        let hello = convert::hello_from(request.into_inner()).map_err(invalid)?;
        if let Some(header) = &hello.header {
            self.offered.lock().unwrap_or_else(PoisonError::into_inner).insert(peer.clone(), header.clone());
        }
        let welcome = self.blocking(move |replica| replica.welcome(&peer, hello)).await?;
        Ok(Response::new(convert::welcome_to(&welcome)))
    }

    async fn statements(&self, request: Request<pb::StatementList>) -> Result<Response<pb::Empty>, Status> {
        let peer = self.member(&request).await?;
        let list = request.into_inner();
        let remembered = self.offered.lock().unwrap_or_else(PoisonError::into_inner).remove(&peer);
        let header = list.header.as_ref().map(convert::header_from).transpose().map_err(invalid)?.or(remembered);
        let caller = peer.clone();
        self.blocking(move |replica| replica.accept_statements(&caller, header.as_ref(), &list.statements)).await?;
        Ok(Response::new(pb::Empty {}))
    }

    async fn pull(&self, request: Request<pb::PullRequest>) -> Result<Response<pb::Page>, Status> {
        let peer = self.member(&request).await?;
        let since = request.into_inner().since;
        let page = self.blocking(move |replica| replica.serve_pull(&peer, since)).await?;
        Ok(Response::new(convert::page_to(&page)))
    }

    async fn push(&self, request: Request<pb::PushRequest>) -> Result<Response<pb::Applied>, Status> {
        let peer = self.member(&request).await?;
        let request = request.into_inner();
        let log = convert::id(&request.log).map_err(invalid)?;
        let page = convert::page_from(request.page.ok_or_else(|| Status::invalid_argument("the push holds no page"))?).map_err(invalid)?;
        let from = peer.clone();
        let applied = self.blocking(move |replica| replica.accept_push(&from, log, &page)).await?;
        if applied.versions + applied.blobs > 0 {
            self.changed(&peer);
        }
        Ok(Response::new(convert::applied_to(applied)))
    }

    type GetBlobStream = ChunkStream;

    async fn get_blob(&self, request: Request<pb::BlobId>) -> Result<Response<Self::GetBlobStream>, Status> {
        self.member(&request).await?;
        let id = convert::id(&request.get_ref().id).map_err(invalid)?;
        let blob = self.blocking(move |replica| replica.blob(id)).await?.ok_or_else(|| Status::not_found("no such file"))?;
        let chunks: Vec<Result<pb::BlobChunk, Status>> = convert::chunks(&blob).into_iter().map(Ok).collect();
        Ok(Response::new(Box::pin(tokio_stream::iter(chunks))))
    }

    async fn put_blob(&self, request: Request<Streaming<pb::BlobChunk>>) -> Result<Response<pb::Empty>, Status> {
        let peer = self.member(&request).await?;
        let mut stream = request.into_inner();
        let mut assembler = Assembler::new(MAX_BLOB);
        let mut blob = None;
        while let Some(chunk) = stream.message().await? {
            if blob.is_some() {
                return Err(Status::invalid_argument("one file per upload"));
            }
            blob = match assembler.add(chunk) {
                Ok(next) => next,
                Err(error) => {
                    self.note(format!("rejected a file from {peer}: {error}")).await;
                    return Err(invalid(error));
                }
            };
        }
        if let Err(error) = assembler.finish() {
            self.note(format!("rejected a file from {peer}: {error}")).await;
            return Err(invalid(error));
        }
        let blob = blob.ok_or_else(|| Status::invalid_argument("the upload holds no file"))?;
        if self.blocking(move |replica| replica.accept_blob(&blob)).await? {
            self.changed(&peer);
        }
        Ok(Response::new(pb::Empty {}))
    }

    async fn missing(&self, request: Request<pb::Empty>) -> Result<Response<pb::BlobIds>, Status> {
        self.member(&request).await?;
        let missing = self.blocking(|replica| replica.missing()).await?;
        Ok(Response::new(pb::BlobIds { ids: missing.iter().map(|id| id.as_bytes().to_vec()).collect() }))
    }

    async fn enroll(&self, request: Request<pb::EnrollRequest>) -> Result<Response<pb::EnrollReply>, Status> {
        let caller = request.extensions().get::<Caller>().cloned().ok_or_else(|| Status::unauthenticated("no device key"))?;
        let request = request.into_inner();
        let kind = match request.kind.as_str() {
            "mobile" => DeviceKind::Mobile,
            "desktop" => DeviceKind::Desktop,
            _ => return Err(Status::invalid_argument("unknown device kind")),
        };
        let device = fingerprint(&caller.key);
        let asking = device.clone();
        if self.blocking(move |replica| Ok(replica.members()?.removed.contains(&asking))).await? {
            return Err(Status::permission_denied("this device was removed from the vault and cannot join it again"));
        }
        let version = request.version;
        if !self.blocking(move |replica| Ok(replica.members()?.admits(version))).await? {
            return Err(Status::failed_precondition("update Tessera on the new device first, then pair it again"));
        }
        let (statement, header) = self.invites.redeem(&request.token, &device, &request.name, kind).map_err(status)?;
        let (header, statements) = self
            .blocking(move |replica| {
                if replica.header()?.as_ref() != Some(&header) {
                    return Err(Error::Rekeyed);
                }
                replica.add_statement(&statement)?;
                Ok((header, replica.statements()?))
            })
            .await?;
        let _ = self.events.send(Event::Enrolled { peer: device });
        Ok(Response::new(pb::EnrollReply { header: Some(convert::header_to(&header)), statements }))
    }

    async fn relay(&self, request: Request<pb::RelayRequest>) -> Result<Response<pb::Empty>, Status> {
        let peer = self.member(&request).await?;
        let trust = self.trust.clone();
        let named = peer.clone();
        let name = self
            .blocking(move |replica| Ok(trust.members(replica)?.get(&named).map(|member| member.name.clone())))
            .await?
            .unwrap_or(peer);
        let relayed = request.into_inner();
        let code = zeroize::Zeroizing::new(relayed.code);
        self.codes.add(&code, &relayed.sender, &name, now_millis()).map_err(invalid)?;
        Ok(Response::new(pb::Empty {}))
    }

    async fn codes(&self, request: Request<pb::Empty>) -> Result<Response<pb::CodeList>, Status> {
        self.member(&request).await?;
        let codes = self
            .codes
            .recent(now_millis())
            .into_iter()
            .map(|known| pb::RelayedCode { code: known.code.to_string(), sender: known.sender, received: known.received, device: known.device })
            .collect();
        Ok(Response::new(pb::CodeList { codes }))
    }
}

struct Connection {
    stream: TlsStream<TcpStream>,
    caller: Caller,
}

impl Connected for Connection {
    type ConnectInfo = Caller;

    fn connect_info(&self) -> Caller {
        self.caller.clone()
    }
}

impl AsyncRead for Connection {
    fn poll_read(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().stream).poll_read(cx, buf)
    }
}

impl AsyncWrite for Connection {
    fn poll_write(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.get_mut().stream).poll_write(cx, buf)
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().stream).poll_flush(cx)
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().stream).poll_shutdown(cx)
    }

    fn poll_write_vectored(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bufs: &[io::IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.get_mut().stream).poll_write_vectored(cx, bufs)
    }

    fn is_write_vectored(&self) -> bool {
        self.stream.is_write_vectored()
    }
}

pub async fn serve(
    listener: TcpListener,
    identity: &Identity,
    service: PeerService,
    shutdown: impl Future<Output = ()> + Send,
) -> tessera_core::Result<()> {
    let acceptor = TlsAcceptor::from(Arc::new(tls::server_config(identity)?));
    let (sender, receiver) = mpsc::channel::<Result<Connection, io::Error>>(16);
    let accepting = tokio::spawn(async move {
        loop {
            let Ok((tcp, address)) = listener.accept().await else {
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            };
            let acceptor = acceptor.clone();
            let sender = sender.clone();
            tokio::spawn(async move {
                let _ = tcp.set_nodelay(true);
                let Ok(Ok(stream)) = tokio::time::timeout(HANDSHAKE_TIMEOUT, acceptor.accept(tcp)).await else {
                    return;
                };
                let Some(key) = stream.get_ref().1.peer_certificates().and_then(|keys| keys.first()) else {
                    return;
                };
                let caller = Caller { key: Arc::new(key.to_vec()), address };
                let _ = sender.send(Ok(Connection { stream, caller })).await;
            });
        }
    });
    let api = PeerServer::new(service).max_decoding_message_size(MAX_MESSAGE).max_encoding_message_size(MAX_MESSAGE);
    let result = Server::builder()
        .timeout(REQUEST_TIMEOUT)
        .concurrency_limit_per_connection(32)
        .add_service(api)
        .serve_with_incoming_shutdown(ReceiverStream::new(receiver), shutdown)
        .await;
    accepting.abort();
    result.map_err(|failure| Error::Network(format!("the peer server stopped: {failure}")))
}
