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
    permissions,
    presence::{self, Status},
    profiles,
    spaces::{lock_space, member_ids, parse_space_id, push_space_updated, require_manager},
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
pub(crate) async fn member_json(
    conn: &mut PgConnection,
    space_id: Uuid,
    user: Option<Uuid>,
) -> Result<Vec<Value>, Problem> {
    let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT m.space_id, m.user_id, p.username, p.avatar_file_id, m.nickname, \
                COALESCE(g.admin_id = m.user_id, false) AS is_admin, \
                COALESCE(sv.owner_id = m.user_id, false) AS is_owner, m.permissions, \
                {} AS muted_until, COALESCE((SELECT array_agg(mr.role_id ORDER BY r.position) \
                          FROM member_roles mr JOIN roles r ON r.id = mr.role_id AND r.space_id = mr.space_id \
                          WHERE mr.space_id = m.space_id AND mr.user_id = m.user_id), \
                         ARRAY[]::uuid[]) AS role_ids, {} AS joined_at \
         FROM members m LEFT JOIN groups g ON g.space_id = m.space_id \
         LEFT JOIN servers sv ON sv.space_id = m.space_id \
         LEFT JOIN profile_copies p ON p.user_id = m.user_id \
         WHERE m.space_id = $1 AND ($2::uuid IS NULL OR m.user_id = $2) \
         ORDER BY m.joined_at, m.user_id",
        ts("m.muted_until"),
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
                "is_owner": r.get::<bool, _>("is_owner"),
                "role_ids": r.get::<Vec<Uuid>, _>("role_ids"),
                "permissions": r.get::<Vec<String>, _>("permissions"),
                "muted_until": r.get::<Option<String>, _>("muted_until"),
                "joined_at": r.get::<String, _>("joined_at"),
            })
        })
        .collect())
}

pub(crate) async fn one_member(
    conn: &mut PgConnection,
    space_id: Uuid,
    user: Uuid,
) -> Result<Value, Problem> {
    member_json(conn, space_id, Some(user))
        .await?
        .pop()
        .ok_or_else(not_found)
}

pub(crate) async fn is_member(
    conn: &mut PgConnection,
    space_id: Uuid,
    user: Uuid,
) -> Result<bool, Problem> {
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
    let is_server: bool = sqlx::query_scalar("SELECT kind = 'server' FROM spaces WHERE id = $1")
        .bind(space_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(internal)?;
    permissions::require(&mut tx, space_id, me, "invite_members").await?;
    // Même ordre que `create_group` : verrou de paire, copie de l'acteur, copie de la cible.
    Pair::new(me, target).lock(&mut tx).await?;
    profiles::lock_actor(&mut tx, me).await?;
    if is_server {
        // Le plafond de serveurs de la cible se compte sous sa ligne en `FOR UPDATE` (AD-51).
        // Cible supprimée : le refus vient ensuite de l'amitié effacée (`member_add_refused`).
        profiles::lock_exclusive(&mut tx, target)
            .await
            .or_else(|p| {
                if p.code() == ProblemCode::DmRefused {
                    Ok(())
                } else {
                    Err(p)
                }
            })?;
    } else {
        profiles::lock_target(&mut tx, target).await?;
    }
    if is_member(&mut tx, space_id, target).await? {
        return Err(Problem::new(ProblemCode::AlreadyMember));
    }
    refuse_banned(&mut tx, space_id, target).await?;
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
    if is_server {
        let mut deliveries = Deliveries::default();
        let member = join_server(&state, &mut tx, space_id, target, &mut deliveries).await?;
        tx.commit().await.map_err(internal)?;
        deliveries.publish(&state.nats).await;
        return Ok((StatusCode::CREATED, Json(member)).into_response());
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
    let users = member_ids(&mut tx, space_id).await?;
    let mut deliveries = Deliveries::default();
    for user in &users {
        deliveries.push(*user, "member.updated", json!({ "member": member }));
    }
    push_space_updated(&mut tx, &mut deliveries, space_id, &[target]).await?;
    tx.commit().await.map_err(internal)?;
    deliveries.publish(&state.nats).await;
    Ok((StatusCode::CREATED, Json(member)).into_response())
}

/// `403 banned` si `user` figure dans `bans` de l'espace (INV-6). L'appelant tient `spaces` en
/// `FOR UPDATE`.
pub(crate) async fn refuse_banned(
    conn: &mut PgConnection,
    space_id: Uuid,
    user: Uuid,
) -> Result<(), Problem> {
    let banned: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM bans WHERE space_id = $1 AND user_id = $2)",
    )
    .bind(space_id)
    .bind(user)
    .fetch_one(conn)
    .await
    .map_err(internal)?;
    if banned {
        return Err(Problem::new(ProblemCode::Banned));
    }
    Ok(())
}

