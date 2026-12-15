//! Écritures enrichies d'un message : réactions et épingles (AD-67, AD-68). Toutes suivent le
//! même chemin : accès `404`, muet `403`, amitié `403`, droit `403`, état du message `409`, forme
//! `422`, plafond `409`. `seq` ne bouge que s'il y a un changement réel, dans la transaction du
//! changement ; la trame `message.updated` part après le commit, par destinataire (`reactions[].me`).
//! Ces écritures ne créent aucun texte : elles ne passent pas par la porte de modération.

use axum::{
    Json, Router,
    extract::{Path, State},
    routing::{get, put},
};
use common::{AuthUser, Problem, ProblemCode};
use serde_json::{Value, json};
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use crate::{
    conversations::{Access, Message, internal, message_columns, recipients},
    messages::{
        Write, begin, bump_seq, fetch_message, lock_message, publish, require_friends, snapshot,
    },
    permissions,
    state::AppState,
};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/conversations/{conversation_id}/messages/{message_id}/reactions/{emoji}",
            put(react).delete(unreact),
        )
        .route(
            "/conversations/{conversation_id}/messages/{message_id}/pin",
            put(pin).delete(unpin),
        )
        .route("/conversations/{conversation_id}/pins", get(pins))
}

/// Plus long, aucun emoji de la crate n'est atteint : `422` sans la consulter.
const EMOJI_MAX_BYTES: usize = 64;

fn invalid_emoji() -> Problem {
    Problem::new(ProblemCode::ValidationFailed).with_field_error("emoji", "invalid")
}

/// Forme canonique d'un emoji : celle de la crate `emojis`.
fn canonical_emoji(raw: &str) -> Result<&'static str, Problem> {
    if raw.len() > EMOJI_MAX_BYTES {
        return Err(invalid_emoji());
    }
    emojis::get(raw)
        .map(|e| e.as_str())
        .ok_or_else(invalid_emoji)
}

/// Chemin commun : ouvre la transaction d'écriture et verrouille le message. `right` : droit exigé
/// hors MP. Rend `(transaction, message_id)` ; message supprimé ou retiré : `409`.
async fn open_write(
    state: &AppState,
    access: &Access,
    raw_message_id: &str,
    right: Option<&str>,
) -> Result<(Transaction<'static, Postgres>, Uuid), Problem> {
    let mut tx = begin(state, access, Write::Author).await?;
    require_friends(&mut tx, access).await?;
    if let (Some(right), Some(space_id)) = (right, access.space_id()) {
        permissions::require(&mut tx, space_id, access.me, right).await?;
    }
    let (id, _author, message_state) = lock_message(&mut tx, access, raw_message_id).await?;
    match message_state.as_str() {
        "deleted" => return Err(Problem::new(ProblemCode::MessageDeleted)),
        "removed" => return Err(Problem::new(ProblemCode::MessageRemoved)),
        _ => {}
    }
    Ok((tx, id))
}

/// Réponse sans changement : la vue de l'appelant, aucun `seq`.
async fn unchanged(
    mut tx: Transaction<'static, Postgres>,
    access: &Access,
    id: Uuid,
) -> Result<Json<Value>, Problem> {
    let message = fetch_message(&mut tx, id).await?;
    tx.commit().await.map_err(internal)?;
    Ok(Json(message.view(access.me)))
}

/// Changement réel : `seq` avancé par `bump` déjà fait ; relit le message, commit, publie.
async fn finish(
    state: &AppState,
    access: &Access,
    mut tx: Transaction<'static, Postgres>,
    id: Uuid,
    seq: i64,
) -> Result<Json<Value>, Problem> {
    let message: Message = fetch_message(&mut tx, id).await?;
    let users = recipients(&mut tx, access).await?;
    tx.commit().await.map_err(internal)?;
    publish(state, access, users, "message.updated", seq, &message).await;
    Ok(Json(message.view(access.me)))
}

async fn touch(tx: &mut Transaction<'static, Postgres>, id: Uuid, seq: i64) -> Result<(), Problem> {
    sqlx::query("UPDATE messages SET last_change_seq = $2 WHERE id = $1")
        .bind(id)
        .bind(seq)
        .execute(&mut **tx)
        .await
        .map_err(internal)?;
    Ok(())
}

/// `PUT …/reactions/{emoji}`.
async fn react(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((conversation_id, message_id, emoji)): Path<(String, String, String)>,
) -> Result<Json<Value>, Problem> {
    let access = Access::load(&state.pool, &conversation_id, auth.user_id).await?;
    let (mut tx, id) = open_write(&state, &access, &message_id, None).await?;
    let emoji = canonical_emoji(&emoji)?;
    let already: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM message_reactions \
         WHERE message_id = $1 AND user_id = $2 AND emoji = $3)",
    )
    .bind(id)
    .bind(access.me)
    .bind(emoji)
    .fetch_one(&mut *tx)
    .await
    .map_err(internal)?;
    if already {
        return unchanged(tx, &access, id).await;
    }
    // Le verrou du message sérialise les réactions concurrentes : le décompte est stable.
    let (present, distinct): (bool, i64) = sqlx::query_as(
        "SELECT COALESCE(bool_or(emoji = $2), false), count(DISTINCT emoji) \
         FROM message_reactions WHERE message_id = $1",
    )
    .bind(id)
    .bind(emoji)
    .fetch_one(&mut *tx)
    .await
    .map_err(internal)?;
    if !present && distinct as usize >= state.config.message_max_reactions {
        return Err(Problem::new(ProblemCode::ReactionsFull));
    }
    let seq = bump_seq(&mut tx, access.conversation_id).await?;
    sqlx::query(
        "INSERT INTO message_reactions (message_id, user_id, emoji, created_at) \
         VALUES ($1, $2, $3, clock_timestamp())",
    )
    .bind(id)
    .bind(access.me)
    .bind(emoji)
    .execute(&mut *tx)
    .await
    .map_err(internal)?;
    touch(&mut tx, id, seq).await?;
    finish(&state, &access, tx, id, seq).await
}

