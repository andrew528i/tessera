use std::fs;
use std::io::{BufReader, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::Serialize;
use serde_json::Value;
use tessera_api::{
    ApiError, Code, Created, DeviceView, ErrorCode, FieldInput, File, Generated, GeneratedView, GroupView, InviteView, Request,
    Response, Revealed, Secret, SmsCode, Status, Style, read_line,
};
use tessera_core::clock::now_millis;
use tessera_core::crypto::KdfParams;
use tessera_core::generator::{self, Style as GeneratorStyle};
use tessera_core::item::field;
use tessera_core::totp::Totp;
use tessera_core::{Change, Error, Item, Vault};
use tessera_net::devices::INVITE_MILLIS;
use tessera_net::{HubClient, Invite};
use zeroize::Zeroizing;

use crate::peer::Peer;
use crate::state::{Shared, locked};
use crate::views;

const IDLE: Duration = Duration::from_secs(24 * 60 * 60);
const UNLOCK_SYNC: Duration = Duration::from_millis(1500);

type Reply = Result<Value, ApiError>;

pub fn listen(shared: Arc<Shared>, path: &Path, owner: u32) -> std::io::Result<()> {
    accept(path, owner, "session", move |stream| serve(shared.clone(), stream))
}

pub fn accept<F>(path: &Path, owner: u32, name: &'static str, handler: F) -> std::io::Result<()>
where
    F: Fn(UnixStream) + Send + Sync + 'static,
{
    if path.exists() {
        fs::remove_file(path)?;
    }
    let listener = UnixListener::bind(path)?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o666))?;
    let handler = Arc::new(handler);
    std::thread::Builder::new().name(format!("{name}-socket")).spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { continue };
            match peer_uid(&stream) {
                Some(uid) if uid == owner => {}
                _ => continue,
            }
            let handler = handler.clone();
            let _ = std::thread::Builder::new().name(name.into()).spawn(move || handler(stream));
        }
    })?;
    Ok(())
}

fn peer_uid(stream: &UnixStream) -> Option<u32> {
    let mut credentials = libc::ucred { pid: 0, uid: 0, gid: 0 };
    let mut length = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    let result = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&mut credentials as *mut libc::ucred).cast(),
            &mut length,
        )
    };
    (result == 0 && length as usize == std::mem::size_of::<libc::ucred>()).then_some(credentials.uid)
}

fn serve(shared: Arc<Shared>, stream: UnixStream) {
    let _ = stream.set_read_timeout(Some(IDLE));
    let Ok(mut writer) = stream.try_clone() else { return };
    let mut reader = BufReader::new(stream);
    let mut session = Session { shared, vault: None, ring: None, dirty: false };
    loop {
        let Ok(line) = read_line(&mut reader) else { break };
        if line.is_empty() {
            break;
        }
        let response = match serde_json::from_slice::<Request>(&line) {
            Ok(request) => session.handle(request),
            Err(error) => Err(ApiError::new(ErrorCode::Invalid, format!("unreadable request: {error}"))),
        };
        let response = match response {
            Ok(value) => Response::Ok(value),
            Err(error) => Response::Error(error),
        };
        let mut bytes = Zeroizing::new(serde_json::to_vec(&response).expect("responses always serialize"));
        bytes.push(b'\n');
        if writer.write_all(&bytes).is_err() {
            break;
        }
    }
}

struct Session {
    shared: Arc<Shared>,
    vault: Option<Vault>,
    ring: Option<u64>,
    dirty: bool,
}

impl Drop for Session {
    fn drop(&mut self) {
        self.lock();
    }
}

fn ok(value: impl Serialize) -> Reply {
    Ok(serde_json::to_value(value).expect("replies always serialize"))
}

fn done() -> Reply {
    Ok(Value::Null)
}

impl Session {
    fn handle(&mut self, request: Request) -> Reply {
        match request {
            Request::Status => self.status(),
            Request::Init { password } => self.init(&password),
            Request::Unlock { password } => self.unlock(&password),
            Request::Lock => {
                self.lock();
                done()
            }
            Request::Pair { link, name } => self.pair(&link, &name),
            Request::Generate { style } => ok(Generated { password: generate(style)? }),
            request => self.unlocked(request),
        }
    }

