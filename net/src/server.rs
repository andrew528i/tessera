use std::future::Future;
use std::io;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll};
use std::time::Duration;

use tessera_core::protocol::{MAX_BLOB, Rekey, RekeyOutcome};
use tessera_core::{Error, Hub, Id};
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
use crate::devices::{Device, Devices};
use crate::identity::Identity;
use crate::pb::hub_server::{Hub as HubApi, HubServer};
use crate::{MAX_MESSAGE, pb, tls};

const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(300);
const MAX_REKEY: usize = 1024 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct Peer {
    pub key: Arc<Vec<u8>>,
    pub address: SocketAddr,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Changed { device: Id },
    Enrolled { device: Id },
}

#[derive(Clone)]
pub struct HubService {
    hub: Arc<Mutex<Hub>>,
    devices: Arc<Devices>,
    codes: Arc<Codes>,
    events: broadcast::Sender<Event>,
}

impl HubService {
    pub fn new(hub: Arc<Mutex<Hub>>, devices: Arc<Devices>, codes: Arc<Codes>, events: broadcast::Sender<Event>) -> Self {
        Self { hub, devices, codes, events }
    }

    fn device<T>(&self, request: &Request<T>) -> Result<Device, Status> {
        let peer = request.extensions().get::<Peer>().ok_or_else(|| Status::unauthenticated("no device key"))?;
        self.devices
            .authorize(&peer.key)
            .ok_or_else(|| Status::unauthenticated("this device is not paired with the hub"))
    }

    async fn blocking<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Hub) -> tessera_core::Result<T> + Send + 'static,
    ) -> Result<T, Status> {
        let hub = self.hub.clone();
        tokio::task::spawn_blocking(move || work(&mut hub.lock().unwrap_or_else(PoisonError::into_inner)))
            .await
            .map_err(|_| Status::internal("the hub failed"))?
            .map_err(status)
    }

    fn changed(&self, device: &Device) {
        let _ = self.events.send(Event::Changed { device: device.id });
    }
}

fn invalid(error: Error) -> Status {
    Status::invalid_argument(error.to_string())
}

type ChunkStream = Pin<Box<dyn Stream<Item = Result<pb::BlobChunk, Status>> + Send>>;

#[tonic::async_trait]
impl HubApi for HubService {
    async fn pull(&self, request: Request<pb::PullRequest>) -> Result<Response<pb::PullReply>, Status> {
        self.device(&request)?;
        let since = request.into_inner().since;
        let pull = self.blocking(move |hub| hub.pull(since)).await?;
        Ok(Response::new(convert::pull_to(pull)))
    }

    async fn init(&self, request: Request<pb::Header>) -> Result<Response<pb::Empty>, Status> {
        let device = self.device(&request)?;
        let header = convert::header_from(request.get_ref()).map_err(invalid)?;
        self.blocking(move |hub| hub.init(&header)).await?;
        self.changed(&device);
        Ok(Response::new(pb::Empty {}))
    }

    async fn push(&self, request: Request<pb::PushRequest>) -> Result<Response<pb::PushReply>, Status> {
        let device = self.device(&request)?;
        let request = request.into_inner();
        let epoch = request.epoch;
        let records = request.records.into_iter().map(convert::record_from).collect::<Result<Vec<_>, _>>().map_err(invalid)?;
        let outcomes = self.blocking(move |hub| hub.push(epoch, &records)).await?;
        if outcomes.iter().any(|outcome| matches!(outcome, tessera_core::protocol::Outcome::Accepted { .. })) {
            self.changed(&device);
        }
        Ok(Response::new(pb::PushReply { outcomes: outcomes.iter().map(convert::outcome_to).collect() }))
    }

    async fn put_blob(&self, request: Request<Streaming<pb::BlobChunk>>) -> Result<Response<pb::Empty>, Status> {
        let device = self.device(&request)?;
        let mut stream = request.into_inner();
        let mut assembler = Assembler::new(MAX_BLOB);
        let mut blob = None;
        while let Some(chunk) = stream.message().await? {
            if blob.is_some() {
                return Err(Status::invalid_argument("one file per upload"));
            }
            blob = assembler.add(chunk).map_err(invalid)?;
        }
        assembler.finish().map_err(invalid)?;
        let blob = blob.ok_or_else(|| Status::invalid_argument("the upload holds no file"))?;
        self.blocking(move |hub| hub.put_blob(&blob)).await?;
        self.changed(&device);
        Ok(Response::new(pb::Empty {}))
    }

    async fn drop_blobs(&self, request: Request<pb::BlobIds>) -> Result<Response<pb::Empty>, Status> {
        let device = self.device(&request)?;
        let ids = request.into_inner().ids.iter().map(|id| convert::id(id)).collect::<Result<Vec<_>, _>>().map_err(invalid)?;
        self.blocking(move |hub| hub.drop_blobs(&ids)).await?;
        self.changed(&device);
        Ok(Response::new(pb::Empty {}))
    }

    type GetBlobStream = ChunkStream;

