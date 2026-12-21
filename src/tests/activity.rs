use super::*;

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