/// Fonction d'entrée d'un serveur (AD-48) : plafonds `server_max_members` et `server_max_per_user`,
/// inscription de `user`, trames `member.updated` (tous les membres) et `space.updated` (`user`).
/// L'appelant tient `spaces` en `FOR UPDATE` et la copie de `user` en `FOR UPDATE`, et a contrôlé
/// l'absence d'appartenance. Rend le membre ajouté.
pub(crate) async fn join_server(
    state: &AppState,
    tx: &mut PgConnection,
    space_id: Uuid,
    user: Uuid,
    deliveries: &mut Deliveries,
) -> Result<Value, Problem> {
    refuse_banned(&mut *tx, space_id, user).await?;
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM members WHERE space_id = $1")
        .bind(space_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(internal)?;
    if count >= state.config.server_max_members as i64 {
        return Err(Problem::new(ProblemCode::SpaceFull));
    }
    let joined: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM members m JOIN spaces s ON s.id = m.space_id AND s.kind = 'server' \
         WHERE m.user_id = $1",
    )
    .bind(user)
    .fetch_one(&mut *tx)
    .await
    .map_err(internal)?;
    if joined >= state.config.server_max_per_user as i64 {
        return Err(Problem::new(ProblemCode::ServerLimitReached));
    }
    sqlx::query("INSERT INTO members (space_id, user_id) VALUES ($1, $2)")
        .bind(space_id)
        .bind(user)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    let member = one_member(&mut *tx, space_id, user).await?;
    let users = member_ids(&mut *tx, space_id).await?;
    for u in &users {
        deliveries.push(*u, "member.updated", json!({ "member": member }));
    }
    push_space_updated(&mut *tx, deliveries, space_id, &[user]).await?;
    Ok(member)
}

#[derive(Deserialize)]
struct LeaveQuery {
    successor_id: Option<String>,
}

/// Retire `user` de l'espace (règle de départ unique : `leave` et la suppression de compte).
/// Dernier membre : images libérées, groupe supprimé. Sinon `member.left` aux restants, puis
/// `space.updated` si l'admin change (`successor` ou le plus ancien) ou si le propriétaire d'un
/// serveur part (le plus ancien lui succède, sans audit : seule la suppression de compte l'atteint,
/// `leave` refuse le propriétaire). Rend `true` si `user` était admin. L'espace est déjà verrouillé
/// par l'appelant.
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
            .fetch_optional(&mut *tx)
            .await
            .map_err(internal)?
            .unwrap_or(false);
    let was_owner: bool =
        sqlx::query_scalar("SELECT owner_id = $2 FROM servers WHERE space_id = $1")
            .bind(space_id)
            .bind(user)
            .fetch_optional(&mut *tx)
            .await
            .map_err(internal)?
            .unwrap_or(false);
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
        crate::settings::release_images(&mut *tx, space_id).await?;
        sqlx::query("DELETE FROM spaces WHERE id = $1")
            .bind(space_id)
            .execute(&mut *tx)
            .await
            .map_err(internal)?;
    } else {
        if was_owner {
            sqlx::query("UPDATE servers SET owner_id = $2 WHERE space_id = $1")
                .bind(space_id)
                .bind(remaining[0])
                .execute(&mut *tx)
                .await
                .map_err(internal)?;
        }
        let space_changed = was_admin || was_owner;
        if was_admin {
            // `member_ids` est trié par `(joined_at, user_id)` : le premier est le plus ancien.
            let admin = successor.unwrap_or(remaining[0]);
            sqlx::query("UPDATE groups SET admin_id = $2 WHERE space_id = $1")
                .bind(space_id)
                .bind(admin)
                .execute(&mut *tx)
                .await
                .map_err(internal)?;
        }
        for member in &remaining {
            deliveries.push(
                *member,
                "member.left",
                json!({ "space_id": space_id, "user_id": user }),
            );
        }
        if space_changed {
            push_space_updated(&mut *tx, deliveries, space_id, &remaining).await?;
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
    let is_owner: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM servers WHERE space_id = $1 AND owner_id = $2)",
    )
    .bind(space_id)
    .bind(me)
    .fetch_one(&mut *tx)
    .await
    .map_err(internal)?;
    if is_owner {
        return Err(Problem::new(ProblemCode::OwnerCannotLeave));
    }
    let was_admin: bool =
        sqlx::query_scalar("SELECT admin_id = $2 FROM groups WHERE space_id = $1")
            .bind(space_id)
            .bind(me)
            .fetch_optional(&mut *tx)
            .await
            .map_err(internal)?
            .unwrap_or(false);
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

/// Retire `target` d'un espace par sanction (exclusion, bannissement) : ligne `members`
/// supprimée, `member.left` aux restants, puis `space.removed` à la cible en dernier. L'appelant
/// tient `spaces` en `FOR UPDATE`, a contrôlé le droit et la hiérarchie, et publie après le commit.
pub(crate) async fn evict(
    tx: &mut PgConnection,
    space_id: Uuid,
    target: Uuid,
    deliveries: &mut Deliveries,
) -> Result<(), Problem> {
    sqlx::query("DELETE FROM members WHERE space_id = $1 AND user_id = $2")
        .bind(space_id)
        .bind(target)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    let remaining = member_ids(&mut *tx, space_id).await?;
    for user in &remaining {
        deliveries.push(
            *user,
            "member.left",
            json!({ "space_id": space_id, "user_id": target }),
        );
    }
    deliveries.push(target, "space.removed", json!({ "space_id": space_id }));
    Ok(())
}

/// `DELETE /spaces/{space_id}/members/{user_id}` : exclusion, `kick_members` et hiérarchie.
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
    let actor = permissions::require(&mut tx, space_id, me, "kick_members").await?;
    let target = target.map_err(|_| not_found())?;
    if !is_member(&mut tx, space_id, target).await? {
        return Err(not_found());
    }
    let target_rights = permissions::effective(&mut tx, space_id, target).await?;
    if !permissions::Rank::acts_on(actor.rank, target_rights.rank) {
        return Err(Problem::new(ProblemCode::PermissionDenied));
    }
    let mut deliveries = Deliveries::default();
    evict(&mut tx, space_id, target, &mut deliveries).await?;
    audit::record(&mut tx, space_id, me, "member.excluded", Some(target), None).await?;
    tx.commit().await.map_err(internal)?;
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
        require_manager(&mut tx, space_id, me).await?;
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
