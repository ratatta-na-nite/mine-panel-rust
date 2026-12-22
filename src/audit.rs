use crate::{
    App,
    error::{ApiError, ApiResult},
    users::User,
};
use axum::{
    Json, RequestExt,
    extract::{ConnectInfo, MatchedPath, Path, Query, Request, State},
    http::Method,
    middleware::Next,
    response::Response,
};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{Row, SqlitePool};
use std::{
    net::SocketAddr,
    sync::{Arc, OnceLock},
};

#[derive(Clone)]
pub struct Actor(pub i64, pub String);
pub type ActorSlot = Arc<OnceLock<Actor>>;

// Collect only trusted route patterns, never request bodies, raw URLs or cookies.
pub async fn record(State(db): State<SqlitePool>, mut req: Request, next: Next) -> Response {
    let Some(route) = req.extensions().get::<MatchedPath>().cloned() else {
        return next.run(req).await;
    };
    let path = route.as_str();
    if !matches!(
        *req.method(),
        Method::POST | Method::PUT | Method::PATCH | Method::DELETE
    ) || path == "/auth/refresh"
    {
        return next.run(req).await;
    }
    let ip = req
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|addr| addr.0.ip().to_string());
    let action = format!("{} {path}", req.method());
    let resource = if path.contains("{id}") {
        req.extract_parts::<Path<String>>()
            .await
            .ok()
            .map(|p| p.0)
            .filter(|id| crate::servers::valid_id(id))
    } else {
        None
    };
    let slot = ActorSlot::default();
    req.extensions_mut().insert(slot.clone());
    let response = next.run(req).await;
    let actor = slot.get().or_else(|| response.extensions().get::<Actor>());
    let status = response.status().as_u16();
    if actor.is_none() && !(path == "/auth/login" && matches!(status, 401 | 403 | 428)) {
        return response;
    }
    // Creation routes may identify a template, not the newly allocated server.
    // Only use the canonical Location emitted by the successful handler.
    let created = (status == 201)
        .then(|| response.headers().get(axum::http::header::LOCATION))
        .flatten()
        .and_then(|value| value.to_str().ok())
        .and_then(|location| location.strip_prefix("/servers/"))
        .filter(|id| crate::servers::valid_id(id));
    let resource = resource.as_deref().or(created);
    let server = created.or_else(|| resource.filter(|_| path.starts_with("/servers/")));
    let event = sqlx::query(
        "INSERT INTO audit_logs(actor_id,actor,action,resource,server,ip,metadata)
        VALUES(?,?,?,?,?,?,?)",
    )
    .bind(actor.map(|a| a.0))
    .bind(actor.map(|a| &a.1))
    .bind(action)
    .bind(resource)
    .bind(server)
    .bind(ip)
    .bind(json!({"status":status}).to_string())
    .execute(&db)
    .await;
    if event.is_err() {
        eprintln!("Falha ao gravar evento de auditoria.");
    }
    response
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Filter {
    actor: Option<String>,
    server: Option<String>,
    action: Option<String>,
    from: Option<i64>,
    until: Option<i64>,
    before: Option<i64>,
}

pub async fn list(
    user: User,
    State(app): State<App>,
    Query(q): Query<Filter>,
) -> ApiResult<Json<Value>> {
    user.require_admin()?;
    if q.from.zip(q.until).is_some_and(|(a, b)| a >= b) {
        return Err(ApiError::Invalid);
    }
    let mut sql = sqlx::QueryBuilder::new("SELECT * FROM audit_logs WHERE 1=1");
    for (clause, value) in [
        (" AND actor=", q.actor),
        (" AND server=", q.server),
        (" AND action=", q.action),
    ] {
        if let Some(text) = value {
            sql.push(clause).push_bind(text);
        }
    }
    for (clause, value) in [
        (" AND at>=", q.from),
        (" AND at<", q.until),
        (" AND id<", q.before),
    ] {
        if let Some(num) = value {
            sql.push(clause).push_bind(num);
        }
    }
    sql.push(" ORDER BY id DESC LIMIT 51");
    let rows = sql.build().fetch_all(&app.db).await?;
    let entries:Vec<_>=rows.iter().take(50).map(|row| json!({
        "id":row.get::<i64,_>("id"),"at":row.get::<i64,_>("at"),
        "actorId":row.get::<Option<i64>,_>("actor_id"),"actor":row.get::<Option<String>,_>("actor"),
        "action":row.get::<String,_>("action"),"resource":row.get::<Option<String>,_>("resource"),
        "server":row.get::<Option<String>,_>("server"),"ip":row.get::<Option<String>,_>("ip"),
        "metadata":serde_json::from_str::<Value>(row.get("metadata")).unwrap_or_default(),
    })).collect();
    Ok(Json(json!({"entries":entries,"more":rows.len()>50})))
}
