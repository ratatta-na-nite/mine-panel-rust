use super::*;
use serde_json::Value;

fn settings(server: &Value) -> Value {
    json!({
        "configRevision":server["configRevision"], "port":server["port"],
        "serverName":"Mundo azul", "memoryMb":3072, "maxPlayers":server["maxPlayers"],
        "game":{"difficulty":"hard","gameMode":"creative","playerIdleTimeout":0}
    })
}

#[tokio::test]
async fn settings_cannot_add_aikar_to_a_server_using_zgc() {
    let (_dir, _db, app) = test_app().await;
    let admin = setup(&app).await;
    let mut data = spec("zgc", "25672", "JAVA");
    data["java"] = json!({"version":25,"jvmFlags":"-XX:+UseZGC"});
    expect_status(&app, "POST", "/servers", data, &admin, 201).await;
    let path = "/servers/zgc";
    let original = get_json(&app, path, &admin).await;
    let mut edit = settings(&original);
    edit["game"]["useAikarFlags"] = json!(true);
    expect_status(&app, "PUT", path, edit, &admin, 400).await;
    assert_eq!(get_json(&app, path, &admin).await, original);
}

#[tokio::test]
async fn settings_are_admin_only_versioned_and_persistent() {
    let (dir, db, app) = test_app().await;
    let admin = setup(&app).await;
    let (access, guest) = create_guest(&app, &admin).await;
    let grant = json!({"serverAccess":["ilha"],"permissions":{"changeServerVersion":true}});
    expect_status(&app, "PATCH", &access, grant, &admin, 200).await;
    let path = "/servers/ilha";
    let root = dir.path().join("servers");
    let file = root.join("ilha/server.json");
    let original: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    let world = root.join("ilha/mc-data/world");
    fs::create_dir_all(&world).unwrap();
    fs::write(world.join("level.dat"), b"world").unwrap();
    let mut data = settings(&get_json(&app, path, &admin).await);
    data["maxPlayers"] = json!(20);
    data["game"]["motd"] = json!("Bem-vindos!");
    data["game"]["pvp"] = json!(false);
    expect_status(&app, "PUT", path, data.clone(), "", 401).await;
    expect_status(&app, "PUT", path, data.clone(), &guest, 403).await;
    let res = send(&app, "PUT", path, data.clone(), &admin).await;
    assert_eq!(res.status(), 200);
    let saved = body(res).await;
    assert_ne!(saved["server"]["configRevision"], data["configRevision"]);
    assert!(saved["server"].get("key").is_none());
    data["serverName"] = json!("Edição antiga");
    expect_status(&app, "PUT", path, data, &admin, 409).await;
    let disk: Value = serde_json::from_slice(&fs::read(file).unwrap()).unwrap();
    assert_eq!(disk["key"], original["key"]);
    assert_eq!(fs::read(world.join("level.dat")).unwrap(), b"world");
    let app = api(root.clone(), db).await.unwrap();
    let server = get_json(&app, path, &guest).await;
    assert_eq!(server, saved["server"]);
    assert_eq!(server["serverName"], "Mundo azul");
    assert_eq!(server["memoryMb"], 3072);
    assert_eq!(server["maxPlayers"], 20);
    assert_eq!(server["motd"], "Bem-vindos!");
    assert_eq!(server["game"]["pvp"], false);
    assert_eq!(server["game"]["playerIdleTimeout"], 0);
    assert_eq!(
        json!(read_catalog(&root).unwrap())[0]["motd"],
        server["motd"]
    );
}

