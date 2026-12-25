pub mod access;
use crate::{
    App,
    error::{ApiError, ApiResult},
    users::User,
};
use access::Target;
use axum::{
    Json,
    extract::{Query, State},
};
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

fn decode<T: serde::de::DeserializeOwned>(raw: &str) -> ApiResult<T> {
    serde_json::from_str(raw).map_err(|_| ApiError::Internal)
}

pub async fn show(
    user: User,
    State(app): State<App>,
    Query(target): Query<Target>,
) -> ApiResult<Json<Value>> {
    let owner = target.owner.unwrap_or(user.id);
    let mut conn = app.db.acquire().await?;
    let row = match access::lookup(&mut conn, user.id, owner).await {
        Err(ApiError::NotFound) if owner == user.id => return Ok(Json(Value::Null)),
        other => other?,
    };
    let local = row
        .get::<Option<&str>, _>("local_limits")
        .map(decode::<Limits>)
        .transpose()?;
    let mine = owner == user.id;
    Ok(Json(json!({
        "linked":row.get::<bool,_>("linked"),
        "online":row.get::<Option<bool>,_>("online").unwrap_or(false),
        "status":row.get::<String,_>("status"),
        "config":decode::<Config>(row.get("config"))?,
        "limits":decode::<Limits>(row.get("limits"))?,
        "local":local,
        "operate":mine || row.get::<bool,_>("operate"),
        "tune":mine || row.get::<bool,_>("tune")
    })))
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
    let username: String = sqlx::query_scalar(
        "UPDATE nodes SET secret=?, expires=NULL WHERE secret=? AND expires>unixepoch()
        AND owner IN (SELECT id FROM users WHERE active=1)
        RETURNING (SELECT username FROM users WHERE id=nodes.owner)",
    )
    .bind(digest(&key))
    .bind(digest(&input.code))
    .fetch_optional(&app.db)
    .await?
    .ok_or(ApiError::Unauthorized)?;
    Ok(Json(json!({"key":key,"username":username})))
}

#[derive(Deserialize)]
pub struct Report {
    key: String,
    status: String,
    limits: Option<Limits>,
}

pub async fn poll(State(app): State<App>, Json(input): Json<Report>) -> ApiResult<Json<Value>> {
    if !matches!(
        input.status.as_str(),
        "waiting" | "running" | "stopped" | "error"
    ) {
        return Err(ApiError::Invalid);
    }
    if let Some(local) = &input.limits {
        local.validate()?;
    }
    let secret = digest(&input.key);
    let updated: Option<String> = sqlx::query_scalar(
        "UPDATE nodes SET status=?,local_limits=?,last_seen=unixepoch()
        WHERE secret=? AND expires IS NULL AND owner IN (SELECT id FROM users WHERE active=1)
        AND (last_seen IS NULL OR last_seen<=unixepoch()-2) RETURNING config",
    )
    .bind(input.status)
    .bind(input.limits.map(|l| json!(l).to_string()))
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

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Limits {
    memory: u16,
    players: u16,
    cpus: u16,
}

impl Limits {
    fn validate(&self) -> ApiResult<()> {
        if !(1024..=8192).contains(&self.memory)
            || !(1..=100).contains(&self.players)
            || !(1..=16).contains(&self.cpus)
        {
            return Err(ApiError::Invalid);
        }
        Ok(())
    }

    fn fits(&self, c: &Config) -> bool {
        (1024..=self.memory).contains(&c.memory)
            && (1..=self.players).contains(&c.players)
            && (1..=self.cpus).contains(&c.cpus)
    }
}

pub async fn limits(
    user: User,
    State(app): State<App>,
    Json(limits): Json<Limits>,
) -> ApiResult<Json<Value>> {
    limits.validate()?;
    let result = sqlx::query(
        "UPDATE nodes SET limits=?,config=json_set(config,
        '$.memory',min(json_extract(config,'$.memory'),?),
        '$.players',min(json_extract(config,'$.players'),?),
        '$.cpus',min(coalesce(json_extract(config,'$.cpus'),2),?))
        WHERE owner=? AND expires IS NULL AND local_limits IS NOT NULL
        AND ?<=json_extract(local_limits,'$.memory') AND ?<=json_extract(local_limits,'$.players')
        AND ?<=json_extract(local_limits,'$.cpus')",
    )
    .bind(json!(limits).to_string())
    .bind(limits.memory)
    .bind(limits.players)
    .bind(limits.cpus)
    .bind(user.id)
    .bind(limits.memory)
    .bind(limits.players)
    .bind(limits.cpus)
    .execute(&app.db)
    .await?;
    if result.rows_affected() != 1 {
        return Err(ApiError::Invalid);
    }
    Ok(Json(json!(limits)))
}

fn default_cpus() -> u16 {
    2
}

#[derive(Clone, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    running: bool,
    memory: u16,
    players: u16,
    version: String,
    #[serde(default = "default_cpus")]
    cpus: u16,
}

pub async fn configure(
    user: User,
    State(app): State<App>,
    Query(target): Query<Target>,
    Json(change): Json<Change>,
) -> ApiResult<Json<Value>> {
    let owner = target.owner.unwrap_or(user.id);
    let mut tx = app.db.begin_with("BEGIN IMMEDIATE").await?;
    let row = access::lookup(&mut tx, user.id, owner).await?;
    if !row.get::<bool, _>("linked") {
        return Err(ApiError::NotFound);
    }
    let previous: Config = decode(row.get("config"))?;
    let power = matches!(change, Change::Power { .. });
    let config = change.apply(&previous)?;
    let tuned = previous.memory != config.memory
        || previous.players != config.players
        || previous.cpus != config.cpus;
    let local = row
        .get::<Option<&str>, _>("local_limits")
        .map(decode::<Limits>)
        .transpose()?;
    if owner != user.id
        && (local.is_none()
            || (!power && !row.get::<bool, _>("tune"))
            || config.version != previous.version
            || ((power || previous.running != config.running) && !row.get::<bool, _>("operate")))
    {
        return Err(ApiError::Forbidden);
    }
    let parts: Vec<_> = config.version.split('.').collect();
    if !decode::<Limits>(row.get("limits"))?.fits(&config)
        || (config.running || tuned) && local.as_ref().is_some_and(|l| !l.fits(&config))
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
        .bind(owner)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Json(json!(config)))
}
