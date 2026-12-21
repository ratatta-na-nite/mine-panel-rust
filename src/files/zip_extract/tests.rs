use super::*;
use std::io::Write;
use zip::{ZipWriter, write::SimpleFileOptions};

fn archive(names: &[&str]) -> File {
    let mut zip = ZipWriter::new(tempfile::tempfile().unwrap());
    let options = SimpleFileOptions::default();
    for &name in names {
        if name.ends_with('/') {
            zip.add_directory(name, options).unwrap();
        } else {
            zip.start_file(name, options).unwrap();
            zip.write_all(b"abc").unwrap();
        }
    }
    zip.finish().unwrap()
}

#[test]
fn nested_and_shared_directories_count_once_across_each_extraction() {
    let mut budget = ZipBudget {
        entries: 6,
        bytes: 9,
    };
    let first = tempfile::tempdir().unwrap();
    budget
        .extract(archive(&["a/b/one", "a/b/two", "a/"]), first.path())
        .unwrap();
    assert_eq!((budget.entries, budget.bytes), (2, 3));
    assert_eq!(fs::read(first.path().join("a/b/one")).unwrap(), b"abc");
    let second = tempfile::tempdir().unwrap();
    budget
        .extract(archive(&["a/", "a/three"]), second.path())
        .unwrap();
    assert_eq!((budget.entries, budget.bytes), (0, 0));
}

#[test]
fn cumulative_limits_stop_before_creating_extra_files_or_parents() {
    for (entries, bytes, names) in [
        (2, 9, vec!["one", "two"]),
        (3, 6, vec!["a/b/leaf"]),
        (3, 5, vec!["a/leaf"]),
    ] {
        let mut budget = ZipBudget { entries, bytes };
        let first = tempfile::tempdir().unwrap();
        budget.extract(archive(&["item"]), first.path()).unwrap();
        let next = tempfile::tempdir().unwrap();
        assert!(matches!(
            budget.extract(archive(&names), next.path()),
            Err(ApiError::FileLimit)
        ));
        assert_eq!(next.path().read_dir().unwrap().count(), 0);
    }
}

#[test]
fn inconsistent_headers_links_and_conflicting_names_are_rejected() {
    let mut mismatch = archive(&["item.txt"]);
    mismatch.rewind().unwrap();
    let mut data = Vec::new();
    mismatch.read_to_end(&mut data).unwrap();
    let name = data
        .windows(8)
        .position(|bytes| bytes == b"item.txt")
        .unwrap();
    data[name] = b'x';
    mismatch.rewind().unwrap();
    mismatch.write_all(&data).unwrap();
    let mut link = ZipWriter::new(tempfile::tempfile().unwrap());
    link.add_symlink("link", "../outside", SimpleFileOptions::default())
        .unwrap();
    for input in [
        mismatch,
        link.finish().unwrap(),
        archive(&["file", "file/child"]),
        archive(&["a/b", "a"]),
        archive(&["../outside"]),
        tempfile::tempfile().unwrap(),
    ] {
        let stage = tempfile::tempdir().unwrap();
        let mut budget = ZipBudget {
            entries: 10,
            bytes: 64,
        };
        assert!(matches!(
            budget.extract(input, stage.path()),
            Err(ApiError::InvalidArchive)
        ));
    }
}
