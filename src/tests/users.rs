use super::*;

#[tokio::test]
async fn upgrade_keeps_existing_memberships_and_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("existing.db");
    let db = SqlitePool::connect_with(
        sqlx::sqlite::SqliteConnectOptions::new()
            .filename(&file)
            .create_if_missing(true),
    )
    .await
    .unwrap();
    sqlx::migrate::Migrator::new(std::path::Path::new("migrations"))
        .await
        .unwrap()
        .run_to(5, &db)
        .await
        .unwrap();
    sqlx::query(
        r#"INSERT INTO users(username,password_hash,server_access,permissions)
        VALUES ('existing',?, '["ilha"]','{"viewLogs":true}')"#,
    )
    .bind(
        auth::hash_new_password("example-pass".into())
            .await
            .unwrap(),
    )
    .execute(&db)
    .await
    .unwrap();
    db.close().await;
    let db = db::open(&file).await.unwrap();
    let root = dir.path().join("servers");
    fs::create_dir(&root).unwrap();
    servers::save(
        &root,
        serde_json::from_value(spec("ilha", "25565", "JAVA")).unwrap(),
        &Default::default(),
    )
    .unwrap();
    let app = api(root, db).await.unwrap();
    let session = cookies(
        &send(
            &app,
            "POST",
            "/auth/login",
            json!({"username":"existing","password":"example-pass"}),
            "",
        )
        .await,
    );
    let visible = get_json(&app, "/servers", &session).await;
    assert_eq!(visible[0]["id"], "ilha");
    assert_eq!(visible[0]["permissions"]["viewLogs"], true);
    assert_eq!(visible[0]["permissions"]["useConsole"], false);
}

#[tokio::test]
async fn server_overrides_replace_defaults_and_do_not_grant_membership() {
    let (dir, db, app) = test_app().await;
    let admin = setup(&app).await;
    let users = get_json(&app, "/users", &admin).await;
    let permissions = &users[0]["access"]["permissions"];
    assert_eq!(permissions["manageUsers"], true);
    for key in ["useApiTokens", "viewGlobalFiles", "useGlobalFiles"] {
        assert!(permissions.get(key).is_none());
    }
    let (path, guest) = create_guest(&app, &admin).await;
    let grant = json!({
        "accessRevision":0, "serverAccess":["ilha","vila"],
        "permissions":{"viewServerFiles":true,"viewLogs":true},
        "serverPermissions":{"vila":["useConsole"]}
    });
    expect_status(&app, "PATCH", &path, grant.clone(), &admin, 200).await;
    expect_status(&app, "PATCH", &path, grant, &admin, 409).await;
    let app = api(dir.path().join("servers"), db).await.unwrap();
    let servers = get_json(&app, "/servers", &guest).await;
    assert_eq!(servers[0]["permissions"]["viewLogs"], true);
    assert_eq!(servers[0]["permissions"]["useConsole"], false);
    assert_eq!(servers[1]["permissions"]["viewLogs"], false);
    assert_eq!(servers[1]["permissions"]["useConsole"], true);
    expect_status(&app, "GET", "/servers/ilha/files", json!({}), &guest, 200).await;
    for uri in [
        "/servers/vila/files",
        "/servers/vila/logs",
        "/servers/vila/files/content?path=x",
    ] {
        expect_status(&app, "GET", uri, json!({}), &guest, 403).await;
    }
    expect_status(
        &app,
        "POST",
        "/servers/ilha/command",
        json!({"command":"list"}),
        &guest,
        403,
    )
    .await;
    expect_status(&app, "POST", "/servers/vila/files", json!({}), &guest, 403).await;
    expect_status(
        &app,
        "PATCH",
        &path,
        json!({"serverAccess":["ilha"]}),
        &admin,
        200,
    )
    .await;
    assert_eq!(
        get_json(&app, "/auth/me", &guest).await["access"]["serverPermissions"],
        json!({})
    );
    expect_status(&app, "GET", "/servers/vila/files", json!({}), &guest, 404).await;
    for patch in [
        json!({"serverPermissions":{"vila":["viewLogs"]}}),
        json!({"serverPermissions":{"ilha":["manageUsers"]}}),
        json!({"serverPermissions":{"ilha":["accessAllServers"]}}),
        json!({"serverPermissions":{"no-such-server":[]}, "permissions":{"accessAllServers":true}}),
    ] {
        expect_status(&app, "PATCH", &path, patch, &admin, 400).await;
    }
    assert_eq!(
        get_json(&app, "/servers", &guest)
            .await
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn delegated_account_manager_cannot_grant_permissions() {
    let (_dir, _, app) = test_app().await;
    let admin = setup(&app).await;
    let (path, manager) = create_guest(&app, &admin).await;
    let data = json!({"username":"player","password":"test-user-pass"});
    expect_status(&app, "POST", "/users", data.clone(), &manager, 403).await;
    expect_status(
        &app,
        "PATCH",
        &path,
        json!({"permissions":{"manageUsers":true}}),
        &admin,
        200,
    )
    .await;
    let created = send(&app, "POST", "/users", data, &manager).await;
    assert_eq!(created.status(), 201);
    let account = body(created).await;
    assert_eq!(account["access"]["serverAccess"], json!([]));
    assert_eq!(account["access"]["serverPermissions"], json!({}));
    assert_eq!(account["role"], "USER");
    let target = format!("/users/{}/access", account["id"]);
    expect_status(
        &app,
        "PATCH",
        &target,
        json!({"serverAccess":["ilha"]}),
        &manager,
        403,
    )
    .await;
    let profiles = get_json(&app, "/users", &manager).await;
    assert_eq!(profiles.as_array().unwrap().len(), 3);
    assert!(profiles[0].get("password_hash").is_none());
    let owner = format!("/users/{}/access", profiles[0]["id"]);
    expect_status(
        &app,
        "PATCH",
        &owner,
        json!({"isActive":false}),
        &admin,
        403,
    )
    .await;
}

#[tokio::test]
async fn archive_clears_overrides_even_for_all_servers() {
    let (dir, db, app) = test_app().await;
    let admin = setup(&app).await;
    let (path, guest) = create_guest(&app, &admin).await;
    let grant = json!({"permissions":{"accessAllServers":true,"viewServerFiles":true},
        "serverPermissions":{"ilha":["useConsole"],"vila":[]}});
    expect_status(&app, "PATCH", &path, grant, &admin, 200).await;
    expect_status(&app, "GET", "/servers/vila/files", json!({}), &guest, 403).await;
    let root = dir.path().join("servers");
    servers::archive_files(&db, "ilha", &root.join("ilha"), &root.join(".archive-ilha"))
        .await
        .unwrap();
    let me = get_json(&app, "/auth/me", &guest).await;
    assert_eq!(me["access"]["serverPermissions"], json!({"vila":[]}));
    expect_status(
        &app,
        "PATCH",
        &path,
        json!({"accessRevision":1}),
        &admin,
        409,
    )
    .await;
}
