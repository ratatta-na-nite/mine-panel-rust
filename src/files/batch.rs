use super::*;
use std::{collections::HashSet, io::Write};
use zip::{ZipWriter, write::SimpleFileOptions};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
enum Action {
    Move,
    Copy,
    Compress,
    Extract,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Batch {
    action: Action,
    paths: Vec<String>,
    destination: String,
}

pub async fn change(op: Operation, Json(batch): Json<Batch>) -> ApiResult<Json<Value>> {
    disk(op, true, move |s| {
        apply(s, batch)?;
        Ok(Json(json!({"ok":true})))
    })
    .await
}

pub(super) const MAX_BYTES: u64 = 1024 * 1024 * 1024;

fn budget() -> ZipBudget {
    ZipBudget {
        entries: 10_000,
        bytes: MAX_BYTES,
    }
}

fn join(parent: &str, name: &str) -> String {
    if parent.is_empty() {
        name.to_owned()
    } else {
        format!("{parent}/{name}")
    }
}

fn stem(name: &str) -> ApiResult<&str> {
    name.rsplit_once('.')
        .filter(|(stem, ext)| ext.eq_ignore_ascii_case("zip") && valid_name(stem))
        .map(|(stem, _)| stem)
        .ok_or(ApiError::InvalidArchive)
}

fn vacant(s: &Server, path: &str) -> ApiResult<PathBuf> {
    let target = writable(s, path)?;
    if metadata(&target)?.is_some() {
        return Err(ApiError::FileConflict);
    }
    Ok(target)
}

// Walk only ordinary files and directories. Validate each leaf before joining it
// so a backslash in a Unix filename can never become a separator on Windows.
fn walk(
    path: &Path,
    name: &str,
    left: &mut ZipBudget,
    visit: &mut impl FnMut(&Path, &str, &Metadata) -> ApiResult<()>,
) -> ApiResult<()> {
    validate(name)?;
    let meta = metadata(path)?.ok_or(ApiError::FileMissing)?;
    left.entries = left.entries.checked_sub(1).ok_or(ApiError::FileLimit)?;
    if meta.is_file() {
        left.bytes = left
            .bytes
            .checked_sub(meta.len())
            .ok_or(ApiError::FileLimit)?;
    }
    visit(path, name, &meta)?;
    if meta.is_dir() {
        for item in fs::read_dir(path)? {
            let item = item?;
            let leaf = item
                .file_name()
                .into_string()
                .map_err(|_| ApiError::Invalid)?;
            walk(&item.path(), &join(name, &leaf), left, visit)?;
        }
    }
    Ok(())
}

fn transfer(path: &Path, size: u64, sink: &mut impl Write) -> ApiResult<()> {
    if io::copy(&mut File::open(path)?.take(size + 1), sink)? != size {
        return Err(ApiError::FileConflict);
    }
    Ok(())
}

fn compress(s: &Server, items: &[(PathBuf, &str)], destination: &str) -> ApiResult<()> {
    stem(destination.rsplit('/').next().ok_or(ApiError::Invalid)?)?;
    let target = vacant(s, destination)?;
    let mut stage = NamedTempFile::new_in(&s.dir)?;
    let mut zip = ZipWriter::new(stage.as_file_mut());
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut left = budget();
    for (path, name) in items {
        walk(path, name, &mut left, &mut |file, relative, meta| {
            if meta.is_dir() {
                zip.add_directory(format!("{relative}/"), options)
                    .map_err(|_| ApiError::InvalidArchive)?;
            } else {
                zip.start_file(relative, options)
                    .map_err(|_| ApiError::InvalidArchive)?;
                transfer(file, meta.len(), &mut zip)?;
            }
            Ok(())
        })?;
    }
    if zip
        .finish()
        .map_err(|_| ApiError::InvalidArchive)?
        .metadata()?
        .len()
        > MAX_BYTES
    {
        return Err(ApiError::FileLimit);
    }
    publish(stage, target)
}

fn apply(s: &Server, batch: Batch) -> ApiResult<()> {
    let Batch {
        action,
        paths,
        destination,
    } = batch;
    if paths.is_empty() || paths.len() > 100 {
        return Err(ApiError::Invalid);
    }
    let mut items = Vec::new();
    let mut names = HashSet::new();
    let parent = Path::new(&paths[0]).parent();
    let dest = destination.to_lowercase();
    for path in &paths {
        let source = writable(s, path)?;
        let name = path.rsplit('/').next().ok_or(ApiError::Invalid)?;
        if Path::new(path).parent() != parent
            || !names.insert(name.to_lowercase())
            || Path::new(&dest).starts_with(path.to_lowercase())
        {
            return Err(ApiError::Invalid);
        }
        items.push((source, name));
    }
    if action == Action::Compress {
        return compress(s, &items, &destination);
    }

    // No changes under mc-data until every source and destination has passed
    // validation. For moves, the original files never enter temporary storage.
    let stage = tempfile::tempdir_in(&s.dir)?;
    let mut plan = Vec::new();
    let mut left = budget();
    let mut archives = budget();
    let mut compressed = MAX_BYTES;
    for (source, name) in items {
        let name = if action == Action::Extract {
            stem(name)?
        } else {
            name
        };
        let target = vacant(s, &join(&destination, name))?;
        let staged = stage.path().join(name);
        let tree = if action == Action::Extract {
            let meta = metadata(&source)?.ok_or(ApiError::FileMissing)?;
            if !meta.is_file() {
                return Err(ApiError::InvalidArchive);
            }
            compressed = compressed
                .checked_sub(meta.len())
                .ok_or(ApiError::FileLimit)?;
            fs::create_dir(&staged)?;
            archives.extract(File::open(&source)?, &staged)?;
            &staged
        } else {
            &source
        };
        walk(tree, name, &mut left, &mut |file, relative, meta| {
            let result = join(&destination, relative);
            validate(&result)?;
            // A nested folder promoted to the root must not sidestep world import.
            if world_marker(s, &result) {
                return Err(ApiError::Protected);
            }
            if action == Action::Copy {
                let output = stage.path().join(relative);
                if meta.is_dir() {
                    fs::create_dir(output)?;
                } else {
                    transfer(file, meta.len(), &mut File::create_new(output)?)?;
                }
            }
            Ok(())
        })?;
        plan.push((
            if action == Action::Move {
                source
            } else {
                staged
            },
            target,
        ));
    }
    move_all(&plan)
}
