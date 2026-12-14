//! Serveurs : création et organisation des salons (AD-46, AD-47). Un non-membre reçoit `404`
//! avant tout autre contrôle (INV-2).

use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use common::{ApiJson, AuthUser, Problem, ProblemCode};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::{
    conversations::{internal, not_found},
    delivery::Deliveries,
    profiles,
    spaces::{check_name, parse_space_id, space_json, validation},
    state::AppState,
};

/// Nom du salon créé avec le serveur.
pub const DEFAULT_CHANNEL_NAME: &str = "général";

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/servers", post(create_server))
        .route("/servers/{space_id}/channels", get(list_channels))
}

#[derive(Deserialize)]
struct CreateBody {
    name: String,
}

/// `POST /servers`.
async fn create_server(
    State(state): State<AppState>,
    auth: AuthUser,
    ApiJson(body): ApiJson<CreateBody>,
) -> Result<Response, Problem> {
    let me = auth.user_id;
    if body.name.chars().any(char::is_control) {
        return Err(validation("name"));
    }
    let name = check_name(Some(&body.name), state.config.space_name_max_chars)?
        .ok_or_else(|| validation("name"))?;

    let mut tx = state.pool.begin().await.map_err(internal)?;
    profiles::lock_exclusive(&mut tx, me).await?;
    let joined: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM members m JOIN spaces s ON s.id = m.space_id AND s.kind = 'server' \
         WHERE m.user_id = $1",
    )
    .bind(me)
    .fetch_one(&mut *tx)
    .await
    .map_err(internal)?;
    if joined >= state.config.server_max_per_user as i64 {
        return Err(Problem::new(ProblemCode::ServerLimitReached));
    }
    let space_id = Uuid::now_v7();
    let conversation_id = Uuid::now_v7();
    sqlx::query("INSERT INTO spaces (id, kind, name) VALUES ($1, 'server', $2)")
        .bind(space_id)
        .bind(&name)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    sqlx::query("INSERT INTO servers (space_id, owner_id) VALUES ($1, $2)")
        .bind(space_id)
        .bind(me)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    sqlx::query("INSERT INTO members (space_id, user_id) VALUES ($1, $2)")
        .bind(space_id)
        .bind(me)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    sqlx::query("INSERT INTO conversations (id, kind, space_id) VALUES ($1, 'channel', $2)")
        .bind(conversation_id)
        .bind(space_id)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    sqlx::query(
        "INSERT INTO channels (conversation_id, category_id, name, position) \
         VALUES ($1, NULL, $2, 0)",
    )
    .bind(conversation_id)
    .bind(DEFAULT_CHANNEL_NAME)
    .execute(&mut *tx)
    .await
    .map_err(internal)?;
    let space = space_json(&mut tx, &[space_id])
        .await?
        .pop()
        .ok_or_else(|| Problem::internal("espace créé introuvable"))?;
    tx.commit().await.map_err(internal)?;

    let mut deliveries = Deliveries::default();
    deliveries.push(me, "space.updated", json!({ "space": space }));
    deliveries.publish(&state.nats).await;
    Ok((StatusCode::CREATED, Json(space)).into_response())
}

/// Organisation du serveur : catégories par position, salons hors catégorie d'abord, puis par
/// position de catégorie et position.
pub(crate) async fn layout_json(conn: &mut PgConnection, space_id: Uuid) -> Result<Value, Problem> {
    let categories = sqlx::query(
        "SELECT id, name, position FROM categories WHERE space_id = $1 ORDER BY position, id",
    )
    .bind(space_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(internal)?;
    let channels = sqlx::query(
        "SELECT ch.conversation_id, ch.name, ch.category_id, ch.position \
         FROM channels ch JOIN conversations c ON c.id = ch.conversation_id \
         LEFT JOIN categories cat ON cat.id = ch.category_id \
         WHERE c.space_id = $1 \
         ORDER BY (ch.category_id IS NOT NULL), cat.position, ch.position, ch.conversation_id",
    )
    .bind(space_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(internal)?;
    Ok(json!({
        "space_id": space_id,
        "categories": categories.iter().map(|r| json!({
            "category_id": r.get::<Uuid, _>("id"),
            "space_id": space_id,
            "name": r.get::<String, _>("name"),
            "position": r.get::<i32, _>("position"),
        })).collect::<Vec<_>>(),
        "channels": channels.iter().map(|r| json!({
            "conversation_id": r.get::<Uuid, _>("conversation_id"),
            "space_id": space_id,
            "name": r.get::<String, _>("name"),
            "category_id": r.get::<Option<Uuid>, _>("category_id"),
            "position": r.get::<i32, _>("position"),
        })).collect::<Vec<_>>(),
    }))
}

/// `GET /servers/{space_id}/channels` : non-membre ou groupe, `404`.
async fn list_channels(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(raw): Path<String>,
) -> Result<Json<Value>, Problem> {
    let space_id = parse_space_id(&raw)?;
    let mut conn = state.pool.acquire().await.map_err(internal)?;
    let member: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM members m JOIN spaces s ON s.id = m.space_id \
         WHERE m.space_id = $1 AND m.user_id = $2 AND s.kind = 'server')",
    )
    .bind(space_id)
    .bind(auth.user_id)
    .fetch_one(&mut *conn)
    .await
    .map_err(internal)?;
    if !member {
        return Err(not_found());
    }
    let layout = layout_json(&mut conn, space_id).await?;
    let rows = sqlx::query(
        "SELECT c.id, c.seq, COALESCE(rm.last_read_seq, 0) AS last_read_seq \
         FROM conversations c JOIN channels ch ON ch.conversation_id = c.id \
         LEFT JOIN read_markers rm ON rm.conversation_id = c.id AND rm.user_id = $2 \
         WHERE c.space_id = $1 ORDER BY c.id",
    )
    .bind(space_id)
    .bind(auth.user_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(internal)?;
    let channels: Vec<Value> = rows
        .iter()
        .map(|r| {
            json!({
                "conversation_id": r.get::<Uuid, _>("id"),
                "seq": r.get::<i64, _>("seq"),
                "last_read_seq": r.get::<i64, _>("last_read_seq"),
            })
        })
        .collect();
    Ok(Json(json!({ "layout": layout, "channels": channels })))
}