    fn unlocked(&mut self, request: Request) -> Reply {
        let mutates = mutates(&request);
        let reply = self.query(request);
        if mutates && reply.is_ok() {
            self.dirty = true;
            self.shared.wake.notify_one();
        }
        reply
    }

    fn query(&mut self, request: Request) -> Reply {
        let vault = self.vault.as_mut().ok_or_else(locked)?;
        match request {
            Request::List => {
                let groups = vault.groups()?;
                let entries: Vec<_> = vault.entries()?.into_iter().map(|item| views::entry(item, &groups)).collect();
                ok(entries)
            }
            Request::Trashed => {
                let groups = vault.groups()?;
                let entries: Vec<_> = vault.trashed()?.into_iter().map(|item| views::entry(item, &groups)).collect();
                ok(entries)
            }
            Request::Item { id } => {
                let groups = vault.groups()?;
                ok(views::item(entry_of(vault, id)?, &groups))
            }
            Request::Reveal { id, field, version } => {
                let item = entry_of(vault, id)?;
                let value = match version {
                    None => item.value(&field).map(str::to_owned),
                    Some(stamp) => item
                        .history
                        .iter()
                        .find(|candidate| candidate.stamp == stamp)
                        .ok_or(Error::NotFound)?
                        .fields
                        .get(&field)
                        .map(|value| value.value.clone()),
                };
                ok(Revealed { value: Zeroizing::new(value.ok_or(Error::NotFound)?) })
            }
            Request::Totp { id } => {
                let uri = entry_of(vault, id)?.value(field::TOTP).ok_or(Error::NotFound)?.to_owned();
                let totp = Totp::parse(&uri)?;
                let now = now_millis() / 1000;
                ok(Code { code: Zeroizing::new(totp.code(now)), remaining: totp.remaining(now), period: totp.period })
            }
            Request::Create { kind, fields, group } => {
                if let Some(group) = group
                    && !views::has_group(&vault.groups()?, group)
                {
                    return Err(Error::NotFound.into());
                }
                let id = vault.create_item(kind, &changes(&fields))?;
                if group.is_some() {
                    vault.move_to(id, group)?;
                }
                ok(Created { id })
            }
            Request::Update { id, fields } => {
                vault.update(id, &changes(&fields))?;
                done()
            }
            Request::Move { id, group } => {
                vault.move_to(id, group)?;
                done()
            }
            Request::Trash { id } => {
                vault.trash_item(id)?;
                done()
            }
            Request::Restore { id } => {
                vault.restore_item(id)?;
                done()
            }
            Request::Purge { id } => {
                vault.purge_item(id)?;
                done()
            }
            Request::Groups => {
                let groups: Vec<_> = vault
                    .groups()?
                    .into_iter()
                    .map(|group| GroupView { id: group.id, name: group.name, count: group.count })
                    .collect();
                ok(groups)
            }
            Request::CreateGroup { name } => ok(Created { id: vault.create_group(&name)? }),
            Request::RenameGroup { id, name } => {
                vault.rename_group(id, &name)?;
                done()
            }
            Request::DeleteGroup { id } => {
                vault.delete_group(id)?;
                done()
            }
            Request::Attach { id, name, data } => {
                let bytes = Zeroizing::new(
                    STANDARD
                        .decode(data.as_bytes())
                        .map_err(|_| ApiError::new(ErrorCode::Invalid, "the file is not base64"))?,
                );
                ok(Created { id: vault.attach(id, &name, &bytes)? })
            }
            Request::Detach { id, attachment } => {
                vault.detach(id, attachment)?;
                done()
            }
            Request::Attachment { id, attachment } => {
                let name = entry_of(vault, id)?
                    .live_attachments()
                    .find(|(candidate, _)| **candidate == attachment)
                    .map(|(_, file)| file.name.clone())
                    .ok_or(Error::NotFound)?;
                let data = vault.attachment(id, attachment)?;
                ok(File { name, data: Zeroizing::new(STANDARD.encode(&*data)) })
            }
            Request::History { id } => ok(views::history(entry_of(vault, id)?)),
            Request::Revert { id, version } => {
                vault.restore_version(id, version)?;
                done()
            }
            Request::ChangePassword { current, new } => self.change_password(&current, &new),
            Request::Sync => {
                let keys = vault.keys().clone();
                self.shared.handle.block_on(self.shared.sync_with(keys)).and_then(ok)
            }
            Request::Devices => {
                let devices = self.devices()?.list();
                let views: Vec<_> = devices
                    .into_iter()
                    .map(|device| DeviceView {
                        id: device.id,
                        name: device.name,
                        fingerprint: device.fingerprint,
                        added: device.added,
                        seen: device.seen,
                    })
                    .collect();
                ok(views)
            }
            Request::Invite { name } => self.invite(name.as_deref()),
            Request::Codes => {
                let codes: Vec<SmsCode> = self
                    .shared
                    .recent_codes()?
                    .into_iter()
                    .map(|known| SmsCode { code: known.code, sender: known.sender, received: known.received, device: known.device })
                    .collect();
                ok(codes)
            }
            Request::Generated => {
                let kept: Vec<GeneratedView> = vault
                    .generated(now_millis())?
                    .into_iter()
                    .map(|kept| GeneratedView { id: kept.id, password: kept.password.clone(), place: kept.place.clone(), created: kept.created })
                    .collect();
                ok(kept)
            }
            Request::KeepGenerated { password, place } => ok(Created { id: vault.keep_generated(&password, place.as_deref(), now_millis())? }),
            Request::ForgetGenerated { id } => {
                vault.forget_generated(id)?;
                done()
            }
            Request::RenameDevice { id, name } => {
                self.devices()?.rename(id, &name)?;
                done()
            }
            Request::RemoveDevice { id } => {
                self.devices()?.remove(id)?;
                done()
            }
            Request::Status
            | Request::Init { .. }
            | Request::Unlock { .. }
            | Request::Lock
            | Request::Pair { .. }
            | Request::Generate { .. } => unreachable!("handled before unlocking"),
        }
    }

