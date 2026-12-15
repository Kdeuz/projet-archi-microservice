//! Messages d'un MP ou d'un groupe : envoi, édition, suppression, retrait par l'administrateur
//! (AD-41, AD-42), historique, rattrapage (AD-29 à AD-31, AD-36).
//! Toute écriture prend le verrou de la paire, puis la copie de l'acteur, puis applique les
//! règles ; `seq` ne bouge que par `UPDATE conversations … RETURNING seq` dans cette transaction.
//! Les trames partent après le commit.

use axum::{
    Json, Router,
    body::Bytes,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, patch, post},
};
use common::{ApiQuery, AuthUser, Problem, ProblemCode};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use sqlx::{PgConnection, Postgres, Row, Transaction};
use uuid::Uuid;

use crate::{
    audit,
    conversations::{
        Access, Message, Scope, friends, internal, message_columns, not_found, recipients,
    },
    delivery::Deliveries,
    mentions,
    moderation::Verdict,
    permissions, profiles,
    state::AppState,
    ts,
};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/conversations/{conversation_id}/messages",
            get(history).post(send),
        )
        .route("/conversations/{conversation_id}/changes", get(changes))
        .route(
            "/conversations/{conversation_id}/messages/{message_id}",
            patch(edit).delete(delete),
        )
        .route(
            "/conversations/{conversation_id}/messages/{message_id}/removal",
            post(remove),
        )
}

fn validation(field: &str) -> Problem {
    Problem::new(ProblemCode::ValidationFailed).with_field_error(field, "invalid")
}

pub(crate) fn parse_body<T: DeserializeOwned>(bytes: &Bytes) -> Result<T, Problem> {
    serde_json::from_slice(bytes).map_err(|_| validation("body"))
}

#[derive(Deserialize)]
struct Content {
    content: String,
}

#[derive(Deserialize)]
struct SendBody {
    content: String,
    reply_to_id: Option<Uuid>,
}

/// Contenu non vide après `trim`, d'au plus `max` valeurs scalaires Unicode.
fn check_content(content: &str, max: usize) -> Result<(), Problem> {
    // PostgreSQL refuse U+0000 dans `text`.
    if content.contains('\0') {
        return Err(validation("content"));
    }
    if content.trim().is_empty() {
        return Err(Problem::new(ProblemCode::MessageEmpty));
    }
    if content.chars().count() > max {
        return Err(Problem::new(ProblemCode::MessageTooLong));
    }
    Ok(())
}

/// Nature d'une écriture : `Author` crée ou édite un message (refusée à un muet, AD-66) ;
/// `Other` ne produit pas de message de l'appelant (suppression, retrait, marqueur de lecture).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Write {
    Author,
    Other,
}

/// Transaction d'écriture. MP : verrou de paire (si l'autre existe), puis copie de l'acteur.
/// Groupe : ligne `spaces` en `FOR SHARE`, copie de l'acteur, puis appartenance relue (AD-39).
pub(crate) async fn begin(
    state: &AppState,
    access: &Access,
    write: Write,
) -> Result<Transaction<'static, Postgres>, Problem> {
    let mut tx = state.pool.begin().await.map_err(internal)?;
    match access.scope {
        Scope::Dm { .. } => {
            if let Some(pair) = access.pair() {
                pair.lock(&mut tx).await?;
            }
            profiles::lock_actor(&mut tx, access.me).await?;
        }
        Scope::Group { space_id } | Scope::Channel { space_id } => {
            let locked: Option<Uuid> =
                sqlx::query_scalar("SELECT id FROM spaces WHERE id = $1 FOR SHARE")
                    .bind(space_id)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(internal)?;
            if locked.is_none() {
                return Err(not_found());
            }
            profiles::lock_actor(&mut tx, access.me).await?;
            // Une requête : appartenance et fin de mute, comparée à `now()` de la base.
            let row = sqlx::query(sqlx::AssertSqlSafe(format!(
                "SELECT CASE WHEN muted_until > now() THEN {} END AS muted_until \
                 FROM members WHERE space_id = $1 AND user_id = $2",
                ts("muted_until")
            )))
            .bind(space_id)
            .bind(access.me)
            .fetch_optional(&mut *tx)
            .await
            .map_err(internal)?
            .ok_or_else(not_found)?;
            if write == Write::Author
                && let Some(until) = row.get::<Option<String>, _>("muted_until")
            {
                return Err(
                    Problem::new(ProblemCode::MemberMuted).with("muted_until", json!(until))
                );
            }
            if matches!(access.scope, Scope::Channel { .. }) {
                // Le salon a pu disparaître entre la lecture de l'accès et le verrou d'espace.
                let exists: bool =
                    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM conversations WHERE id = $1)")
                        .bind(access.conversation_id)
                        .fetch_one(&mut *tx)
                        .await
                        .map_err(internal)?;
                if !exists {
                    return Err(not_found());
                }
                // AD-60 : la lecture du salon se relit sous le verrou (retrait d'accès concurrent).
                let channel_id = access.channel_id.ok_or_else(not_found)?;
                if !crate::conversations::reads_channel(&mut *tx, channel_id, access.me).await? {
                    return Err(not_found());
                }
            }
        }
    }
    Ok(tx)
}

