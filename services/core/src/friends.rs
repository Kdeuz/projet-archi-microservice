//! Amitié : demandes, acceptation, retrait (AD-31). Chaque écriture prend le verrou de la paire,
//! puis la copie de l'acteur ; chaque transition est un `UPDATE … WHERE status = <attendu>`.

use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{delete, get, post},
};
use common::{ApiJson, AuthUser, Problem, ProblemCode};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{PgConnection, Postgres, Row, Transaction};
use uuid::Uuid;

use crate::{
    delivery::Deliveries,
    pairs::{self, Pair},
    presence::{self, Status},
    profiles,
    state::AppState,
    ts,
};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/friends", get(list_friends))
        .route("/friends/{user_id}", delete(unfriend))
        .route("/friend-requests", get(list_requests).post(request))
        .route("/friend-requests/{friendship_id}", delete(cancel))
        .route("/friend-requests/{friendship_id}/accept", post(accept))
        .route("/friend-requests/{friendship_id}/refuse", post(refuse))
}

fn not_found() -> Problem {
    Problem::new(ProblemCode::NotFound)
}

fn internal(e: sqlx::Error) -> Problem {
    Problem::internal(e)
}

/// `friendship.updated` à l'acteur, puis à l'autre sauf s'il bloque l'acteur : la trame ne doit
/// pas révéler un blocage.
pub(crate) async fn push_friendship(
    tx: &mut PgConnection,
    deliveries: &mut Deliveries,
    id: Uuid,
    actor: Uuid,
    other: Uuid,
    status: &str,
) -> Result<(), Problem> {
    deliveries.push(
        actor,
        "friendship.updated",
        json!({ "friendship_id": id, "user_id": other, "status": status }),
    );
    if !pairs::blocked(tx, other, actor).await? {
        deliveries.push(
            other,
            "friendship.updated",
            json!({ "friendship_id": id, "user_id": actor, "status": status }),
        );
    }
    Ok(())
}

/// Transaction d'écriture sur la paire `(me, other)` : verrou de paire, puis copie de l'acteur.
async fn begin(
    state: &AppState,
    me: Uuid,
    other: Uuid,
) -> Result<(Transaction<'static, Postgres>, Pair), Problem> {
    let mut tx = state.pool.begin().await.map_err(internal)?;
    let pair = Pair::new(me, other);
    pair.lock(&mut tx).await?;
    profiles::lock_actor(&mut tx, me).await?;
    Ok((tx, pair))
}

struct Request {
    id: Uuid,
    requester: Uuid,
    other: Uuid,
}

/// Ligne de la demande `id` vue de `me` ; `None` : inconnue ou `me` hors de la paire.
async fn request_of(pool: &sqlx::PgPool, id: Uuid, me: Uuid) -> Result<Option<Request>, Problem> {
    let row =
        sqlx::query("SELECT user_low, user_high, requester_id FROM friendships WHERE id = $1")
            .bind(id)
            .fetch_optional(pool)
            .await
            .map_err(internal)?;
    Ok(row.and_then(|r| {
        let (low, high): (Uuid, Uuid) = (r.get("user_low"), r.get("user_high"));
        let other = if low == me {
            high
        } else if high == me {
            low
        } else {
            return None;
        };
        Some(Request {
            id,
            requester: r.get("requester_id"),
            other,
        })
    }))
}

fn request_json(
    id: Uuid,
    other: Uuid,
    username: Option<String>,
    status: &str,
    created: String,
) -> Value {
    json!({
        "friendship_id": id, "user_id": other, "username": username,
        "status": status, "created_at": created,
    })
}

async fn username_of(tx: &mut PgConnection, user: Uuid) -> Result<Option<String>, Problem> {
    sqlx::query_scalar("SELECT username FROM profile_copies WHERE user_id = $1")
        .bind(user)
        .fetch_optional(tx)
        .await
        .map(Option::flatten)
        .map_err(internal)
}