    fn status(&self) -> Reply {
        let sync = self.shared.status();
        ok(Status {
            vault: Vault::is_set_up(&self.shared.replica)?,
            unlocked: self.vault.is_some(),
            hub: self.shared.hub.is_some(),
            paired: self.shared.hub.is_some() || self.shared.peer().is_some(),
            address: self.shared.peer().map(|peer| peer.address),
            last_sync: sync.last,
            sync_error: sync.error,
        })
    }

    fn init(&mut self, password: &Secret) -> Reply {
        let Some(hub) = &self.shared.hub else {
            return Err(ApiError::new(ErrorCode::Invalid, "create the vault on the hub, then pair this device"));
        };
        if hub.lock().unwrap_or_else(std::sync::PoisonError::into_inner).header()?.is_some() {
            return Err(ApiError::new(ErrorCode::Invalid, "the hub already holds a vault"));
        }
        check_password(password)?;
        let vault = Vault::create(&self.shared.replica, password.as_bytes(), KdfParams::recommended()?)?;
        self.opened(vault);
        let keys = self.vault.as_ref().map(|vault| vault.keys().clone()).ok_or_else(locked)?;
        self.shared.handle.block_on(self.shared.sync_with(keys))?;
        done()
    }

    fn unlock(&mut self, password: &Secret) -> Reply {
        if !Vault::is_set_up(&self.shared.replica)? {
            return Err(ApiError::new(ErrorCode::NoVault, "this device holds no vault yet"));
        }
        let vault = Vault::unlock(&self.shared.replica, password.as_bytes())?;
        let keys = vault.keys().clone();
        self.opened(vault);
        self.sync_soon(keys, UNLOCK_SYNC);
        done()
    }

    fn sync_soon(&self, keys: tessera_core::Keys, wait: Duration) {
        if self.shared.hub.is_none() && self.shared.peer().is_none() {
            return;
        }
        let shared = self.shared.clone();
        let task = self.shared.handle.spawn(async move {
            let _ = shared.sync_with(keys).await;
        });
        if !wait.is_zero() {
            let _ = self.shared.handle.block_on(async move { tokio::time::timeout(wait, task).await });
        }
    }

    fn opened(&mut self, vault: Vault) {
        self.lock();
        self.ring = Some(self.shared.register(vault.keys().clone()));
        self.vault = Some(vault);
    }

    fn lock(&mut self) {
        if let Some(vault) = self.vault.take()
            && std::mem::take(&mut self.dirty)
        {
            self.sync_soon(vault.keys().clone(), Duration::ZERO);
        }
        if let Some(ring) = self.ring.take() {
            self.shared.unregister(ring);
        }
    }