/// Amitié acceptée requise (AD-31) : sans autre participant, jamais.
pub(crate) async fn require_friends(tx: &mut PgConnection, access: &Access) -> Result<(), Problem> {
    if matches!(access.scope, Scope::Group { .. } | Scope::Channel { .. }) {
        return Ok(());
    }
    match access.pair() {
        Some(pair) if friends(tx, pair).await? => Ok(()),
        _ => Err(Problem::new(ProblemCode::DmRefused)),
    }
}

pub(crate) async fn bump_seq(tx: &mut PgConnection, conversation_id: Uuid) -> Result<i64, Problem> {
    sqlx::query_scalar("UPDATE conversations SET seq = seq + 1 WHERE id = $1 RETURNING seq")
        .bind(conversation_id)
        .fetch_one(tx)
        .await
        .map_err(internal)
}

pub(crate) async fn fetch_message(tx: &mut PgConnection, id: Uuid) -> Result<Message, Problem> {
    let row = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {} FROM messages m WHERE m.id = $1",
        message_columns("m")
    )))
    .bind(id)
    .fetch_one(tx)
    .await
    .map_err(internal)?;
    Ok(Message::from_row(&row))
}

/// `kind` (`message.created` ou `message.updated`) aux destinataires lus dans la transaction,
/// après le commit.
pub(crate) async fn publish(
    state: &AppState,
    access: &Access,
    users: Vec<Uuid>,
    kind: &str,
    seq: i64,
    message: &Message,
) {
    let mut deliveries = Deliveries::default();
    for user in users {
        deliveries.push(
            user,
            kind,
            json!({ "conversation_id": access.conversation_id, "seq": seq, "message": message.view(user) }),
        );
    }
    deliveries.publish(&state.nats).await;
}

/// Message de salon commité : la porte de modération passe avant toute livraison (AD-49).
/// Les MP et les groupes ne passent pas par elle.
async fn deliver(
    state: &AppState,
    access: &Access,
    users: Vec<Uuid>,
    kind: &str,
    seq: i64,
    message: &Message,
) {
    if matches!(access.scope, Scope::Channel { .. }) {
        match state.moderation.gate(&message.view(access.me)) {
            Verdict::Deliver => publish(state, access, users, kind, seq, message).await,
        }
    } else {
        publish(state, access, users, kind, seq, message).await;
    }
}

