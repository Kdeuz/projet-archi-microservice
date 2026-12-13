//! Blocage (AD-31). Pour le bloqué, chaque réponse et chaque trame égale celle d'un retrait
//! d'ami ou d'une demande sans réponse : `block.updated` ne part qu'à l'auteur.

use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    routing::{get, put},
};
use common::{AuthUser, Problem, ProblemCode};
use serde_json::{Value, json};
use sqlx::Row;
use uuid::Uuid;

use crate::{
    delivery::Deliveries, friends::push_friendship, pairs::Pair, profiles, state::AppState, ts,
};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/blocks", get(list))
        .route("/blocks/{user_id}", put(block).delete(unblock))
}

/// `GET /blocks`.
async fn list(State(state): State<AppState>, auth: AuthUser) -> Result<Json<Value>, Problem> {
    let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT b.blocked_id, p.username, {} AS since \
         FROM blocks b LEFT JOIN profile_copies p ON p.user_id = b.blocked_id \
         WHERE b.blocker_id = $1 ORDER BY b.created_at, b.blocked_id",
        ts("b.created_at")
    )))
    .bind(auth.user_id)
    .fetch_all(&state.pool)
    .await
    .map_err(Problem::internal)?;
    let blocks: Vec<Value> = rows
        .iter()
        .map(|r| {
            json!({
                "user_id": r.get::<Uuid, _>("blocked_id"),
                "username": r.get::<Option<String>, _>("username"),
                "since": r.get::<String, _>("since"),
            })
        })
        .collect();
    Ok(Json(json!({ "blocks": blocks })))
}

/// `PUT /blocks/{user_id}` : idempotent. Amitié `accepted` → `removed` ; demande de l'auteur →
/// `cancelled` ; demande du bloqué inchangée.
async fn block(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(target): Path<Uuid>,
) -> Result<StatusCode, Problem> {
    let me = auth.user_id;
    if target == me {
        return Err(Problem::new(ProblemCode::CannotTargetSelf));
    }
    let mut tx = state.pool.begin().await.map_err(Problem::internal)?;
    let pair = Pair::new(me, target);
    pair.lock(&mut tx).await?;
    profiles::lock_actor(&mut tx, me).await?;
    profiles::lock_target(&mut tx, target).await?;
    if !profiles::is_known(&mut tx, target).await? {
        return Err(Problem::new(ProblemCode::NotFound));
    }
    let inserted = sqlx::query(
        "INSERT INTO blocks (blocker_id, blocked_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
    )
    .bind(me)
    .bind(target)
    .execute(&mut *tx)
    .await
    .map_err(Problem::internal)?
    .rows_affected();
    if inserted == 0 {
        return Ok(StatusCode::NO_CONTENT);
    }
    let mut deliveries = Deliveries::default();
    for (from, to, own_only) in [
        ("accepted", "removed", false),
        ("requested", "cancelled", true),
    ] {
        let id: Option<Uuid> = sqlx::query_scalar(
            "UPDATE friendships SET status = $3, updated_at = now() \
             WHERE user_low = $1 AND user_high = $2 AND status = $4 \
               AND ($5 = false OR requester_id = $6) \
             RETURNING id",
        )
        .bind(pair.low)
        .bind(pair.high)
        .bind(to)
        .bind(from)
        .bind(own_only)
        .bind(me)
        .fetch_optional(&mut *tx)
        .await
        .map_err(Problem::internal)?;
        if let Some(id) = id {
            push_friendship(&mut tx, &mut deliveries, id, me, target, to).await?;
        }
    }
    deliveries.push(
        me,
        "block.updated",
        json!({ "user_id": target, "blocked": true }),
    );
    tx.commit().await.map_err(Problem::internal)?;
    deliveries.publish(&state.nats).await;
    Ok(StatusCode::NO_CONTENT)
}

/// `DELETE /blocks/{user_id}` : idempotent ; l'amitié reste `removed`.
async fn unblock(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(target): Path<Uuid>,
) -> Result<StatusCode, Problem> {
    let me = auth.user_id;
    let mut tx = state.pool.begin().await.map_err(Problem::internal)?;
    Pair::new(me, target).lock(&mut tx).await?;
    profiles::lock_actor(&mut tx, me).await?;
    let deleted = sqlx::query("DELETE FROM blocks WHERE blocker_id = $1 AND blocked_id = $2")
        .bind(me)
        .bind(target)
        .execute(&mut *tx)
        .await
        .map_err(Problem::internal)?
        .rows_affected();
    let mut deliveries = Deliveries::default();
    if deleted > 0 {
        deliveries.push(
            me,
            "block.updated",
            json!({ "user_id": target, "blocked": false }),
        );
    }
    tx.commit().await.map_err(Problem::internal)?;
    deliveries.publish(&state.nats).await;
    Ok(StatusCode::NO_CONTENT)
}
