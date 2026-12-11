use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};
use tessera_core::clock::{Stamp, now_millis};
use tessera_core::crypto::KdfParams;
use tessera_core::generator::{self, Style as GeneratorStyle};
use tessera_core::item::{Value, field};
use tessera_core::totp::Totp;
use tessera_core::{Change, Error, Id, Item, Keys, Kind as CoreKind, Vault, files, sync};
use tessera_net::{HubClient, Identity, Invite};
use tokio::runtime::Runtime;
use zeroize::Zeroizing;

uniffi::setup_scaffolding!();

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum TesseraError {
    #[error("Wrong password")]
    WrongPassword,
    #[error("The vault is locked")]
    Locked,
    #[error("The master password was changed on another device")]
    Rekeyed,
    #[error("Not found")]
    NotFound,
    #[error("{detail}")]
    Invalid { detail: String },
    #[error("{detail}")]
    Network { detail: String },
    #[error("The vault data is damaged")]
    Corrupt,
    #[error("{detail}")]
    Internal { detail: String },
}

impl From<Error> for TesseraError {
    fn from(error: Error) -> Self {
        match error {
            Error::WrongPassword => Self::WrongPassword,
            Error::Rekeyed => Self::Rekeyed,
            Error::NotFound => Self::NotFound,
            Error::Invalid(detail) => Self::Invalid { detail },
            Error::Network(detail) => Self::Network { detail },
            Error::StaleEpoch => Self::Network { detail: "the hub changed during sync, try again".into() },
            Error::Corrupt => Self::Corrupt,
            Error::Crypto | Error::Storage(_) => Self::Internal { detail: error.to_string() },
        }
    }
}

type Outcome<T> = Result<T, TesseraError>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum Kind {
    Login,
    Note,
    Card,
    Ssh,
}

impl Kind {
    fn core(self) -> CoreKind {
        match self {
            Self::Login => CoreKind::Login,
            Self::Note => CoreKind::Note,
            Self::Card => CoreKind::Card,
            Self::Ssh => CoreKind::Ssh,
        }
    }

