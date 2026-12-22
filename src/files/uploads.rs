use super::*;
use crate::{App, auth, servers, users::User};
use axum::{
    body::to_bytes,
    extract::{Path as Id, State},
    http::HeaderMap,
};
use rand_core::{OsRng, RngCore};
use std::{
    collections::{HashMap, VecDeque},
    error::Error,
    io::{SeekFrom, Write},
    sync::{Arc, Once, Weak},
    time::{Duration, Instant},
};
use tokio::sync::{Mutex, Semaphore};

#[cfg(test)]
mod tests;

const CHUNK_LIMIT: usize = 4 * 1024 * 1024;
const IDLE_LIMIT: Duration = Duration::from_secs(30 * 60);
static READERS: Semaphore = Semaphore::const_new(8);

const PREFIX: &str = ".minepanel-upload-v1-";
const SUFFIX: &str = ".part";
const RANDOM_LEN: usize = 32;

// Outside the game mount and the server directory so archiving a server never
// moves an unfinished upload with it. The name is independent of the session ID.
fn staging(root: &Path) -> io::Result<NamedTempFile> {
    tempfile::Builder::new()
        .prefix(PREFIX)
        .rand_bytes(RANDOM_LEN)
        .suffix(SUFFIX)
        .tempfile_in(root)
}

// Only during startup under .panel.lock, before serving requests.
pub(crate) fn cleanup_orphans(root: &Path) -> ApiResult<()> {
    if !real_dir(root) || !metadata(root)?.is_some_and(|m| m.is_dir()) {
        return Err(ApiError::Protected);
    }
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(token) = name
            .to_str()
            .and_then(|n| n.strip_prefix(PREFIX))
            .and_then(|n| n.strip_suffix(SUFFIX))
        else {
            continue;
        };
        if token.len() != RANDOM_LEN || !token.bytes().all(|b| b.is_ascii_alphanumeric()) {
            continue;
        }
        let path = entry.path();
        match metadata(&path) {
            Ok(Some(m)) if m.is_file() => fs::remove_file(path)?,
            Ok(_) | Err(ApiError::Protected) => (),
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

#[derive(Default)]
pub(crate) struct Sessions {
    active: Mutex<HashMap<String, Upload>>,
    completed: Mutex<VecDeque<Receipt>>,
    cleanup: Once,
}

// A dropped finish response must not force a second publication. Keep only
// bounded, short-lived acknowledgments, never uploaded bytes or inventories.
struct Receipt {
    id: String,
    user: i64,
    server: Weak<Server>,
    admin: bool,
    size: u64,
    at: Instant,
}

impl Receipt {
    fn matches(&self, id: &str, user: &User, server: &Server) -> bool {
        self.id == id
            && self.user == user.id
            && (!self.admin || user.admin())
            && std::ptr::eq(self.server.as_ptr(), server)
            && self.at.elapsed() < IDLE_LIMIT
    }
}

struct Upload {
    user: i64,
    // The registry replaces this instance on profile changes and on ID reuse.
    server: Weak<Server>,
    target: Target,
    temp: NamedTempFile,
    offset: u64,
    size: u64,
    last: Instant,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    File,
    World,
    Modpack,
    Addon,
    Plugin,
    Mod,
}

#[derive(Clone)]
enum Target {
    File(String),
    World(String),
    Modpack,
    Addon,
    Extension(extensions::Jar),
}

impl Target {
    fn new(s: &Server, kind: Kind, name: String, size: u64) -> ApiResult<Self> {
        let (target, limit) = match kind {
            Kind::File => {
                validate(&name)?;
                metadata(&s.data_dir())?;
                if protected(s, &name, &worlds::current(s)?)? {
                    return Err(ApiError::Protected);
                }
                (Self::File(name), FILE_LIMIT)
            }
            Kind::Addon => {
                addons::validate_upload(s, &name)?;
                (Self::Addon, FILE_LIMIT)
            }
            Kind::World => {
                if !worlds::valid_level(&name) {
                    return Err(ApiError::InvalidWorld);
                }
                (Self::World(name), worlds::ZIP_LIMIT)
            }
            Kind::Modpack => {
                extensions::ensure_java(s)?;
                if !valid_name(&name) || !name.to_ascii_lowercase().ends_with(".mrpack") {
                    return Err(ApiError::InvalidPack);
                }
                (Self::Modpack, modpacks::LIMIT)
            }
            Kind::Plugin | Kind::Mod => {
                let jar = extensions::Jar {
                    kind: if matches!(kind, Kind::Plugin) {
                        extensions::Kind::Plugin
                    } else {
                        extensions::Kind::Mod
                    },
                    name,
                };
                jar.validate_install(s)?;
                (Self::Extension(jar), FILE_LIMIT)
            }
        };
        if size > limit {
            return Err(ApiError::FileLimit);
        }
        Ok(target)
    }
}

fn publish_file(s: &Server, name: String, temp: NamedTempFile) -> ApiResult<Json<Value>> {
    s.ensure_world()?;
    // Folder drops may include parents not yet present. Resolve each
    // component under the same protections as a regular mkdir.
    for (end, _) in name.match_indices('/') {
        let dir = writable(s, &name[..end])?;
        match metadata(&dir)? {
            None => fs::create_dir(dir)?,
            Some(m) if m.is_dir() => (),
            _ => return Err(ApiError::FileConflict),
        }
    }
    publish(temp, writable(s, &name)?)?;
    Ok(Json(json!({"ok":true})))
}

impl Upload {
    fn live(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.last) < IDLE_LIMIT && self.server.strong_count() != 0
    }

    fn append(&mut self, offset: u64, bytes: &[u8]) -> ApiResult<u64> {
        if offset != self.offset {
            return Err(ApiError::FileConflict);
        }
        if bytes.is_empty() {
            return Err(ApiError::Invalid);
        }
        if bytes.len() > CHUNK_LIMIT || bytes.len() as u64 > self.size - offset {
            return Err(ApiError::FileLimit);
        }
        // A failed write may leave a partial tail. Always overwrite from the
        // last acknowledged position and advance only after writing every byte.
        let file = self.temp.as_file_mut();
        file.seek(SeekFrom::Start(offset))?;
        file.write_all(bytes)?;
        self.offset += bytes.len() as u64;
        self.last = Instant::now();
        Ok(self.offset)
    }
}

fn lookup<'a>(
    active: &'a mut HashMap<String, Upload>,
    id: &str,
    user: &User,
    server: &Server,
) -> ApiResult<&'a mut Upload> {
    let session = active
        .get_mut(id)
        .filter(|u| {
            u.user == user.id && std::ptr::eq(u.server.as_ptr(), server) && u.live(Instant::now())
        })
        .ok_or(ApiError::FileMissing)?;
    if !matches!(session.target, Target::File(_)) {
        user.require_admin()?;
    }
    Ok(session)
}

