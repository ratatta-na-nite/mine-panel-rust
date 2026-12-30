use super::*;

#[tokio::test]
async fn only_authorized_accounts_can_create_users() {
    let (_dir, _, app) = test_app().await;
    let data = json!({"username":"D'Ávila","email":"ana@example.org","password":"abc123!X"});
    let path = "/auth/register";
    expect_status(&app, "POST", path, data.clone(), "", 404).await;
    let admin = setup(&app).await;
    expect_status(&app, "POST", path, data.clone(), "", 404).await;
    expect_status(&app, "POST", "/users", data.clone(), "", 401).await;
    expect_status(&app, "POST", "/users", data.clone(), &admin, 201).await;
    let res = send(&app, "POST", "/auth/login", data.clone(), "").await;
    let auth = cookies(&res);
    let me = body(send(&app, "GET", "/auth/me", json!({}), &auth).await).await;
    assert_eq!(me["role"], "USER");
    assert_eq!(me["username"], "D'Ávila");
    let events = get_json(&app, "/audit-logs?actor=D%27%C3%81vila", &admin).await;
    assert_eq!(events["entries"].as_array().unwrap().len(), 1);
    assert_eq!(events["entries"][0]["actor"], "D'Ávila");
    assert_eq!(
        body(send(&app, "GET", "/servers", json!({}), &auth).await).await,
        json!([])
    );
    assert_eq!(
        get_json(&app, "/servers/all-status", &auth).await,
        json!({})
    );
    expect_status(
        &app,
        "GET",
        "/servers/all-status/ilha",
        json!({}),
        &auth,
        404,
    )
    .await;
    expect_status(&app, "GET", "/users", json!({}), &auth, 403).await;
    expect_status(&app, "POST", "/users", data, &auth, 403).await;
}

#[tokio::test]
async fn local_setup_and_headers() {
    let (dir, _, app) = test_app().await;
    assert!(!dir.path().join("setup-code.txt").exists());
    let page = send(&app, "GET", "/", json!({}), "").await;
    assert_eq!(page.headers()["referrer-policy"], "no-referrer");
    assert_eq!(page.headers()["cross-origin-opener-policy"], "same-origin");
    assert!(page.headers().contains_key("permissions-policy"));
    assert!(
        page.headers()["content-security-policy"]
            .to_str()
            .unwrap()
            .contains("frame-ancestors 'none'")
    );
    assert_eq!(page.headers()["cache-control"], "no-store, no-transform");
    assert!(
        page.headers()["content-security-policy"]
            .to_str()
            .unwrap()
            .contains("script-src-elem 'self'")
    );
    let status = send(&app, "GET", "/auth/setup-status", json!({}), "").await;
    assert_eq!(
        status.headers()["cross-origin-resource-policy"],
        "same-origin"
    );
    assert_eq!(status.headers()["x-frame-options"], "DENY");
    assert_eq!(status.headers()["cache-control"], "no-store");
    assert_eq!(body(status).await["requiresSetup"], true);
    for (host, path, expected) in [
        ("localhost:8092", "/", 307),
        ("127.0.0.1:8092", "/auth/me", 403),
        ("minepanel-8093.localhost:8092", "/", 403),
    ] {
        let req = Request::get(path)
            .header("host", host)
            .body(Body::empty())
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), expected);
        if expected == 307 {
            assert_eq!(
                res.headers()["location"],
                "http://minepanel-8092.localhost:8092/"
            )
        }
    }
}

#[tokio::test]
async fn first_admin_requires_the_local_panel_origin() {
    let (_dir, _, app) = test_app().await;
    for origin in [
        None,
        Some("null"),
        Some("https://other.example.org"),
        Some("http://minepanel-8093.localhost:8093"),
    ] {
        let mut req = Request::post("/auth/setup-admin")
            .header("host", "minepanel-8092.localhost:8092")
            .header("content-type", "application/json");
        if let Some(origin) = origin {
            req = req.header("origin", origin);
        }
        let res = app
            .clone()
            .oneshot(req.body(Body::from(admin_data().to_string())).unwrap())
            .await
            .unwrap();
        assert_eq!(res.status(), 403);
    }
    setup(&app).await;
}