/// Présence des deux amis, lue après le commit ; sans réponse, aucune trame de présence.
async fn exchange_presence(state: &AppState, a: Uuid, b: Uuid) {
    let Some(statuses) = presence::query(&state.nats, &[a, b], state.presence_timeout).await else {
        return;
    };
    // La requête de présence peut durer : l'amitié a pu être rompue ou bloquée entre-temps.
    let pair = pairs::Pair::new(a, b);
    let still_friends: Option<bool> = sqlx::query_scalar(
        "SELECT status = 'accepted' FROM friendships WHERE user_low = $1 AND user_high = $2",
    )
    .bind(pair.low)
    .bind(pair.high)
    .fetch_optional(&state.pool)
    .await
    .unwrap_or(None);
    if still_friends != Some(true) {
        return;
    }
    let mut deliveries = Deliveries::default();
    for (to, about) in [(a, b), (b, a)] {
        if let Some(status) = statuses.get(&about) {
            deliveries.push(
                to,
                "presence.updated",
                json!({ "user_id": about, "status": status }),
            );
        }
    }
    deliveries.publish(&state.nats).await;
}

/// `GET /friends`.
async fn list_friends(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Value>, Problem> {
    let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT p.user_id, p.username, p.avatar_file_id, {} AS since \
         FROM friendships f \
         JOIN profile_copies p ON p.user_id = CASE WHEN f.user_low = $1 THEN f.user_high ELSE f.user_low END \
         WHERE f.status = 'accepted' AND (f.user_low = $1 OR f.user_high = $1) \
         ORDER BY f.updated_at, p.user_id",
        ts("f.updated_at")
    )))
    .bind(auth.user_id)
    .fetch_all(&state.pool)
    .await
    .map_err(internal)?;
    let ids: Vec<Uuid> = rows.iter().map(|r| r.get("user_id")).collect();
    let statuses = if ids.is_empty() {
        None
    } else {
        presence::query(&state.nats, &ids, state.presence_timeout).await
    };
    let friends: Vec<Value> = rows
        .iter()
        .map(|r| {
            let id: Uuid = r.get("user_id");
            let status: Option<Status> = statuses.as_ref().and_then(|s| s.get(&id).copied());
            json!({
                "user_id": id,
                "username": r.get::<Option<String>, _>("username"),
                "avatar_file_id": r.get::<Option<Uuid>, _>("avatar_file_id"),
                "presence": status,
                "since": r.get::<String, _>("since"),
            })
        })
        .collect();
    Ok(Json(json!({ "friends": friends })))
}

/// `GET /friend-requests` : les demandes reçues d'un utilisateur que l'appelant bloque sont
/// cachées ; les envoyées restent visibles même si le destinataire bloque.
async fn list_requests(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Value>, Problem> {
    let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT f.id, f.requester_id, p.user_id AS other, p.username, f.status, {} AS created_at \
         FROM friendships f \
         JOIN profile_copies p ON p.user_id = CASE WHEN f.user_low = $1 THEN f.user_high ELSE f.user_low END \
         WHERE f.status = 'requested' AND (f.user_low = $1 OR f.user_high = $1) \
           AND NOT (f.requester_id <> $1 AND EXISTS ( \
               SELECT 1 FROM blocks b WHERE b.blocker_id = $1 AND b.blocked_id = f.requester_id)) \
         ORDER BY f.created_at, f.id",
        ts("f.created_at")
    )))
    .bind(auth.user_id)
    .fetch_all(&state.pool)
    .await
    .map_err(internal)?;
    let (mut incoming, mut outgoing) = (Vec::new(), Vec::new());
    for r in &rows {
        let value = request_json(
            r.get("id"),
            r.get("other"),
            r.get("username"),
            r.get::<String, _>("status").as_str(),
            r.get("created_at"),
        );
        if r.get::<Uuid, _>("requester_id") == auth.user_id {
            outgoing.push(value);
        } else {
            incoming.push(value);
        }
    }
    Ok(Json(json!({ "incoming": incoming, "outgoing": outgoing })))
}

#[derive(Deserialize)]
struct RequestBody {
    username: String,
}

