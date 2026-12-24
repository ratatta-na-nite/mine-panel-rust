use super::*;
use zip::{ZipWriter, write::SimpleFileOptions};

pub(super) const ZIP_LIMIT: u64 = PACKAGE_LIMIT;
const MAX_BYTES: u64 = 4 * 1024 * 1024 * 1024;
const MAX_ENTRIES: usize = 50000;
const DIMENSIONS: [&str; 2] = ["_nether", "_the_end"];

impl From<zip::result::ZipError> for ApiError {
    fn from(_: zip::result::ZipError) -> Self {
        Self::InvalidWorld
    }
}

fn parts(s: &Server, name: &str) -> Vec<String> {
    let mut names = vec![name.to_owned()];
    if s.spec.server_type == "PAPER" {
        names.extend(DIMENSIONS.map(|suffix| format!("{name}{suffix}")));
    }
    names
}

pub(super) fn ensure_free(s: &Server, name: &str) -> ApiResult<()> {
    let base = root(s)?;
    for item in parts(s, name) {
        if metadata(&base.join(item))?.is_some() {
            return Err(ApiError::FileConflict);
        }
    }
    Ok(())
}

fn existing(s: &Server, name: &str) -> ApiResult<Vec<String>> {
    let base = root(s)?;
    if !generated(&base.join(name))? {
        return Err(ApiError::InvalidWorld);
    }
    let mut dirs = Vec::new();
    for item in parts(s, name) {
        if let Some(meta) = metadata(&base.join(&item))? {
            if !meta.is_dir() {
                return Err(ApiError::InvalidWorld);
            }
            dirs.push(item);
        }
    }
    Ok(dirs)
}

// Paper can store the Nether and End in sibling directories. Keep them together.
pub(super) fn archive_world(s: &Server, name: &str) -> ApiResult<()> {
    let base = root(s)?;
    let dirs = existing(s, name)?;
    // Keep this folder even if moving a dimension or rolling back fails.
    let trash = tempfile::Builder::new()
        .prefix(".trash-")
        .tempdir_in(&s.dir)?
        .keep();
    let paths: Vec<_> = dirs.iter().map(|d| (base.join(d), trash.join(d))).collect();
    move_all(&paths)
}

pub(super) fn unpack(s: &Server, name: &str, file: File) -> ApiResult<()> {
    ensure_free(s, name)?;
    let temp = tempfile::tempdir_in(&s.dir)?;
    let stage = temp.path().join("world");
    fs::create_dir(&stage)?;
    ZipBudget {
        entries: MAX_ENTRIES,
        bytes: MAX_BYTES,
    }
    .extract(file, &stage)
    .map_err(|error| match error {
        ApiError::InvalidArchive => ApiError::InvalidWorld,
        other => other,
    })?;
    let base = root(s)?;
    let mut paths = Vec::new();
    if generated(&stage)? {
        paths.push((stage, base.join(name)));
    } else {
        let entries = fs::read_dir(&stage)?.collect::<Result<Vec<_>, _>>()?;
        let mut candidates = Vec::new();
        for entry in &entries {
            let folder = entry
                .file_name()
                .into_string()
                .map_err(|_| ApiError::InvalidWorld)?;
            if !DIMENSIONS.iter().any(|suffix| folder.ends_with(suffix))
                && generated(&entry.path())?
            {
                candidates.push(folder);
            }
        }
        let [original] = candidates.as_slice() else {
            return Err(ApiError::InvalidWorld);
        };
        for (src, dest) in parts(s, original).iter().zip(parts(s, name)) {
            let path = stage.join(src);
            if path.is_dir() {
                paths.push((path, base.join(dest)));
            }
        }
        if paths.len() != entries.len() {
            return Err(ApiError::InvalidWorld);
        }
    }
    let bedrock = s.spec.edition == Edition::Bedrock;
    if paths[0].0.join("db").is_dir() != bedrock {
        return Err(ApiError::InvalidWorld);
    }
    s.ensure_world()?;
    if bedrock && !base.exists() {
        fs::create_dir(&base)?;
    }
    ensure_free(s, name)?;
    move_all(&paths)
}

pub(super) fn pack(s: &Server, name: &str) -> ApiResult<File> {
    write_zip(s, name, tempfile::tempfile_in(&s.dir)?)
}

pub(super) fn write_zip(s: &Server, name: &str, output: File) -> ApiResult<File> {
    let base = root(s)?;
    let dirs = existing(s, name)?;
    let mut pending = Vec::new();
    for dir in &dirs {
        let prefix = if dirs.len() == 1 {
            String::new()
        } else {
            format!("{dir}/")
        };
        pending.push((base.join(dir), prefix));
    }
    let mut zip = ZipWriter::new(output);
    let opt = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut remaining = MAX_BYTES;
    let mut count = if dirs.len() > 1 { dirs.len() } else { 0 };
    while let Some((dir, prefix)) = pending.pop() {
        if !prefix.is_empty() {
            zip.add_directory(&prefix, opt)?;
        }
        for item in fs::read_dir(dir)? {
            let item = item?;
            count += 1;
            if count > MAX_ENTRIES {
                return Err(ApiError::FileLimit);
            }
            let leaf = item
                .file_name()
                .into_string()
                .map_err(|_| ApiError::InvalidWorld)?;
            let path = format!("{prefix}{leaf}");
            validate(&path)?;
            let meta = metadata(&item.path())?.ok_or(ApiError::FileMissing)?;
            if meta.is_dir() {
                pending.push((item.path(), format!("{path}/")));
            } else {
                if meta.len() > remaining {
                    return Err(ApiError::FileLimit);
                }
                zip.start_file(path, opt.large_file(meta.len() >= u32::MAX as u64))?;
                let n = io::copy(&mut File::open(item.path())?.take(remaining + 1), &mut zip)?;
                remaining = remaining.checked_sub(n).ok_or(ApiError::FileLimit)?;
            }
        }
    }
    let mut file = zip.finish()?;
    if file.metadata()?.len() > ZIP_LIMIT {
        return Err(ApiError::FileLimit);
    }
    file.rewind()?;
    Ok(file)
}
