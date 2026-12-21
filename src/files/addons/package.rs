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

pub(super) fn install(s: &Server, input: File) -> ApiResult<()> {
    let catalog = Catalog::load(s)?;
    let work = tempfile::tempdir_in(&s.dir)?;
    let mut budget = ZipBudget {
        entries: 10_000,
        bytes: 256 * 1024 * 1024,
    };
    let mut packs = Vec::new();
    collect(
        input,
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
    ensure_unused(s, &ids)?;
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
