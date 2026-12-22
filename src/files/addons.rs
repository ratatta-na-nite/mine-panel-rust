//! Bedrock packs are installed per server, but activation and priority belong to a world.
use super::*;
use crate::servers::Edition;
use serde::Serialize;
use std::collections::HashSet;

mod package;
#[cfg(test)]
mod tests;

const MAX_PACKS: usize = 512;
const MAX_WORLDS: usize = 512;
const MAX_JSON: u64 = 256 * 1024;

#[derive(Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Behavior,
    Resource,
}

impl Kind {
    fn folder(self) -> &'static str {
        match self {
            Self::Behavior => "behavior_packs",
            Self::Resource => "resource_packs",
        }
    }

    fn order_file(self, world: &Path) -> PathBuf {
        world.join(format!("world_{}.json", self.folder()))
    }
}

struct Pack {
    kind: Kind,
    id: String,
    version: [u32; 3],
    name: String,
    dir: PathBuf,
}

fn bedrock(s: &Server) -> ApiResult<()> {
    if s.spec.edition != Edition::Bedrock {
        return Err(ApiError::Unsupported);
    }
    Ok(())
}

fn uuid(value: &Value) -> ApiResult<String> {
    let id = value.as_str().ok_or(ApiError::InvalidAddon)?;
    if id.len() != 36
        || !id.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
    {
        return Err(ApiError::InvalidAddon);
    }
    Ok(id.to_ascii_lowercase())
}

fn read_json(path: &Path) -> ApiResult<Option<Value>> {
    let Some(meta) = metadata(path)? else {
        return Ok(None);
    };
    if !meta.is_file() || meta.len() > MAX_JSON {
        return Err(ApiError::InvalidAddon);
    }
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_JSON + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_JSON {
        return Err(ApiError::FileLimit);
    }
    let raw = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
    serde_json::from_slice(raw)
        .map(Some)
        .map_err(|_| ApiError::InvalidAddon)
}

fn version(value: &Value) -> ApiResult<[u32; 3]> {
    if let Some(text) = value.as_str() {
        let mut parts = text.split('.');
        let mut numbers = [0; 3];
        for n in &mut numbers {
            let part = parts.next().ok_or(ApiError::InvalidAddon)?;
            if !part.bytes().all(|b| b.is_ascii_digit()) {
                return Err(ApiError::InvalidAddon);
            }
            *n = part.parse().map_err(|_| ApiError::InvalidAddon)?;
        }
        if parts.next().is_some() {
            return Err(ApiError::InvalidAddon);
        }
        return Ok(numbers);
    }
    serde_json::from_value(value.clone()).map_err(|_| ApiError::InvalidAddon)
}

fn manifest(dir: &Path) -> ApiResult<Pack> {
    let data = read_json(&dir.join("manifest.json"))?.ok_or(ApiError::InvalidAddon)?;
    let header = &data["header"];
    let id = uuid(&header["uuid"])?;
    let name = header["name"].as_str().unwrap_or(&id).trim();
    if name.is_empty() || name.len() > 256 || name.chars().any(char::is_control) {
        return Err(ApiError::InvalidAddon);
    }
    let modules = data["modules"].as_array().ok_or(ApiError::InvalidAddon)?;
    let mut kind = None;
    for module in modules {
        let ty = match module["type"].as_str() {
            Some("resources") => Kind::Resource,
            Some("data" | "script" | "client_data") => Kind::Behavior,
            _ => return Err(ApiError::InvalidAddon),
        };
        if kind.replace(ty).is_some_and(|old| old != ty) {
            return Err(ApiError::InvalidAddon);
        }
    }
    Ok(Pack {
        kind: kind.ok_or(ApiError::InvalidAddon)?,
        version: version(&header["version"])?,
        name: name.to_owned(),
        id,
        dir: dir.to_owned(),
    })
}

// Keep entire entries, including custom fields and references to packs outside
// our catalog. Never replace a damaged file with an empty array.
fn references(path: &Path) -> ApiResult<Vec<Value>> {
    let Some(value) = read_json(path)? else {
        return Ok(Vec::new());
    };
    let Value::Array(entries) = value else {
        return Err(ApiError::InvalidAddon);
    };
    let mut seen = HashSet::new();
    for entry in &entries {
        let id = uuid(&entry["pack_id"])?;
        if !seen.insert(id) {
            return Err(ApiError::InvalidAddon);
        }
    }
    Ok(entries)
}

