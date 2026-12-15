//! Fils (AD-73) : un fil est une conversation `kind = 'thread'` rattachée à un message racine. Son
//! accès est celui de son parent ; son `seq`, son historique et sa saisie lui sont propres.
//! L'ouverture suit le chemin des écritures enrichies (AD-68) : accès `404`, muet `403`, amitié
//! `403`, message `404`, racine dans un fil `422`, état `409`, nom `422`, fil existant `200`.
//! Elle ne crée aucun texte : pas de porte de modération.

use axum::{
    Json, Router,
    body::Bytes,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use common::{ApiQuery, AuthUser, Problem, ProblemCode};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{Row, postgres::PgRow};
use uuid::Uuid;

use crate::{
    conversations::{Access, internal, recipients},
    messages::{
        Write, begin, bump_seq, fetch_message, lock_message, parse_body, publish, require_friends,
        snapshot,
    },
    state::AppState,
    ts,
};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/conversations/{conversation_id}/messages/{message_id}/thread",
            post(open_thread),
        )
        .route(
            "/conversations/{conversation_id}/threads",
            get(list_threads),
        )
}

/// Plus longue valeur scalaire d'un nom de fil (contrat : `thread_name`).
const NAME_MAX_CHARS: usize = 100;

fn validation(field: &str) -> Problem {
    Problem::new(ProblemCode::ValidationFailed).with_field_error(field, "invalid")
}

fn thread_columns() -> String {
    format!(
        "c.id, c.parent_id, c.root_message_id, c.thread_name, c.created_by, {} AS created_at, c.seq",
        ts("c.created_at")
    )
}

/// JSON `thread` du contrat, lu avec `thread_columns`.
pub(crate) fn thread_json(row: &PgRow) -> Value {
    json!({
        "conversation_id": row.get::<Uuid, _>("id"),
        "parent_id": row.get::<Uuid, _>("parent_id"),
        "root_message_id": row.get::<Uuid, _>("root_message_id"),
        "name": row.get::<Option<String>, _>("thread_name"),
        "created_by": row.get::<Option<Uuid>, _>("created_by"),
        "created_at": row.get::<String, _>("created_at"),
        "seq": row.get::<i64, _>("seq"),
    })
}

#[derive(Deserialize)]
struct NameBody {
    name: String,
}

/// Nom rogné, de 1 à 100 valeurs scalaires, sans caractère de contrôle.
fn check_name(raw: &str) -> Result<String, Problem> {
    let name = raw.trim();
    let len = name.chars().count();
    if len == 0 || len > NAME_MAX_CHARS || name.chars().any(char::is_control) {
        return Err(validation("name"));
    }
    Ok(name.to_owned())
}

/// `POST /conversations/{id}/messages/{message_id}/thread`.
async fn open_thread(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((conversation_id, message_id)): Path<(String, String)>,
    body: Bytes,
) -> Result<Response, Problem> {
    let access = Access::load(&state.pool, &conversation_id, auth.user_id).await?;
    let mut tx = begin(&state, &access, Write::Author).await?;
    require_friends(&mut tx, &access).await?;
    let (id, _author, message_state) = lock_message(&mut tx, &access, &message_id).await?;
    if access.parent_id.is_some() {
        return Err(validation("message_id"));
    }
    match message_state.as_str() {
        "deleted" => return Err(Problem::new(ProblemCode::MessageDeleted)),
        "removed" => return Err(Problem::new(ProblemCode::MessageRemoved)),
        _ => {}
    }
    let NameBody { name } = parse_body(&body)?;
    let existing = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {} FROM conversations c WHERE c.root_message_id = $1",
        thread_columns()
    )))
    .bind(id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(internal)?;
    if let Some(row) = existing {
        tx.commit().await.map_err(internal)?;
        return Ok((StatusCode::OK, Json(thread_json(&row))).into_response());
    }
    let name = check_name(&name)?;
    // `seq` du parent seul : le fil naît à `seq = 0`.
    let seq = bump_seq(&mut tx, access.conversation_id).await?;
    let thread_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO conversations (id, kind, space_id, parent_id, root_message_id, thread_name, created_by) \
         VALUES ($1, 'thread', $2, $3, $4, $5, $6)",
    )
    .bind(thread_id)
    .bind(access.space_id())
    .bind(access.conversation_id)
    .bind(id)
    .bind(&name)
    .bind(access.me)
    .execute(&mut *tx)
    .await
    .map_err(internal)?;
    sqlx::query("UPDATE messages SET last_change_seq = $2 WHERE id = $1")
        .bind(id)
        .bind(seq)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    let message = fetch_message(&mut tx, id).await?;
    let users = recipients(&mut tx, &access).await?;
    let row = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {} FROM conversations c WHERE c.id = $1",
        thread_columns()
    )))
    .bind(thread_id)
    .fetch_one(&mut *tx)
    .await
    .map_err(internal)?;
    tx.commit().await.map_err(internal)?;
    publish(&state, &access, users, "message.updated", seq, &message).await;
    Ok((StatusCode::CREATED, Json(thread_json(&row))).into_response())
}

#[derive(Deserialize)]
struct ListQuery {
    before: Option<String>,
    limit: Option<String>,
}

/// `GET /conversations/{id}/threads` : le fil le plus récent d'abord.
async fn list_threads(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(conversation_id): Path<String>,
    ApiQuery(query): ApiQuery<ListQuery>,
) -> Result<Json<Value>, Problem> {
    let access = Access::load(&state.pool, &conversation_id, auth.user_id).await?;
    let before: Option<Uuid> = query
        .before
        .as_deref()
        .map(|v| v.parse().map_err(|_| validation("before")))
        .transpose()?;
    let limit = match query.limit.as_deref() {
        None => state.config.threads_page_default,
        Some(v) => v.parse::<i64>().map_err(|_| validation("limit"))?,
    };
    if !(1..=state.config.threads_page_max).contains(&limit) {
        return Err(validation("limit"));
    }
    let mut tx = snapshot(&state).await?;
    let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {} FROM conversations c WHERE c.parent_id = $1 AND ($2::uuid IS NULL OR c.id < $2) \
         ORDER BY c.id DESC LIMIT $3",
        thread_columns()
    )))
    .bind(access.conversation_id)
    .bind(before)
    .bind(limit)
    .fetch_all(&mut *tx)
    .await
    .map_err(internal)?;
    tx.commit().await.map_err(internal)?;
    let threads: Vec<Value> = rows.iter().map(thread_json).collect();
    Ok(Json(json!({ "threads": threads })))
}