/// `POST /friend-requests`.
async fn request(
    State(state): State<AppState>,
    auth: AuthUser,
    ApiJson(body): ApiJson<RequestBody>,
) -> Result<Response, Problem> {
    let me = auth.user_id;
    let mut tx = state.pool.begin().await.map_err(internal)?;
    let Some(target) = profiles::find_by_username(&mut tx, &body.username).await? else {
        // L'acteur supprimé reçoit `dm_refused` avant `not_found`.
        Pair::new(me, me).lock(&mut tx).await?;
        profiles::lock_actor(&mut tx, me).await?;
        return Err(not_found());
    };
    if target == me {
        return Err(Problem::new(ProblemCode::CannotTargetSelf));
    }
    let pair = Pair::new(me, target);
    pair.lock(&mut tx).await?;
    profiles::lock_actor(&mut tx, me).await?;
    profiles::lock_target(&mut tx, target).await?;
    if !profiles::is_known(&mut tx, target).await? {
        return Err(not_found());
    }
    if pairs::blocked(&mut tx, me, target).await? {
        return Err(Problem::new(ProblemCode::FriendRequestRefused));
    }
    let existing = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT id, requester_id, status, {} AS created_at FROM friendships \
         WHERE user_low = $1 AND user_high = $2",
        ts("created_at")
    )))
    .bind(pair.low)
    .bind(pair.high)
    .fetch_optional(&mut *tx)
    .await
    .map_err(internal)?;
    let username = Some(body.username.clone());
    let mut deliveries = Deliveries::default();
    let (id, status, created, accepted) = match existing {
        Some(row) => {
            let (id, requester): (Uuid, Uuid) = (row.get("id"), row.get("requester_id"));
            let created: String = row.get("created_at");
            match row.get::<String, _>("status").as_str() {
                "accepted" => return Err(Problem::new(ProblemCode::AlreadyFriends)),
                "requested" if requester == me => {
                    return Err(Problem::new(ProblemCode::RequestPending));
                }
                "requested" => {
                    let updated = sqlx::query(
                        "UPDATE friendships SET status = 'accepted', updated_at = now() \
                         WHERE id = $1 AND status = 'requested'",
                    )
                    .bind(id)
                    .execute(&mut *tx)
                    .await
                    .map_err(internal)?
                    .rows_affected();
                    if updated == 0 {
                        return Err(not_found());
                    }
                    (id, "accepted", created, true)
                }
                _ => {
                    let new_id = Uuid::now_v7();
                    let created: String = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
                        "UPDATE friendships SET id = $1, requester_id = $2, status = 'requested', \
                         created_at = now(), updated_at = now() \
                         WHERE id = $3 AND status IN ('refused', 'cancelled', 'removed') \
                         RETURNING {}",
                        ts("created_at")
                    )))
                    .bind(new_id)
                    .bind(me)
                    .bind(id)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(internal)?;
                    (new_id, "requested", created, false)
                }
            }
        }
        None => {
            let id = Uuid::now_v7();
            let created: String = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
                "INSERT INTO friendships (id, user_low, user_high, requester_id, status) \
                 VALUES ($1, $2, $3, $4, 'requested') RETURNING {}",
                ts("created_at")
            )))
            .bind(id)
            .bind(pair.low)
            .bind(pair.high)
            .bind(me)
            .fetch_one(&mut *tx)
            .await
            .map_err(internal)?;
            (id, "requested", created, false)
        }
    };
    push_friendship(&mut tx, &mut deliveries, id, me, target, status).await?;
    tx.commit().await.map_err(internal)?;
    deliveries.publish(&state.nats).await;
    let reply = Json(request_json(id, target, username, status, created));
    if accepted {
        exchange_presence(&state, me, target).await;
        Ok((StatusCode::OK, reply).into_response())
    } else {
        Ok((StatusCode::CREATED, reply).into_response())
    }
}

