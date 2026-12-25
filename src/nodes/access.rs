use super::*;
use sqlx::SqliteConnection;

#[derive(Deserialize)]
pub struct Target {
    pub owner: Option<i64>,
}

pub async fn lookup(
    conn: &mut SqliteConnection,
    actor: i64,
    owner: i64,
) -> ApiResult<sqlx::sqlite::SqliteRow> {
    sqlx::query(
        "SELECT n.config,n.limits,n.local_limits,n.status,n.expires IS NULL AS linked,
        n.last_seen >= unixepoch()-45 AS online,m.operate,m.tune
        FROM nodes n JOIN users u ON u.id=n.owner AND u.active=1
        LEFT JOIN node_members m ON m.owner=n.owner AND m.member=? AND m.expires IS NULL
        WHERE n.owner=? AND (n.expires IS NULL OR n.expires>unixepoch())
        AND (n.owner=? OR m.member IS NOT NULL)",
    )
    .bind(actor)
    .bind(owner)
    .bind(actor)
    .fetch_optional(conn)
    .await?
    .ok_or(ApiError::NotFound)
}

pub async fn list(user: User, State(app): State<App>) -> ApiResult<Json<Value>> {
    let rows = sqlx::query(
        "SELECT m.owner,m.member,u.username,m.invitation,m.operate,m.tune,m.expires
        FROM node_members m JOIN users u ON u.id=CASE WHEN m.owner=? THEN m.member ELSE m.owner END
        WHERE (m.owner=? OR (m.member=? AND u.active=1))
        AND (m.expires IS NULL OR m.expires>unixepoch()) ORDER BY u.username",
    )
    .bind(user.id)
    .bind(user.id)
    .bind(user.id)
    .fetch_all(&app.db)
    .await?;
    Ok(Json(Value::Array(
        rows.into_iter()
            .map(|r| {
                json!({
                    "mine":r.get::<i64,_>("owner")==user.id,
                    "owner":r.get::<i64,_>("owner"),
                    "username":r.get::<String,_>("username"),
                    "id":r.get::<String,_>("invitation"),
                    "operate":r.get::<bool,_>("operate"),
                    "tune":r.get::<bool,_>("tune"),
                    "expires":r.get::<Option<i64>,_>("expires")
                })
            })
            .collect(),
    )))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Grant {
    username: String,
    operate: bool,
    tune: bool,
}

pub async fn grant(
    user: User,
    State(app): State<App>,
    Json(grant): Json<Grant>,
) -> ApiResult<Json<Value>> {
    let mut tx = app.db.begin_with("BEGIN IMMEDIATE").await?;
    sqlx::query("DELETE FROM node_members WHERE owner=? AND expires<=unixepoch()")
        .bind(user.id)
        .execute(&mut *tx)
        .await?;
    let result = sqlx::query(
        "INSERT INTO node_members(owner,member,invitation,expires,operate,tune)
        SELECT n.owner,u.id,?,unixepoch()+86400,?,? FROM nodes n JOIN users u ON u.username=?
        WHERE n.owner=? AND n.expires IS NULL AND n.local_limits IS NOT NULL
        AND u.id<>n.owner AND u.active=1 AND
        (( (SELECT count(*) FROM node_members WHERE owner=n.owner)<20
           AND (SELECT count(*) FROM node_members WHERE member=u.id AND
               (expires IS NULL OR expires>unixepoch()))<100 )
        OR EXISTS(SELECT 1 FROM node_members WHERE owner=n.owner AND member=u.id))
        ON CONFLICT(owner,member) DO UPDATE SET operate=excluded.operate,tune=excluded.tune,
        invitation=CASE WHEN expires IS NULL THEN invitation ELSE excluded.invitation END,
        expires=CASE WHEN expires IS NULL THEN NULL ELSE excluded.expires END",
    )
    .bind(token())
    .bind(grant.operate)
    .bind(grant.tune)
    .bind(grant.username.trim())
    .bind(user.id)
    .execute(&mut *tx)
    .await?;
    if result.rows_affected() != 1 {
        return Err(ApiError::Invalid);
    }
    tx.commit().await?;
    Ok(Json(json!({})))
}

#[derive(Deserialize)]
pub struct Invitation {
    id: String,
}

pub async fn accept(
    user: User,
    State(app): State<App>,
    Json(invite): Json<Invitation>,
) -> ApiResult<Json<Value>> {
    let result = sqlx::query(
        "UPDATE node_members SET expires=NULL WHERE member=? AND invitation=?
        AND expires>unixepoch() AND owner IN (SELECT id FROM users WHERE active=1)",
    )
    .bind(user.id)
    .bind(invite.id)
    .execute(&app.db)
    .await?;
    if result.rows_affected() != 1 {
        return Err(ApiError::NotFound);
    }
    Ok(Json(json!({})))
}

pub async fn remove(
    user: User,
    State(app): State<App>,
    Json(invite): Json<Invitation>,
) -> ApiResult<Json<Value>> {
    sqlx::query("DELETE FROM node_members WHERE invitation=? AND (owner=? OR member=?)")
        .bind(invite.id)
        .bind(user.id)
        .bind(user.id)
        .execute(&app.db)
        .await?;
    Ok(Json(json!({})))
}
