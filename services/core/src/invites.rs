//! Liens d'invitation d'un serveur : création, liste, révocation, aperçu et entrée (AD-48,
//! AD-51). L'entrée passe par `members::join_server`, qui rend seule les refus de taille et de
//! plafond (INV-6). Un non-membre reçoit `404` avant tout autre contrôle sur
//! `/servers/{id}/invites…` (INV-2).

use axum::{
    Json, Router,
    body::Bytes,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{delete, get, post},
};
use common::{AuthUser, Problem, ProblemCode};
use rand::distr::{Alphanumeric, SampleString};
use serde_json::{Map, Value, json};
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::{
    conversations::{internal, not_found},
    delivery::Deliveries,
    members, permissions, profiles,
    spaces::{lock_space, parse_space_id, space_json, validation},
    state::AppState,
    ts,
};

/// Longueur du code d'un lien.
const CODE_LENGTH: usize = 12;
/// Essais de tirage d'un code avant d'abandonner.
const CODE_ATTEMPTS: usize = 3;
/// Durées de vie proposées, en secondes.
const MAX_AGE_SECONDS: [i64; 6] = [1800, 3600, 21600, 43200, 86400, 604800];
/// Durée de vie par défaut : un jour.
const DEFAULT_MAX_AGE_SECONDS: i64 = 86400;
/// Nombres d'utilisations proposés.
const MAX_USES: [i64; 6] = [1, 5, 10, 25, 50, 100];

/// Lien actif (définition unique) : ni révoqué, ni expiré, ni épuisé. Colonnes de `invites`.
const ACTIVE: &str = "(revoked_at IS NULL AND (expires_at IS NULL OR expires_at > now()) \
                      AND (max_uses IS NULL OR uses < max_uses))";

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/servers/{space_id}/invites",
            post(create_invite).get(list_invites),
        )
        .route("/servers/{space_id}/invites/{code}", delete(revoke_invite))
        .route("/invites/{code}", get(preview))
        .route("/invites/{code}/accept", post(accept))
}

/// Code d'un chemin : 12 caractères alphanumériques, sinon `404` sans requête.
fn parse_code(raw: &str) -> Result<&str, Problem> {
    if raw.len() == CODE_LENGTH && raw.bytes().all(|b| b.is_ascii_alphanumeric()) {
        Ok(raw)
    } else {
        Err(not_found())
    }
}

fn new_code() -> String {
    Alphanumeric.sample_string(&mut rand::rng(), CODE_LENGTH)
}

/// Colonnes d'un lien rendu au client.
fn invite_columns() -> String {
    format!(
        "code, space_id, creator_id, {} AS created_at, {} AS expires_at, max_uses, uses",
        ts("created_at"),
        ts("expires_at"),
    )
}

fn invite_json(row: &sqlx::postgres::PgRow) -> Value {
    json!({
        "code": row.get::<String, _>("code"),
        "space_id": row.get::<Uuid, _>("space_id"),
        "creator_id": row.get::<Option<Uuid>, _>("creator_id"),
        "created_at": row.get::<String, _>("created_at"),
        "expires_at": row.get::<Option<String>, _>("expires_at"),
        "max_uses": row.get::<Option<i32>, _>("max_uses"),
        "uses": row.get::<i32, _>("uses"),
    })
}

/// Membre d'un serveur (`kind = 'server'`) ; sinon `404`.
async fn require_server_member(
    conn: &mut PgConnection,
    space_id: Uuid,
    me: Uuid,
) -> Result<(), Problem> {
    let member: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM members m JOIN spaces s ON s.id = m.space_id \
         WHERE m.space_id = $1 AND m.user_id = $2 AND s.kind = 'server')",
    )
    .bind(space_id)
    .bind(me)
    .fetch_one(conn)
    .await
    .map_err(internal)?;
    if member { Ok(()) } else { Err(not_found()) }
}

/// Valeur d'un champ du corps : absente, `default` ; `null`, sans limite ; sinon un entier de
/// `allowed`.
fn choice(
    body: &Map<String, Value>,
    field: &str,
    allowed: &[i64],
    default: Option<i64>,
) -> Result<Option<i64>, Problem> {
    match body.get(field) {
        None => Ok(default),
        Some(Value::Null) => Ok(None),
        Some(v) => match v.as_i64() {
            Some(n) if allowed.contains(&n) => Ok(Some(n)),
            _ => Err(validation(field)),
        },
    }
}

