use crate::{
    App, auth, docker,
    error::{ApiError, ApiResult},
    servers,
    users::User,
};
use axum::{
    Json,
    extract::{Path, State},
    http::HeaderMap,
    response::{
        IntoResponse,
        sse::{Event, Sse},
    },
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{sync::Arc, time::Duration};
use tokio::sync::Semaphore;

static STREAMS: Semaphore = Semaphore::const_new(8);

pub async fn stream(
    user: User,
    State(app): State<App>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> ApiResult<impl IntoResponse> {
    user.require_on(&id, "viewLogs")?;
    let server = servers::get(&user, &app, &id).await?;
    let permit = STREAMS.try_acquire().map_err(|_| ApiError::Busy)?;
    let container = docker::container(&server).await?;
    let shutdown = app.stopping.subscribe();
    if *shutdown.borrow() {
        return Err(ApiError::Unavailable);
    }
    // Keep Docker's bounded tail so a slow reader cannot accumulate a queue.
    let events = futures_util::stream::unfold(
        (permit, shutdown, None, (app, server, container, headers)),
        |(permit, mut shutdown, mut last, session)| async move {
            let (app, server, container, headers) = &session;
            loop {
                let logs = tokio::select! {
                    _=shutdown.changed()=>return None,
                    value=async {
                        if last.is_some(){tokio::time::sleep(Duration::from_millis(1500)).await;}
                        container.logs().await
                    }=>value.ok()?,
                };
                let user = auth::authenticated_user(app, headers).await.ok()?;
                let id = &server.spec.id;
                user.require_on(id, "viewLogs").ok()?;
                if !Arc::ptr_eq(server, &servers::get(&user, app, id).await.ok()?) {
                    return None;
                }
                if last.as_ref() == Some(&logs) {
                    continue;
                }
                let event = Event::default().json_data(&logs);
                last = Some(logs);
                return Some((event, (permit, shutdown, last, session)));
            }
        },
    );
    Ok(Sse::new(events).keep_alive(Default::default()))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preset {
    kind: String,
    name: String,
    #[serde(default)]
    value: String,
    #[serde(default)]
    level: String,
    #[serde(default)]
    remove: bool,
}

pub async fn list(
    user: User,
    State(app): State<App>,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    let server = servers::get(&user, &app, &id).await?;
    let filters = user.require_on(&id, "viewLogs").is_ok();
    let shortcuts = user.require_on(&id, "useConsole").is_ok();
    if !filters && !shortcuts {
        return Err(ApiError::Forbidden);
    }
    let rows: Vec<(String, String, String, String)> = sqlx::query_as(
        "SELECT kind,name,value,level FROM log_presets WHERE user_id=? AND server_key=?
        AND ((kind='filter' AND ?) OR (kind='shortcut' AND ?)) ORDER BY name",
    )
    .bind(user.id)
    .bind(&server.key)
    .bind(filters)
    .bind(shortcuts)
    .fetch_all(&app.db)
    .await?;
    Ok(Json(Value::Array(rows.into_iter().map(|(kind,name,value,level)|
        json!({"kind":kind,"name":name,"value":value,"level":level})).collect())))
}

pub async fn change(
    user: User,
    State(app): State<App>,
    Path(id): Path<String>,
    Json(p): Json<Preset>,
) -> ApiResult<Json<Value>> {
    let right = match p.kind.as_str() {
        "filter" => "viewLogs",
        "shortcut" => "useConsole",
        _ => return Err(ApiError::Invalid),
    };
    user.require_on(&id, right)?;
    let s = servers::get(&user, &app, &id).await?;
    if p.name.trim().is_empty() || p.name.len() > 64 || p.name.chars().any(char::is_control) {
        return Err(ApiError::Invalid);
    }
    if p.remove {
        sqlx::query(
            "DELETE FROM log_presets WHERE user_id=? AND server_key=? AND kind=? AND name=?",
        )
        .bind(user.id)
        .bind(&s.key)
        .bind(p.kind)
        .bind(p.name)
        .execute(&app.db)
        .await?;
    } else {
        if p.value.len() > 512
            || p.value.chars().any(char::is_control)
            || !matches!(p.level.as_str(), "" | "INFO" | "WARN" | "ERROR")
            || (p.kind == "shortcut"
                && (!p.level.is_empty() || !docker::valid_command(&p.value, 512)))
        {
            return Err(ApiError::Invalid);
        }
        let mut tx = app.db.begin_with("BEGIN IMMEDIATE").await?;
        let count:i64=sqlx::query_scalar("SELECT count(*) FROM log_presets WHERE user_id=? AND server_key=? AND kind=? AND name<>?")
            .bind(user.id).bind(&s.key).bind(&p.kind).bind(&p.name).fetch_one(&mut *tx).await?;
        if count >= 30 {
            return Err(ApiError::Limited);
        }
        sqlx::query("INSERT INTO log_presets(user_id,server_key,kind,name,value,level) VALUES(?,?,?,?,?,?)
            ON CONFLICT(user_id,server_key,kind,name) DO UPDATE SET value=excluded.value,level=excluded.level")
            .bind(user.id).bind(&s.key).bind(p.kind).bind(p.name).bind(p.value).bind(p.level)
            .execute(&mut *tx).await?;
        tx.commit().await?;
    }
    Ok(Json(json!({"ok":true})))
}
