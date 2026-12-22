use super::*;

#[tokio::test]
async fn creation_is_filterable_only_after_registration() {
    let (_dir, _db, app) = test_app().await;
    let admin = setup(&app).await;
    let data = spec("lobby", "25566", "JAVA");
    let created = send(&app, "POST", "/servers", data.clone(), &admin).await;
    assert_eq!(created.status(), 201);
    assert_eq!(created.headers()["location"], "/servers/lobby");
    expect_status(&app, "POST", "/servers", data, &admin, 409).await;
    let audit = get_json(&app, "/audit-logs?server=lobby", &admin).await;
    let events = audit["entries"].as_array().unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["action"], "POST /servers");
    assert_eq!(events[0]["resource"], "lobby");
    assert_eq!(events[0]["actor"], "admin");
}

#[tokio::test]
async fn logout_records_only_the_live_session_once() {
    let (_dir, db, app) = test_app().await;
    let admin = setup(&app).await;
    let login = || {
        send(
            &app,
            "POST",
            "/auth/login",
            json!({"username":"admin","password":"abc123!X"}),
            "",
        )
    };
    let refresh_only = admin
        .split("; ")
        .find(|cookie| cookie.starts_with("mp_rust_refresh="))
        .unwrap();
    for auth in [refresh_only, refresh_only, "", "mp_rust_refresh=invalid"] {
        expect_status(&app, "POST", "/auth/logout", json!({}), auth, 201).await;
    }
    expect_status(&app, "GET", "/auth/me", json!({}), &admin, 401).await;
    let expired = cookies(&login().await);
    sqlx::query("UPDATE sessions SET expires_at=0")
        .execute(&db)
        .await
        .unwrap();
    expect_status(&app, "POST", "/auth/logout", json!({}), &expired, 201).await;
    let active = cookies(&login().await);
    expect_status(&app, "POST", "/auth/logout", json!({}), &active, 201).await;
    let admin = cookies(&login().await);
    let audit = get_json(&app, "/audit-logs?action=POST%20%2Fauth%2Flogout", &admin).await;
    let entries = audit["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 2);
    assert!(
        entries
            .iter()
            .all(|e| e["actor"] == "admin" && e["metadata"]["status"] == 201)
    );
}

#[tokio::test]
async fn logout_never_attributes_mixed_accounts_to_one_user() {
    let (_dir, _db, app) = test_app().await;
    let admin = setup(&app).await;
    let (_, guest) = create_guest(&app, &admin).await;
    let access = admin
        .split("; ")
        .find(|v| v.starts_with("mp_rust_access="))
        .unwrap();
    let refresh = guest
        .split("; ")
        .find(|v| v.starts_with("mp_rust_refresh="))
        .unwrap();
    let mixed = format!("{access}; {refresh}");
    expect_status(&app, "POST", "/auth/logout", json!({}), &mixed, 201).await;
    for cookies in [&admin, &guest] {
        expect_status(&app, "GET", "/auth/me", json!({}), cookies, 401).await;
    }
    let login = send(
        &app,
        "POST",
        "/auth/login",
        json!({"username":"admin","password":"abc123!X"}),
        "",
    )
    .await;
    let audit = get_json(
        &app,
        "/audit-logs?action=POST%20%2Fauth%2Flogout",
        &cookies(&login),
    )
    .await;
    assert_eq!(audit["entries"], json!([]));
}

#[tokio::test]
async fn audit_is_admin_only_paginated_filtered_and_omits_payloads() {
    let (_dir, db, app) = test_app().await;
    let admin = setup(&app).await;
    let (_, guest) = create_guest(&app, &admin).await;
    let path = "/audit-logs";
    for (auth, status) in [("", 401), (&guest[..], 403)] {
        expect_status(&app, "GET", path, json!({}), auth, status).await;
    }
    let password = "never-log-this-password";
    expect_status(
        &app,
        "POST",
        "/auth/login",
        json!({"username":"guest","password":password}),
        "",
        401,
    )
    .await;
    let data = json!({"command":"say sensitive content"});
    expect_status(&app, "POST", "/servers/ilha/command", data, &guest, 404).await;
    let audit = get_json(&app, path, &admin).await;
    let text = audit.to_string();
    for secret in [
        password,
        "sensitive content",
        "temporary123tests",
        "mp_rust_access",
    ] {
        assert!(!text.contains(secret));
    }
    let logins = get_json(&app, "/audit-logs?action=POST%20%2Fauth%2Flogin", &admin).await;
    let login = &logins["entries"];
    assert_eq!(login[0]["metadata"]["status"], 401);
    assert!(login[0]["actor"].is_null());
    assert_eq!(login[1]["actor"], "guest");
    let events = get_json(&app, "/audit-logs?actor=guest&server=ilha&from=0", &admin).await;
    assert_eq!(events["entries"].as_array().unwrap().len(), 1);
    assert_eq!(events["entries"][0]["action"], "POST /servers/{id}/command");
    assert_eq!(
        get_json(&app, "/audit-logs?until=1", &admin).await["entries"],
        json!([])
    );
    expect_status(
        &app,
        "GET",
        "/audit-logs?from=5&until=3",
        json!({}),
        &admin,
        400,
    )
    .await;
    sqlx::query(
        "WITH RECURSIVE nums(n) AS (VALUES(1) UNION ALL SELECT n+1 FROM nums WHERE n<51)
        INSERT INTO audit_logs(action,metadata) SELECT 'test','{}' FROM nums",
    )
    .execute(&db)
    .await
    .unwrap();
    let page = get_json(&app, "/audit-logs?action=test", &admin).await;
    assert_eq!(page["more"], true);
    let cursor = &page["entries"][49]["id"];
    let second = get_json(
        &app,
        &format!("/audit-logs?action=test&before={cursor}"),
        &admin,
    )
    .await;
    assert_eq!(second["entries"].as_array().unwrap().len(), 1);
    assert_eq!(second["more"], false);
}

#[tokio::test]
async fn presets_respect_user_server_and_individual_grants() {
    let (_dir, db, app) = test_app().await;
    let admin = setup(&app).await;
    let (access, guest) = create_guest(&app, &admin).await;
    let path = "/servers/ilha/presets";
    let stream = "/servers/ilha/logs/stream";
    expect_status(&app, "GET", stream, json!({}), "", 401).await;
    expect_status(&app, "GET", stream, json!({}), &guest, 404).await;
    let mut grant = json!({"serverAccess":["ilha","vila"],"permissions":{"viewLogs":true}});
    expect_status(&app, "PATCH", &access, grant.clone(), &admin, 200).await;
    let mut filter = json!({"name":"Falhas","kind":"filter","level":"ERROR","value":"lag"});
    let shortcut = json!({"name":"Lista","kind":"shortcut","value":"list"});
    expect_status(&app, "POST", path, shortcut.clone(), &guest, 403).await;
    expect_status(&app, "POST", path, filter.clone(), &guest, 200).await;
    filter["value"] = json!("tick");
    expect_status(&app, "POST", path, filter.clone(), &guest, 200).await;
    assert_eq!(get_json(&app, path, &guest).await, json!([filter]));
    assert_eq!(get_json(&app, path, &admin).await, json!([]));
    assert_eq!(
        get_json(&app, "/servers/vila/presets", &guest).await,
        json!([])
    );
    filter["remove"] = json!(true);
    expect_status(&app, "POST", path, filter.clone(), &guest, 200).await;
    assert_eq!(get_json(&app, path, &guest).await, json!([]));
    grant["permissions"] = json!({"useConsole":true,"viewLogs":false});
    expect_status(&app, "PATCH", &access, grant, &admin, 200).await;
    expect_status(&app, "GET", stream, json!({}), &guest, 403).await;
    expect_status(&app, "POST", path, filter, &guest, 403).await;
    expect_status(&app, "POST", path, shortcut, &guest, 200).await;
    expect_status(
        &app,
        "POST",
        path,
        json!({"name":"ruim","kind":"shortcut","value":"list\nstop"}),
        &guest,
        400,
    )
    .await;
    sqlx::query("UPDATE sessions SET expires_at=0")
        .execute(&db)
        .await
        .unwrap();
    expect_status(&app, "GET", path, json!({}), &guest, 401).await;
    expect_status(&app, "GET", stream, json!({}), &guest, 401).await;
}