/// `POST /servers/{space_id}/invites`.
async fn create_invite(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(raw): Path<String>,
    body: Bytes,
) -> Result<Response, Problem> {
    let me = auth.user_id;
    let space_id = parse_space_id(&raw)?;
    let mut tx = state.pool.begin().await.map_err(internal)?;
    lock_space(&mut tx, space_id, me).await?;
    require_server_member(&mut tx, space_id, me).await?;
    permissions::require(&mut tx, space_id, me, "invite_members").await?;

    let fields = if body.is_empty() {
        Map::new()
    } else {
        match serde_json::from_slice::<Value>(&body) {
            Ok(Value::Object(map)) => map,
            _ => return Err(validation("body")),
        }
    };
    let max_age = choice(
        &fields,
        "max_age_seconds",
        &MAX_AGE_SECONDS,
        Some(DEFAULT_MAX_AGE_SECONDS),
    )?;
    let max_uses = choice(&fields, "max_uses", &MAX_USES, None)?;

    for _ in 0..CODE_ATTEMPTS {
        let code = new_code();
        let inserted = sqlx::query(
            "INSERT INTO invites (code, space_id, creator_id, expires_at, max_uses) \
             VALUES ($1, $2, $3, CASE WHEN $4::bigint IS NULL THEN NULL \
                                      ELSE now() + make_interval(secs => $4::bigint) END, $5) \
             ON CONFLICT (code) DO NOTHING",
        )
        .bind(&code)
        .bind(space_id)
        .bind(me)
        .bind(max_age)
        .bind(max_uses.map(|n| n as i32))
        .execute(&mut *tx)
        .await
        .map_err(internal)?
        .rows_affected();
        if inserted == 1 {
            let row = sqlx::query(sqlx::AssertSqlSafe(format!(
                "SELECT {} FROM invites WHERE code = $1",
                invite_columns()
            )))
            .bind(&code)
            .fetch_one(&mut *tx)
            .await
            .map_err(internal)?;
            tx.commit().await.map_err(internal)?;
            return Ok((StatusCode::CREATED, Json(invite_json(&row))).into_response());
        }
    }
    Err(Problem::internal("code d'invitation toujours en collision"))
}

/// `GET /servers/{space_id}/invites` : le propriétaire voit tous les liens actifs, un autre
/// membre les siens.
async fn list_invites(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(raw): Path<String>,
) -> Result<Json<Value>, Problem> {
    let me = auth.user_id;
    let space_id = parse_space_id(&raw)?;
    let mut conn = state.pool.acquire().await.map_err(internal)?;
    require_server_member(&mut conn, space_id, me).await?;
    let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {} FROM invites i \
         WHERE i.space_id = $1 AND {ACTIVE} \
           AND (i.creator_id = $2 \
                OR EXISTS (SELECT 1 FROM servers sv WHERE sv.space_id = $1 AND sv.owner_id = $2)) \
         ORDER BY i.created_at, i.code",
        invite_columns()
    )))
    .bind(space_id)
    .bind(me)
    .fetch_all(&mut *conn)
    .await
    .map_err(internal)?;
    let invites: Vec<Value> = rows.iter().map(invite_json).collect();
    Ok(Json(json!({ "invites": invites })))
}

/// `DELETE /servers/{space_id}/invites/{code}` : propriétaire ou créateur ; rejouable.
async fn revoke_invite(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((raw, code)): Path<(String, String)>,
) -> Result<StatusCode, Problem> {
    let me = auth.user_id;
    let space_id = parse_space_id(&raw)?;
    let mut conn = state.pool.acquire().await.map_err(internal)?;
    require_server_member(&mut conn, space_id, me).await?;
    let code = parse_code(&code)?;
    let creator: Option<Option<Uuid>> =
        sqlx::query_scalar("SELECT creator_id FROM invites WHERE code = $1 AND space_id = $2")
            .bind(code)
            .bind(space_id)
            .fetch_optional(&mut *conn)
            .await
            .map_err(internal)?;
    let creator = creator.ok_or_else(not_found)?;
    let owner: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM servers WHERE space_id = $1 AND owner_id = $2)",
    )
    .bind(space_id)
    .bind(me)
    .fetch_one(&mut *conn)
    .await
    .map_err(internal)?;
    if !owner && creator != Some(me) {
        return Err(Problem::new(ProblemCode::PermissionDenied));
    }
    sqlx::query("UPDATE invites SET revoked_at = now() WHERE code = $1 AND revoked_at IS NULL")
        .bind(code)
        .execute(&mut *conn)
        .await
        .map_err(internal)?;
    Ok(StatusCode::NO_CONTENT)
}