#[tokio::test]
async fn settings_reject_invalid_inputs_collisions_and_external_changes() {
    let (dir, _db, app) = test_app().await;
    let admin = setup(&app).await;
    let path = "/servers/ilha";
    let file = dir.path().join("servers/ilha/server.json");
    let before = fs::read(&file).unwrap();
    let data = settings(&get_json(&app, path, &admin).await);
    for (key, value, code) in [
        ("id", json!("outro"), 422),
        ("serverType", json!("PAPER"), 422),
        ("serverName", json!("  "), 400),
        ("port", json!("19140"), 409),
        ("port", json!("80"), 400),
        ("memoryMb", json!(32769), 400),
        ("game", json!({"onlineMode":false}), 422),
        ("game", json!({"motd":"linha\nextra"}), 400),
        ("game", json!({"allowCheats":false}), 400),
        ("game", json!({"viewDistance":1}), 400),
        ("game", json!({"cpuLimit":0.01}), 400),
        ("game", json!({"difficulty":"unknown"}), 400),
    ] {
        let mut invalid = data.clone();
        invalid[key] = value;
        expect_status(&app, "PUT", path, invalid, &admin, code).await;
    }
    assert_eq!(fs::read(&file).unwrap(), before);
    let mut external: Value = serde_json::from_slice(&before).unwrap();
    external["memoryMb"] = json!(4096);
    fs::write(&file, external.to_string()).unwrap();
    expect_status(&app, "PUT", path, data, &admin, 409).await;
    assert_eq!(fs::read_to_string(file).unwrap(), external.to_string());
}

#[tokio::test]
async fn bedrock_settings_respect_edition_and_udp_range() {
    let (_dir, _db, app) = test_app().await;
    let admin = setup(&app).await;
    let path = "/servers/vila";
    let mut data = settings(&get_json(&app, path, &admin).await);
    for game in [
        json!({"pvp":true}),
        json!({"gameMode":"spectator"}),
        json!({"tickDistance":3}),
    ] {
        data["game"] = game;
        expect_status(&app, "PUT", path, data.clone(), &admin, 400).await;
    }
    data["game"] = json!({"allowCheats":false,"tickDistance":6,"maxThreads":4,"cpuLimit":1.5});
    for (port, code) in [("65530", 400), ("25560", 409), ("19132", 200)] {
        data["port"] = json!(port);
        expect_status(&app, "PUT", path, data.clone(), &admin, code).await;
    }
    assert_eq!(
        get_json(&app, path, &admin).await["game"]["tickDistance"],
        6
    );
}

#[tokio::test]
async fn published_java_port_stays_bound_after_settings_change() {
    let (dir, db, app) = test_app().await;
    let admin = setup(&app).await;
    let state = app_state(dir.path().join("servers"), db).await.unwrap();
    servers::configure_java(
        &mut *state.servers.write().await,
        "ilha=192.0.2.1:25565",
        "mc.example.org",
    )
    .unwrap();
    let app = router(state);
    let path = "/servers/ilha";
    let mut data = settings(&get_json(&app, path, &admin).await);
    data["port"] = json!("25566");
    expect_status(&app, "PUT", path, data.clone(), &admin, 409).await;
    data["port"] = json!("25565");
    expect_status(&app, "PUT", path, data, &admin, 200).await;
    let server = get_json(&app, path, &admin).await;
    assert_eq!(server["localOnly"], false);
    assert_eq!(server["publicHost"], "mc.example.org");
    assert_eq!(server["port"], "25565");
}

#[tokio::test]
async fn settings_preserve_active_pack_and_original_base_version() {
    let (dir, db, app) = test_app().await;
    let admin = setup(&app).await;
    let root = dir.path().join("servers");
    let file = root.join("ilha/server.json");
    let mut disk: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    disk["activePack"] = json!({"id":"a".repeat(64),"loader":"FABRIC",
        "minecraft":"1.21.4","name":"Pack","version":"1","files":1});
    fs::write(&file, disk.to_string()).unwrap();
    let app = api(root, db).await.unwrap();
    let path = "/servers/ilha";
    let server = get_json(&app, path, &admin).await;
    assert_eq!(server["serverType"], "FABRIC");
    expect_status(&app, "PUT", path, settings(&server), &admin, 200).await;
    let updated: Value = serde_json::from_slice(&fs::read(file).unwrap()).unwrap();
    for key in ["serverType", "minecraftVersion", "activePack", "key"] {
        assert_eq!(updated[key], disk[key]);
    }
}