    fn pair(&mut self, link: &Secret, name: &str) -> Reply {
        if self.shared.hub.is_some() {
            return Err(ApiError::new(ErrorCode::Invalid, "this device is the hub"));
        }
        if self.shared.peer().is_some() || Vault::is_set_up(&self.shared.replica)? {
            return Err(ApiError::new(ErrorCode::Invalid, "this device is already paired"));
        }
        let invite = Invite::parse(link)?;
        let shared = self.shared.clone();
        let name = name.to_owned();
        self.shared.handle.block_on(async move {
            let address = invite.address();
            let mut client = HubClient::connect(&address, &invite.hub, &shared.identity).await?;
            client.enroll(&invite.token, &name).await?;
            tessera_core::sync::join(&shared.replica, &mut client).await?;
            shared.set_peer(Peer { address, hub: invite.hub.clone() })
        })?;
        done()
    }

    fn change_password(&mut self, current: &Secret, new: &Secret) -> Reply {
        let vault = self.vault.take().ok_or_else(locked)?;
        let verified = vault.header().and_then(|header| header.unlock(current.as_bytes()));
        if let Err(error) = verified {
            self.vault = Some(vault);
            return Err(error.into());
        }
        if let Err(error) = check_password(new) {
            self.vault = Some(vault);
            return Err(error);
        }
        let password = Zeroizing::new(new.as_bytes().to_vec());
        let result = self.shared.handle.block_on(self.shared.change_password(vault, password));
        match result {
            Ok(vault) => {
                self.dirty = false;
                if let Some(ring) = self.ring {
                    self.shared.replace(ring, vault.keys().clone());
                }
                self.vault = Some(vault);
                done()
            }
            Err(error) => {
                self.vault = Vault::unlock(&self.shared.replica, current.as_bytes()).ok();
                if self.vault.is_none() {
                    self.lock();
                }
                Err(error)
            }
        }
    }

    fn devices(&self) -> Result<&tessera_net::Devices, ApiError> {
        self.shared
            .devices
            .as_deref()
            .ok_or_else(|| ApiError::new(ErrorCode::Invalid, "devices are managed on the hub"))
    }

    fn invite(&self, name: Option<&str>) -> Reply {
        let devices = self.devices()?;
        let (host, port) = self
            .shared
            .advertise
            .clone()
            .ok_or_else(|| ApiError::new(ErrorCode::Invalid, "the hub has no address to advertise"))?;
        let token = devices.invite(name)?;
        let invite = Invite { host, port, hub: self.shared.identity.fingerprint(), token };
        ok(InviteView { link: Zeroizing::new(invite.uri()), expires: now_millis() + INVITE_MILLIS })
    }
}

fn mutates(request: &Request) -> bool {
    matches!(
        request,
        Request::Create { .. }
            | Request::Update { .. }
            | Request::Move { .. }
            | Request::Trash { .. }
            | Request::Restore { .. }
            | Request::Purge { .. }
            | Request::CreateGroup { .. }
            | Request::RenameGroup { .. }
            | Request::DeleteGroup { .. }
            | Request::Attach { .. }
            | Request::Detach { .. }
            | Request::Revert { .. }
    )
}

fn entry_of(vault: &mut Vault, id: tessera_core::Id) -> Result<&Item, ApiError> {
    let item = vault.item(id)?;
    if !views::is_entry(item.kind) {
        return Err(Error::NotFound.into());
    }
    Ok(item)
}

fn changes(fields: &[FieldInput]) -> Vec<Change> {
    fields
        .iter()
        .map(|input| Change {
            name: input.name.clone(),
            value: input.value.as_ref().map(|value| value.to_string()),
            protected: input.protected,
        })
        .collect()
}

fn check_password(password: &Secret) -> Result<(), ApiError> {
    if password.chars().count() < 8 {
        return Err(ApiError::new(ErrorCode::Invalid, "the master password needs at least 8 characters"));
    }
    Ok(())
}

fn generate(style: Style) -> Result<Secret, ApiError> {
    let style = match style {
        Style::Strong => GeneratorStyle::Strong,
        Style::Letters { length } => GeneratorStyle::Letters { length },
        Style::Symbols { length } => GeneratorStyle::Symbols { length },
        Style::Pin { length } => GeneratorStyle::Pin { length },
    };
    Ok(generator::generate(style)?)
}