fn visit_references(
    s: &Server,
    mut visit: impl FnMut(&Path, Kind, &str, &Value) -> ApiResult<()>,
) -> ApiResult<()> {
    let worlds = resolve(&s.data_dir(), "worlds")?;
    if !worlds.try_exists()? {
        return Ok(());
    }
    for (i, child) in fs::read_dir(worlds)?.enumerate() {
        if i >= MAX_WORLDS {
            return Err(ApiError::FileLimit);
        }
        let world = child?.path();
        if !metadata(&world)?.is_some_and(|m| m.is_dir()) {
            continue;
        }
        for kind in [Kind::Behavior, Kind::Resource] {
            for entry in references(&kind.order_file(&world))? {
                visit(&world, kind, &uuid(&entry["pack_id"])?, &entry)?;
            }
        }
    }
    Ok(())
}

struct Catalog {
    world: String,
    ready: bool,
    orders: [Vec<Value>; 2],
    packs: Vec<Pack>,
    occupied: usize,
    warnings: Vec<String>,
}

impl Catalog {
    fn load(s: &Server) -> ApiResult<Self> {
        bedrock(s)?;
        let root = s.data_dir();
        let exists = metadata(&root)?.is_some_and(|m| m.is_dir());
        let world = worlds::current(s)?;
        let levels = root.join("worlds");
        let ready = exists
            && metadata(&levels)?.is_some_and(|m| m.is_dir())
            && metadata(&levels.join(&world))?.is_some_and(|m| m.is_dir())
            && metadata(&levels.join(&world).join("level.dat"))?
                .is_some_and(|m| m.is_file() && m.len() > 0);
        let mut packs = Vec::new();
        let mut occupied = 0;
        let mut warnings = Vec::new();
        let mut ids = HashSet::new();
        let mut orders = [Vec::new(), Vec::new()];
        for kind in [Kind::Behavior, Kind::Resource] {
            if ready {
                orders[kind as usize] = references(&kind.order_file(&levels.join(&world)))?;
            }
            let base = root.join(kind.folder());
            if !exists || metadata(&base)?.is_none() {
                continue;
            }
            for child in fs::read_dir(base)? {
                occupied += 1;
                if occupied > MAX_PACKS {
                    return Err(ApiError::FileLimit);
                }
                let dir = child?.path();
                if !metadata(&dir)?.is_some_and(|m| m.is_dir()) {
                    continue;
                }
                match manifest(&dir) {
                    Ok(pack) if pack.kind == kind => {
                        if !ids.insert(pack.id.clone()) {
                            return Err(ApiError::FileConflict);
                        }
                        packs.push(pack);
                    }
                    Ok(_) | Err(ApiError::InvalidAddon) => {
                        warnings.push(format!(
                            "Manifesto ignorado em {}/{}.",
                            kind.folder(),
                            dir.file_name().unwrap_or_default().to_string_lossy()
                        ));
                    }
                    Err(err) => return Err(err),
                }
            }
        }
        packs.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
        Ok(Self {
            world,
            ready,
            orders,
            packs,
            occupied,
            warnings,
        })
    }

    // Reorder only matching slots. Unmanaged references retain their priority.
    fn active(&self, kind: Kind, entries: &[Value]) -> Vec<(usize, &Pack)> {
        entries
            .iter()
            .enumerate()
            .filter_map(|(index, item)| {
                let id = item["pack_id"].as_str()?;
                let pack = self
                    .packs
                    .iter()
                    .find(|p| p.kind == kind && id.eq_ignore_ascii_case(&p.id))?;
                Some((index, pack))
            })
            .collect()
    }

