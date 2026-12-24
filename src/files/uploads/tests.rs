use super::*;
use crate::{
    servers::{Edition, Spec},
    tests::{send, setup},
};
use axum::http::Request;
use std::io::Cursor;
use tower::ServiceExt;
use zip::{ZipWriter, write::SimpleFileOptions};

fn server(root: &Path) -> Server {
    servers::save(
        root,
        Spec {
            java: Default::default(),
            id: "one".into(),
            server_name: "One".into(),
            edition: Edition::Java,
            server_type: "PAPER".into(),
            minecraft_version: "LATEST".into(),
            port: "25565".into(),
            memory_mb: 1024,
            max_players: 10,
        },
        &Default::default(),
    )
    .unwrap()
}

#[test]
fn startup_cleanup_only_removes_reserved_regular_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("servers");
    fs::create_dir(&root).unwrap();
    let orphan = staging(&root).unwrap().into_temp_path().keep().unwrap();
    let neighbor = root.join(".upload-data");
    let short = root.join(format!("{PREFIX}a{SUFFIX}"));
    let punctuation = root.join(format!("{PREFIX}{}{SUFFIX}", "-".repeat(RANDOM_LEN)));
    let reserved = |token: &str| root.join(format!("{PREFIX}{}{SUFFIX}", token.repeat(RANDOM_LEN)));
    let folder = reserved("d");
    fs::create_dir(&folder).unwrap();
    let nested = folder.join(orphan.file_name().unwrap());
    let protected = dir.path().join("outside");
    let link = reserved("h");
    for file in [&neighbor, &short, &punctuation, &nested, &protected] {
        fs::write(file, b"keep").unwrap();
    }
    fs::hard_link(&protected, &link).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&protected, reserved("s")).unwrap();

    cleanup_orphans(&root).unwrap();
    assert!(!orphan.exists());
    for file in [&neighbor, &short, &punctuation, &nested, &protected, &link] {
        assert_eq!(fs::read(file).unwrap(), b"keep");
    }
    #[cfg(unix)]
    assert!(reserved("s").is_symlink());
}

#[test]
fn world_conflicts_are_rejected_before_receiving_chunks() {
    let dir = tempfile::tempdir().unwrap();
    let s = server(dir.path());
    s.ensure_world().unwrap();
    for suffix in ["", "_nether", "_the_end"] {
        let path = s.data_dir().join(format!("monotype mine{suffix}"));
        fs::create_dir(&path).unwrap();
        assert!(matches!(
            Target::new(&s, Kind::World, "monotype mine".into(), worlds::ZIP_LIMIT),
            Err(ApiError::FileConflict)
        ));
        fs::remove_dir(path).unwrap();
    }
}

#[test]
fn target_limits_paths_and_no_clobber() {
    let dir = tempfile::tempdir().unwrap();
    let s = server(dir.path());
    for (kind, name, size) in [
        (Kind::File, "docs/a.txt", FILE_LIMIT),
        (Kind::File, "packs/a.ZIP", batch::MAX_BYTES),
        (Kind::Plugin, "plugin.jar", FILE_LIMIT),
        (Kind::World, "map", worlds::ZIP_LIMIT),
        (Kind::Modpack, "a.mrpack", modpacks::LIMIT),
    ] {
        assert!(matches!(
            Target::new(&s, kind, name.into(), size + 1),
            Err(ApiError::FileLimit)
        ));
    }
    for (kind, name) in [
        (Kind::World, "monotype mine"),
        (Kind::Modpack, "test.mrpack"),
        (Kind::File, "mods.zip"),
    ] {
        assert!(Target::new(&s, kind, name.into(), 563 * 1024 * 1024).is_ok());
    }
    for (kind, name) in [
        (Kind::File, "../bad"),
        (Kind::File, "eula.txt"),
        (Kind::File, "world/log"),
        (Kind::File, "other/Level.dat"),
        (Kind::Addon, "test.mcpack"),
        (Kind::Plugin, "plugin.txt"),
        (Kind::Mod, "mod.jar"),
        (Kind::World, "a/b"),
    ] {
        assert!(Target::new(&s, kind, name.into(), 1).is_err());
    }

    let path = "docs/config/a.txt";
    let target = || {
        let Target::File(name) = Target::new(&s, Kind::File, path.into(), 2).unwrap() else {
            panic!()
        };
        name
    };
    let mut temp = NamedTempFile::new_in(dir.path()).unwrap();
    temp.write_all(b"ok").unwrap();
    let _ = publish_file(&s, target(), temp).unwrap();
    assert!(matches!(
        publish_file(&s, target(), NamedTempFile::new_in(dir.path()).unwrap()),
        Err(ApiError::FileConflict)
    ));
    assert_eq!(fs::read(s.data_dir().join(path)).unwrap(), b"ok");
}

