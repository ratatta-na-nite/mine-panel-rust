use super::*;

#[tokio::test]
async fn pairing_and_revocation() {
    let (_dir, db, app) = test_app().await;
    let auth = setup(&app).await;
    expect_status(&app, "POST", "/node/invite", json!({}), "", 401).await;
    let invite = body(send(&app, "POST", "/node/invite", json!({}), &auth).await).await;
    let key = body(send(&app, "POST", "/node/claim", invite.clone(), "").await).await;
    assert!(key["key"].is_string());
    assert_eq!(key["username"], "admin");
    expect_status(&app, "POST", "/node/claim", invite, "", 401).await;
    expect_status(&app, "POST", "/node/invite", json!({}), &auth, 409).await;
    let mut config = json!({"running":true,"cpus":2,"memory":2048,"players":5,"version":"LATEST"});
    let original = get_json(&app, "/node", &auth).await["config"].clone();
    let save = json!({"expected":original,"config":config});
    expect_status(&app, "POST", "/node", save.clone(), &auth, 200).await;
    expect_status(&app, "POST", "/node", save, &auth, 409).await;
    let other = json!({"username":"visitor","password":"example-pass"});
    expect_status(&app, "POST", "/users", other.clone(), &auth, 201).await;
    let visitor = cookies(&send(&app, "POST", "/auth/login", other, "").await);
    assert!(
        body(send(&app, "GET", "/node", json!({}), &visitor).await)
            .await
            .is_null()
    );
    expect_status(
        &app,
        "POST",
        "/node",
        json!({"running":false}),
        &visitor,
        404,
    )
    .await;
    expect_status(&app, "DELETE", "/node", json!({}), &visitor, 200).await;
    let report = json!({"key":key["key"],"status":"waiting"});
    assert_eq!(
        body(send(&app, "POST", "/node/poll", report.clone(), "").await).await,
        config
    );
    expect_status(&app, "POST", "/node", json!({"running":false}), &auth, 200).await;
    config["running"] = json!(false);
    assert_eq!(
        body(send(&app, "POST", "/node/poll", report.clone(), "").await).await,
        config
    );
    expect_status(
        &app,
        "POST",
        "/node/poll",
        json!({"key":"invalid","status":"waiting"}),
        "",
        401,
    )
    .await;
    let mut invalid = config.clone();
    invalid["memory"] = json!(9000);
    expect_status(
        &app,
        "POST",
        "/node",
        json!({"expected":config,"config":invalid}),
        &auth,
        400,
    )
    .await;
    expect_status(&app, "DELETE", "/node", json!({}), &auth, 200).await;
    expect_status(&app, "POST", "/node/poll", report, "", 401).await;
    let invite = body(send(&app, "POST", "/node/invite", json!({}), &auth).await).await;
    sqlx::query("UPDATE nodes SET expires=0")
        .execute(&db)
        .await
        .unwrap();
    expect_status(&app, "POST", "/node/claim", invite, "", 401).await;
}

#[tokio::test]
async fn private_membership_and_limits() {
    let (_dir, db, app) = test_app().await;
    let owner = setup(&app).await;
    let guest = json!({"username":"guest","password":"example-pass"});
    expect_status(&app, "POST", "/users", guest.clone(), &owner, 201).await;
    let member = cookies(&send(&app, "POST", "/auth/login", guest, "").await);
    let invite = body(send(&app, "POST", "/node/invite", json!({}), &owner).await).await;
    let key = body(send(&app, "POST", "/node/claim", invite, "").await).await;
    let limits = json!({"memory":4096,"players":20,"cpus":3});
    let report = json!({"key":key["key"],"status":"waiting","limits":limits});
    expect_status(&app, "POST", "/node/poll", report, "", 200).await;
    let access = "/node/access";
    let accept = "/node/accept";
    let path = "/node?owner=1";
    let mut grant = json!({"username":"guest","operate":true,"tune":false});
    expect_status(&app, "POST", access, grant.clone(), &owner, 200).await;
    let id = get_json(&app, access, &member).await[0]["id"].clone();
    let ticket = json!({"id":id});
    expect_status(&app, "GET", path, json!({}), &member, 404).await;
    expect_status(&app, "POST", accept, ticket.clone(), &owner, 404).await;
    expect_status(&app, "POST", accept, ticket.clone(), &member, 200).await;
    expect_status(&app, "POST", accept, ticket.clone(), &member, 404).await;
    let mut config = get_json(&app, path, &member).await["config"].clone();
    expect_status(&app, "POST", path, json!({"running":true}), &member, 200).await;
    config["running"] = json!(true);
    let mut expected = config.clone();
    config["memory"] = json!(3072);
    expect_status(
        &app,
        "POST",
        path,
        json!({"expected":expected,"config":config}),
        &member,
        403,
    )
    .await;
    grant["operate"] = json!(false);
    grant["tune"] = json!(true);
    expect_status(&app, "POST", access, grant.clone(), &owner, 200).await;
    expect_status(
        &app,
        "POST",
        path,
        json!({"expected":expected,"config":config}),
        &member,
        200,
    )
    .await;
    expected = config.clone();
    config["running"] = json!(false);
    expect_status(
        &app,
        "POST",
        path,
        json!({"expected":expected,"config":config}),
        &member,
        403,
    )
    .await;
    config["running"] = json!(true);
    config["version"] = json!("1.20");
    expect_status(
        &app,
        "POST",
        path,
        json!({"expected":expected,"config":config}),
        &member,
        403,
    )
    .await;
    config["version"] = json!("LATEST");
    config["memory"] = json!(5000);
    expect_status(
        &app,
        "POST",
        path,
        json!({"expected":expected,"config":config}),
        &member,
        400,
    )
    .await;
    let lower = json!({"memory":1536,"players":4,"cpus":1});
    expect_status(&app, "POST", "/node/limits", lower.clone(), &member, 400).await;
    expect_status(&app, "POST", "/node/limits", lower, &owner, 200).await;
    let mut reduced = get_json(&app, path, &member).await["config"].clone();
    assert_eq!(reduced["memory"], 1536);
    assert_eq!(reduced["players"], 4);
    assert_eq!(reduced["cpus"], 1);
    reduced["cpus"] = json!(2);
    expect_status(
        &app,
        "POST",
        path,
        json!({"expected":get_json(&app,path,&member).await["config"],"config":reduced}),
        &member,
        400,
    )
    .await;
    grant["tune"] = json!(false);
    expect_status(&app, "POST", access, grant.clone(), &owner, 200).await;
    assert_eq!(get_json(&app, path, &member).await["operate"], false);
    expect_status(&app, "POST", path, json!({"running":true}), &member, 403).await;
    expect_status(&app, "DELETE", access, ticket, &owner, 200).await;
    expect_status(&app, "GET", path, json!({}), &member, 404).await;
    expect_status(&app, "POST", path, json!({"running":false}), &member, 404).await;
    expect_status(&app, "POST", access, grant, &owner, 200).await;
    let id = get_json(&app, access, &member).await[0]["id"].clone();
    sqlx::query("UPDATE node_members SET expires=0")
        .execute(&db)
        .await
        .unwrap();
    expect_status(&app, "POST", accept, json!({"id":id}), &member, 404).await;
    expect_status(&app, "DELETE", "/node", json!({}), &owner, 200).await;
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM node_members")
            .fetch_one(&db)
            .await
            .unwrap(),
        0
    );
}
