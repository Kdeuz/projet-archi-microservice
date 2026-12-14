//! Membres d'un groupe : liste avec présence, ajout, départ, exclusion, pseudo (AD-38 à AD-40,
//! AD-42, AD-44, AD-45). Toute écriture prend d'abord la ligne `spaces` en `FOR UPDATE`, puis
//! l'appartenance de l'appelant (`404`), avant tout autre contrôle ou lecture du corps (AD-39).
//! Les trames partent après le commit, vers les destinataires lus dans la transaction.

use axum::{
    Json, Router,
    body::Bytes,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{delete, get, put},
};
use common::{ApiQuery, AuthUser, Problem, ProblemCode};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::{
    audit,
    conversations::{internal, not_found},
    delivery::Deliveries,
    messages::parse_body,
    pairs::Pair,
    presence::{self, Status},
    profiles,
    spaces::{
        lock_space, member_ids, parse_space_id, push_space_updated, require_admin, space_json,
    },
    state::AppState,
    ts,
};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/spaces/{space_id}/members",
            get(list_members).post(add_member),
        )
        .route("/spaces/{space_id}/members/me", delete(leave))
        .route("/spaces/{space_id}/members/{user_id}", delete(exclude))
        .route(
            "/spaces/{space_id}/members/{user_id}/nickname",
            put(set_nickname),
        )
}

fn validation(field: &str) -> Problem {
    Problem::new(ProblemCode::ValidationFailed).with_field_error(field, "invalid")
}

/// Membres de l'espace, au format `member` sans `presence`, filtrés par `user` si présent.
async fn member_json(
    conn: &mut PgConnection,
    space_id: Uuid,
    user: Option<Uuid>,
) -> Result<Vec<Value>, Problem> {
    let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT m.space_id, m.user_id, p.username, p.avatar_file_id, m.nickname, \
                g.admin_id = m.user_id AS is_admin, {} AS joined_at \
         FROM members m JOIN groups g ON g.space_id = m.space_id \
         LEFT JOIN profile_copies p ON p.user_id = m.user_id \
         WHERE m.space_id = $1 AND ($2::uuid IS NULL OR m.user_id = $2) \
         ORDER BY m.joined_at, m.user_id",
        ts("m.joined_at")
    )))
    .bind(space_id)
    .bind(user)
    .fetch_all(conn)
    .await
    .map_err(internal)?;
    Ok(rows
        .iter()
        .map(|r| {
            json!({
                "space_id": r.get::<Uuid, _>("space_id"),
                "user_id": r.get::<Uuid, _>("user_id"),
                "username": r.get::<Option<String>, _>("username"),
                "avatar_file_id": r.get::<Option<Uuid>, _>("avatar_file_id"),
                "nickname": r.get::<Option<String>, _>("nickname"),
                "is_admin": r.get::<bool, _>("is_admin"),
                "joined_at": r.get::<String, _>("joined_at"),
            })
        })
        .collect())
}

async fn one_member(conn: &mut PgConnection, space_id: Uuid, user: Uuid) -> Result<Value, Problem> {
    member_json(conn, space_id, Some(user))
        .await?
        .pop()
        .ok_or_else(not_found)
}

async fn is_member(conn: &mut PgConnection, space_id: Uuid, user: Uuid) -> Result<bool, Problem> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM members WHERE space_id = $1 AND user_id = $2)")
        .bind(space_id)
        .bind(user)
        .fetch_one(conn)
        .await
        .map_err(internal)
}

/// `GET /spaces/{space_id}/members`.
async fn list_members(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(raw): Path<String>,
) -> Result<Json<Value>, Problem> {
    let space_id = parse_space_id(&raw)?;
    let mut conn = state.pool.acquire().await.map_err(internal)?;
    if !is_member(&mut conn, space_id, auth.user_id).await? {
        return Err(not_found());
    }
    let mut members = member_json(&mut conn, space_id, None).await?;
    drop(conn);
    let ids: Vec<Uuid> = members
        .iter()
        .filter_map(|m| m["user_id"].as_str()?.parse().ok())
        .collect();
    let statuses = presence::query(&state.nats, &ids, state.presence_timeout).await;
    for member in &mut members {
        let status: Option<Status> = statuses.as_ref().and_then(|s| {
            let id: Uuid = member["user_id"].as_str()?.parse().ok()?;
            s.get(&id).copied()
        });
        member["presence"] = json!(status);
    }
    Ok(Json(json!({ "members": members })))
}

#[derive(Deserialize)]
struct AddBody {
    user_id: Uuid,
}

