use super::*;

const MAX_IMPORT: usize = 64;

pub(super) fn supported(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, extension)| {
        matches!(
            extension.to_ascii_lowercase().as_str(),
            "mcpack" | "mcaddon" | "zip"
        )
    })
}

// The outer bundle may contain directories with manifests or individual pack
// archives. Each nested archive gets a separate, empty staging folder.
fn collect(
    input: File,
    stage: &Path,
    nested: bool,
    budget: &mut ZipBudget,
    packs: &mut Vec<Pack>,
) -> ApiResult<()> {
    fs::create_dir(stage)?;
    budget.extract(input, stage).map_err(|err| match err {
        ApiError::InvalidArchive => ApiError::InvalidAddon,
        other => other,
    })?;
    let before = packs.len();
    let mut pending = vec![stage.to_owned()];
    while let Some(dir) = pending.pop() {
        if dir.join("manifest.json").try_exists()? {
            if packs.len() >= MAX_IMPORT {
                return Err(ApiError::FileLimit);
            }
            packs.push(manifest(&dir)?);
            continue;
        }
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                pending.push(entry.path());
            } else if entry.file_name().to_str().is_some_and(supported) {
                if nested {
                    return Err(ApiError::InvalidAddon);
                }
                let next = stage.with_file_name(format!("part-{}", packs.len()));
                collect(File::open(entry.path())?, &next, true, budget, packs)?;
            }
        }
    }
    if packs.len() == before {
        return Err(ApiError::InvalidAddon);
    }
    Ok(())
}

// Installing a missing UUID can immediately enable code. Bind explicit
// consent to the exact bytes, server and current world-to-pack references.
fn confirm_references(
    s: &Server,
    packs: &[Pack],
    mut input: File,
    confirmation: Option<&str>,
) -> ApiResult<()> {
    let mut affected = std::collections::BTreeMap::<String, Vec<String>>::new();
    visit_references(s, |world, kind, id, entry| {
        let Some(pack) = packs.iter().find(|p| p.id == id) else {
            return Ok(());
        };
        if kind != pack.kind || version(&entry["version"]).ok() != Some(pack.version) {
            return Err(ApiError::AddonMismatch);
        }
        let name = world
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or(ApiError::InvalidWorld)?;
        if name.chars().any(char::is_control) {
            return Err(ApiError::InvalidWorld);
        }
        affected
            .entry(name.to_owned())
            .or_default()
            .push(id.to_owned());
        Ok(())
    })?;
    if affected.is_empty() {
        return Ok(());
    }
    input.rewind()?;
    let mut hash = digest_io::IoWrapper(Sha256::new());
    serde_json::to_writer(&mut hash, &(&s.key, &affected)).map_err(|_| ApiError::Internal)?;
    io::copy(&mut input, &mut hash)?;
    let token = hex::encode(hash.0.finalize());
    if confirmation != Some(token.as_str()) {
        return Err(ApiError::AddonConfirmation {
            worlds: affected.into_keys().collect(),
            token,
        });
    }
    Ok(())
}

pub(super) fn install(s: &Server, input: File, confirmation: Option<&str>) -> ApiResult<()> {
    let catalog = Catalog::load(s)?;
    let work = tempfile::tempdir_in(&s.dir)?;
    let mut budget = ZipBudget {
        entries: 10_000,
        bytes: 256 * 1024 * 1024,
    };
    let mut packs = Vec::new();
    collect(
        input.try_clone()?,
        &work.path().join("bundle"),
        false,
        &mut budget,
        &mut packs,
    )?;
    if catalog.occupied + packs.len() > MAX_PACKS {
        return Err(ApiError::FileLimit);
    }
    // Reject every collision before publishing any part of a bundle.
    let mut ids = HashSet::new();
    for pack in &packs {
        if !ids.insert(pack.id.as_str()) || catalog.packs.iter().any(|p| p.id == pack.id) {
            return Err(ApiError::FileConflict);
        }
    }
    s.ensure_world()?;
    confirm_references(s, &packs, input, confirmation)?;
    let mut paths = Vec::new();
    for pack in packs {
        let base = resolve(&s.data_dir(), pack.kind.folder())?;
        if !base.try_exists()? {
            fs::create_dir(&base)?;
        }
        let to = resolve(&base, &pack.id)?;
        if to.try_exists()? {
            return Err(ApiError::FileConflict);
        }
        paths.push((pack.dir, to));
    }
    move_all(&paths)
}
