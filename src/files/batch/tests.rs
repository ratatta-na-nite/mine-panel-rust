use super::*;
use crate::servers::{Edition, Spec, save};

fn sample(dir: &Path) -> Server {
    let s = save(
        dir,
        Spec {
            java: Default::default(),
            id: "example".into(),
            server_name: "Test".into(),
            edition: Edition::Java,
            server_type: "VANILLA".into(),
            minecraft_version: "LATEST".into(),
            port: "25565".into(),
            memory_mb: 1024,
            max_players: 10,
        },
        &Default::default(),
    )
    .unwrap();
    s.ensure_world().unwrap();
    s
}

fn run(s: &Server, action: Action, paths: &[&str], destination: &str) -> ApiResult<()> {
    apply(
        s,
        Batch {
            action,
            paths: paths.iter().map(|p| p.to_string()).collect(),
            destination: destination.into(),
        },
    )
}

fn make_zip(path: &Path, name: &str) {
    let mut zip = ZipWriter::new(File::create_new(path).unwrap());
    zip.start_file(name, SimpleFileOptions::default()).unwrap();
    zip.write_all(b"test").unwrap();
    zip.finish().unwrap();
}

#[test]
fn late_name_collision_restores_the_original_items() {
    let folder = tempfile::tempdir().unwrap();
    let first = folder.path().join("first");
    let second = folder.path().join("second");
    let target = folder.path().join("target");
    fs::write(&first, b"one").unwrap();
    fs::write(&second, b"two").unwrap();
    assert!(matches!(
        move_all(&[
            (first.clone(), target.clone()),
            (second.clone(), target.clone())
        ]),
        Err(ApiError::FileConflict)
    ));
    assert!(!target.exists());
    assert_eq!(fs::read(first).unwrap(), b"one");
    assert_eq!(fs::read(second).unwrap(), b"two");
}

#[test]
fn batch_preserves_files_and_empty_directories() {
    let dir = tempfile::tempdir().unwrap();
    let s = sample(dir.path());
    let root = s.data_dir();
    fs::create_dir_all(root.join("config/empty")).unwrap();
    fs::create_dir(root.join("copy")).unwrap();
    fs::create_dir(root.join("moved")).unwrap();
    fs::write(root.join("config/settings.yml"), b"foo").unwrap();
    fs::write(root.join("list.txt"), b"bar").unwrap();
    run(&s, Action::Copy, &["config", "list.txt"], "copy").unwrap();
    run(&s, Action::Move, &["copy/config", "copy/list.txt"], "moved").unwrap();
    assert_eq!(fs::read_dir(root.join("copy")).unwrap().count(), 0);
    run(
        &s,
        Action::Compress,
        &["moved/config", "moved/list.txt"],
        "bundle.zip",
    )
    .unwrap();
    make_zip(&root.join("auxiliary.ZIP"), "data.txt");
    run(&s, Action::Extract, &["bundle.zip", "auxiliary.ZIP"], "").unwrap();
    for base in [root.clone(), root.join("moved"), root.join("bundle")] {
        assert_eq!(fs::read(base.join("config/settings.yml")).unwrap(), b"foo");
        assert_eq!(fs::read(base.join("list.txt")).unwrap(), b"bar");
        assert!(base.join("config/empty").is_dir());
    }
    assert_eq!(fs::read(root.join("auxiliary/data.txt")).unwrap(), b"test");
}

#[test]
fn conflict_and_bad_archive_leave_all_sources_and_destinations_intact() {
    let dir = tempfile::tempdir().unwrap();
    let s = sample(dir.path());
    let root = s.data_dir();
    fs::create_dir(root.join("target")).unwrap();
    fs::write(root.join("a"), b"one").unwrap();
    fs::write(root.join("b"), b"two").unwrap();
    fs::write(root.join("target/b"), b"original").unwrap();
    for action in [Action::Move, Action::Copy] {
        assert!(matches!(
            run(&s, action, &["a", "b"], "target"),
            Err(ApiError::FileConflict)
        ));
        assert!(root.join("a").exists());
        assert!(!root.join("target/a").exists());
        assert_eq!(fs::read(root.join("target/b")).unwrap(), b"original");
    }
    make_zip(&root.join("good.zip"), "file");
    make_zip(&root.join("bad.zip"), "../outside");
    assert!(run(&s, Action::Extract, &["good.zip", "bad.zip"], "target").is_err());
    assert!(run(&s, Action::Compress, &["a"], "good.zip").is_err());
    assert_eq!(fs::read_dir(root.join("target")).unwrap().count(), 1);
    assert!(!root.join("outside").exists());
}

#[test]
fn recursive_paths_links_and_protected_worlds_are_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let s = sample(dir.path());
    let root = s.data_dir();
    fs::create_dir_all(root.join("src/nested")).unwrap();
    fs::write(root.join("src/nested/level.dat"), b"world").unwrap();
    fs::create_dir(root.join("world")).unwrap();
    fs::write(root.join("eula.txt"), b"example").unwrap();
    make_zip(&root.join("map.zip"), "level.dat");
    assert!(run(&s, Action::Copy, &["src"], "src/nested").is_err());
    assert!(run(&s, Action::Move, &["src/nested"], "").is_err());
    assert!(run(&s, Action::Compress, &["src"], "src/archive.zip").is_err());
    assert!(run(&s, Action::Compress, &["eula.txt"], "archive.zip").is_err());
    assert!(run(&s, Action::Extract, &["map.zip"], "").is_err());
    assert!(run(&s, Action::Copy, &["src"], "world").is_err());
    assert!(run(&s, Action::Copy, &["src"], "..").is_err());
    assert!(run(&s, Action::Move, &["src", "src/nested"], "world").is_err());
    assert!(run(&s, Action::Move, &[], "src").is_err());
    assert!(run(&s, Action::Copy, &["map.zip"; 101], "src").is_err());
    assert!(root.join("src/nested/level.dat").is_file());
    assert!(!root.join("map").exists());
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&s.dir, root.join("src/linked")).unwrap();
        assert!(run(&s, Action::Compress, &["src"], "archive.zip").is_err());
        assert!(!root.join("archive.zip").exists());
    }
}

#[test]
fn tree_budget_limits_bytes_and_entry_count_across_paths() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("test");
    fs::write(&file, b"123").unwrap();
    let mut visit = |_: &Path, _: &str, _: &Metadata| Ok(());
    for mut left in [
        ZipBudget {
            entries: 2,
            bytes: 5,
        },
        ZipBudget {
            entries: 1,
            bytes: 6,
        },
    ] {
        walk(&file, "a", &mut left, &mut visit).unwrap();
        assert!(matches!(
            walk(&file, "b", &mut left, &mut visit),
            Err(ApiError::FileLimit)
        ));
    }
}