    fn of(kind: CoreKind) -> Option<Self> {
        match kind {
            CoreKind::Login => Some(Self::Login),
            CoreKind::Note => Some(Self::Note),
            CoreKind::Card => Some(Self::Card),
            CoreKind::Ssh => Some(Self::Ssh),
            CoreKind::Group => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum Style {
    Strong,
    Letters,
    Symbols,
    Pin,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct Entry {
    pub id: String,
    pub kind: Kind,
    pub title: String,
    pub username: Option<String>,
    pub urls: Vec<String>,
    pub group_id: Option<String>,
    pub group_name: Option<String>,
    pub has_password: bool,
    pub has_totp: bool,
    pub totp_period: Option<u64>,
    pub attachments: u32,
    pub modified: u64,
    pub trashed: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct Field {
    pub name: String,
    pub value: String,
    pub protected: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct FieldValue {
    pub name: String,
    pub value: Option<String>,
    pub protected: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct AttachmentInfo {
    pub id: String,
    pub name: String,
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct ItemDetails {
    pub entry: Entry,
    pub fields: Vec<Field>,
    pub attachments: Vec<AttachmentInfo>,
    pub history: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct Version {
    pub millis: u64,
    pub counter: u32,
    pub device: String,
    pub fields: Vec<Field>,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct GroupInfo {
    pub id: String,
    pub name: String,
    pub count: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct Code {
    pub code: String,
    pub remaining: u64,
    pub period: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, uniffi::Record)]
pub struct SyncResult {
    pub received: u32,
    pub sent: u32,
    pub merged: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct HubAddress {
    pub host: String,
    pub port: u16,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Peer {
    host: String,
    port: u16,
    hub: String,
}

#[derive(uniffi::Object)]
pub struct Tessera {
    replica: PathBuf,
    peer: PathBuf,
    identity: Identity,
    runtime: Runtime,
    vault: Mutex<Option<Vault>>,
    syncing: Mutex<()>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn id(text: &str) -> Outcome<Id> {
    text.parse().map_err(|_| TesseraError::NotFound)
}

fn fields(content: &std::collections::BTreeMap<String, Value>) -> Vec<Field> {
    content
        .iter()
        .map(|(name, value)| Field { name: name.clone(), value: value.value.clone(), protected: value.protected })
        .collect()
}

fn changes(values: &[FieldValue]) -> Vec<Change> {
    values
        .iter()
        .map(|value| Change { name: value.name.clone(), value: value.value.clone(), protected: value.protected })
        .collect()
}

#[uniffi::export]
impl Tessera {
    #[uniffi::constructor]
    pub fn new(directory: String) -> Outcome<Arc<Self>> {
        let directory = Path::new(&directory);
        std::fs::create_dir_all(directory).map_err(|error| TesseraError::Internal { detail: error.to_string() })?;
        let identity = Identity::load_or_create(&directory.join("identity.pk8"))?;
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .map_err(|error| TesseraError::Internal { detail: error.to_string() })?;
        Ok(Arc::new(Self {
            replica: directory.join("replica.db"),
            peer: directory.join("peer.json"),
            identity,
            runtime,
            vault: Mutex::new(None),
            syncing: Mutex::new(()),
        }))
    }

    pub fn is_set_up(&self) -> Outcome<bool> {
        Ok(Vault::is_set_up(&self.replica)?)
    }

    pub fn hub(&self) -> Outcome<Option<HubAddress>> {
        Ok(self.load_peer()?.map(|peer| HubAddress { host: peer.host, port: peer.port }))
    }

    pub fn pair(&self, link: String, name: String, address: Option<String>) -> Outcome<()> {
        if self.load_peer()?.is_some() || Vault::is_set_up(&self.replica)? {
            return Err(TesseraError::Invalid { detail: "This phone is already paired".into() });
        }
        let invite = Invite::parse(&link)?;
        let target = address.unwrap_or_else(|| invite.address());
        self.runtime.block_on(async {
            let mut client = HubClient::connect(&target, &invite.hub, &self.identity).await?;
            client.enroll(&invite.token, &name).await?;
            sync::join(&self.replica, &mut client).await
        })?;
        let peer = Peer { host: invite.host.clone(), port: invite.port, hub: invite.hub.clone() };
        files::write_private(&self.peer, &serde_json::to_vec(&peer).map_err(|_| TesseraError::Corrupt)?)?;
        Ok(())
    }

    pub fn unlock(&self, password: String) -> Outcome<()> {
        let password = Zeroizing::new(password);
        let vault = Vault::unlock(&self.replica, password.as_bytes())?;
        *lock(&self.vault) = Some(vault);
        Ok(())
    }

    pub fn unlock_with_secret(&self, secret: Vec<u8>) -> Outcome<()> {
        let secret = Zeroizing::new(secret);
        let keys = Keys::from_secret(&secret)?;
        let mut vault = Vault::with_keys(&self.replica, keys)?;
        vault.entries()?;
        *lock(&self.vault) = Some(vault);
        Ok(())
    }

    pub fn key_secret(&self) -> Outcome<Vec<u8>> {
        let guard = lock(&self.vault);
        let vault = guard.as_ref().ok_or(TesseraError::Locked)?;
        Ok(vault.keys().to_secret().to_vec())
    }

    pub fn lock(&self) {
        *lock(&self.vault) = None;
    }

    pub fn is_unlocked(&self) -> bool {
        lock(&self.vault).is_some()
    }

    pub fn entries(&self) -> Outcome<Vec<Entry>> {
        self.with(|vault| {
            let groups = vault.groups()?;
            Ok(vault.entries()?.into_iter().filter_map(|item| entry(item, &groups)).collect())
        })
    }

    pub fn trashed(&self) -> Outcome<Vec<Entry>> {
        self.with(|vault| {
            let groups = vault.groups()?;
            Ok(vault.trashed()?.into_iter().filter_map(|item| entry(item, &groups)).collect())
        })
    }

    pub fn item(&self, id: String) -> Outcome<ItemDetails> {
        let target = self::id(&id)?;
        self.with(|vault| {
            let groups = vault.groups()?;
            let item = vault.item(target)?;
            let entry = entry(item, &groups).ok_or(TesseraError::NotFound)?;
            Ok(ItemDetails {
                entry,
                fields: fields(&item.content()),
                attachments: item
                    .live_attachments()
                    .map(|(id, attachment)| AttachmentInfo {
                        id: id.to_string(),
                        name: attachment.name.clone(),
                        size: attachment.size,
                    })
                    .collect(),
                history: item.history.len() as u32,
            })
        })
    }

    pub fn create(&self, kind: Kind, values: Vec<FieldValue>, group: Option<String>) -> Outcome<String> {
        let group = group.as_deref().map(id).transpose()?;
        self.with(|vault| {
            let created = vault.create_item(kind.core(), &changes(&values))?;
            if group.is_some() {
                vault.move_to(created, group)?;
            }
            Ok(created.to_string())
        })
    }

    pub fn update(&self, id: String, values: Vec<FieldValue>) -> Outcome<()> {
        let target = self::id(&id)?;
        self.with(|vault| Ok(vault.update(target, &changes(&values))?))
    }

    pub fn move_to(&self, id: String, group: Option<String>) -> Outcome<()> {
        let target = self::id(&id)?;
        let group = group.as_deref().map(self::id).transpose()?;
        self.with(|vault| Ok(vault.move_to(target, group)?))
    }

    pub fn trash(&self, id: String) -> Outcome<()> {
        let target = self::id(&id)?;
        self.with(|vault| Ok(vault.trash_item(target)?))
    }

    pub fn restore(&self, id: String) -> Outcome<()> {
        let target = self::id(&id)?;
        self.with(|vault| Ok(vault.restore_item(target)?))
    }

    pub fn purge(&self, id: String) -> Outcome<()> {
        let target = self::id(&id)?;
        self.with(|vault| Ok(vault.purge_item(target)?))
    }

    pub fn groups(&self) -> Outcome<Vec<GroupInfo>> {
        self.with(|vault| {
            Ok(vault
                .groups()?
                .into_iter()
                .map(|group| GroupInfo { id: group.id.to_string(), name: group.name, count: group.count as u32 })
                .collect())
        })
    }

    pub fn create_group(&self, name: String) -> Outcome<String> {
        self.with(|vault| Ok(vault.create_group(&name)?.to_string()))
    }

    pub fn rename_group(&self, id: String, name: String) -> Outcome<()> {
        let target = self::id(&id)?;
        self.with(|vault| Ok(vault.rename_group(target, &name)?))
    }

    pub fn delete_group(&self, id: String) -> Outcome<()> {
        let target = self::id(&id)?;
        self.with(|vault| Ok(vault.delete_group(target)?))
    }

    pub fn totp(&self, id: String) -> Outcome<Code> {
        let target = self::id(&id)?;
        self.with(|vault| {
            let uri = vault.item(target)?.value(field::TOTP).ok_or(TesseraError::NotFound)?.to_owned();
            let totp = Totp::parse(&uri)?;
            let now = now_millis() / 1000;
            Ok(Code { code: totp.code(now), remaining: totp.remaining(now), period: totp.period })
        })
    }

    pub fn history(&self, id: String) -> Outcome<Vec<Version>> {
        let target = self::id(&id)?;
        self.with(|vault| {
            Ok(vault
                .item(target)?
                .history
                .iter()
                .rev()
                .map(|version| Version {
                    millis: version.stamp.millis,
                    counter: version.stamp.counter,
                    device: version.stamp.device.to_string(),
                    fields: fields(&version.fields),
                })
                .collect())
        })
    }

    pub fn revert(&self, id: String, version: Version) -> Outcome<()> {
        let target = self::id(&id)?;
        let stamp = Stamp { millis: version.millis, counter: version.counter, device: self::id(&version.device)? };
        self.with(|vault| Ok(vault.restore_version(target, stamp)?))
    }

    pub fn attach(&self, id: String, name: String, data: Vec<u8>) -> Outcome<String> {
        let target = self::id(&id)?;
        let data = Zeroizing::new(data);
        self.with(|vault| Ok(vault.attach(target, &name, &data)?.to_string()))
    }

    pub fn attachment(&self, id: String, attachment: String) -> Outcome<Vec<u8>> {
        let target = self::id(&id)?;
        let attachment = self::id(&attachment)?;
        self.with(|vault| Ok(vault.attachment(target, attachment)?.to_vec()))
    }

    pub fn detach(&self, id: String, attachment: String) -> Outcome<()> {
        let target = self::id(&id)?;
        let attachment = self::id(&attachment)?;
        self.with(|vault| Ok(vault.detach(target, attachment)?))
    }

    pub fn generate(&self, style: Style, length: u32) -> Outcome<String> {
        let length = length as usize;
        let style = match style {
            Style::Strong => GeneratorStyle::Strong,
            Style::Letters => GeneratorStyle::Letters { length },
            Style::Symbols => GeneratorStyle::Symbols { length },
            Style::Pin => GeneratorStyle::Pin { length },
        };
        Ok(generator::generate(style)?.to_string())
    }

    pub fn sync(&self, address: String) -> Outcome<SyncResult> {
        let _guard = lock(&self.syncing);
        let peer = self.paired()?;
        let keys = {
            let guard = lock(&self.vault);
            guard.as_ref().ok_or(TesseraError::Locked)?.keys().clone()
        };
        let mut vault = Vault::with_keys(&self.replica, keys)?;
        let report = self.runtime.block_on(async {
            let mut client = HubClient::connect(&address, &peer.hub, &self.identity).await?;
            sync::sync(&mut vault, &mut client).await
        });
        match report {
            Ok(report) => Ok(SyncResult {
                received: report.received as u32,
                sent: report.sent as u32,
                merged: report.merged as u32,
            }),
            Err(Error::Rekeyed) => {
                self.lock();
                Err(TesseraError::Rekeyed)
            }
            Err(error) => Err(error.into()),
        }
    }

    pub fn fetch(&self, address: String) -> Outcome<u32> {
        let _guard = lock(&self.syncing);
        let peer = self.paired()?;
        let fetched = self.runtime.block_on(async {
            let mut client = HubClient::connect(&address, &peer.hub, &self.identity).await?;
            sync::fetch(&self.replica, &mut client).await
        })?;
        Ok(u32::try_from(fetched).unwrap_or(u32::MAX))
    }

    pub fn register_push(&self, address: String, token: String) -> Outcome<()> {
        let peer = self.paired()?;
        self.runtime.block_on(async {
            let mut client = HubClient::connect(&address, &peer.hub, &self.identity).await?;
            client.notify(&token).await
        })?;
        Ok(())
    }

    pub fn relay_code(&self, address: String, code: String, sender: String) -> Outcome<()> {
        let code = Zeroizing::new(code);
        let peer = self.paired()?;
        self.runtime.block_on(async {
            let mut client = HubClient::connect(&address, &peer.hub, &self.identity).await?;
            client.relay(&code, &sender).await
        })?;
        Ok(())
    }

    pub fn change_password(&self, address: String, current: String, new: String) -> Outcome<()> {
        let current = Zeroizing::new(current);
        let new = Zeroizing::new(new);
        if new.chars().count() < 8 {
            return Err(TesseraError::Invalid { detail: "The master password needs at least 8 characters".into() });
        }
        let _guard = lock(&self.syncing);
        let peer = self.paired()?;
        let mut vault = Vault::unlock(&self.replica, current.as_bytes())?;
        let kdf = KdfParams::recommended()?;
        self.runtime.block_on(async {
            let mut client = HubClient::connect(&address, &peer.hub, &self.identity).await?;
            sync::change_password(&mut vault, &mut client, new.as_bytes(), kdf).await
        })?;
        *lock(&self.vault) = Some(vault);
        Ok(())
    }

    pub fn purge_expired(&self) -> Outcome<u32> {
        self.with(|vault| Ok(vault.purge_expired(now_millis())? as u32))
    }
}

impl Tessera {
    fn with<T>(&self, work: impl FnOnce(&mut Vault) -> Outcome<T>) -> Outcome<T> {
        let mut guard = lock(&self.vault);
        let vault = guard.as_mut().ok_or(TesseraError::Locked)?;
        match work(vault) {
            Err(TesseraError::Rekeyed) => {
                *guard = None;
                Err(TesseraError::Rekeyed)
            }
            other => other,
        }
    }

    fn paired(&self) -> Outcome<Peer> {
        self.load_peer()?.ok_or(TesseraError::Invalid { detail: "This phone is not paired".into() })
    }

    fn load_peer(&self) -> Outcome<Option<Peer>> {
        files::read_optional(&self.peer)?
            .map(|bytes| serde_json::from_slice(&bytes).map_err(|_| TesseraError::Corrupt))
            .transpose()
    }
}

fn entry(item: &Item, groups: &[tessera_core::Group]) -> Option<Entry> {
    let kind = Kind::of(item.kind)?;
    let group = item.group().and_then(|id| groups.iter().find(|group| group.id == id));
    let modified = item
        .fields
        .values()
        .map(|field| field.stamp.millis)
        .chain(item.attachments.values().map(|attachment| attachment.stamp.millis))
        .max()
        .unwrap_or(item.created.millis);
    Some(Entry {
        id: item.id.to_string(),
        kind,
        title: item.value(field::TITLE).unwrap_or_default().to_owned(),
        username: item.value(field::USERNAME).map(str::to_owned),
        urls: item
            .value(field::URLS)
            .map(|urls| urls.lines().map(str::trim).filter(|url| !url.is_empty()).map(str::to_owned).collect())
            .unwrap_or_default(),
        group_id: group.map(|group| group.id.to_string()),
        group_name: group.map(|group| group.name.clone()),
        has_password: item.value(field::PASSWORD).is_some(),
        has_totp: item.value(field::TOTP).is_some(),
        totp_period: item.value(field::TOTP).and_then(|uri| Totp::parse(uri).ok()).map(|totp| totp.period),
        attachments: item.live_attachments().count() as u32,
        modified,
        trashed: item.trashed_at(),
    })
}