#[tokio::test]
async fn public_admin_must_enroll_even_after_refresh_or_recovery() {
    use totp_rs::{Algorithm, Builder, Secret};
    let (dir, db, local) = test_app().await;
    setup(&local).await;
    let site = "https://panel.example.org";
    let state = build_state(
        dir.path().join("servers"),
        db,
        Some(public_origin(site).unwrap()),
    )
    .await
    .unwrap();
    let app = router_at(state, 3000);
    let call =
        async |method: &str, path: &str, auth: &str, data: serde_json::Value, expected: u16| {
            let req = Request::builder()
                .method(method)
                .uri(path)
                .header("host", "panel.example.org")
                .header("origin", site)
                .header("x-forwarded-proto", "https")
                .header("cookie", auth)
                .header("content-type", "application/json")
                .body(Body::from(data.to_string()))
                .unwrap();
            let response = app.clone().oneshot(req).await.unwrap();
            assert_eq!(response.status(), expected, "{method} {path}");
            response
        };
    call("POST", "/auth/register", "", admin_data(), 404).await;
    let pending = cookies(&call("POST", "/auth/login", "", admin_data(), 201).await);
    let pending = cookies(&call("POST", "/auth/refresh", &pending, json!({}), 200).await);
    for path in [
        "/users",
        "/servers",
        "/audit-logs",
        "/servers/ilha/files",
        "/node",
    ] {
        call("GET", path, &pending, json!({}), 403).await;
    }
    let status = body(call("GET", "/auth/security", &pending, json!({}), 200).await).await;
    assert_eq!(status, json!({"enabled":false,"required":true}));
    let password = admin_data()["password"].clone();
    call(
        "POST",
        "/auth/security",
        &pending,
        json!({"action":"password","password":password,"newPassword":"newpassword"}),
        403,
    )
    .await;
    let draft = body(call("POST", "/auth/security/enroll", &pending, json!({}), 200).await).await;
    let otp = Builder::new()
        .with_algorithm(Algorithm::SHA1)
        .with_secret(Secret::try_from_base32(draft["secret"].as_str().unwrap()).unwrap())
        .with_account_name("test")
        .build()
        .unwrap();
    let now = jsonwebtoken::get_current_timestamp();
    let data = json!({"action":"enable","password":password,"code":otp.generate(now).to_string()});
    let res = call("POST", "/auth/security", &pending, data, 200).await;
    let full = cookies(&res);
    let recovery = body(res).await["recovery"].clone();
    call("GET", "/users", &pending, json!({}), 401).await;
    call("POST", "/auth/refresh", &pending, json!({}), 401).await;
    call("GET", "/users", &full, json!({}), 200).await;
    call(
        "POST",
        "/auth/security",
        &full,
        json!({"action":"disable","password":password,"code":otp.generate(now+30).to_string()}),
        403,
    )
    .await;
    call("POST", "/auth/login", "", admin_data(), 428).await;
    let mut login = admin_data();
    login["code"] = recovery;
    let restored = cookies(&call("POST", "/auth/login", "", login, 201).await);
    call("GET", "/users", &full, json!({}), 401).await;
    call("GET", "/servers", &restored, json!({}), 403).await;
    call("POST", "/auth/security/enroll", &restored, json!({}), 200).await;
    call("POST", "/auth/logout", &restored, json!({}), 201).await;
    call("GET", "/auth/me", &restored, json!({}), 401).await;
}

