use super::*;
use std::collections::{BTreeMap, HashMap};
use zip::unstable::read::ZipIterable;

#[cfg(test)]
mod tests;

enum Node {
    File,
    Directory,
    ImplicitDirectory,
}

// Charge each output path once. A directory record may follow its children.
fn reserve(
    nodes: &mut HashMap<String, Node>,
    name: &str,
    directory: bool,
    limit: usize,
) -> ApiResult<()> {
    let kind = if directory {
        Node::Directory
    } else {
        Node::File
    };
    match nodes.insert(name.to_owned(), kind) {
        None => {}
        Some(Node::ImplicitDirectory) if directory => {}
        _ => return Err(ApiError::InvalidArchive),
    }
    let mut current = name;
    while let Some((parent, _)) = current.rsplit_once('/') {
        match nodes.get(parent) {
            Some(Node::File) => return Err(ApiError::InvalidArchive),
            Some(_) => break,
            None => {
                nodes.insert(parent.to_owned(), Node::ImplicitDirectory);
                current = parent;
            }
        }
    }
    if nodes.len() > limit {
        return Err(ApiError::FileLimit);
    }
    Ok(())
}

/// Remaining budget across all archives in one operation, including nested packs.
pub(super) struct ZipBudget {
    pub entries: usize,
    pub bytes: u64,
}

impl ZipBudget {
    /// Only extract into an empty, private staging directory owned by the caller.
    pub fn extract(&mut self, file: File, stage: &Path) -> ApiResult<()> {
        let invalid = |_| ApiError::InvalidArchive;
        // Read only the footer before checking the count. Never build an index
        // of untrusted file names, comments and extra fields with ZipArchive.
        let mut zip = ZipIterable::try_new(&file, Default::default())
            .map_err(invalid)?
            .enforce_header_consistency(true);
        if zip.len() > self.entries {
            return Err(ApiError::FileLimit);
        }
        let mut nodes = HashMap::new();
        let mut ranges = BTreeMap::new();
        let mut directory_start = None;
        let mut files = zip
            .files_with_cloned_reader(Default::default())
            .map_err(invalid)?;
        while let Some(item) = files.next() {
            let mut entry = item.map_err(invalid)?;
            if entry.is_symlink() || entry.encrypted() || entry.enclosed_name().is_none() {
                return Err(ApiError::InvalidArchive);
            }
            // The iterator yields central-directory order. Check disjoint
            // local headers and payloads before decompressing each entry.
            let start = entry.header_start();
            let end = entry
                .data_start()
                .and_then(|offset| offset.checked_add(entry.compressed_size()))
                .ok_or(ApiError::InvalidArchive)?;
            if end > *directory_start.get_or_insert(entry.central_header_start())
                || ranges
                    .range(..end)
                    .next_back()
                    .is_some_and(|(_, &prev)| prev > start)
            {
                return Err(ApiError::InvalidArchive);
            }
            ranges.insert(start, end);
            let raw = entry.name().map_err(invalid)?;
            let name = raw.strip_suffix('/').unwrap_or(&raw);
            validate(name).map_err(|_| ApiError::InvalidArchive)?;
            reserve(&mut nodes, name, entry.is_dir(), self.entries)?;
            let path = stage.join(name);
            if entry.is_dir() {
                if entry.size() != 0 {
                    return Err(ApiError::InvalidArchive);
                }
                fs::create_dir_all(path)?;
                continue;
            }
            let size = entry.size();
            if size > self.bytes {
                return Err(ApiError::FileLimit);
            }
            fs::create_dir_all(path.parent().ok_or(ApiError::InvalidArchive)?)?;
            let mut out = File::create_new(path)?;
            let count = io::copy(&mut entry.by_ref().take(size.saturating_add(1)), &mut out)
                .map_err(|_| ApiError::InvalidArchive)?;
            if count != entry.size() {
                return Err(ApiError::InvalidArchive);
            }
            self.bytes -= count;
        }
        self.entries -= nodes.len();
        Ok(())
    }
}