/// `POST /spaces/{space_id}/members`.
async fn add_member(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(raw): Path<String>,
    body: Bytes,
) -> Result<Response, Problem> {
    let me = auth.user_id;
    let space_id = parse_space_id(&raw)?;
    let mut tx = state.pool.begin().await.map_err(internal)?;
    lock_space(&mut tx, space_id, me).await?;
    let AddBody { user_id: target } = parse_body(&body)?;
    if target == me {
        return Err(Problem::new(ProblemCode::CannotTargetSelf));
    }
    let (admin, policy): (Uuid, String) =
        sqlx::query_as("SELECT admin_id, add_policy FROM groups WHERE space_id = $1")
            .bind(space_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(internal)?;
    if policy == "admin_only" && admin != me {
        return Err(Problem::new(ProblemCode::PermissionDenied));
    }
    // Même ordre que `create_group` : verrou de paire, copie de l'acteur, copie de la cible.
    Pair::new(me, target).lock(&mut tx).await?;
    profiles::lock_actor(&mut tx, me).await?;
    profiles::lock_target(&mut tx, target).await?;
    if is_member(&mut tx, space_id, target).await? {
        return Err(Problem::new(ProblemCode::AlreadyMember));
    }
    let pair = Pair::new(me, target);
    let friends: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM friendships \
         WHERE user_low = $1 AND user_high = $2 AND status = 'accepted')",
    )
    .bind(pair.low)
    .bind(pair.high)
    .fetch_one(&mut *tx)
    .await
    .map_err(internal)?;
    if !friends {
        return Err(Problem::new(ProblemCode::MemberAddRefused));
    }
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM members WHERE space_id = $1")
        .bind(space_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(internal)?;
    if count >= state.config.group_max_members as i64 {
        return Err(Problem::new(ProblemCode::SpaceFull));
    }
    sqlx::query("INSERT INTO members (space_id, user_id) VALUES ($1, $2)")
        .bind(space_id)
        .bind(target)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    let member = one_member(&mut tx, space_id, target).await?;
    let space = space_json(&mut tx, &[space_id])
        .await?
        .pop()
        .ok_or_else(not_found)?;
    let users = member_ids(&mut tx, space_id).await?;
    tx.commit().await.map_err(internal)?;

    let mut deliveries = Deliveries::default();
    for user in &users {
        deliveries.push(*user, "member.updated", json!({ "member": member }));
    }
    deliveries.push(target, "space.updated", json!({ "space": space }));
    deliveries.publish(&state.nats).await;
    Ok((StatusCode::CREATED, Json(member)).into_response())
}

#[derive(Deserialize)]
struct LeaveQuery {
    successor_id: Option<String>,
}