impl Sessions {
    // The server operation guard covers the entire publication, including
    // receipt insertion if the HTTP connection goes away.
    fn finish(
        &self,
        s: &Server,
        user: &User,
        id: String,
        confirmation: Option<String>,
    ) -> ApiResult<Json<Value>> {
        let mut active = self.active.blocking_lock();
        let upload = lookup(&mut active, &id, user, s)?;
        upload.last = Instant::now();
        let server = upload.server.clone();
        let size = upload.size;
        let target = upload.target.clone();
        let admin = !matches!(target, Target::File(_));
        drop(active);
        let take_temp = || -> ApiResult<NamedTempFile> {
            let mut upload = self
                .active
                .blocking_lock()
                .remove(&id)
                .ok_or(ApiError::FileMissing)?;
            upload.temp.as_file_mut().rewind()?;
            Ok(upload.temp)
        };
        let result = match target {
            Target::Addon => {
                // Reopen a separate handle so confirmation never consumes the original.
                let input = self
                    .active
                    .blocking_lock()
                    .get(&id)
                    .ok_or(ApiError::FileMissing)?
                    .temp
                    .reopen()?;
                let result = addons::install_file(s, input, confirmation.as_deref());
                if !matches!(result, Err(ApiError::AddonConfirmation { .. })) {
                    self.active.blocking_lock().remove(&id);
                }
                result
            }
            Target::File(name) => publish_file(s, name, take_temp()?),
            Target::World(name) => worlds::import_file(s, &name, take_temp()?),
            Target::Modpack => modpacks::store(s, take_temp()?),
            Target::Extension(jar) => extensions::install_file(s, jar.kind, jar.name, take_temp()?),
        }?;
        let receipt = Receipt {
            id,
            user: user.id,
            server,
            admin,
            size,
            at: Instant::now(),
        };
        let mut completed = self.completed.blocking_lock();
        if completed.len() >= 256 {
            completed.pop_front();
        }
        completed.push_back(receipt);
        Ok(result)
    }
}

