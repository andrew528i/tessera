use std::cmp::Reverse;
use std::fs;
use std::io::{BufReader, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::Serialize;
use serde_json::Value;
use tessera_api::{
    ActivityView, ApiError, AppView, Code, Created, DeviceView, EntryRef, ErrorCode, Exported, ExportedFile, ExportedPasskey, FieldInput, WebsiteIconView,
    File, FileImportReport, Generated, GeneratedView, GroupView, HealthView, HiddenDeleted, HiddenView, ImportPreviewView, ImportReport, InviteView,
    BrowserPairing, Moved, PageCardSecret, PageCardView, PageEditView, PageEdited, PageFieldChange, PageLogin, PageSaveInput, PageSaveMatch, PageSaved, PageSecret, Request, Response, Revealed, Secret, SmsCode, Status, Style, UndoPreviewView, Undone, WeakView, read_line,
};
use tessera_core::clock::now_millis;
use tessera_core::crypto::KdfParams;
use tessera_core::generated::Origin;
use tessera_core::generator::{self, Style as GeneratorStyle};
use tessera_core::import::{self, Unlock};
use tessera_core::item::field;
use tessera_core::totp::Totp;
use tessera_core::members::{Claim, DeviceKind};
use tessera_core::sync::{self, Replica};
use tessera_core::{Change, Error, FieldEdit, Item, Kind, Vault, backup, save, search};
use tessera_net::invites::INVITE_MILLIS;
use tessera_net::{Invite, PeerClient, Scanned, arrival, pairing};
use zeroize::Zeroizing;

use crate::joining;
use crate::browsers;
use crate::passkeys;
use crate::state::{Shared, locked};
use crate::views;

const IDLE: Duration = Duration::from_secs(24 * 60 * 60);
const MAX_PAGE_QUERY: usize = 200;
const MAX_PAGE_RESULTS: usize = 50;
const UNSAVE_MILLIS: u64 = 10 * 60 * 1000;

type Reply = Result<Value, ApiError>;

pub fn listen(shared: Arc<Shared>, path: &Path, owner: u32) -> std::io::Result<()> {
    accept(path, owner, "session", move |stream| {
        let session = shared.next_session.fetch_add(1, Ordering::SeqCst) + 1;
        serve(shared.clone(), stream, session);
        shared.release_temporary(session);
    })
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

fn serve(shared: Arc<Shared>, stream: UnixStream, session_id: u64) {
    let _ = stream.set_read_timeout(Some(IDLE));
    let Ok(mut writer) = stream.try_clone() else { return };
    let mut reader = BufReader::new(stream);
    let mut session = Session { shared, id: session_id, vault: None, ring: None, dirty: false };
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
    id: u64,
    vault: Option<Vault>,
    ring: Option<u64>,
    dirty: bool,
}

impl Drop for Session {
    fn drop(&mut self) {
        self.lock();
    }
}

fn announce(shared: &Shared) {
    shared.wake.notify_one();
    if let Some(push) = &shared.push {
        push.changed(None);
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
            Request::Init { password, name } => self.init(&password, name.as_deref()),
            Request::InitWithHidden { password, hidden, name } => self.init_with_hidden(&password, Some(&hidden), name.as_deref()),
            Request::Unlock { password } => self.unlock(&password),
            Request::Lock => {
                self.lock();
                done()
            }
            Request::Pair { link, name } => self.pair(&link, &name),
            Request::JoinStart => ok(joining::start(&self.shared)?),
            Request::JoinStatus => ok(joining::status(&self.shared)?),
            Request::JoinRenew => ok(joining::renew(&self.shared)?),
            Request::JoinStop => {
                joining::stop(&self.shared);
                done()
            }
            Request::JoinLeave => {
                joining::leave(&self.shared)?;
                done()
            }
            Request::FirewallSeen => {
                self.shared.forget_firewall();
                done()
            }
            Request::RestoreBackup { data, password, name } => self.restore(&data, &password, &name),
            Request::Listen => ok(self.shared.listen_view()),
            Request::SetListen { enabled, port, temporary } => self.shared.set_listen(enabled, port, temporary, Some(self.id)).and_then(ok),
            Request::Sync => self.shared.handle.block_on(self.shared.sync_now()).and_then(ok),
            Request::Generate { style } => ok(Generated { password: generate(style)? }),
            Request::DeleteHiddenSpace { password } => self.delete_hidden_space(&password),
            Request::PageState { token } => self.page("state", &token, |_| done()),
            Request::PageLogins { token, origin } => self.page("logins", &token, |vault| page_logins(vault, &origin)),
            Request::PageFill { token, origin, id } => self.page("fill", &token, |vault| page_fill(vault, &origin, id)),
            Request::PageSearch { token, query } => self.page("search", &token, |vault| page_search(vault, &query)),
            Request::PageValue { token, id, field } => self.page("value", &token, |vault| page_value(vault, id, &field)),
            Request::PageIcons { token, hosts } => self.page("icons", &token, |vault| page_icons(vault, &hosts)),
            Request::PageCards { token } => self.page("cards", &token, page_cards),
            Request::PageCard { token, id } => self.page("card", &token, |vault| page_card(vault, id)),
            Request::PageUsed { token, id } => self.page("used", &token, |vault| page_used(vault, id)),
            Request::PageCode { token, id } => self.page("code", &token, |vault| page_code(vault, id)),
            Request::PageSaveCheck { token, origin, save } => self.page("save check", &token, |vault| page_save_check(vault, &origin, save)),
            Request::PageSave { token, origin, save, update, as_new } => self.page("save", &token, |vault| page_save(vault, &origin, save, update, as_new)),
            Request::PageUnsave { token, id } => self.page("unsave", &token, |vault| page_unsave(vault, id)),
            Request::PageRested { token, visit } => self.page_rested(&token, visit),
            Request::PageKeepGenerated { token, origin, password } => self.page("keep generated", &token, |vault| page_keep_generated(vault, &origin, &password)),
            Request::PageEditable { token, id } => self.page("editable", &token, |vault| page_editable(vault, id)),
            Request::PageEdit { token, id, changes } => self.page("edit", &token, |vault| page_edit(vault, id, &changes)),
            Request::BrowserPair { name, token } => self.browser_pair(&name, &token),
            Request::PagePasskeys { token, origin, request, create, top_origin, related } => {
                self.page("passkeys", &token, |vault| ok(passkeys::list(vault, &passkeys::Page { origin: &origin, top_origin: top_origin.as_deref(), related: related.as_deref() }, &request, create)?))
            }
            Request::PagePasskeySign { token, origin, id, request, top_origin, credential, related } => {
                self.page("passkey", &token, |vault| ok(passkeys::sign(vault, &passkeys::Page { origin: &origin, top_origin: top_origin.as_deref(), related: related.as_deref() }, id, credential.as_deref(), &request)?))
            }
            Request::PagePasskeyCreate { token, origin, request, top_origin, related } => {
                let reply = self.page("new passkey", &token, |vault| ok(passkeys::create(vault, &passkeys::Page { origin: &origin, top_origin: top_origin.as_deref(), related: related.as_deref() }, &request)?));
                if reply.is_ok() {
                    announce(&self.shared);
                }
                reply
            }
            request => self.unlocked(request),
        }
    }

    fn unlocked(&mut self, request: Request) -> Reply {
        let mutates = mutates(&request);
        let hidden = self.vault.as_ref().is_some_and(|vault| vault.space() == tessera_core::Space::Hidden);
        let reply = self.query(request);
        if mutates && reply.is_ok() {
            self.changed();
        }
        if hidden && reply.as_ref().is_err_and(|error| error.code == ErrorCode::Rekeyed) && self.vault.as_ref().is_some_and(space_deleted) {
            self.lock();
            return Err(locked());
        }
        reply
    }

    fn changed(&mut self) {
        self.dirty = true;
        announce(&self.shared);
    }

    fn query(&mut self, request: Request) -> Reply {
        let vault = self.vault.as_mut().ok_or_else(locked)?;
        match request {
            Request::List => {
                let groups = vault.groups()?;
                let used = vault.used()?;
                let entries: Vec<_> = vault.entries()?.into_iter().map(|item| views::entry(item, &groups, &used)).collect();
                ok(entries)
            }
            Request::Trashed => {
                let groups = vault.groups()?;
                let used = vault.used()?;
                let entries: Vec<_> = vault.trashed()?.into_iter().map(|item| views::entry(item, &groups, &used)).collect();
                ok(entries)
            }
            Request::Item { id } => {
                let groups = vault.groups()?;
                let used = vault.used()?;
                ok(views::item(entry_of(vault, id)?, &groups, &used))
            }
            Request::Apps => {
                let apps: Vec<AppView> = vault
                    .apps()?
                    .into_iter()
                    .map(|app| AppView { package: app.package, name: app.name, icon: app.icon.map(|bytes| STANDARD.encode(bytes)) })
                    .collect();
                ok(apps)
            }
            Request::WebsiteIcon { host } => ok(vault.website_icon(&host)?.map(website_icon_view)),
            Request::WebsiteIcons => ok(vault.website_icons()?.into_iter().map(website_icon_view).collect::<Vec<_>>()),
            Request::RememberWebsiteIcon { host, icon, quality } => {
                let bytes = STANDARD
                    .decode(icon)
                    .map_err(|_| ApiError::new(ErrorCode::Invalid, "the website icon is not valid base64"))?;
                let quality = tessera_core::websites::parse_quality(&quality)?;
                ok(vault.remember_website_icon(&host, &bytes, &quality)?)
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
            Request::Used { id } => {
                vault.mark_used(id)?;
                done()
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
            Request::Update { id, fields, revision } => {
                if let Some(revision) = revision {
                    vault.update_loaded(id, &revision, &changes(&fields))?;
                } else {
                    vault.update(id, &changes(&fields))?;
                }
                done()
            }
            Request::MarkTask { id, revision, line, done: checked } => {
                vault.mark_task(id, &revision, line as usize, checked)?;
                done()
            }
            Request::Move { id, group } => {
                vault.move_to(id, group)?;
                done()
            }
            Request::MoveMany { moves } => {
                let movements: Vec<(tessera_core::Id, Option<tessera_core::Id>)> = moves.iter().map(|movement| (movement.id, movement.group)).collect();
                let moved = vault.move_each(&movements)?;
                ok(Moved { moved })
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
            Request::MoveGroup { id, index } => {
                vault.move_group(id, index)?;
                done()
            }
            Request::DeleteGroup { id, to_trash, group } => {
                let target = if to_trash { tessera_core::GroupTarget::Trash } else { tessera_core::GroupTarget::Group(group) };
                let moved = vault.delete_group(id, target)?;
                ok(Moved { moved })
            }
            Request::TrashMany { ids } => ok(Moved { moved: vault.trash_many(&ids)? }),
            Request::RestoreMany { ids } => ok(Moved { moved: vault.restore_many(&ids)? }),
            Request::RestoreGroup { name, ids } => ok(Created { id: vault.restore_group(&name, &ids)? }),
            Request::VerifyPassword { password } => {
                vault.verify_password(password.as_bytes())?;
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
            Request::Health => {
                let health = vault.health()?;
                ok(HealthView {
                    reused: health
                        .reused
                        .into_iter()
                        .map(|group| group.into_iter().map(|entry| EntryRef { id: entry.id, title: entry.title }).collect())
                        .collect(),
                    weak: health.weak.into_iter().map(|entry| WeakView { id: entry.id, title: entry.title, score: entry.score }).collect(),
                })
            }
            Request::Revert { id, version } => {
                vault.restore_version(id, version)?;
                done()
            }
            Request::ChangePassword { current, new } => self.change_password(&current, &new),
            Request::ChangePasswordWithHidden { current, new, hidden } => self.change_password_with_hidden(&current, &new, Some(&hidden)),
            Request::CreateHiddenSpace { current, hidden } => self.create_hidden_space(&current, &hidden),
            Request::CreateHiddenSpaceOpen { hidden } => {
                vault.create_hidden_space_open(hidden.as_bytes())?;
                done()
            }
            Request::Devices => devices(&self.shared),
            Request::GuestExpect { link } => ok(joining::expect(&self.shared, vault, &link, self.id)?),
            Request::GuestAnswer { allow } => ok(joining::answer(&self.shared, allow.then(|| vault.invite_keys()).transpose()?)?),
            Request::GuestStatus => ok(if vault.space() == tessera_core::Space::Ordinary { joining::guest_status(&self.shared)? } else { None }),
            Request::GuestStop => {
                joining::guest_stop(&self.shared, self.id);
                done()
            }
            Request::Invite { name } => invite(&self.shared, vault, name.as_deref()),
            Request::Codes => {
                let codes: Vec<SmsCode> = self
                    .shared
                    .recent_codes()
                    .into_iter()
                    .map(|known| SmsCode { code: known.code, sender: known.sender, received: known.received, device: known.device })
                    .collect();
                ok(codes)
            }
            Request::Generated => {
                let kept: Vec<GeneratedView> = vault
                    .generated(now_millis())?
                    .into_iter()
                    .map(|kept| GeneratedView {
                        id: kept.id,
                        password: kept.password.clone(),
                        place: kept.origin.place.clone().or_else(|| kept.origin.domain.clone()).or_else(|| kept.origin.package.clone()),
                        created: kept.created,
                        username: kept.origin.username.clone(),
                    })
                    .collect();
                ok(kept)
            }
            Request::KeepGenerated { password, place } => {
                ok(Created { id: vault.keep_generated(&password, &Origin { place, ..Origin::default() }, now_millis())? })
            }
            Request::ForgetGenerated { id } => {
                vault.forget_generated(id)?;
                done()
            }
            Request::RenameDevice { fingerprint, name } => {
                let members = self.shared.members()?;
                if !members.contains(&fingerprint) {
                    return Err(Error::NotFound.into());
                }
                let taken = members.devices.values().any(|member| member.fingerprint != fingerprint && member.name.eq_ignore_ascii_case(name.trim()));
                if taken {
                    return Err(ApiError::new(ErrorCode::Invalid, format!("another device is already called {}", name.trim())));
                }
                let mine = fingerprint == self.shared.me;
                let renamed = name.trim().to_owned();
                let statement = vault.sign_claim(Claim::Rename { fingerprint, name })?;
                vault.add_statements(&[statement])?;
                if mine {
                    self.shared.set_name(renamed);
                }
                self.shared.wake.notify_one();
                done()
            }
            Request::RemoveDevice { fingerprint } => {
                if fingerprint == self.shared.me {
                    return Err(ApiError::new(ErrorCode::Invalid, "remove this device from another one"));
                }
                if !self.shared.members()?.contains(&fingerprint) {
                    return Err(Error::NotFound.into());
                }
                let statement = vault.sign_claim(Claim::Remove { fingerprint })?;
                vault.add_statements(&[statement])?;
                self.shared.wake.notify_one();
                done()
            }
            Request::Recover { password } => {
                let recovered = vault.recover(password.as_bytes())?;
                self.dirty = true;
                self.shared.wake.notify_one();
                ok(recovered)
            }
            Request::Export { password } => {
                let exported = vault.export(password.as_bytes(), KdfParams::recommended()?, &self.shared.name(), now_millis())?;
                ok(Exported { activity: exported.activity, data: Zeroizing::new(STANDARD.encode(exported.data.as_slice())) })
            }
            Request::ExportPasskey { id, password, credential } => {
                let credential = credential.as_deref().map(passkeys::credential).transpose()?;
                ok(ExportedPasskey { file: vault.export_passkey(id, credential.as_deref(), password.as_bytes())? })
            }
            Request::RemovePasskey { id, credential } => {
                vault.remove_passkey(id, &passkeys::credential(&credential)?)?;
                done()
            }
            Request::NamePasskey { id, credential, label } => {
                vault.name_passkey(id, &passkeys::credential(&credential)?, &label)?;
                done()
            }
            Request::Import { data, password } => {
                let bytes = STANDARD
                    .decode(data.as_bytes())
                    .map_err(|_| ApiError::new(ErrorCode::Invalid, "the backup is not base64"))?;
                let (_, opened) = backup::open(&bytes, password.as_bytes())?;
                let imported = vault.import(&opened)?;
                ok(ImportReport { added: imported.added, merged: imported.merged, skipped: imported.skipped })
            }
            Request::ImportPreview { path, password, key_file } => {
                let parsed = read_import(&path, password.as_ref().map(|value| value.as_str()), key_file.as_deref())?;
                let preview = vault.import_preview(&parsed)?;
                ok(ImportPreviewView::of(&parsed, &preview))
            }
            Request::ImportRow { path, password, key_file, key } => {
                let parsed = read_import(&path, password.as_ref().map(|value| value.as_str()), key_file.as_deref())?;
                let details = vault.import_row_details(&parsed, &key)?;
                ok(tessera_api::ImportRowDetailsView::of(&details))
            }
            Request::ImportFile { path, password, key_file, placement, choices } => {
                let parsed = read_import(&path, password.as_ref().map(|value| value.as_str()), key_file.as_deref())?;
                let report = vault.import_choices(&parsed, &placement.core(), &self.shared.name(), now_millis(), &choices.core())?;
                ok(FileImportReport::of(report))
            }
            Request::ImportPreviewData { name, data, database, password, key_file } => {
                let parsed = read_import_data(&name, &data, database.as_ref().map(|value| value.as_str()), password.as_ref().map(|value| value.as_str()), key_file.as_ref().map(|value| value.as_str()))?;
                let preview = vault.import_preview(&parsed)?;
                ok(ImportPreviewView::of(&parsed, &preview))
            }
            Request::ImportRowData { name, data, database, password, key_file, key } => {
                let parsed = read_import_data(&name, &data, database.as_ref().map(|value| value.as_str()), password.as_ref().map(|value| value.as_str()), key_file.as_ref().map(|value| value.as_str()))?;
                let details = vault.import_row_details(&parsed, &key)?;
                ok(tessera_api::ImportRowDetailsView::of(&details))
            }
            Request::ImportFileData { name, data, database, password, key_file, placement, choices } => {
                let parsed = read_import_data(&name, &data, database.as_ref().map(|value| value.as_str()), password.as_ref().map(|value| value.as_str()), key_file.as_ref().map(|value| value.as_str()))?;
                let report = vault.import_choices(&parsed, &placement.core(), &self.shared.name(), now_millis(), &choices.core())?;
                ok(FileImportReport::of(report))
            }
            Request::UndoPreview { activity } => {
                let preview = vault.undo_preview(activity)?;
                ok(UndoPreviewView { entries: preview.entries, edited: preview.edited, restored: preview.restored, groups: preview.groups, undone: preview.undone })
            }
            Request::UndoImport { activity } => ok(Undone { trashed: vault.undo_import(activity)? }),
            Request::Activity => ok(vault.activity()?.iter().map(ActivityView::of).collect::<Vec<_>>()),
            Request::ExportFile { password, path, overwrite } => {
                let target = export_target(&path, overwrite)?;
                let exported = vault.export(password.as_bytes(), KdfParams::recommended()?, &self.shared.name(), now_millis())?;
                write_export(&target, &exported.data)?;
                ok(ExportedFile { activity: exported.activity })
            }
            Request::Search { query, candidates } => {
                let searching = !query.trim().is_empty();
                if searching {
                    vault.refresh()?;
                }
                let vault = &*vault;
                let found: Vec<search::Candidate> = candidates
                    .iter()
                    .map(|candidate| search::Candidate {
                        title: &candidate.title,
                        username: &candidate.username,
                        urls: &candidate.urls,
                        group: &candidate.group,
                        notes: candidate.id.filter(|_| searching).and_then(|id| vault.peek(id)).map(Item::search_notes).unwrap_or_default(),
                        tags: &candidate.tags,
                        touched: candidate.touched,
                        boost: candidate.boost,
                    })
                    .collect();
                ok(search::rank(&found, &query, &[], now_millis()))
            }
            Request::Status
            | Request::Sync
            | Request::Init { .. }
            | Request::InitWithHidden { .. }
            | Request::Unlock { .. }
            | Request::Lock
            | Request::Pair { .. }
            | Request::JoinStart
            | Request::JoinStatus
            | Request::JoinRenew
            | Request::JoinStop
            | Request::JoinLeave
            | Request::FirewallSeen
            | Request::RestoreBackup { .. }
            | Request::Listen
            | Request::SetListen { .. }
            | Request::Generate { .. }
            | Request::DeleteHiddenSpace { .. }
            | Request::PageState { .. }
            | Request::PageLogins { .. }
            | Request::PageFill { .. }
            | Request::PageSearch { .. }
            | Request::PageValue { .. }
            | Request::PageIcons { .. }
            | Request::PageCards { .. }
            | Request::PageCard { .. }
            | Request::PageUsed { .. }
            | Request::PageCode { .. }
            | Request::PageSaveCheck { .. }
            | Request::PageSave { .. }
            | Request::PageUnsave { .. }
            | Request::PageKeepGenerated { .. }
            | Request::PageEditable { .. }
            | Request::PageEdit { .. }
            | Request::BrowserPair { .. }
            | Request::PagePasskeys { .. }
            | Request::PagePasskeySign { .. }
            | Request::PagePasskeyCreate { .. } => unreachable!("handled before unlocking"),
            Request::BrowserPending => ok(self.shared.browsers.pending()),
            Request::BrowserAnswer { code, allow } => {
                self.shared.browsers.answer(&code, allow)?;
                done()
            }
            Request::Browsers => ok(self.shared.browsers.list()),
            Request::RemoveBrowser { id } => {
                self.shared.browsers.remove(&id)?;
                done()
            }
        }
    }

    fn status(&mut self) -> Reply {
        let deleted = match self.vault.as_mut() {
            Some(vault) if vault.space() == tessera_core::Space::Hidden => matches!(vault.refresh(), Err(Error::Rekeyed)) && space_deleted(vault),
            _ => false,
        };
        if deleted {
            self.lock();
            return Err(locked());
        }
        let sync = self.shared.status();
        let members = self.shared.members()?;
        let last_sync = self
            .shared
            .seen()?
            .into_iter()
            .filter(|(fingerprint, _)| *fingerprint != self.shared.me && members.contains(fingerprint))
            .map(|(_, seen)| seen)
            .chain(sync.last)
            .max();
        let mut hidden = false;
        let mut hidden_status = None;
        let (recovery, newer_format) = match self.vault.as_mut() {
            Some(vault) => {
                let recovery = vault.needs_recovery().unwrap_or(false);
                let newer_format = vault.newer_format().unwrap_or(false);
                if vault.space() == tessera_core::Space::Hidden {
                    hidden = true;
                    hidden_status = vault.hidden_status().ok().flatten().map(|status| HiddenView {
                        waiting_for_devices: status.waiting_for_devices,
                        waiting_for: status.waiting_for,
                        weaker_deniability: status.weaker_deniability,
                        entries: status.entries as u32,
                        opaque_rows: status.opaque_rows as u32,
                    });
                }
                (recovery, newer_format)
            }
            None => (false, false),
        };
        ok(Status {
            vault: Vault::is_set_up(&self.shared.replica)?,
            unlocked: self.vault.is_some(),
            devices: members.devices.len(),
            listening: self.shared.listening(),
            last_sync,
            sync_error: sync.error,
            offline: sync.offline,
            waiting: sync.waiting,
            recovery,
            newer_format,
            hidden,
            hidden_status,
            joined_through: if self.vault.is_none() { arrival::joined_through(&self.shared.replica) } else { None },
            changes: self.vault.as_ref().map(Vault::changes).transpose()?,
        })
    }

    fn page(&self, name: &str, token: &Secret, run: impl FnOnce(&mut Vault) -> Reply) -> Reply {
        let reply = (|| {
            if !self.shared.browsers.allowed(token) {
                return Err(ApiError::new(ErrorCode::Unpaired, "this browser is not paired with Tessera"));
            }
            if !Vault::is_set_up(&self.shared.replica)? {
                return Err(ApiError::new(ErrorCode::NoVault, "this device holds no vault yet"));
            }
            self.shared.with_browser_vault(run)
        })();
        if let Err(error) = &reply
            && !matches!(error.code, ErrorCode::Locked | ErrorCode::NotFound | ErrorCode::Unpaired | ErrorCode::Refused { .. })
        {
            eprintln!("tesserad: browser request {name} failed: {:?}", error.code);
        }
        reply
    }

    fn page_rested(&self, token: &Secret, visit: bool) -> Reply {
        if !self.shared.browsers.allowed(token) {
            return Err(ApiError::new(ErrorCode::Unpaired, "this browser is not paired with Tessera"));
        }
        let limit = if visit { "for too long" } else { "too fast" };
        eprintln!("tesserad: a page kept changing {limit}, the browser extension rests on it until the next click");
        done()
    }

    fn browser_pair(&self, name: &str, token: &Secret) -> Reply {
        match self.shared.browsers.ask(name, token)? {
            browsers::Asked::Paired => ok(BrowserPairing { paired: true, code: None }),
            browsers::Asked::Waiting(code) => ok(BrowserPairing { paired: false, code: Some(code) }),
        }
    }

    fn init(&mut self, password: &Secret, name: Option<&str>) -> Reply {
        self.init_with_hidden(password, None, name)
    }

    fn init_with_hidden(&mut self, password: &Secret, hidden: Option<&Secret>, name: Option<&str>) -> Reply {
        if Vault::is_set_up(&self.shared.replica)? {
            return Err(ApiError::new(ErrorCode::Invalid, "this device already holds a vault"));
        }
        joining::stop(&self.shared);
        check_password(password)?;
        if let Some(hidden) = hidden {
            if hidden.as_bytes() == password.as_bytes() {
                return Err(ApiError::new(ErrorCode::Invalid, "the hidden password must be different from the ordinary one"));
            }
            check_hidden_password(hidden)?;
        }
        let name = match name.map(str::trim).filter(|name| !name.is_empty()) {
            Some(name) => tessera_core::members::device_name(name)?,
            None => self.shared.name(),
        };
        self.shared.reopen_replica()?;
        let vault = Vault::create_with_hidden(&self.shared.replica, password.as_bytes(), hidden.map(|secret| secret.as_bytes()), KdfParams::recommended()?)?;
        let (vault, ()) = self.founded(vault, &name, |_| Ok(()))?;
        self.shared.set_name(name);
        self.opened(vault);
        self.shared.publish_profile()?;
        done()
    }

    fn founded<T>(&self, mut vault: Vault, name: &str, fill: impl FnOnce(&mut Vault) -> tessera_core::Result<T>) -> Result<(Vault, T), ApiError> {
        let filled = vault
            .sign_claim(Claim::Add { fingerprint: self.shared.me.clone(), name: name.to_owned(), kind: DeviceKind::Desktop })
            .and_then(|statement| vault.add_statements(&[statement]))
            .and_then(|_| fill(&mut vault));
        match filled {
            Ok(filled) => Ok((vault, filled)),
            Err(error) => {
                drop(vault);
                self.shared.forget_replica();
                Err(error.into())
            }
        }
    }

    fn unlock(&mut self, password: &Secret) -> Reply {
        if !Vault::is_set_up(&self.shared.replica)? {
            return Err(ApiError::new(ErrorCode::NoVault, "this device holds no vault yet"));
        }
        let mut vault = Vault::unlock(&self.shared.replica, password.as_bytes())?;
        vault.hidden_inbox_public()?;
        arrival::settle(&self.shared.replica);
        if vault.header()?.is_legacy() && (!self.shared.legacy.is_empty() || self.shared.legacy_peer.is_none()) {
            vault.upgrade_header(password.as_bytes(), &self.shared.legacy_claims())?;
            self.shared.publish_profile()?;
        }
        self.opened(vault);
        self.sync_soon();
        done()
    }

    fn sync_soon(&self) {
        let shared = self.shared.clone();
        self.shared.handle.spawn(async move {
            let _ = shared.sync_now().await;
        });
    }

    fn opened(&mut self, vault: Vault) {
        self.lock();
        self.ring = Some(self.shared.register(vault.keys().clone(), vault.space()));
        self.vault = Some(vault);
    }

    fn lock(&mut self) {
        if let Some(vault) = self.vault.take()
            && std::mem::take(&mut self.dirty)
        {
            drop(vault);
            self.sync_soon();
        }
        if let Some(ring) = self.ring.take() {
            self.shared.unregister(ring);
        }
    }

    fn pair(&mut self, link: &Secret, name: &str) -> Reply {
        if Vault::is_set_up(&self.shared.replica)? {
            return Err(ApiError::new(ErrorCode::Invalid, "this device already holds a vault"));
        }
        let invite = match pairing::read(link)? {
            Scanned::Pair(invite) => invite,
            Scanned::Join(_) => return Err(ApiError::new(ErrorCode::Invalid, "this is the code of another new device, scan it with a device that already has your vault")),
        };
        let name = if name.trim().is_empty() { self.shared.name() } else { tessera_core::members::device_name(name)? };
        let enrolled = name.clone();
        let shared = self.shared.clone();
        self.shared.handle.block_on(async move {
            let address = invite.address();
            let mut client = PeerClient::connect(&address, &invite.peer, &shared.identity).await?;
            let (header, statements) = client.enroll(&invite.token, &enrolled, DeviceKind::Desktop).await?;
            Replica::open(&shared.replica)?.join(&header, &statements)?;
            let mut replica = Replica::open(&shared.replica)?;
            sync::sync(&mut replica, &invite.peer, &mut client).await
        })?;
        if joining::waiting(&self.shared) {
            joining::stop(&self.shared);
            self.shared.keep_listening();
        }
        self.shared.set_name(name);
        self.shared.publish_profile()?;
        self.shared.wake.notify_one();
        done()
    }

    fn restore(&mut self, data: &Secret, password: &Secret, name: &str) -> Reply {
        if Vault::is_set_up(&self.shared.replica)? {
            return Err(ApiError::new(ErrorCode::Invalid, "this device already holds a vault"));
        }
        joining::stop(&self.shared);
        let bytes = STANDARD
            .decode(data.as_bytes())
            .map_err(|_| ApiError::new(ErrorCode::Invalid, "the backup is not base64"))?;
        let (_, opened) = backup::open(&bytes, password.as_bytes())?;
        check_password(password)?;
        let kdf = match opened.header_kdf.clone() {
            Some(kdf) => kdf,
            None => backup::info(&bytes)?.kdf,
        };
        let name = if name.trim().is_empty() { self.shared.name() } else { tessera_core::members::device_name(name)? };
        self.shared.reopen_replica()?;
        let vault = Vault::create(&self.shared.replica, password.as_bytes(), kdf)?;
        let (vault, imported) = self.founded(vault, &name, |vault| {
            let imported = vault.import(&opened)?;
            vault.restore_opaque(&opened)?;
            Ok(imported)
        })?;
        self.shared.set_name(name);
        self.opened(vault);
        self.dirty = true;
        self.shared.publish_profile()?;
        self.shared.wake.notify_one();
        self.sync_soon();
        ok(ImportReport { added: imported.added, merged: imported.merged, skipped: imported.skipped })
    }

    fn change_password(&mut self, current: &Secret, new: &Secret) -> Reply {
        self.change_password_with_hidden(current, new, None)
    }

    fn change_password_with_hidden(&mut self, current: &Secret, new: &Secret, hidden: Option<&Secret>) -> Reply {
        let vault = self.vault.take().ok_or_else(locked)?;
        let verified = vault.verify_password(current.as_bytes());
        if let Err(error) = verified {
            self.vault = Some(vault);
            return Err(error.into());
        }
        if let Err(error) = check_password(new) {
            self.vault = Some(vault);
            return Err(error);
        }
        if let Some(hidden) = hidden {
            if let Err(error) = check_hidden_password(hidden) {
                self.vault = Some(vault);
                return Err(error);
            }
            if hidden.as_bytes() == current.as_bytes() || hidden.as_bytes() == new.as_bytes() {
                self.vault = Some(vault);
                return Err(ApiError::new(ErrorCode::Invalid, "the hidden password must be different from the ordinary one"));
            }
        }
        let mut vault = vault;
        let result = (|| -> tessera_core::Result<Vault> {
            vault.change_password(new.as_bytes(), KdfParams::recommended()?)?;
            if let Some(hidden) = hidden {
                vault.create_hidden_space(new.as_bytes(), hidden.as_bytes())?;
            }
            Ok(vault)
        })()
        .map_err(ApiError::from);
        match result {
            Ok(vault) => {
                self.dirty = true;
                self.shared.wake.notify_one();
                if let Some(ring) = self.ring {
                    self.shared.replace(ring, vault.keys().clone(), vault.space());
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

    fn create_hidden_space(&mut self, current: &Secret, hidden: &Secret) -> Reply {
        check_hidden_password(hidden)?;
        if hidden.as_bytes() == current.as_bytes() {
            return Err(ApiError::new(ErrorCode::Invalid, "the hidden password must be different from the ordinary one"));
        }
        self.vault.as_mut().ok_or_else(locked)?.create_hidden_space(current.as_bytes(), hidden.as_bytes())?;
        self.dirty = true;
        self.shared.wake.notify_one();
        done()
    }

    fn delete_hidden_space(&mut self, password: &Secret) -> Reply {
        let vault = self.vault.as_mut().ok_or_else(locked)?;
        if vault.space() == tessera_core::Space::Hidden {
            vault.verify_password(password.as_bytes())?;
            vault.delete_hidden_space()?;
            self.changed();
            self.lock();
            return ok(HiddenDeleted { closed: true });
        }
        let mut hidden = Vault::open_hidden(&self.shared.replica, password.as_bytes())?;
        hidden.delete_hidden_space()?;
        drop(hidden);
        vault.refresh()?;
        self.changed();
        ok(HiddenDeleted { closed: false })
    }
}

fn devices(shared: &Shared) -> Reply {
    let members = shared.members()?;
    let seen = shared.seen()?;
    let now = now_millis();
    let mut views: Vec<DeviceView> = members
        .devices
        .values()
        .map(|member| DeviceView {
            fingerprint: member.fingerprint.clone(),
            name: member.name.clone(),
            kind: match member.kind {
                DeviceKind::Desktop => "desktop".into(),
                DeviceKind::Mobile => "mobile".into(),
            },
            this: member.fingerprint == shared.me,
            added: member.added,
            seen: seen.get(&member.fingerprint).copied(),
            addresses: member.addresses.clone(),
            release: member.release.clone(),
            protocol: member.version,
            last_seen: member.last_seen(seen.get(&member.fingerprint).copied(), now),
            behind: member.behind(),
            outdated: member.outdated(),
            silent: member.silent(seen.get(&member.fingerprint).copied(), now),
            twin: members.older_twin(&member.fingerprint).filter(|twin| twin.fingerprint != shared.me).map(|twin| twin.fingerprint.clone()),
        })
        .collect();
    views.sort_by_key(|view| (!view.this, view.name.to_lowercase()));
    ok(views)
}

fn invite(shared: &Shared, vault: &Vault, name: Option<&str>) -> Reply {
    let (header, keys) = vault.invite_keys()?;
    if !shared.listens() {
        return Err(ApiError::new(ErrorCode::Invalid, "this device does not listen for other devices, turn on letting devices connect in Settings or the services.tessera.listen option"));
    }
    let (host, port) = shared
        .reachable_at()
        .ok_or_else(|| ApiError::new(ErrorCode::Invalid, "this device has no network address the others can reach, connect it to the network first"))?;
    let token = shared.invites.create(name, header, keys)?;
    let invite = Invite { host, port, peer: shared.me.clone(), token };
    ok(InviteView { link: Zeroizing::new(invite.uri()), expires: now_millis() + INVITE_MILLIS })
}

fn website_icon_view(icon: tessera_core::websites::WebsiteIcon) -> WebsiteIconView {
    WebsiteIconView {
        host: icon.host,
        icon: STANDARD.encode(icon.icon),
        score: icon.quality.score(),
        good: icon.quality.good(),
        quality: serde_json::to_string(&icon.quality).unwrap_or_default(),
    }
}

fn page_logins(vault: &mut Vault, origin: &str) -> Reply {
    let page = page_origin(origin)?;
    let used = vault.used()?;
    let mut found: Vec<(i32, &Item)> = vault
        .entries()?
        .into_iter()
        .filter(|item| item.kind == Kind::Login)
        .map(|item| (save::score_page(&views::urls(item), &page), item))
        .filter(|(score, _)| *score > 0)
        .collect();
    found.sort_by_cached_key(|(score, item)| {
        (Reverse(*score), Reverse(used.get(&item.id).copied().unwrap_or(0)), item.value(field::TITLE).unwrap_or_default().to_lowercase())
    });
    let logins: Vec<PageLogin> = found.into_iter().map(|(_, item)| page_login(item, true)).collect();
    ok(logins)
}

fn page_search(vault: &mut Vault, query: &str) -> Reply {
    let query = query.trim();
    if query.is_empty() || query.chars().count() > MAX_PAGE_QUERY {
        return Err(ApiError::new(ErrorCode::Invalid, "the search is empty or too long"));
    }
    let used = vault.used()?;
    let logins: Vec<&Item> = vault.entries()?.into_iter().filter(|item| item.kind == Kind::Login).collect();
    let texts: Vec<(String, String, Vec<String>)> = logins
        .iter()
        .map(|item| (item.value(field::TITLE).unwrap_or_default().to_owned(), item.value(field::USERNAME).unwrap_or_default().to_owned(), views::urls(item)))
        .collect();
    let candidates: Vec<search::Candidate> = logins
        .iter()
        .zip(&texts)
        .map(|(item, (title, username, urls))| search::Candidate {
            title,
            username,
            urls,
            touched: used.get(&item.id).copied().unwrap_or(0),
            ..search::Candidate::default()
        })
        .collect();
    let found: Vec<PageLogin> =
        search::rank(&candidates, query, &[], now_millis()).into_iter().take(MAX_PAGE_RESULTS).map(|index| page_login(logins[index], false)).collect();
    ok(found)
}

fn page_value(vault: &mut Vault, id: tessera_core::Id, name: &str) -> Reply {
    let item = vault.entries()?.into_iter().find(|item| item.id == id && item.kind == Kind::Login).ok_or(Error::NotFound)?;
    let value = match name {
        "username" => item.value(field::USERNAME).map(str::to_owned),
        "password" => item.value(field::PASSWORD).map(str::to_owned),
        "code" => match item.value(field::TOTP) {
            Some(uri) => Some(Totp::parse(uri)?.code(now_millis() / 1000)),
            None => None,
        },
        _ => return Err(ApiError::new(ErrorCode::Invalid, "only the username, the password and the one-time code can be copied")),
    };
    ok(Revealed { value: Zeroizing::new(value.ok_or(Error::NotFound)?) })
}

fn page_icons(vault: &mut Vault, hosts: &[String]) -> Reply {
    if hosts.len() > MAX_PAGE_RESULTS {
        return Err(ApiError::new(ErrorCode::Invalid, "too many website icons at once"));
    }
    let mut icons = Vec::new();
    for host in hosts {
        if let Some(icon) = vault.website_icon(host)? {
            icons.push(website_icon_view(icon));
        }
    }
    ok(icons)
}

fn page_cards(vault: &mut Vault) -> Reply {
    let cards: Vec<PageCardView> = vault
        .entries()?
        .into_iter()
        .filter(|item| item.kind == Kind::Card)
        .map(|item| {
            let digits: String = item.value(field::CARD_NUMBER).unwrap_or_default().chars().filter(char::is_ascii_digit).collect();
            PageCardView {
                id: item.id,
                title: item.value(field::TITLE).unwrap_or_default().to_owned(),
                holder: item.value(field::CARD_HOLDER).map(str::to_owned),
                last: (digits.len() >= 4).then(|| digits[digits.len() - 4..].to_owned()),
                expiry: item.value(field::CARD_EXPIRY).map(str::to_owned),
            }
        })
        .collect();
    ok(cards)
}

fn page_card(vault: &mut Vault, id: tessera_core::Id) -> Reply {
    let item = vault.entries()?.into_iter().find(|item| item.id == id && item.kind == Kind::Card).ok_or(Error::NotFound)?;
    let secret = |name: &str| item.value(name).map(|value| Zeroizing::new(value.to_owned()));
    ok(PageCardSecret {
        number: secret(field::CARD_NUMBER),
        holder: secret(field::CARD_HOLDER),
        expiry: secret(field::CARD_EXPIRY),
        code: secret(field::CARD_CVV),
        name: secret(field::BILLING_NAME),
        email: secret(field::BILLING_EMAIL),
        phone: secret(field::BILLING_PHONE),
        line1: secret(field::BILLING_LINE1),
        line2: secret(field::BILLING_LINE2),
        city: secret(field::BILLING_CITY),
        region: secret(field::BILLING_REGION),
        postal: secret(field::BILLING_POSTAL),
        country: secret(field::BILLING_COUNTRY),
    })
}

fn page_code(vault: &mut Vault, id: tessera_core::Id) -> Reply {
    let item = vault.entries()?.into_iter().find(|item| item.id == id && item.kind == Kind::Login).ok_or(Error::NotFound)?;
    let totp = Totp::parse(item.value(field::TOTP).ok_or(Error::NotFound)?)?;
    let now = now_millis() / 1000;
    ok(Code { code: Zeroizing::new(totp.code(now)), remaining: totp.remaining(now), period: totp.period })
}

fn page_save_request(origin: &str, save: PageSaveInput, update: Option<tessera_core::Id>, as_new: bool) -> Result<save::SaveRequest, ApiError> {
    let page = page_origin(origin)?;
    let plain = page.secure && page.port.is_none();
    let target = save::Target { domain: Some(page.host.clone()), origin: (!plain).then(|| origin.to_owned()), ..save::Target::default() };
    Ok(save::SaveRequest {
        target,
        title: page.host.strip_prefix("www.").unwrap_or(&page.host).to_owned(),
        username: save.username.map(|name| name.trim().to_owned()).filter(|name| !name.is_empty()),
        password: save.password,
        current: save.current,
        signup: save.signup,
        changing: save.changing,
        picked: None,
        as_new,
        group: None,
        update,
        id: None,
    })
}

fn page_save_check(vault: &mut Vault, origin: &str, save: PageSaveInput) -> Reply {
    let request = page_save_request(origin, save, None, false)?;
    let found = vault.match_save(&request)?;
    let entry = found.entry.map(|id| vault.item(id)).transpose()?;
    ok(PageSaveMatch {
        entry: found.entry,
        title: found.title,
        username: entry.and_then(|item| item.value(field::USERNAME)).map(str::to_owned),
        same: entry.is_some_and(|item| item.value(field::PASSWORD) == Some(request.password.as_str())),
        choice: found.choice,
    })
}

fn page_save(vault: &mut Vault, origin: &str, save: PageSaveInput, update: Option<tessera_core::Id>, as_new: bool) -> Reply {
    let request = page_save_request(origin, save, update, as_new)?;
    let outcome = vault.save_login(&request)?;
    let name = match outcome {
        save::SaveOutcome::Created { .. } => "created",
        save::SaveOutcome::UpdatedPassword { .. } => "updated",
        save::SaveOutcome::AddedLogin { .. } => "added",
        save::SaveOutcome::AlreadyHasPassword { .. } => "unchanged",
    };
    ok(PageSaved { id: outcome.id(), title: outcome.title().to_owned(), outcome: name.to_owned() })
}

fn page_unsave(vault: &mut Vault, id: tessera_core::Id) -> Reply {
    let item = vault.entries()?.into_iter().find(|item| item.id == id && item.kind == Kind::Login).ok_or(Error::NotFound)?;
    if now_millis().saturating_sub(item.created.millis) > UNSAVE_MILLIS {
        return Err(ApiError::new(ErrorCode::Invalid, "only a login saved moments ago can be taken back from the browser"));
    }
    vault.trash_item(id)?;
    done()
}

fn page_keep_generated(vault: &mut Vault, origin: &str, password: &str) -> Reply {
    let place = page_origin(origin)?.host;
    vault.keep_generated(password, &Origin { place: Some(place), ..Origin::default() }, now_millis())?;
    done()
}

fn page_editable(vault: &mut Vault, id: tessera_core::Id) -> Reply {
    let item = vault.entries()?.into_iter().find(|item| item.id == id && item.kind == Kind::Login).ok_or(Error::NotFound)?;
    ok(PageEditView {
        title: item.value(field::TITLE).unwrap_or_default().to_owned(),
        username: item.value(field::USERNAME).unwrap_or_default().to_owned(),
        password: Zeroizing::new(item.value(field::PASSWORD).unwrap_or_default().to_owned()),
        website: views::urls(item).into_iter().next().unwrap_or_default(),
    })
}

fn page_edit(vault: &mut Vault, id: tessera_core::Id, changes: &[PageFieldChange]) -> Reply {
    if changes.iter().filter(|change| change.field == "website").count() > 1 {
        return Err(ApiError::new(ErrorCode::Invalid, "only one website is edited at a time"));
    }
    vault.entries()?.into_iter().find(|item| item.id == id && item.kind == Kind::Login).ok_or(Error::NotFound)?;
    let filled = |value: &str| (!value.is_empty()).then(|| value.to_owned());
    let mut edits = Vec::new();
    let mut changed = Vec::new();
    for change in changes {
        let (name, protected) = match change.field.as_str() {
            "title" => (field::TITLE, false),
            "username" => (field::USERNAME, false),
            "password" => (field::PASSWORD, true),
            "website" => (field::URLS, false),
            _ => return Err(ApiError::new(ErrorCode::Invalid, "only the title, username, password and website are edited here")),
        };
        let after = match change.field.as_str() {
            "password" => change.after.to_string(),
            "website" if !change.after.trim().is_empty() => web_address(change.after.trim())?,
            _ => change.after.trim().to_owned(),
        };
        if name == field::TITLE && after.is_empty() {
            return Err(ApiError::new(ErrorCode::Invalid, "a login needs a title"));
        }
        if after != change.before.as_str() {
            changed.push(change.field.clone());
        }
        edits.push(FieldEdit { name: name.to_owned(), before: filled(&change.before), after: filled(&after), protected });
    }
    vault.edit_fields(id, &edits).map_err(|error| match error {
        Error::Conflict => ApiError::new(ErrorCode::Conflict, "this login was changed meanwhile"),
        error => error.into(),
    })?;
    let title = vault.item(id)?.value(field::TITLE).unwrap_or_default().to_owned();
    ok(PageEdited { id, title, changed })
}

fn web_address(text: &str) -> Result<String, ApiError> {
    let address = if text.contains("://") { text.to_owned() } else { format!("https://{text}") };
    let scheme = address.split_once("://").map(|(scheme, _)| scheme.to_ascii_lowercase());
    let host = tessera_core::site::host(&address);
    if !matches!(scheme.as_deref(), Some("https" | "http")) || tessera_core::websites::host_key(&host).is_err() {
        return Err(ApiError::new(ErrorCode::Invalid, "the website is not a web address"));
    }
    Ok(address)
}

fn page_used(vault: &mut Vault, id: tessera_core::Id) -> Reply {
    vault.entries()?.into_iter().find(|item| item.id == id && matches!(item.kind, Kind::Login | Kind::Card)).ok_or(Error::NotFound)?;
    vault.mark_used(id)?;
    done()
}

fn page_fill(vault: &mut Vault, origin: &str, id: tessera_core::Id) -> Reply {
    let page = page_origin(origin)?;
    let item = vault
        .entries()?
        .into_iter()
        .find(|item| item.id == id && item.kind == Kind::Login && save::score_page(&views::urls(item), &page) > 0)
        .ok_or(Error::NotFound)?;
    let secret = |name: &str| item.value(name).map(|value| Zeroizing::new(value.to_owned()));
    ok(PageSecret { username: secret(field::USERNAME), password: secret(field::PASSWORD) })
}

fn page_login(item: &Item, fills: bool) -> PageLogin {
    let urls = views::urls(item);
    PageLogin {
        id: item.id,
        title: item.value(field::TITLE).unwrap_or_default().to_owned(),
        username: item.value(field::USERNAME).map(str::to_owned),
        host: urls.iter().filter(|url| tessera_core::site::app(url).is_none()).map(|url| tessera_core::site::host(url)).find(|host| !host.is_empty()),
        password: item.value(field::PASSWORD).is_some(),
        totp: item.value(field::TOTP).is_some(),
        fills,
    }
}

fn page_origin(origin: &str) -> Result<tessera_core::site::Origin, ApiError> {
    tessera_core::site::origin(origin).ok_or_else(|| ApiError::new(ErrorCode::Invalid, "the page origin is not valid"))
}

fn mutates(request: &Request) -> bool {
    matches!(
        request,
        Request::RememberWebsiteIcon { .. }
            | Request::Create { .. }
            | Request::Update { .. }
            | Request::MarkTask { .. }
            | Request::Move { .. }
            | Request::MoveMany { .. }
            | Request::Trash { .. }
            | Request::RemovePasskey { .. }
            | Request::NamePasskey { .. }
            | Request::Restore { .. }
            | Request::Purge { .. }
            | Request::CreateGroup { .. }
            | Request::RenameGroup { .. }
            | Request::MoveGroup { .. }
            | Request::DeleteGroup { .. }
            | Request::TrashMany { .. }
            | Request::RestoreMany { .. }
            | Request::RestoreGroup { .. }
            | Request::Attach { .. }
            | Request::Detach { .. }
            | Request::Revert { .. }
            | Request::Import { .. }
            | Request::Export { .. }
            | Request::ImportFile { .. }
            | Request::ImportFileData { .. }
            | Request::UndoImport { .. }
            | Request::ExportFile { .. }
            | Request::CreateHiddenSpaceOpen { .. }
    )
}

fn read_input(path: &str) -> Result<Vec<u8>, ApiError> {
    let absolute = Path::new(path);
    if !absolute.is_absolute() {
        return Err(ApiError::new(ErrorCode::Invalid, "the file path must be absolute"));
    }
    let metadata = fs::metadata(absolute).map_err(|error| ApiError::new(ErrorCode::Invalid, format!("cannot read {path}: {error}")))?;
    if !metadata.is_file() {
        return Err(ApiError::new(ErrorCode::Invalid, format!("{path} is not a file")));
    }
    if metadata.len() > import::MAX_FILE as u64 {
        return Err(ApiError::new(
            ErrorCode::Invalid,
            format!("the file is larger than {} bytes", import::MAX_FILE),
        ));
    }
    let bytes = fs::read(absolute).map_err(|error| ApiError::new(ErrorCode::Invalid, format!("cannot read {path}: {error}")))?;
    if bytes.len() > import::MAX_FILE {
        return Err(ApiError::new(
            ErrorCode::Invalid,
            format!("the file is larger than {} bytes", import::MAX_FILE),
        ));
    }
    Ok(bytes)
}

fn decode_import(value: &str, what: &str) -> Result<Vec<u8>, ApiError> {
    STANDARD.decode(value.as_bytes()).map_err(|_| ApiError::new(ErrorCode::Invalid, format!("{what} is not base64")))
}

fn read_import_data(
    name: &str,
    data: &Secret,
    database: Option<&str>,
    password: Option<&str>,
    key_file: Option<&str>,
) -> Result<import::Parsed, ApiError> {
    let bytes = Zeroizing::new(decode_import(data.as_str(), "the file")?);
    if bytes.len() > import::MAX_FILE {
        return Err(ApiError::new(ErrorCode::Invalid, format!("the file is larger than {} bytes", import::MAX_FILE)));
    }
    if let Some(database) = database {
        let database = Zeroizing::new(decode_import(database, "the database")?);
        if database.len() > import::MAX_FILE {
            return Err(ApiError::new(ErrorCode::Invalid, format!("the file is larger than {} bytes", import::MAX_FILE)));
        }
        return import::read_firefox_profile_bytes(&bytes, &database, password.map(str::as_bytes)).map_err(ApiError::from);
    }
    let format = import::detect(name, &bytes).ok_or_else(|| {
        let names: Vec<&str> = tessera_core::import::known_sources()
            .iter()
            .filter(|info| matches!(info.origin, tessera_core::import::SourceOrigin::File))
            .map(|info| info.source.name())
            .collect();
        ApiError::new(ErrorCode::Invalid, format!("this file is not a {} export", names.join(", ")))
    })?;
    let key = match key_file {
        Some(key_file) => {
            let key = Zeroizing::new(decode_import(key_file, "the key file")?);
            if key.len() > import::MAX_FILE {
                return Err(ApiError::new(ErrorCode::Invalid, format!("the file is larger than {} bytes", import::MAX_FILE)));
            }
            Some(key)
        }
        None => None,
    };
    let unlock = Unlock { password: password.map(str::as_bytes), key_file: key.as_deref().map(Vec::as_slice) };
    Ok(import::read(format, &bytes, Some(&unlock))?)
}

fn read_import(path: &str, password: Option<&str>, key_file: Option<&str>) -> Result<import::Parsed, ApiError> {
    let absolute = Path::new(path);
    if !absolute.is_absolute() {
        return Err(ApiError::new(ErrorCode::Invalid, "the file path must be absolute"));
    }
    if absolute.is_dir() {
        if absolute.join("logins.json").is_file() && absolute.join("key4.db").is_file() {
            return import::read_firefox_profile(absolute, password.map(str::as_bytes)).map_err(ApiError::from);
        }
        return Err(ApiError::new(ErrorCode::Invalid, format!("{path} is not a file")));
    }
    let bytes = read_input(path)?;
    let file_name = Path::new(path)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let format = import::detect(&file_name, &bytes)
        .ok_or_else(|| {
            let names: Vec<&str> = tessera_core::import::known_sources()
                .iter()
                .filter(|info| matches!(info.origin, tessera_core::import::SourceOrigin::File))
                .map(|info| info.source.name())
                .collect();
            ApiError::new(ErrorCode::Invalid, format!("this file is not a {} export", names.join(", ")))
        })?;
    let key = match key_file {
        Some(key_file) => Some(Zeroizing::new(read_input(key_file)?)),
        None => None,
    };
    let unlock = Unlock { password: password.map(str::as_bytes), key_file: key.as_deref().map(Vec::as_slice) };
    Ok(import::read(format, &bytes, Some(&unlock))?)
}

fn export_target(path: &str, overwrite: bool) -> Result<PathBuf, ApiError> {
    let target = PathBuf::from(path);
    if !target.is_absolute() {
        return Err(ApiError::new(ErrorCode::Invalid, "the export path must be absolute"));
    }
    if target.is_dir() {
        return Err(ApiError::new(ErrorCode::Invalid, "the export path is a directory"));
    }
    if target.exists() && !overwrite {
        return Err(ApiError::new(ErrorCode::Invalid, "the file already exists; choose overwrite to replace it"));
    }
    let parent = target
        .parent()
        .ok_or_else(|| ApiError::new(ErrorCode::Invalid, "the export path has no folder"))?;
    if !parent.is_dir() {
        return Err(ApiError::new(ErrorCode::Invalid, "the export folder does not exist"));
    }
    Ok(target)
}

fn write_export(target: &Path, bytes: &[u8]) -> Result<(), ApiError> {
    let parent = target.parent().unwrap_or_else(|| Path::new("/"));
    let name = target.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| "export".into());
    let temporary = parent.join(format!(".{name}.{}.tmp", tessera_core::Id::random().map_err(ApiError::from)?));
    let written = (|| -> std::io::Result<()> {
        let mut file = fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&temporary)?;
        file.set_permissions(fs::Permissions::from_mode(0o600))?;
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::rename(&temporary, target)
    })();
    match written {
        Ok(()) => Ok(()),
        Err(error) => {
            let _ = fs::remove_file(&temporary);
            Err(ApiError::new(ErrorCode::Invalid, format!("cannot write {}: {error}", target.display())))
        }
    }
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

fn space_deleted(vault: &Vault) -> bool {
    vault.header().is_ok_and(|header| header.epoch <= vault.keys().epoch())
}

fn check_hidden_password(password: &Secret) -> Result<(), ApiError> {
    if password.chars().count() < 8 {
        return Err(ApiError::new(ErrorCode::Invalid, "the hidden password needs at least 8 characters"));
    }
    Ok(())
}

fn generate(style: Style) -> Result<Secret, ApiError> {
    let style = match style {
        Style::Strong => GeneratorStyle::Strong,
        Style::Letters { length } => GeneratorStyle::Letters { length },
        Style::Symbols { length } => GeneratorStyle::Symbols { length },
        Style::Pin { length } => GeneratorStyle::Pin { length },
        Style::Words { count } => GeneratorStyle::Words { count },
    };
    Ok(generator::generate(style)?)
}