/// `GET /invites/{code}` : aperçu, sans conversation ni message (INV-2).
async fn preview(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(raw): Path<String>,
) -> Result<Json<Value>, Problem> {
    let code = parse_code(&raw)?;
    let row = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT i.code, {} AS expires_at, {ACTIVE} AS active, s.id AS space_id, s.name, \
                s.icon_file_id, \
                (SELECT count(*) FROM members m WHERE m.space_id = s.id) AS member_count, \
                EXISTS (SELECT 1 FROM members m WHERE m.space_id = s.id AND m.user_id = $2) \
                    AS is_member \
         FROM invites i JOIN spaces s ON s.id = i.space_id WHERE i.code = $1",
        ts("i.expires_at"),
    )))
    .bind(code)
    .bind(auth.user_id)
    .fetch_optional(&state.pool)
    .await
    .map_err(internal)?
    .ok_or_else(not_found)?;
    if !row.get::<bool, _>("active") {
        return Err(Problem::new(ProblemCode::InviteExpired));
    }
    Ok(Json(json!({
        "code": row.get::<String, _>("code"),
        "expires_at": row.get::<Option<String>, _>("expires_at"),
        "space": {
            "space_id": row.get::<Uuid, _>("space_id"),
            "name": row.get::<Option<String>, _>("name"),
            "icon_file_id": row.get::<Option<Uuid>, _>("icon_file_id"),
            "member_count": row.get::<i64, _>("member_count"),
        },
        "is_member": row.get::<bool, _>("is_member"),
    })))
}

/// `POST /invites/{code}/accept`. Verrous : `spaces`, `invites`, copie de profil de l'entrant.
async fn accept(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(raw): Path<String>,
) -> Result<Response, Problem> {
    let me = auth.user_id;
    let code = parse_code(&raw)?;
    let mut tx = state.pool.begin().await.map_err(internal)?;

    let space_id: Uuid = sqlx::query_scalar("SELECT space_id FROM invites WHERE code = $1")
        .bind(code)
        .fetch_optional(&mut *tx)
        .await
        .map_err(internal)?
        .ok_or_else(not_found)?;
    let locked: Option<Uuid> = sqlx::query_scalar("SELECT id FROM spaces WHERE id = $1 FOR UPDATE")
        .bind(space_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(internal)?;
    if locked.is_none() {
        return Err(not_found());
    }
    let active: bool = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT {ACTIVE} FROM invites WHERE code = $1 FOR UPDATE"
    )))
    .bind(code)
    .fetch_optional(&mut *tx)
    .await
    .map_err(internal)?
    .ok_or_else(not_found)?;
    let member: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM members WHERE space_id = $1 AND user_id = $2)",
    )
    .bind(space_id)
    .bind(me)
    .fetch_one(&mut *tx)
    .await
    .map_err(internal)?;
    if member {
        let space = space_json(&mut tx, &[space_id], me)
            .await?
            .pop()
            .ok_or_else(not_found)?;
        tx.commit().await.map_err(internal)?;
        return Ok((StatusCode::OK, Json(space)).into_response());
    }
    // Ordre des refus : `200` membre, `403 banned`, `410`, `409`.
    members::refuse_banned(&mut tx, space_id, me).await?;
    if !active {
        return Err(Problem::new(ProblemCode::InviteExpired));
    }
    profiles::lock_exclusive(&mut tx, me).await?;

    let mut deliveries = Deliveries::default();
    members::join_server(&state, &mut tx, space_id, me, &mut deliveries).await?;
    sqlx::query("UPDATE invites SET uses = uses + 1 WHERE code = $1")
        .bind(code)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    let space = space_json(&mut tx, &[space_id], me)
        .await?
        .pop()
        .ok_or_else(not_found)?;
    tx.commit().await.map_err(internal)?;
    deliveries.publish(&state.nats).await;
    Ok((StatusCode::CREATED, Json(space)).into_response())
}