    fn response(self, query: &str) -> Json<Value> {
        let mut rows = Vec::new();
        for kind in [Kind::Behavior, Kind::Resource] {
            let active = self.active(kind, &self.orders[kind as usize]);
            for pack in self.packs.iter().filter(|p| p.kind == kind) {
                if !query.is_empty()
                    && !pack.id.contains(query)
                    && !pack.name.to_lowercase().contains(query)
                {
                    continue;
                }
                let position = active
                    .iter()
                    .position(|(_, p)| p.id == pack.id)
                    .map(|i| i + 1);
                let [a, b, c] = pack.version;
                rows.push(json!({"id":pack.id,"name":pack.name,"kind":kind,
                    "version":format!("{a}.{b}.{c}"),"enabled":position.is_some(),"position":position}));
            }
        }
        Json(json!({"world":self.world,"ready":self.ready,"packs":rows,"warnings":self.warnings}))
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Action {
    Enable,
    Disable,
    Up,
    Down,
    Archive,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Change {
    action: Action,
    kind: Kind,
    id: String,
    world: String,
}

fn change_pack(s: &Server, change: Change) -> ApiResult<()> {
    let mut catalog = Catalog::load(s)?;
    if change.world != catalog.world {
        return Err(ApiError::PendingVersion);
    }
    let pack = catalog
        .packs
        .iter()
        .find(|p| p.id == change.id && p.kind == change.kind)
        .ok_or(ApiError::FileMissing)?;
    if matches!(change.action, Action::Archive) {
        visit_references(s, |_, _, id, _| {
            if id == pack.id {
                Err(ApiError::AddonInUse)
            } else {
                Ok(())
            }
        })?;
        return archive(s, &pack.dir);
    }
    if !catalog.ready {
        return Err(ApiError::InvalidWorld);
    }
    let path = pack
        .kind
        .order_file(&s.data_dir().join("worlds").join(&catalog.world));
    let mut entries = std::mem::take(&mut catalog.orders[pack.kind as usize]);
    let active = catalog.active(pack.kind, &entries);
    let at = active.iter().position(|(_, p)| p.id == pack.id);
    match (change.action, at) {
        (Action::Enable, None) => entries.push(json!({"pack_id":pack.id,"version":pack.version})),
        (Action::Disable, Some(i)) => {
            entries.remove(active[i].0);
        }
        (Action::Up, Some(i)) if i > 0 => entries.swap(active[i].0, active[i - 1].0),
        (Action::Down, Some(i)) if i + 1 < active.len() => {
            entries.swap(active[i].0, active[i + 1].0)
        }
        _ => return Err(ApiError::FileConflict),
    }
    let mut file = NamedTempFile::new_in(&s.dir)?;
    serde_json::to_writer(&mut file, &entries).map_err(|_| ApiError::Internal)?;
    if file.as_file().metadata()?.len() > MAX_JSON {
        return Err(ApiError::FileLimit);
    }
    file.as_file().sync_all()?;
    if let Some(meta) = metadata(&path)? {
        file.as_file().set_permissions(meta.permissions())?;
        file.persist(path).map_err(|e| e.error)?;
    } else {
        publish(file, path)?;
    }
    Ok(())
}

fn inventory(s: &Server) -> ApiResult<Json<Value>> {
    Ok(Catalog::load(s)?.response(""))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Search {
    #[serde(default)]
    q: String,
}

pub async fn list(op: Operation, Query(search): Query<Search>) -> ApiResult<Json<Value>> {
    if search.q.len() > 256 {
        return Err(ApiError::Invalid);
    }
    let query = search.q.trim().to_lowercase();
    disk(op, false, move |s| Ok(Catalog::load(s)?.response(&query))).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Upload {
    name: String,
    confirmation: Option<String>,
}

pub(super) fn validate_upload(s: &Server, name: &str) -> ApiResult<()> {
    bedrock(s)?;
    if !valid_name(name) || !package::supported(name) {
        return Err(ApiError::InvalidAddon);
    }
    Ok(())
}

pub(super) fn install_file(
    s: &Server,
    file: File,
    confirmation: Option<&str>,
) -> ApiResult<Json<Value>> {
    package::install(s, file, confirmation)?;
    inventory(s)
}

pub async fn import(
    op: Operation,
    Query(input): Query<Upload>,
    body: Body,
) -> ApiResult<Json<Value>> {
    validate_upload(&op.server, &input.name)?;
    let temp = receive(&op.server, body, FILE_LIMIT).await?;
    disk(op, true, move |s| {
        install_file(s, temp.into_file(), input.confirmation.as_deref())
    })
    .await
}

pub async fn change(op: Operation, Json(change): Json<Change>) -> ApiResult<Json<Value>> {
    bedrock(&op.server)?;
    disk(op, true, move |s| {
        change_pack(s, change)?;
        inventory(s)
    })
    .await
}
