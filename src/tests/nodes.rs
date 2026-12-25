use super::*;

#[tokio::test]
async fn pairing_and_revocation() {
    let (_dir, db, app) = test_app().await;
    let auth = setup(&app).await;
    expect_status(&app, "POST", "/node/invite", json!({}), "", 401).await;
    let invite = body(send(&app, "POST", "/node/invite", json!({}), &auth).await).await;
    let key = body(send(&app, "POST", "/node/claim", invite.clone(), "").await).await;
    assert!(key["key"].is_string());
    expect_status(&app, "POST", "/node/claim", invite, "", 401).await;
    expect_status(&app, "POST", "/node/invite", json!({}), &auth, 409).await;
    let mut config = json!({"running":true,"memory":2048,"players":5,"version":"LATEST"});
    expect_status(&app, "POST", "/node", config.clone(), &auth, 200).await;
    let other = json!({"username":"visitor","password":"example-pass"});
    expect_status(&app, "POST", "/users", other.clone(), &auth, 201).await;
    let visitor = cookies(&send(&app, "POST", "/auth/login", other, "").await);
    assert!(
        body(send(&app, "GET", "/node", json!({}), &visitor).await)
            .await
            .is_null()
    );
    expect_status(&app, "POST", "/node", config.clone(), &visitor, 404).await;
    expect_status(&app, "DELETE", "/node", json!({}), &visitor, 200).await;
    let report = json!({"key":key["key"],"status":"waiting"});
    assert_eq!(
        body(send(&app, "POST", "/node/poll", report.clone(), "").await).await,
        config
    );
    config["memory"] = json!(9000);
    expect_status(&app, "POST", "/node", config, &auth, 400).await;
    expect_status(&app, "DELETE", "/node", json!({}), &auth, 200).await;
    expect_status(&app, "POST", "/node/poll", report, "", 401).await;
    let invite = body(send(&app, "POST", "/node/invite", json!({}), &auth).await).await;
    sqlx::query("UPDATE nodes SET expires=0")
        .execute(&db)
        .await
        .unwrap();
    expect_status(&app, "POST", "/node/claim", invite, "", 401).await;
}
