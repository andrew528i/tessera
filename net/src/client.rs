use std::sync::Arc;
use std::time::Duration;

use hyper_util::rt::TokioIo;
use rustls::pki_types::ServerName;
use tessera_core::protocol::{Blob, MAX_BLOB, Outcome, Pull, Record, Rekey, RekeyOutcome};
use tessera_core::sync::Remote;
use tessera_core::{Error, Header, Id, Result};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;
use tonic::transport::{Channel, Endpoint, Uri};

use crate::convert::{self, Assembler, error};
use crate::codes::RelayedCode;
use crate::identity::Identity;
use crate::pb;
use crate::pb::hub_client::HubClient as Grpc;
use crate::{MAX_MESSAGE, tls};

pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(120);
const SERVER_NAME: &str = "hub.tessera";

#[derive(Clone)]
pub struct HubClient {
    grpc: Grpc<Channel>,
}

impl HubClient {
    pub async fn connect(address: &str, hub: &str, identity: &Identity) -> Result<Self> {
        let config = Arc::new(tls::client_config(identity, hub)?);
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
        let channel = Endpoint::from_static("http://hub.tessera")
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(REQUEST_TIMEOUT)
            .http2_keep_alive_interval(Duration::from_secs(20))
            .keep_alive_timeout(Duration::from_secs(10))
            .connect_with_connector(connector)
            .await
            .map_err(|failure| Error::Network(format!("the hub at {address} is not reachable: {}", describe(&failure))))?;
        let grpc = Grpc::new(channel).max_decoding_message_size(MAX_MESSAGE).max_encoding_message_size(MAX_MESSAGE);
        Ok(Self { grpc })
    }

    pub async fn enroll(&mut self, token: &[u8], name: &str) -> Result<()> {
        self.grpc
            .enroll(pb::EnrollRequest { token: token.to_vec(), name: name.to_owned() })
            .await
            .map_err(error)?;
        Ok(())
    }

    pub async fn notify(&mut self, push: &str) -> Result<()> {
        self.grpc.notify(pb::NotifyRequest { push_token: push.to_owned() }).await.map_err(error)?;
        Ok(())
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

impl Remote for HubClient {
    async fn pull(&mut self, since: u64) -> Result<Pull> {
        let reply = self.grpc.pull(pb::PullRequest { since }).await.map_err(error)?;
        convert::pull_from(reply.into_inner())
    }

    async fn init(&mut self, header: Header) -> Result<()> {
        self.grpc.init(convert::header_to(&header)).await.map_err(error)?;
        Ok(())
    }

    async fn push(&mut self, epoch: u32, records: Vec<Record>) -> Result<Vec<Outcome>> {
        let request = pb::PushRequest { epoch, records: records.iter().map(convert::record_to).collect() };
        let reply = self.grpc.push(request).await.map_err(error)?;
        reply.into_inner().outcomes.into_iter().map(convert::outcome_from).collect()
    }

    async fn put_blob(&mut self, blob: Blob) -> Result<()> {
        self.grpc.put_blob(tokio_stream::iter(convert::chunks(&blob))).await.map_err(error)?;
        Ok(())
    }

    async fn drop_blobs(&mut self, ids: Vec<Id>) -> Result<()> {
        let request = pb::BlobIds { ids: ids.iter().map(|id| id.as_bytes().to_vec()).collect() };
        self.grpc.drop_blobs(request).await.map_err(error)?;
        Ok(())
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

    async fn rekey(&mut self, rekey: Rekey) -> Result<RekeyOutcome> {
        use pb::rekey_part::Part;
        let mut parts = vec![pb::RekeyPart {
            part: Some(Part::Start(pb::RekeyStart { base: rekey.base, header: Some(convert::header_to(&rekey.header)) })),
        }];
        parts.extend(rekey.records.iter().map(|record| pb::RekeyPart { part: Some(Part::Record(convert::record_to(record))) }));
        for blob in &rekey.blobs {
            parts.extend(convert::chunks(blob).into_iter().map(|chunk| pb::RekeyPart { part: Some(Part::Blob(chunk)) }));
        }
        let reply = self.grpc.rekey(tokio_stream::iter(parts)).await.map_err(error)?.into_inner();
        if reply.behind {
            return Ok(RekeyOutcome::Behind);
        }
        let revs = reply
            .revs
            .into_iter()
            .map(|revision| Ok((convert::id(&revision.id)?, revision.rev)))
            .collect::<Result<_>>()?;
        Ok(RekeyOutcome::Done { seq: reply.seq, revs })
    }
}