/// `DELETE …/reactions/{emoji}` : la réaction de l'appelant seulement.
async fn unreact(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((conversation_id, message_id, emoji)): Path<(String, String, String)>,
) -> Result<Json<Value>, Problem> {
    let access = Access::load(&state.pool, &conversation_id, auth.user_id).await?;
    let (mut tx, id) = open_write(&state, &access, &message_id, None).await?;
    let emoji = canonical_emoji(&emoji)?;
    let removed = sqlx::query(
        "DELETE FROM message_reactions WHERE message_id = $1 AND user_id = $2 AND emoji = $3",
    )
    .bind(id)
    .bind(access.me)
    .bind(emoji)
    .execute(&mut *tx)
    .await
    .map_err(internal)?
    .rows_affected();
    if removed == 0 {
        return unchanged(tx, &access, id).await;
    }
    let seq = bump_seq(&mut tx, access.conversation_id).await?;
    touch(&mut tx, id, seq).await?;
    finish(&state, &access, tx, id, seq).await
}

/// `PUT …/pin` : groupe et salon, `manage_messages` ; MP, l'un ou l'autre participant.
async fn pin(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((conversation_id, message_id)): Path<(String, String)>,
) -> Result<Json<Value>, Problem> {
    let access = Access::load(&state.pool, &conversation_id, auth.user_id).await?;
    let (mut tx, id) = open_write(&state, &access, &message_id, Some("manage_messages")).await?;
    let pinned: bool =
        sqlx::query_scalar("SELECT pinned_at IS NOT NULL FROM messages WHERE id = $1")
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(internal)?;
    if pinned {
        return unchanged(tx, &access, id).await;
    }
    // Le plafond se compte après `bump_seq` : le verrou de la conversation sérialise les épingles.
    let seq = bump_seq(&mut tx, access.conversation_id).await?;
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM messages WHERE conversation_id = $1 AND pinned_at IS NOT NULL",
    )
    .bind(access.conversation_id)
    .fetch_one(&mut *tx)
    .await
    .map_err(internal)?;
    if count as usize >= state.config.conversation_max_pins {
        return Err(Problem::new(ProblemCode::PinsFull));
    }
    sqlx::query(
        "UPDATE messages SET pinned_at = clock_timestamp(), pinned_by = $2, last_change_seq = $3 WHERE id = $1",
    )
    .bind(id)
    .bind(access.me)
    .bind(seq)
    .execute(&mut *tx)
    .await
    .map_err(internal)?;
    finish(&state, &access, tx, id, seq).await
}

/// `DELETE …/pin`.
async fn unpin(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((conversation_id, message_id)): Path<(String, String)>,
) -> Result<Json<Value>, Problem> {
    let access = Access::load(&state.pool, &conversation_id, auth.user_id).await?;
    let (mut tx, id) = open_write(&state, &access, &message_id, Some("manage_messages")).await?;
    let pinned: bool =
        sqlx::query_scalar("SELECT pinned_at IS NOT NULL FROM messages WHERE id = $1")
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(internal)?;
    if !pinned {
        return unchanged(tx, &access, id).await;
    }
    let seq = bump_seq(&mut tx, access.conversation_id).await?;
    sqlx::query(
        "UPDATE messages SET pinned_at = NULL, pinned_by = NULL, last_change_seq = $2 WHERE id = $1",
    )
    .bind(id)
    .bind(seq)
    .execute(&mut *tx)
    .await
    .map_err(internal)?;
    finish(&state, &access, tx, id, seq).await
}

/// `GET /conversations/{id}/pins` : l'épingle la plus récente d'abord.
async fn pins(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(conversation_id): Path<String>,
) -> Result<Json<Value>, Problem> {
    let access = Access::load(&state.pool, &conversation_id, auth.user_id).await?;
    let mut tx = snapshot(&state).await?;
    let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {} FROM messages m WHERE m.conversation_id = $1 AND m.pinned_at IS NOT NULL \
         ORDER BY m.pinned_at DESC, m.id DESC",
        message_columns("m")
    )))
    .bind(access.conversation_id)
    .fetch_all(&mut *tx)
    .await
    .map_err(internal)?;
    tx.commit().await.map_err(internal)?;
    let messages: Vec<Value> = rows
        .iter()
        .map(|r| Message::from_row(r).view(access.me))
        .collect();
    Ok(Json(json!({ "messages": messages })))
}