#[tokio::test]
async fn totp_persistence_replay_and_recovery() {
    use totp_rs::{Algorithm, Builder, Secret};
    let (dir, db, app) = test_app().await;
    let auth = setup(&app).await;
    let draft = body(send(&app, "POST", "/auth/security/enroll", json!({}), &auth).await).await;
    assert!(draft["qr"].as_str().unwrap().starts_with("iVBOR"));
    let secret = Secret::try_from_base32(draft["secret"].as_str().unwrap()).unwrap();
    let sealed: Vec<u8> = sqlx::query_scalar("SELECT totp_pending FROM users")
        .fetch_one(&db)
        .await
        .unwrap();
    assert!(!sealed.windows(secret.len()).any(|s| s == secret.as_bytes()));
    let otp = Builder::new()
        .with_algorithm(Algorithm::SHA1)
        .with_secret(secret)
        .with_account_name("test")
        .build()
        .unwrap();
    let now = jsonwebtoken::get_current_timestamp();
    let password = admin_data()["password"].clone();
    let enable =
        json!({"action":"enable","password":password,"code":otp.generate(now).to_string()});
    let result = send(&app, "POST", "/auth/security", enable, &auth).await;
    assert_eq!(result.status(), 200);
    expect_status(&app, "GET", "/auth/me", json!({}), &auth, 401).await;
    let auth = cookies(&result);
    let recovery = body(result).await["recovery"].clone();
    assert_eq!(recovery.as_str().unwrap().len(), 32);
    let app = api(dir.path().join("servers"), db.clone()).await.unwrap();
    assert_eq!(
        get_json(&app, "/auth/security", &auth).await["enabled"],
        true
    );
    let mut login = json!({"username":"admin","password":password});
    expect_status(&app, "POST", "/auth/login", login.clone(), "", 428).await;
    login["code"] = json!(otp.generate(now).to_string());
    expect_status(&app, "POST", "/auth/login", login.clone(), "", 403).await;
    login["code"] = json!(otp.generate(now + 30).to_string());
    let (first, second) = tokio::join!(
        send(&app, "POST", "/auth/login", login.clone(), ""),
        send(&app, "POST", "/auth/login", login.clone(), "")
    );
    let mut statuses = [first.status().as_u16(), second.status().as_u16()];
    statuses.sort();
    assert_eq!(statuses, [201, 403]);
    login["code"] = recovery;
    let restored = cookies(&send(&app, "POST", "/auth/login", login, "").await);
    expect_status(&app, "GET", "/auth/me", json!({}), &auth, 401).await;
    assert_eq!(
        get_json(&app, "/auth/security", &restored).await["enabled"],
        false
    );
    let cleared: bool =
        sqlx::query_scalar("SELECT recovery_hash IS NULL AND totp_secret IS NULL FROM users")
            .fetch_one(&db)
            .await
            .unwrap();
    assert!(cleared);
}

#[tokio::test]
async fn password_change_requires_password_and_revokes_other_sessions() {
    let (_dir, _, app) = test_app().await;
    let auth = setup(&app).await;
    let other = cookies(&send(&app, "POST", "/auth/login", admin_data(), "").await);
    let mut change = json!({"action":"password","password":"wrong","newPassword":"new123!X"});
    expect_status(&app, "POST", "/auth/security", change.clone(), &auth, 403).await;
    change["password"] = admin_data()["password"].clone();
    change["newPassword"] = json!("new123!");
    expect_status(&app, "POST", "/auth/security", change.clone(), &auth, 400).await;
    change["newPassword"] = json!("new123!X");
    expect_status(&app, "POST", "/auth/security", change, &auth, 200).await;
    expect_status(&app, "GET", "/auth/me", json!({}), &other, 401).await;
    expect_status(&app, "GET", "/auth/me", json!({}), &auth, 200).await;
    expect_status(&app, "POST", "/auth/login", admin_data(), "", 401).await;
    expect_status(
        &app,
        "POST",
        "/auth/login",
        json!({"username":"admin","password":"new123!X"}),
        "",
        201,
    )
    .await;
}
