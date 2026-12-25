use crate::{
    App,
    error::{ApiError, ApiResult},
    users::User,
};
use axum::{Json, extract::State};
use rand_core::{OsRng, RngCore};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::Row;

fn token() -> String {
    let mut bytes = [0; 32];
    OsRng.fill_bytes(&mut bytes);
    hex::encode(bytes)
}

fn digest(value: &str) -> Vec<u8> {
    Sha256::digest(value.as_bytes()).to_vec()
}

pub async fn show(user: User, State(app): State<App>) -> ApiResult<Json<Value>> {
    let row=sqlx::query("SELECT expires IS NULL AS linked, last_seen >= unixepoch()-45 AS online,status,config FROM nodes WHERE owner=? AND (expires IS NULL OR expires>unixepoch())")
        .bind(user.id).fetch_optional(&app.db).await?;
    let Some(row) = row else {
        return Ok(Json(Value::Null));
    };
    let config: Value = serde_json::from_str(row.get("config")).map_err(|_| ApiError::Internal)?;
    Ok(Json(
        json!({"linked":row.get::<bool,_>("linked"),"online":row.get::<Option<bool>,_>("online").unwrap_or(false),"status":row.get::<String,_>("status"),"config":config}),
    ))
}

pub async fn invite(user: User, State(app): State<App>) -> ApiResult<Json<Value>> {
    let code = token();
    let result=sqlx::query("INSERT INTO nodes(owner,secret,expires) VALUES(?,?,unixepoch()+600)
        ON CONFLICT(owner) DO UPDATE SET secret=excluded.secret,expires=excluded.expires WHERE nodes.expires IS NOT NULL")
        .bind(user.id).bind(digest(&code)).execute(&app.db).await?;
    if result.rows_affected() == 0 {
        return Err(ApiError::Conflict);
    }
    Ok(Json(json!({"code":code})))
}

pub async fn revoke(user: User, State(app): State<App>) -> ApiResult<Json<Value>> {
    sqlx::query("DELETE FROM nodes WHERE owner=?")
        .bind(user.id)
        .execute(&app.db)
        .await?;
    Ok(Json(json!({})))
}

#[derive(Deserialize)]
pub struct Claim {
    code: String,
}

pub async fn claim(State(app): State<App>, Json(input): Json<Claim>) -> ApiResult<Json<Value>> {
    app.claim_limit.check()?;
    let key = token();
    let result = sqlx::query(
        "UPDATE nodes SET secret=?, expires=NULL WHERE secret=? AND expires>unixepoch()
        AND owner IN (SELECT id FROM users WHERE active=1)",
    )
    .bind(digest(&key))
    .bind(digest(&input.code))
    .execute(&app.db)
    .await?;
    if result.rows_affected() == 0 {
        return Err(ApiError::Unauthorized);
    }
    Ok(Json(json!({"key":key})))
}

#[derive(Deserialize)]
pub struct Report {
    key: String,
    status: String,
}

pub async fn poll(State(app): State<App>, Json(input): Json<Report>) -> ApiResult<Json<Value>> {
    if !matches!(
        input.status.as_str(),
        "waiting" | "running" | "stopped" | "error"
    ) {
        return Err(ApiError::Invalid);
    }
    let secret = digest(&input.key);
    let updated: Option<String> = sqlx::query_scalar(
        "UPDATE nodes SET status=?,last_seen=unixepoch()
        WHERE secret=? AND expires IS NULL AND owner IN (SELECT id FROM users WHERE active=1)
        AND (last_seen IS NULL OR last_seen<=unixepoch()-2) RETURNING config",
    )
    .bind(input.status)
    .bind(&secret)
    .fetch_optional(&app.db)
    .await?;
    // Throttle heartbeat writes, never authentication or delivery of the latest config.
    let config: String = match updated {
        Some(config) => config,
        None => sqlx::query_scalar(
            "SELECT config FROM nodes JOIN users ON users.id=nodes.owner
             WHERE nodes.secret=? AND nodes.expires IS NULL AND users.active=1",
        )
        .bind(secret)
        .fetch_optional(&app.db)
        .await?
        .ok_or(ApiError::Unauthorized)?,
    };
    Ok(Json(
        serde_json::from_str(&config).map_err(|_| ApiError::Internal)?,
    ))
}

#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum Change {
    Power { running: bool },
    Save { expected: Config, config: Config },
}

impl Change {
    fn apply(self, previous: &Config) -> ApiResult<Config> {
        match self {
            Self::Power { running } => Ok(Config {
                running,
                ..previous.clone()
            }),
            Self::Save { expected, config } if expected == *previous => Ok(config),
            Self::Save { .. } => Err(ApiError::NodeConflict),
        }
    }
}

#[derive(Clone, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    running: bool,
    memory: u16,
    players: u16,
    version: String,
}

pub async fn configure(
    user: User,
    State(app): State<App>,
    Json(change): Json<Change>,
) -> ApiResult<Json<Value>> {
    let mut tx = app.db.begin_with("BEGIN IMMEDIATE").await?;
    let raw: String =
        sqlx::query_scalar("SELECT config FROM nodes WHERE owner=? AND expires IS NULL")
            .bind(user.id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(ApiError::NotFound)?;
    let previous = serde_json::from_str(&raw).map_err(|_| ApiError::Internal)?;
    let config = change.apply(&previous)?;
    let parts: Vec<_> = config.version.split('.').collect();
    if !(1024..=8192).contains(&config.memory)
        || !(1..=100).contains(&config.players)
        || (config.version != "LATEST"
            && (!(2..=3).contains(&parts.len())
                || parts.iter().any(|p| {
                    p.is_empty() || p.len() > 3 || !p.bytes().all(|b| b.is_ascii_digit())
                })))
    {
        return Err(ApiError::Invalid);
    }
    sqlx::query("UPDATE nodes SET config=? WHERE owner=?")
        .bind(json!(config).to_string())
        .bind(user.id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Json(json!(config)))
}