// One cleanup task per application, also when no further requests arrive.
fn start_cleanup(app: &App) {
    app.uploads.cleanup.call_once(|| {
        let state = Arc::downgrade(app);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(60)).await;
                let Some(app) = state.upgrade() else { break };
                app.uploads
                    .active
                    .lock()
                    .await
                    .retain(|_, u| u.live(Instant::now()));
            }
        });
    });
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "lowercase", deny_unknown_fields)]
pub enum Action {
    Start {
        kind: Kind,
        name: String,
        size: u64,
    },
    Status {
        id: String,
    },
    Cancel {
        id: String,
    },
    Finish {
        id: String,
        confirmation: Option<String>,
    },
}

pub async fn manage(
    user: User,
    State(app): State<App>,
    Id(server): Id<String>,
    Json(action): Json<Action>,
) -> ApiResult<Json<Value>> {
    user.require_on(&server, "useServerFiles")?;
    let op = Operation::acquire(&app, &server).await?;
    match action {
        Action::Start { kind, name, size } => {
            if !matches!(kind, Kind::File) {
                user.require_admin()?;
            }
            start_cleanup(&app);
            let instance = Arc::downgrade(&op.server);
            disk(op, false, move |s| {
                let target = Target::new(s, kind, name, size)?;
                let mut active = app.uploads.active.blocking_lock();
                active.retain(|_, u| u.live(Instant::now()));
                if active.len() >= 16 || active.values().filter(|u| u.user == user.id).count() >= 3
                {
                    return Err(ApiError::Limited);
                }
                let mut random = [0u8; 16];
                OsRng.fill_bytes(&mut random);
                let id = hex::encode(random);
                let temp = staging(&app.root)?;
                active.insert(
                    id.clone(),
                    Upload {
                        user: user.id,
                        server: instance,
                        target,
                        temp,
                        size,
                        offset: 0,
                        last: Instant::now(),
                    },
                );
                Ok(Json(json!({"id":id,"offset":0})))
            })
            .await
        }
        Action::Status { id } => {
            if let Some(receipt) = app
                .uploads
                .completed
                .lock()
                .await
                .iter()
                .find(|receipt| receipt.matches(&id, &user, &op.server))
            {
                return Ok(Json(json!({"id":id,"offset":receipt.size,"finished":true})));
            }
            let mut active = app.uploads.active.lock().await;
            let upload = lookup(&mut active, &id, &user, &op.server)?;
            Ok(Json(json!({"id":id,"offset":upload.offset})))
        }
        Action::Cancel { id } => {
            let mut active = app.uploads.active.lock().await;
            lookup(&mut active, &id, &user, &op.server)?;
            active.remove(&id);
            Ok(Json(json!({"ok":true})))
        }
        Action::Finish { id, confirmation } => {
            let stopped = {
                let mut active = app.uploads.active.lock().await;
                let upload = lookup(&mut active, &id, &user, &op.server)?;
                if upload.offset != upload.size {
                    return Err(ApiError::FileConflict);
                }
                !matches!(upload.target, Target::Modpack)
            };
            disk(op, stopped, move |s| {
                app.uploads.finish(s, &user, id, confirmation)
            })
            .await
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Chunk {
    id: String,
    offset: u64,
}

pub async fn chunk(
    user: User,
    State(app): State<App>,
    Id(server): Id<String>,
    Query(part): Query<Chunk>,
    headers: HeaderMap,
    body: Body,
) -> ApiResult<Json<Value>> {
    user.require_on(&server, "useServerFiles")?;
    {
        let s = servers::get(&user, &app, &server).await?;
        let mut active = app.uploads.active.lock().await;
        lookup(&mut active, &part.id, &user, &s)?;
    }
    // Do not block server operations while waiting for the client. Recheck
    // authentication, grants and the server instance after receiving the body.
    let permit = READERS.try_acquire().map_err(|_| ApiError::Busy)?;
    let bytes = tokio::time::timeout(Duration::from_secs(60), to_bytes(body, CHUNK_LIMIT))
        .await
        .map_err(|_| ApiError::UploadTimeout)?
        .map_err(|e| {
            if e.source()
                .is_some_and(|e| e.is::<http_body_util::LengthLimitError>())
            {
                ApiError::FileLimit
            } else {
                ApiError::UploadTimeout
            }
        })?;
    let user = auth::authenticated_user(&app, &headers).await?;
    user.require_on(&server, "useServerFiles")?;
    let op = Operation::acquire(&app, &server).await?;
    disk(op, false, move |s| {
        // The worker can outlive a disconnected client while it owns the bytes.
        let _permit = permit;
        let mut active = app.uploads.active.blocking_lock();
        let upload = lookup(&mut active, &part.id, &user, s)?;
        let offset = upload.append(part.offset, &bytes)?;
        Ok(Json(json!({"id":part.id,"offset":offset})))
    })
    .await
}