/// `POST /conversations/{id}/messages`.
async fn send(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(conversation_id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, Problem> {
    let access = Access::load(&state.pool, &conversation_id, auth.user_id).await?;
    let key: Uuid = headers
        .get("idempotency-key")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse().ok())
        .ok_or_else(|| Problem::new(ProblemCode::IdempotencyKeyRequired))?;
    let SendBody {
        content,
        reply_to_id,
    } = parse_body(&body)?;
    let mut tx = begin(&state, &access, Write::Author).await?;
    // AD-36 : la clé se cherche sous le verrou de paire, avant toute autre règle.
    let existing: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM messages WHERE conversation_id = $1 AND author_id = $2 AND idempotency_key = $3",
    )
    .bind(access.conversation_id)
    .bind(access.me)
    .bind(key)
    .fetch_optional(&mut *tx)
    .await
    .map_err(internal)?;
    if let Some(id) = existing {
        let message = fetch_message(&mut tx, id).await?;
        tx.commit().await.map_err(internal)?;
        return Ok((StatusCode::CREATED, Json(message.view(access.me))).into_response());
    }
    check_content(&content, state.config.message_max_chars)?;
    require_friends(&mut tx, &access).await?;
    if let Some(target) = reply_to_id {
        let cited: Option<String> =
            sqlx::query_scalar("SELECT state FROM messages WHERE id = $1 AND conversation_id = $2")
                .bind(target)
                .bind(access.conversation_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(internal)?;
        match cited.as_deref() {
            None => return Err(validation("reply_to_id")),
            Some("deleted") => return Err(Problem::new(ProblemCode::MessageDeleted)),
            Some("removed") => return Err(Problem::new(ProblemCode::MessageRemoved)),
            Some(_) => {}
        }
    }
    let mentions = mentions::retain(
        &mut tx,
        &access,
        &mentions::parse(&content),
        state.config.message_max_mentions,
    )
    .await?;
    let seq = bump_seq(&mut tx, access.conversation_id).await?;
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO messages (id, conversation_id, seq, last_change_seq, author_id, state, content, \
                               idempotency_key, reply_to_id, mention_user_ids, mention_role_ids, mention_everyone) \
         VALUES ($1, $2, $3, $3, $4, 'sent', $5, $6, $7, $8, $9, $10)",
    )
    .bind(id)
    .bind(access.conversation_id)
    .bind(seq)
    .bind(access.me)
    .bind(&content)
    .bind(key)
    .bind(reply_to_id)
    .bind(&mentions.user_ids)
    .bind(&mentions.role_ids)
    .bind(mentions.everyone)
    .execute(&mut *tx)
    .await
    .map_err(internal)?;
    let message = fetch_message(&mut tx, id).await?;
    let users = recipients(&mut tx, &access).await?;
    tx.commit().await.map_err(internal)?;
    deliver(&state, &access, users, "message.created", seq, &message).await;
    Ok((StatusCode::CREATED, Json(message.view(access.me))).into_response())
}

/// Message de la conversation verrouillé : `(auteur, état)`. Absent ou ailleurs : `404`.
pub(crate) async fn lock_message(
    tx: &mut PgConnection,
    access: &Access,
    raw_id: &str,
) -> Result<(Uuid, Option<Uuid>, String), Problem> {
    let id: Uuid = raw_id.parse().map_err(|_| not_found())?;
    let row = sqlx::query(
        "SELECT author_id, state FROM messages WHERE id = $1 AND conversation_id = $2 FOR UPDATE",
    )
    .bind(id)
    .bind(access.conversation_id)
    .fetch_optional(tx)
    .await
    .map_err(internal)?
    .ok_or_else(not_found)?;
    Ok((id, row.get("author_id"), row.get("state")))
}

/// `PATCH /conversations/{id}/messages/{message_id}`.
async fn edit(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((conversation_id, message_id)): Path<(String, String)>,
    body: Bytes,
) -> Result<Json<Value>, Problem> {
    let access = Access::load(&state.pool, &conversation_id, auth.user_id).await?;
    let mut tx = begin(&state, &access, Write::Author).await?;
    let (id, author, message_state) = lock_message(&mut tx, &access, &message_id).await?;
    if author != Some(access.me) {
        return Err(Problem::new(ProblemCode::NotAuthor));
    }
    if message_state == "removed" {
        return Err(Problem::new(ProblemCode::MessageRemoved));
    }
    if message_state == "deleted" {
        return Err(Problem::new(ProblemCode::MessageDeleted));
    }
    let Content { content } = parse_body(&body)?;
    check_content(&content, state.config.message_max_chars)?;
    require_friends(&mut tx, &access).await?;
    let mentions = mentions::retain(
        &mut tx,
        &access,
        &mentions::parse(&content),
        state.config.message_max_mentions,
    )
    .await?;
    let seq = bump_seq(&mut tx, access.conversation_id).await?;
    sqlx::query(
        "UPDATE messages SET content = $2, state = 'edited', edited_at = now(), last_change_seq = $3, \
                mention_user_ids = $4, mention_role_ids = $5, mention_everyone = $6 \
         WHERE id = $1",
    )
    .bind(id)
    .bind(&content)
    .bind(seq)
    .bind(&mentions.user_ids)
    .bind(&mentions.role_ids)
    .bind(mentions.everyone)
    .execute(&mut *tx)
    .await
    .map_err(internal)?;
    let message = fetch_message(&mut tx, id).await?;
    let users = recipients(&mut tx, &access).await?;
    tx.commit().await.map_err(internal)?;
    deliver(&state, &access, users, "message.updated", seq, &message).await;
    Ok(Json(message.view(access.me)))
}