#[tokio::test]
async fn resume_and_finish_publish_only_the_complete_verified_modpack() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("servers");
    fs::create_dir(&root).unwrap();
    let s = server(&root);
    let db = crate::db::open(&dir.path().join("test.db")).await.unwrap();
    let state = crate::app_state(root, db).await.unwrap();
    let app = crate::router(state.clone());
    let auth = setup(&app).await;
    let url = "/servers/one/uploads";

    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file("modrinth.index.json", SimpleFileOptions::default())
        .unwrap();
    let index = json!({
        "name":"Test","versionId":"1.0","formatVersion":1,"game":"minecraft",
        "dependencies":{"minecraft":"1.21.4","fabric-loader":"0.16.10"},"files":[]
    });
    zip.write_all(index.to_string().as_bytes()).unwrap();
    let bytes = zip.finish().unwrap().into_inner();
    let start = json!({"action":"start","kind":"modpack","name":"one.mrpack","size":bytes.len()});
    let res = send(&app, "POST", url, start.clone(), &auth).await;
    assert_eq!(res.status(), 200);
    let data: Value =
        serde_json::from_slice(&to_bytes(res.into_body(), 1024).await.unwrap()).unwrap();
    let id = data["id"].as_str().unwrap();
    {
        let mut headers = HeaderMap::new();
        headers.insert(header::COOKIE, auth.parse().unwrap());
        let mut user = auth::authenticated_user(&state, &headers).await.unwrap();
        let current = servers::get(&user, &state, "one").await.unwrap();
        let mut active = state.uploads.active.lock().await;
        // Same server ID, different instance (e.g. a changed profile).
        assert!(matches!(
            lookup(&mut active, id, &user, &s),
            Err(ApiError::FileMissing)
        ));
        user.id += 1;
        assert!(matches!(
            lookup(&mut active, id, &user, &current),
            Err(ApiError::FileMissing)
        ));
    }
    let action = |action: &str| json!({"action":action, "id":id});
    let put = |offset: usize, data: Vec<u8>| {
        let request = Request::put(format!("{url}?id={id}&offset={offset}"))
            .header("host", "minepanel-8092.localhost:8092")
            .header("origin", "http://minepanel-8092.localhost:8092")
            .header("cookie", &auth)
            .body(Body::from(data))
            .unwrap();
        app.clone().oneshot(request)
    };
    assert_eq!(
        put(0, vec![0; CHUNK_LIMIT + 1]).await.unwrap().status(),
        413
    );
    assert_eq!(put(0, bytes[..10].to_vec()).await.unwrap().status(), 200);
    assert_eq!(put(0, bytes[..10].to_vec()).await.unwrap().status(), 409);
    assert_eq!(put(10, bytes.clone()).await.unwrap().status(), 413);
    assert_eq!(
        send(&app, "POST", url, action("finish"), &auth)
            .await
            .status(),
        409
    );
    let res = send(&app, "POST", url, action("status"), &auth).await;
    let data: Value =
        serde_json::from_slice(&to_bytes(res.into_body(), 1024).await.unwrap()).unwrap();
    assert_eq!(data["offset"], 10);
    let dest = s.dir.join(format!(
        "pack-{}.mrpack",
        hex::encode(Sha256::digest(&bytes))
    ));
    assert!(!dest.exists());
    assert_eq!(put(10, bytes[10..].to_vec()).await.unwrap().status(), 200);
    assert_eq!(
        send(&app, "POST", url, action("finish"), &auth)
            .await
            .status(),
        200
    );
    assert_eq!(
        send(&app, "POST", url, action("finish"), &auth)
            .await
            .status(),
        404
    );
    let status = send(&app, "POST", url, action("status"), &auth).await;
    let receipt: Value =
        serde_json::from_slice(&to_bytes(status.into_body(), 1024).await.unwrap()).unwrap();
    assert_eq!(
        receipt,
        json!({"id":id,"finished":true,"offset":bytes.len()})
    );
    assert_eq!(fs::read(dest).unwrap(), bytes);

    for expected in [200, 200, 200, 429] {
        assert_eq!(
            send(&app, "POST", url, start.clone(), &auth).await.status(),
            expected
        );
    }
    {
        let mut active = state.uploads.active.lock().await;
        let expired = Instant::now() + IDLE_LIMIT;
        let paths: Vec<_> = active.values().map(|u| u.temp.path().to_owned()).collect();
        active.retain(|_, u| u.live(expired));
        assert!(paths.iter().all(|p| !p.exists()));
    }
    assert_eq!(send(&app, "POST", url, start, &auth).await.status(), 200);
    assert_eq!(state.uploads.active.lock().await.len(), 1);
}
