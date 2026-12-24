use super::*;

#[tokio::test]
async fn templates_share_creation_permissions_and_validate_overrides() {
    let (dir, db, app) = test_app().await;
    let admin = setup(&app).await;
    let (path, guest) = create_guest(&app, &admin).await;
    let list = "/server-templates";
    let paper = "/server-templates/paper";
    let mut data = json!({"id":"lobby","serverName":"Lobby","port":"25566","memoryMb":3072});
    for (actor, code) in [("", 401), (&guest[..], 403)] {
        expect_status(&app, "GET", list, json!({}), actor, code).await;
        expect_status(&app, "POST", paper, data.clone(), actor, code).await;
    }
    expect_status(
        &app,
        "POST",
        "/server-templates/unknown",
        data.clone(),
        &admin,
        400,
    )
    .await;
    for (field, value, code) in [
        ("memoryMb", json!(0), 400),
        ("id", json!("../x"), 400),
        ("minecraftVersion", json!("invalid"), 400),
        ("java", json!({"jvmFlags":"-XX:+UseParallelGC"}), 400),
        ("port", json!("19133"), 409),
        ("image", json!("custom"), 422),
        ("game", json!({}), 422),
        ("edition", json!("BEDROCK"), 422),
        ("serverType", json!("FABRIC"), 422),
    ] {
        let mut invalid = data.clone();
        invalid[field] = value;
        expect_status(&app, "POST", paper, invalid, &admin, code).await;
    }
    let root = dir.path().join("servers");
    assert!(!root.join("lobby").exists());
    expect_status(
        &app,
        "PATCH",
        &path,
        json!({"permissions":{"accessAllServers":true}}),
        &admin,
        200,
    )
    .await;
    let catalog = get_json(&app, list, &guest).await;
    let entries = catalog.as_array().unwrap();
    assert!(
        entries
            .iter()
            .any(|t| t["defaults"]["edition"] == "BEDROCK")
    );
    for (index, t) in entries.iter().enumerate() {
        let id = t["defaults"]["id"].as_str().unwrap();
        let endpoint = format!("{list}/{id}");
        let input = json!({"id":id,"serverName":id,"port":(30000+index*110).to_string()});
        let res = send(&app, "POST", &endpoint, input, &guest).await;
        assert_eq!(res.status(), 201, "{id}");
        let created = body(res).await;
        assert_eq!(created["game"], t["game"]);
        assert_eq!(created["memoryMb"], t["defaults"]["memoryMb"]);
        assert_eq!(created["active"], false);
        assert!(created.get("key").is_none());
    }
    data["maxPlayers"] = json!(14);
    let created = send(&app, "POST", paper, data.clone(), &admin).await;
    assert_eq!(created.status(), 201);
    assert_eq!(created.headers()["location"], "/servers/lobby");
    expect_status(&app, "POST", paper, data, &admin, 409).await;
    let reloaded = api(root, db).await.unwrap();
    let saved = get_json(&reloaded, "/servers/lobby", &admin).await;
    assert_eq!(saved["game"]["useAikarFlags"], true);
    let change = json!({"serverType":"PAPER","minecraftVersion":"LATEST",
        "java":{"jvmFlags":"-XX:+UseZGC"},"backup":false,"confirm":"lobby"});
    expect_status(
        &reloaded,
        "POST",
        "/servers/lobby/version",
        change,
        &admin,
        400,
    )
    .await;
    assert_eq!(saved["serverType"], "PAPER");
    assert_eq!(saved["memoryMb"], 3072);
    assert_eq!(saved["maxPlayers"], 14);
    assert_eq!(saved["port"], "25566");
}