/// `DELETE /conversations/{id}/messages/{message_id}` : sans contrôle d'amitié.
async fn delete(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((conversation_id, message_id)): Path<(String, String)>,
) -> Result<StatusCode, Problem> {
    let access = Access::load(&state.pool, &conversation_id, auth.user_id).await?;
    let mut tx = begin(&state, &access, Write::Other).await?;
    let (id, author, message_state) = lock_message(&mut tx, &access, &message_id).await?;
    if author != Some(access.me) {
        return Err(Problem::new(ProblemCode::NotAuthor));
    }
    if message_state == "removed" {
        return Err(Problem::new(ProblemCode::MessageRemoved));
    }
    if message_state == "deleted" {
        return Ok(StatusCode::NO_CONTENT);
    }
    let seq = bump_seq(&mut tx, access.conversation_id).await?;
    sqlx::query(
        "UPDATE messages SET content = NULL, state = 'deleted', deleted_at = now(), last_change_seq = $2 \
         WHERE id = $1",
    )
    .bind(id)
    .bind(seq)
    .execute(&mut *tx)
    .await
    .map_err(internal)?;
    erase_rich(&mut tx, id).await?;
    let message = fetch_message(&mut tx, id).await?;
    let users = recipients(&mut tx, &access).await?;
    tx.commit().await.map_err(internal)?;
    publish(&state, &access, users, "message.updated", seq, &message).await;
    Ok(StatusCode::NO_CONTENT)
}

/// Efface ce que le message porte de riche (INV-7) : réactions, épingle et mentions. À appeler dans la
/// transaction de la suppression ou du retrait, après la mise à jour de l'état.
pub(crate) async fn erase_rich(tx: &mut PgConnection, message_id: Uuid) -> Result<(), Problem> {
    sqlx::query("DELETE FROM message_reactions WHERE message_id = $1")
        .bind(message_id)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    sqlx::query(
        "UPDATE messages SET pinned_at = NULL, pinned_by = NULL, mention_user_ids = '{}', \
         mention_role_ids = '{}', mention_everyone = false WHERE id = $1",
    )
    .bind(message_id)
    .execute(&mut *tx)
    .await
    .map_err(internal)?;
    sqlx::query("UPDATE conversations SET thread_name = NULL WHERE root_message_id = $1")
        .bind(message_id)
        .execute(tx)
        .await
        .map_err(internal)?;
    Ok(())
}

