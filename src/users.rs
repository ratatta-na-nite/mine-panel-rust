use crate::{
    App,
    auth::hash_new_password,
    error::{ApiError, ApiResult},
};
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use email_address::EmailAddress;
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::SqliteConnection;
use std::collections::{BTreeMap, BTreeSet};

const SERVER_RIGHTS: [&str; 5] = [
    "viewLogs",
    "useConsole",
    "viewServerFiles",
    "useServerFiles",
    "changeServerVersion",
];
type ServerPermissions = BTreeMap<String, BTreeSet<String>>;

pub const PERMISSIONS: [&str; 10] = [
    "manageUsers",
    "accessAllServers",
    "viewLogs",
    "useConsole",
    "viewGlobalFiles",
    "useGlobalFiles",
    "viewServerFiles",
    "useServerFiles",
    "changeServerVersion",
    "useApiTokens",
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewUser {
    username: String,
    email: Option<String>,
    password: String,
}

pub struct User {
    pub id: i64,
    pub username: String,
    email: Option<String>,
    role: String,
    active: bool,
    all_servers: bool,
    server_access: BTreeSet<String>,
    permissions: BTreeMap<String, bool>,
    server_permissions: ServerPermissions,
    access_revision: i64,
}

impl sqlx::FromRow<'_, sqlx::sqlite::SqliteRow> for User {
    fn from_row(row: &sqlx::sqlite::SqliteRow) -> Result<Self, sqlx::Error> {
        use sqlx::Row;
        Ok(Self {
            id: row.try_get("id")?,
            username: row.try_get("username")?,
            email: row.try_get("email")?,
            role: row.try_get("role")?,
            active: row.try_get("active")?,
            all_servers: row.try_get("all_servers")?,
            server_access: serde_json::from_str(row.try_get("server_access")?)
                .map_err(|err| sqlx::Error::Decode(Box::new(err)))?,
            permissions: serde_json::from_str(row.try_get("permissions")?)
                .map_err(|err| sqlx::Error::Decode(Box::new(err)))?,
            server_permissions: serde_json::from_str(row.try_get("server_permissions")?)
                .map_err(|err| sqlx::Error::Decode(Box::new(err)))?,
            access_revision: row.try_get("access_revision")?,
        })
    }
}

impl User {
    pub fn admin(&self) -> bool {
        self.role == "ADMIN"
    }

    pub fn require_admin(&self) -> ApiResult<()> {
        if self.admin() {
            Ok(())
        } else {
            Err(ApiError::Forbidden)
        }
    }

    pub fn can_see(&self, id: &str) -> bool {
        self.admin() || self.all_servers || self.server_access.contains(id)
    }

    pub fn can(&self, right: &str) -> bool {
        self.admin()
            || if right == "accessAllServers" {
                self.all_servers
            } else {
                self.permissions.get(right) == Some(&true)
            }
    }

    pub fn require(&self, right: &str) -> ApiResult<()> {
        self.can(right).then_some(()).ok_or(ApiError::Forbidden)
    }

    // An explicit list replaces the defaults. An empty list grants only visibility.
    pub fn require_on(&self, id: &str, right: &str) -> ApiResult<()> {
        if !self.can_see(id) {
            return Err(ApiError::ServerNotFound);
        }
        let granted = self
            .server_permissions
            .get(id)
            .map_or_else(|| self.can(right), |rights| rights.contains(right));
        (self.admin() || granted)
            .then_some(())
            .ok_or(ApiError::Forbidden)
    }

    pub fn effective_permissions(&self, id: &str) -> BTreeMap<&'static str, bool> {
        SERVER_RIGHTS
            .into_iter()
            .map(|key| (key, self.require_on(id, key).is_ok()))
            .collect()
    }

    fn access(&self) -> Value {
        let permissions: BTreeMap<_, _> = SERVER_RIGHTS
            .into_iter()
            .chain(["manageUsers", "accessAllServers"])
            .map(|name| (name, self.can(name)))
            .collect();
        json!({
            "serverAccess": self.server_access,
            "serverPermissions": self.server_permissions,
            "permissions": permissions
        })
    }

    pub fn session(&self) -> Value {
        json!({"userId":self.id, "username":self.username, "role":self.role, "access":self.access()})
    }

    fn profile(&self) -> Value {
        json!({
            "id": self.id, "username": self.username, "email": self.email, "role": self.role,
            "isActive": self.active, "access": self.access(), "accessRevision": self.access_revision
        })
    }
}

impl NewUser {
    pub async fn prepare(mut self, require_email: bool) -> ApiResult<Self> {
        self.username = self.username.trim().to_owned();
        self.email = self.email.map(|s| s.trim().to_lowercase());
        if self.username.is_empty()
            || self.username.len() > 64
            || self.username.contains('@')
            || self.username.chars().any(char::is_control)
            || (require_email && self.email.is_none())
            || self.email.as_ref().is_some_and(|s| {
                !EmailAddress::is_valid(s)
                    || !s
                        .rsplit_once('@')
                        .is_some_and(|(_, domain)| domain.contains('.'))
                    || s.contains(['<', '>'])
            })
        {
            return Err(ApiError::Invalid);
        }
        self.password = hash_new_password(self.password).await?;
        Ok(self)
    }