    async fn get_blob(&self, request: Request<pb::BlobId>) -> Result<Response<Self::GetBlobStream>, Status> {
        self.device(&request)?;
        let id = convert::id(&request.get_ref().id).map_err(invalid)?;
        let blob = self.blocking(move |hub| hub.blob(id)).await?.ok_or_else(|| Status::not_found("no such file"))?;
        let chunks: Vec<Result<pb::BlobChunk, Status>> = convert::chunks(&blob).into_iter().map(Ok).collect();
        Ok(Response::new(Box::pin(tokio_stream::iter(chunks))))
    }

    async fn rekey(&self, request: Request<Streaming<pb::RekeyPart>>) -> Result<Response<pb::RekeyReply>, Status> {
        use pb::rekey_part::Part;
        let device = self.device(&request)?;
        let mut stream = request.into_inner();
        let mut start = None;
        let mut records = Vec::new();
        let mut blobs = Vec::new();
        let mut assembler = Assembler::new(MAX_BLOB);
        let mut total = 0usize;
        while let Some(part) = stream.message().await? {
            match part.part {
                Some(Part::Start(begin)) if start.is_none() && records.is_empty() && blobs.is_empty() => {
                    let header = begin.header.ok_or_else(|| Status::invalid_argument("the rekey has no header"))?;
                    start = Some((begin.base, convert::header_from(&header).map_err(invalid)?));
                }
                Some(Part::Record(record)) if start.is_some() => {
                    total += record.blob.len();
                    records.push(convert::record_from(record).map_err(invalid)?);
                }
                Some(Part::Blob(chunk)) if start.is_some() => {
                    total += chunk.data.len();
                    if let Some(blob) = assembler.add(chunk).map_err(invalid)? {
                        blobs.push(blob);
                    }
                }
                _ => return Err(Status::invalid_argument("the rekey stream is out of order")),
            }
            if total > MAX_REKEY {
                return Err(Status::invalid_argument("the vault is too large to re-encrypt in one go"));
            }
        }
        assembler.finish().map_err(invalid)?;
        let (base, header) = start.ok_or_else(|| Status::invalid_argument("the rekey has no header"))?;
        let rekey = Rekey { base, header, records, blobs };
        let outcome = self.blocking(move |hub| hub.rekey(&rekey)).await?;
        Ok(Response::new(match outcome {
            RekeyOutcome::Behind => pb::RekeyReply { behind: true, seq: 0, revs: Vec::new() },
            RekeyOutcome::Done { seq, revs } => {
                self.changed(&device);
                pb::RekeyReply {
                    behind: false,
                    seq,
                    revs: revs.into_iter().map(|(id, rev)| pb::RekeyRevision { id: id.as_bytes().to_vec(), rev }).collect(),
                }
            }
        }))
    }

    async fn enroll(&self, request: Request<pb::EnrollRequest>) -> Result<Response<pb::Empty>, Status> {
        let peer = request.extensions().get::<Peer>().cloned().ok_or_else(|| Status::unauthenticated("no device key"))?;
        let request = request.into_inner();
        let device = self.devices.enroll(&request.token, &request.name, &peer.key).map_err(status)?;
        let _ = self.events.send(Event::Enrolled { device: device.id });
        Ok(Response::new(pb::Empty {}))
    }

    async fn notify(&self, request: Request<pb::NotifyRequest>) -> Result<Response<pb::Empty>, Status> {
        let device = self.device(&request)?;
        let token = request.into_inner().push_token;
        if token.len() > 4096 {
            return Err(Status::invalid_argument("the push token is too long"));
        }
        let token = Some(token).filter(|token| !token.is_empty());
        self.devices.set_push(device.id, token).map_err(status)?;
        Ok(Response::new(pb::Empty {}))
    }

    async fn relay(&self, request: Request<pb::RelayRequest>) -> Result<Response<pb::Empty>, Status> {
        let device = self.device(&request)?;
        let relayed = request.into_inner();
        let code = zeroize::Zeroizing::new(relayed.code);
        self.codes.add(&code, &relayed.sender, &device.name, tessera_core::clock::now_millis()).map_err(invalid)?;
        Ok(Response::new(pb::Empty {}))
    }

    async fn codes(&self, request: Request<pb::Empty>) -> Result<Response<pb::CodeList>, Status> {
        self.device(&request)?;
        let codes = self
            .codes
            .recent(tessera_core::clock::now_millis())
            .into_iter()
            .map(|known| pb::RelayedCode {
                code: known.code.to_string(),
                sender: known.sender,
                received: known.received,
                device: known.device,
            })
            .collect();
        Ok(Response::new(pb::CodeList { codes }))
    }
}

struct Connection {
    stream: TlsStream<TcpStream>,
    peer: Peer,
}

impl Connected for Connection {
    type ConnectInfo = Peer;

    fn connect_info(&self) -> Peer {
        self.peer.clone()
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
    service: HubService,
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
                let peer = Peer { key: Arc::new(key.to_vec()), address };
                let _ = sender.send(Ok(Connection { stream, peer })).await;
            });
        }
    });
    let api = HubServer::new(service).max_decoding_message_size(MAX_MESSAGE).max_encoding_message_size(MAX_MESSAGE);
    let result = Server::builder()
        .timeout(REQUEST_TIMEOUT)
        .concurrency_limit_per_connection(32)
        .add_service(api)
        .serve_with_incoming_shutdown(ReceiverStream::new(receiver), shutdown)
        .await;
    accepting.abort();
    result.map_err(|failure| Error::Network(format!("the hub server stopped: {failure}")))
}