/// Retire `user` de l'espace (règle de départ unique : `leave` et la suppression de compte).
/// Dernier membre : images libérées, groupe supprimé. Sinon `member.left` aux restants, puis
/// `space.updated` si l'admin change (`successor` ou le plus ancien). Rend `true` si `user` était
/// admin. L'espace est déjà verrouillé par l'appelant.
pub(crate) async fn remove_member(
    tx: &mut PgConnection,
    space_id: Uuid,
    user: Uuid,
    successor: Option<Uuid>,
    deliveries: &mut Deliveries,
) -> Result<bool, Problem> {
    let was_admin: bool =
        sqlx::query_scalar("SELECT admin_id = $2 FROM groups WHERE space_id = $1")
            .bind(space_id)
            .bind(user)
            .fetch_one(&mut *tx)
            .await
            .map_err(internal)?;
    let deleted = sqlx::query("DELETE FROM members WHERE space_id = $1 AND user_id = $2")
        .bind(space_id)
        .bind(user)
        .execute(&mut *tx)
        .await
        .map_err(internal)?
        .rows_affected();
    if deleted == 0 {
        return Ok(false);
    }
    let remaining = member_ids(&mut *tx, space_id).await?;
    if remaining.is_empty() {
        let images: Vec<Option<Uuid>> = sqlx::query_scalar(
            "SELECT unnest(ARRAY[icon_file_id, background_file_id]) FROM spaces WHERE id = $1",
        )
        .bind(space_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(internal)?;
        for file_id in images.into_iter().flatten() {
            common::outbox::write(
                &mut *tx,
                "core.file.released",
                json!({ "file_id": file_id, "owner_id": space_id }),
            )
            .await
            .map_err(internal)?;
        }
        sqlx::query("DELETE FROM spaces WHERE id = $1")
            .bind(space_id)
            .execute(&mut *tx)
            .await
            .map_err(internal)?;
    } else {
        let space = if was_admin {
            // `member_ids` est trié par `(joined_at, user_id)` : le premier est le plus ancien.
            let admin = successor.unwrap_or(remaining[0]);
            sqlx::query("UPDATE groups SET admin_id = $2 WHERE space_id = $1")
                .bind(space_id)
                .bind(admin)
                .execute(&mut *tx)
                .await
                .map_err(internal)?;
            Some(
                space_json(&mut *tx, &[space_id])
                    .await?
                    .pop()
                    .ok_or_else(not_found)?,
            )
        } else {
            None
        };
        for member in &remaining {
            deliveries.push(
                *member,
                "member.left",
                json!({ "space_id": space_id, "user_id": user }),
            );
        }
        if let Some(space) = space {
            push_space_updated(deliveries, &remaining, &space);
        }
    }
    Ok(was_admin)
}

/// `DELETE /spaces/{space_id}/members/me?successor_id=`.
async fn leave(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(raw): Path<String>,
    ApiQuery(query): ApiQuery<LeaveQuery>,
) -> Result<StatusCode, Problem> {
    let me = auth.user_id;
    let space_id = parse_space_id(&raw)?;
    let mut tx = state.pool.begin().await.map_err(internal)?;
    lock_space(&mut tx, space_id, me).await?;
    let was_admin: bool =
        sqlx::query_scalar("SELECT admin_id = $2 FROM groups WHERE space_id = $1")
            .bind(space_id)
            .bind(me)
            .fetch_one(&mut *tx)
            .await
            .map_err(internal)?;
    // Le successeur se contrôle avant d'écrire : un refus ne change rien.
    let successor = if was_admin {
        match query.successor_id.as_deref() {
            Some(raw) => {
                let id: Uuid = raw.parse().map_err(|_| validation("successor_id"))?;
                if id == me || !is_member(&mut tx, space_id, id).await? {
                    return Err(validation("successor_id"));
                }
                Some(id)
            }
            None => None,
        }
    } else {
        None
    };
    let mut deliveries = Deliveries::default();
    remove_member(&mut tx, space_id, me, successor, &mut deliveries).await?;
    tx.commit().await.map_err(internal)?;
    deliveries.push(me, "space.removed", json!({ "space_id": space_id }));
    deliveries.publish(&state.nats).await;
    Ok(StatusCode::NO_CONTENT)
}

/// `DELETE /spaces/{space_id}/members/{user_id}` : exclusion, admin seul.
async fn exclude(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((raw, target_raw)): Path<(String, String)>,
) -> Result<StatusCode, Problem> {
    let me = auth.user_id;
    let space_id = parse_space_id(&raw)?;
    let mut tx = state.pool.begin().await.map_err(internal)?;
    lock_space(&mut tx, space_id, me).await?;
    let target: Result<Uuid, _> = target_raw.parse();
    if target == Ok(me) {
        return Err(Problem::new(ProblemCode::CannotTargetSelf));
    }
    require_admin(&mut tx, space_id, me).await?;
    let target = target.map_err(|_| not_found())?;
    if !is_member(&mut tx, space_id, target).await? {
        return Err(not_found());
    }
    sqlx::query("DELETE FROM members WHERE space_id = $1 AND user_id = $2")
        .bind(space_id)
        .bind(target)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    audit::record(&mut tx, space_id, me, "member.excluded", Some(target), None).await?;
    let remaining = member_ids(&mut tx, space_id).await?;
    tx.commit().await.map_err(internal)?;

    let mut deliveries = Deliveries::default();
    for user in &remaining {
        deliveries.push(
            *user,
            "member.left",
            json!({ "space_id": space_id, "user_id": target }),
        );
    }
    deliveries.push(target, "space.removed", json!({ "space_id": space_id }));
    deliveries.publish(&state.nats).await;
    Ok(StatusCode::NO_CONTENT)
}

/// Pseudo rogné, de 1 à `max` valeurs scalaires, sans caractère de contrôle.
fn check_nickname(value: &str, max: usize) -> Result<String, Problem> {
    let nickname = value.trim();
    let length = nickname.chars().count();
    if length == 0 || length > max || nickname.chars().any(char::is_control) {
        return Err(validation("nickname"));
    }
    Ok(nickname.to_owned())
}

/// `PUT /spaces/{space_id}/members/{user_id}/nickname`.
async fn set_nickname(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((raw, target_raw)): Path<(String, String)>,
    body: Bytes,
) -> Result<Json<Value>, Problem> {
    let me = auth.user_id;
    let space_id = parse_space_id(&raw)?;
    let mut tx = state.pool.begin().await.map_err(internal)?;
    lock_space(&mut tx, space_id, me).await?;
    let target: Result<Uuid, _> = target_raw.parse();
    if target != Ok(me) {
        require_admin(&mut tx, space_id, me).await?;
    }
    let target = target.map_err(|_| not_found())?;
    if !is_member(&mut tx, space_id, target).await? {
        return Err(not_found());
    }
    let fields: Map<String, Value> = parse_body(&body)?;
    let nickname = match fields.get("nickname") {
        Some(Value::Null) => None,
        Some(Value::String(value)) => Some(check_nickname(value, state.config.nickname_max_chars)?),
        _ => return Err(validation("nickname")),
    };
    sqlx::query("UPDATE members SET nickname = $3 WHERE space_id = $1 AND user_id = $2")
        .bind(space_id)
        .bind(target)
        .bind(&nickname)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    let member = one_member(&mut tx, space_id, target).await?;
    let users = member_ids(&mut tx, space_id).await?;
    tx.commit().await.map_err(internal)?;

    let mut deliveries = Deliveries::default();
    for user in &users {
        deliveries.push(*user, "member.updated", json!({ "member": member }));
    }
    deliveries.publish(&state.nats).await;
    Ok(Json(member))
}