    pub async fn insert(self, conn: &mut SqliteConnection, admin: bool) -> ApiResult<User> {
        // The test for the first account and its creation must be one SQLite statement.
        sqlx::query_as(
            "INSERT INTO users(username, email, password_hash, role)
            SELECT ?, ?, ?, ? WHERE ? OR NOT EXISTS(SELECT 1 FROM users)
            RETURNING id, username, email, role, active, all_servers, server_access, permissions, server_permissions, access_revision",
        )
        .bind(self.username)
        .bind(self.email)
        .bind(self.password)
        .bind(if admin { "ADMIN" } else { "USER" })
        .bind(!admin)
        .fetch_optional(conn)
        .await?
        .ok_or(ApiError::Conflict)
    }
}

pub async fn create(
    actor: User,
    State(app): State<App>,
    Json(data): Json<NewUser>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    actor.require("manageUsers")?;
    app.password_limit.check()?;
    let data = data.prepare(false).await?;
    let mut conn = app.db.acquire().await?;
    let user = data.insert(&mut conn, false).await?;
    Ok((StatusCode::CREATED, Json(user.profile())))
}

pub async fn list(actor: User, State(app): State<App>) -> ApiResult<Json<Vec<Value>>> {
    actor.require("manageUsers")?;
    let users = sqlx::query_as::<_, User>(
        "SELECT id, username, email, role, active, all_servers, server_access, permissions, server_permissions, access_revision FROM users ORDER BY id")
        .fetch_all(&app.db).await?;
    Ok(Json(users.iter().map(User::profile).collect()))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AccessPatch {
    is_active: Option<bool>,
    server_access: Option<BTreeSet<String>>,
    permissions: Option<BTreeMap<String, bool>>,
    server_permissions: Option<ServerPermissions>,
    access_revision: Option<i64>,
}

impl AccessPatch {
    fn apply(self, user: &mut User, exists: impl Fn(&str) -> bool) -> ApiResult<()> {
        if self
            .access_revision
            .is_some_and(|revision| revision != user.access_revision)
        {
            return Err(ApiError::AccessConflict);
        }
        if let Some(ids) = self.server_access {
            if ids.iter().any(|id| !exists(id)) {
                return Err(ApiError::Invalid);
            }
            user.server_access = ids;
        }
        let mut flags = self.permissions.unwrap_or_default();
        user.all_servers = flags.remove("accessAllServers").unwrap_or(user.all_servers);
        if flags.keys().any(|k| !PERMISSIONS.contains(&k.as_str())) {
            return Err(ApiError::Invalid);
        }
        user.permissions.extend(flags);
        user.active = self.is_active.unwrap_or(user.active);
        if let Some(overrides) = self.server_permissions {
            for (server, rights) in &overrides {
                if !exists(server)
                    || !user.can_see(server)
                    || rights
                        .iter()
                        .any(|right| !SERVER_RIGHTS.contains(&right.as_str()))
                {
                    return Err(ApiError::Invalid);
                }
            }
            user.server_permissions = overrides;
        } else if !user.all_servers {
            user.server_permissions
                .retain(|id, _| user.server_access.contains(id));
        }
        user.access_revision += 1;
        Ok(())
    }
}

pub async fn update_access(
    actor: User,
    State(app): State<App>,
    Path(id): Path<i64>,
    Json(patch): Json<AccessPatch>,
) -> ApiResult<Json<Value>> {
    actor.require_admin()?;
    if id == actor.id {
        return Err(ApiError::Forbidden);
    }
    // Hold membership stable through the commit, including against concurrent archival.
    let servers = app.servers.read().await;
    let mut tx = app.db.begin_with("BEGIN IMMEDIATE").await?;
    let mut user = sqlx::query_as::<_, User>(
        "SELECT id, username, email, role, active, all_servers, server_access, permissions, server_permissions, access_revision
         FROM users WHERE id=? AND role='USER'")
        .bind(id).fetch_optional(&mut *tx).await?.ok_or(ApiError::NotFound)?;
    patch.apply(&mut user, |server| servers.contains_key(server))?;
    sqlx::query(
        "UPDATE users SET active=?, all_servers=?, server_access=?, permissions=?,
        server_permissions=?, access_revision=? WHERE id=?",
    )
    .bind(user.active)
    .bind(user.all_servers)
    .bind(json!(user.server_access).to_string())
    .bind(json!(user.permissions).to_string())
    .bind(json!(user.server_permissions).to_string())
    .bind(user.access_revision)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    if !user.active {
        sqlx::query("DELETE FROM sessions WHERE user_id=?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(Json(user.profile()))
}