/// Retrait d'un message `sent` ou `edited` (AD-41) : contenu effacé, `seq` avancé, ligne
/// `message.removed` au journal, dans la transaction de l'appelant. Rend `(seq, message)`, ou
/// `None` quand l'état n'est ni `sent` ni `edited` (rien n'est écrit). Aucun contrôle de droit.
pub(crate) async fn remove_message(
    tx: &mut PgConnection,
    space_id: Uuid,
    conversation_id: Uuid,
    message_id: Uuid,
    actor: Uuid,
) -> Result<Option<(i64, Message)>, Problem> {
    let state: Option<String> = sqlx::query_scalar(
        "SELECT state FROM messages WHERE id = $1 AND conversation_id = $2 FOR UPDATE",
    )
    .bind(message_id)
    .bind(conversation_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(internal)?;
    if !matches!(state.as_deref(), Some("sent" | "edited")) {
        return Ok(None);
    }
    let seq = bump_seq(tx, conversation_id).await?;
    sqlx::query(
        "UPDATE messages SET content = NULL, state = 'removed', removed_at = now(), last_change_seq = $2 \
         WHERE id = $1",
    )
    .bind(message_id)
    .bind(seq)
    .execute(&mut *tx)
    .await
    .map_err(internal)?;
    erase_rich(tx, message_id).await?;
    audit::record(
        tx,
        space_id,
        actor,
        "message.removed",
        None,
        Some(message_id),
    )
    .await?;
    let message = fetch_message(tx, message_id).await?;
    Ok(Some((seq, message)))
}

/// `POST /conversations/{id}/messages/{message_id}/removal` : le détenteur de `manage_messages`
/// retire un message d'un groupe ou d'un salon. Contenu effacé, `seq` avancé et ligne d'audit dans
/// une seule transaction (INV-8). Pas de hiérarchie (AD-59).
async fn remove(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((conversation_id, message_id)): Path<(String, String)>,
) -> Result<StatusCode, Problem> {
    let access = Access::load(&state.pool, &conversation_id, auth.user_id).await?;
    let (Scope::Group { space_id } | Scope::Channel { space_id }) = access.scope else {
        return Err(Problem::new(ProblemCode::PermissionDenied));
    };
    let mut tx = begin(&state, &access, Write::Other).await?;
    permissions::require(&mut tx, space_id, access.me, "manage_messages").await?;
    let (id, _author, message_state) = lock_message(&mut tx, &access, &message_id).await?;
    if message_state == "removed" {
        return Ok(StatusCode::NO_CONTENT);
    }
    if message_state == "deleted" {
        return Err(Problem::new(ProblemCode::MessageDeleted));
    }
    let Some((seq, message)) =
        remove_message(&mut tx, space_id, access.conversation_id, id, access.me).await?
    else {
        return Ok(StatusCode::NO_CONTENT);
    };
    let users = recipients(&mut tx, &access).await?;
    tx.commit().await.map_err(internal)?;
    publish(&state, &access, users, "message.updated", seq, &message).await;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct HistoryQuery {
    before_seq: Option<String>,
    limit: Option<String>,
}

/// Entier lu dans la query ; absent : `None`, illisible : `422`.
fn int_param(raw: &Option<String>, field: &str) -> Result<Option<i64>, Problem> {
    raw.as_deref()
        .map(|v| v.parse::<i64>().map_err(|_| validation(field)))
        .transpose()
}

/// Lecture cohérente : `seq` et messages d'une même vue `REPEATABLE READ`.
pub(crate) async fn snapshot(state: &AppState) -> Result<Transaction<'static, Postgres>, Problem> {
    let mut tx = state.pool.begin().await.map_err(internal)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ")
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    Ok(tx)
}

async fn current_seq(tx: &mut PgConnection, conversation_id: Uuid) -> Result<i64, Problem> {
    sqlx::query_scalar("SELECT seq FROM conversations WHERE id = $1")
        .bind(conversation_id)
        .fetch_one(tx)
        .await
        .map_err(internal)
}

/// `GET /conversations/{id}/messages`.
async fn history(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(conversation_id): Path<String>,
    ApiQuery(query): ApiQuery<HistoryQuery>,
) -> Result<Json<Value>, Problem> {
    let access = Access::load(&state.pool, &conversation_id, auth.user_id).await?;
    let before = int_param(&query.before_seq, "before_seq")?;
    let limit = int_param(&query.limit, "limit")?.unwrap_or(state.config.history_page_default);
    if !(1..=state.config.history_page_max).contains(&limit) {
        return Err(validation("limit"));
    }
    let mut tx = snapshot(&state).await?;
    let seq = current_seq(&mut tx, access.conversation_id).await?;
    let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {} FROM messages m \
         WHERE m.conversation_id = $1 AND ($2::bigint IS NULL OR m.seq < $2) \
         ORDER BY m.seq DESC LIMIT $3",
        message_columns("m")
    )))
    .bind(access.conversation_id)
    .bind(before)
    .bind(limit)
    .fetch_all(&mut *tx)
    .await
    .map_err(internal)?;
    tx.commit().await.map_err(internal)?;
    let messages: Vec<Value> = rows
        .iter()
        .map(|r| Message::from_row(r).view(access.me))
        .collect();
    Ok(Json(json!({ "messages": messages, "seq": seq })))
}

#[derive(Deserialize)]
struct ChangesQuery {
    after_seq: Option<String>,
}

/// `GET /conversations/{id}/changes`.
async fn changes(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(conversation_id): Path<String>,
    ApiQuery(query): ApiQuery<ChangesQuery>,
) -> Result<Json<Value>, Problem> {
    let access = Access::load(&state.pool, &conversation_id, auth.user_id).await?;
    let after = int_param(&query.after_seq, "after_seq")?
        .filter(|n| *n >= 0)
        .ok_or_else(|| validation("after_seq"))?;
    let reset_after = state.config.changes_reset_after;
    let mut tx = snapshot(&state).await?;
    let seq = current_seq(&mut tx, access.conversation_id).await?;
    let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {} FROM messages m \
         WHERE m.conversation_id = $1 AND m.last_change_seq > $2 AND m.last_change_seq <= $3 \
         ORDER BY m.seq LIMIT $4",
        message_columns("m")
    )))
    .bind(access.conversation_id)
    .bind(after)
    .bind(seq)
    .bind(reset_after + 1)
    .fetch_all(&mut *tx)
    .await
    .map_err(internal)?;
    tx.commit().await.map_err(internal)?;
    let reset = rows.len() as i64 > reset_after;
    let messages: Vec<Value> = if reset {
        vec![]
    } else {
        rows.iter()
            .map(|r| Message::from_row(r).view(access.me))
            .collect()
    };
    Ok(Json(
        json!({ "seq": seq, "reset": reset, "messages": messages }),
    ))
}