/// Demande `requested` reçue par `me` et non cachée par un blocage de `me`, sous le verrou ;
/// `new_status` écrit. Rend `(created_at, username de l'auteur)`.
async fn answer(
    state: &AppState,
    me: Uuid,
    id: Uuid,
    new_status: &str,
) -> Result<(Request, String, Option<String>, Deliveries), Problem> {
    let req = request_of(&state.pool, id, me)
        .await?
        .ok_or_else(not_found)?;
    if req.requester == me {
        return Err(not_found());
    }
    let (mut tx, _) = begin(state, me, req.other).await?;
    if pairs::blocked(&mut tx, me, req.other).await? {
        return Err(not_found());
    }
    let created: Option<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "UPDATE friendships SET status = $2, updated_at = now() \
         WHERE id = $1 AND status = 'requested' AND requester_id <> $3 RETURNING {}",
        ts("created_at")
    )))
    .bind(id)
    .bind(new_status)
    .bind(me)
    .fetch_optional(&mut *tx)
    .await
    .map_err(internal)?;
    let created = created.ok_or_else(not_found)?;
    let username = username_of(&mut tx, req.other).await?;
    let mut deliveries = Deliveries::default();
    push_friendship(&mut tx, &mut deliveries, id, me, req.other, new_status).await?;
    tx.commit().await.map_err(internal)?;
    Ok((req, created, username, deliveries))
}

/// `POST /friend-requests/{id}/accept`.
async fn accept(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>, Problem> {
    let (req, created, username, deliveries) = answer(&state, auth.user_id, id, "accepted").await?;
    deliveries.publish(&state.nats).await;
    exchange_presence(&state, auth.user_id, req.other).await;
    Ok(Json(request_json(
        req.id, req.other, username, "accepted", created,
    )))
}

/// `POST /friend-requests/{id}/refuse`.
async fn refuse(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, Problem> {
    let (_, _, _, deliveries) = answer(&state, auth.user_id, id, "refused").await?;
    deliveries.publish(&state.nats).await;
    Ok(StatusCode::NO_CONTENT)
}

/// `DELETE /friend-requests/{id}` : l'auteur seul. La trame ne part pas vers un destinataire qui
/// bloque l'auteur.
async fn cancel(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, Problem> {
    let me = auth.user_id;
    let req = request_of(&state.pool, id, me)
        .await?
        .ok_or_else(not_found)?;
    if req.requester != me {
        return Err(not_found());
    }
    let (mut tx, _) = begin(&state, me, req.other).await?;
    let updated = sqlx::query(
        "UPDATE friendships SET status = 'cancelled', updated_at = now() \
         WHERE id = $1 AND status = 'requested' AND requester_id = $2",
    )
    .bind(id)
    .bind(me)
    .execute(&mut *tx)
    .await
    .map_err(internal)?
    .rows_affected();
    if updated == 0 {
        return Err(not_found());
    }
    let mut deliveries = Deliveries::default();
    push_friendship(&mut tx, &mut deliveries, id, me, req.other, "cancelled").await?;
    tx.commit().await.map_err(internal)?;
    deliveries.publish(&state.nats).await;
    Ok(StatusCode::NO_CONTENT)
}

/// `DELETE /friends/{user_id}`.
async fn unfriend(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(other): Path<Uuid>,
) -> Result<StatusCode, Problem> {
    let me = auth.user_id;
    let (mut tx, pair) = begin(&state, me, other).await?;
    let id: Option<Uuid> = sqlx::query_scalar(
        "UPDATE friendships SET status = 'removed', updated_at = now() \
         WHERE user_low = $1 AND user_high = $2 AND status = 'accepted' RETURNING id",
    )
    .bind(pair.low)
    .bind(pair.high)
    .fetch_optional(&mut *tx)
    .await
    .map_err(internal)?;
    let id = id.ok_or_else(not_found)?;
    let mut deliveries = Deliveries::default();
    push_friendship(&mut tx, &mut deliveries, id, me, other, "removed").await?;
    tx.commit().await.map_err(internal)?;
    deliveries.publish(&state.nats).await;
    Ok(StatusCode::NO_CONTENT)
}
