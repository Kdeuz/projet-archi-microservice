//! Conversations : accès (INV-2), ouverture d'un MP, liste. Le JSON d'un message vit ici et sert
//! `messages.rs` : un message supprimé n'a jamais de contenu (INV-7).

use axum::{
    Json, Router,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use common::{ApiJson, AuthUser, Problem, ProblemCode};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{PgConnection, PgPool, Row, postgres::PgRow};
use uuid::Uuid;

use crate::{pairs::Pair, profiles, state::AppState, ts};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/dms", post(open_dm))
        .route("/conversations", get(list_conversations))
}

pub(crate) fn not_found() -> Problem {
    Problem::new(ProblemCode::NotFound)
}

pub(crate) fn internal(e: sqlx::Error) -> Problem {
    Problem::internal(e)
}

/// Participation de `me` à une conversation. Toute route de conversation commence par là.
#[derive(Debug, Clone, Copy)]
pub struct Access {
    pub conversation_id: Uuid,
    pub me: Uuid,
    /// L'autre participant ; `None` quand son compte est supprimé.
    pub other: Option<Uuid>,
}

impl Access {
    /// `raw` : l'identifiant du chemin. Illisible, inconnu ou hors participation : `404`.
    pub async fn load(pool: &PgPool, raw: &str, me: Uuid) -> Result<Self, Problem> {
        let conversation_id: Uuid = raw.parse().map_err(|_| not_found())?;
        Self::of(pool, conversation_id, me).await
    }

    /// Comme `load`, pour un identifiant déjà lu (signaux reçus de NATS).
    pub async fn of(pool: &PgPool, conversation_id: Uuid, me: Uuid) -> Result<Self, Problem> {
        let row =
            sqlx::query("SELECT user_low, user_high FROM dm_pairs WHERE conversation_id = $1")
                .bind(conversation_id)
                .fetch_optional(pool)
                .await
                .map_err(internal)?
                .ok_or_else(not_found)?;
        let (low, high): (Option<Uuid>, Option<Uuid>) = (row.get("user_low"), row.get("user_high"));
        let other = if low == Some(me) {
            high
        } else if high == Some(me) {
            low
        } else {
            return Err(not_found());
        };
        Ok(Self {
            conversation_id,
            me,
            other,
        })
    }

    pub fn pair(&self) -> Option<Pair> {
        self.other.map(|o| Pair::new(self.me, o))
    }
}

/// Amitié acceptée entre les deux utilisateurs.
pub(crate) async fn friends(tx: &mut PgConnection, pair: Pair) -> Result<bool, Problem> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM friendships \
         WHERE user_low = $1 AND user_high = $2 AND status = 'accepted')",
    )
    .bind(pair.low)
    .bind(pair.high)
    .fetch_one(tx)
    .await
    .map_err(internal)
}

/// Colonnes d'un message, à lire avec `message_json`. Le contenu d'un message supprimé est
/// forcé à `NULL` même si la contrainte de la table l'interdit déjà (INV-7).
pub(crate) fn message_columns(alias: &str) -> String {
    format!(
        "{a}.id, {a}.conversation_id, {a}.seq, {a}.last_change_seq, {a}.author_id, {a}.state, \
         CASE WHEN {a}.state = 'deleted' THEN NULL ELSE {a}.content END AS content, \
         {c} AS created_at, {e} AS edited_at, {d} AS deleted_at",
        a = alias,
        c = ts(&format!("{alias}.created_at")),
        e = ts(&format!("{alias}.edited_at")),
        d = ts(&format!("{alias}.deleted_at")),
    )
}

pub(crate) fn message_json(row: &PgRow) -> Value {
    let state: String = row.get("state");
    let content: Option<String> = if state == "deleted" {
        None
    } else {
        row.get("content")
    };
    json!({
        "id": row.get::<Uuid, _>("id"),
        "conversation_id": row.get::<Uuid, _>("conversation_id"),
        "seq": row.get::<i64, _>("seq"),
        "last_change_seq": row.get::<i64, _>("last_change_seq"),
        "author_id": row.get::<Option<Uuid>, _>("author_id"),
        "state": state,
        "content": content,
        "created_at": row.get::<String, _>("created_at"),
        "edited_at": row.get::<Option<String>, _>("edited_at"),
        "deleted_at": row.get::<Option<String>, _>("deleted_at"),
    })
}

#[derive(Deserialize)]
struct OpenBody {
    user_id: Uuid,
}

/// `POST /dms`.
async fn open_dm(
    State(state): State<AppState>,
    auth: AuthUser,
    ApiJson(body): ApiJson<OpenBody>,
) -> Result<Response, Problem> {
    let me = auth.user_id;
    if body.user_id == me {
        return Err(Problem::new(ProblemCode::CannotTargetSelf));
    }
    let pair = Pair::new(me, body.user_id);
    let mut tx = state.pool.begin().await.map_err(internal)?;
    pair.lock(&mut tx).await?;
    profiles::lock_actor(&mut tx, me).await?;
    profiles::lock_target(&mut tx, body.user_id).await?;
    if !friends(&mut tx, pair).await? {
        return Err(Problem::new(ProblemCode::DmRefused));
    }
    let existing: Option<Uuid> = sqlx::query_scalar(
        "SELECT conversation_id FROM dm_pairs WHERE user_low = $1 AND user_high = $2",
    )
    .bind(pair.low)
    .bind(pair.high)
    .fetch_optional(&mut *tx)
    .await
    .map_err(internal)?;
    let (id, status) = match existing {
        Some(id) => (id, StatusCode::OK),
        None => {
            let id = Uuid::now_v7();
            sqlx::query("INSERT INTO conversations (id, kind) VALUES ($1, 'dm')")
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(internal)?;
            sqlx::query(
                "INSERT INTO dm_pairs (conversation_id, user_low, user_high) VALUES ($1, $2, $3)",
            )
            .bind(id)
            .bind(pair.low)
            .bind(pair.high)
            .execute(&mut *tx)
            .await
            .map_err(internal)?;
            (id, StatusCode::CREATED)
        }
    };
    tx.commit().await.map_err(internal)?;
    Ok((status, Json(json!({ "conversation_id": id }))).into_response())
}

/// `GET /conversations`.
async fn list_conversations(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Value>, Problem> {
    let me = auth.user_id;
    let rows = sqlx::query(
        "SELECT c.id, c.seq, \
                CASE WHEN d.user_low = $1 THEN d.user_high ELSE d.user_low END AS peer_id, \
                p.username, p.avatar_file_id, \
                EXISTS (SELECT 1 FROM friendships f WHERE f.user_low = d.user_low \
                        AND f.user_high = d.user_high AND f.status = 'accepted') AS accepted \
         FROM dm_pairs d JOIN conversations c ON c.id = d.conversation_id \
         LEFT JOIN profile_copies p ON p.user_id = \
             CASE WHEN d.user_low = $1 THEN d.user_high ELSE d.user_low END \
         WHERE d.user_low = $1 OR d.user_high = $1 \
         ORDER BY COALESCE((SELECT max(m.created_at) FROM messages m WHERE m.conversation_id = c.id), \
                           c.created_at) DESC, c.id",
    )
    .bind(me)
    .fetch_all(&state.pool)
    .await
    .map_err(internal)?;
    let ids: Vec<Uuid> = rows.iter().map(|r| r.get("id")).collect();
    let last_rows = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT DISTINCT ON (m.conversation_id) {} FROM messages m \
         WHERE m.conversation_id = ANY($1) ORDER BY m.conversation_id, m.seq DESC",
        message_columns("m")
    )))
    .bind(&ids)
    .fetch_all(&state.pool)
    .await
    .map_err(internal)?;
    let last_by_conversation: std::collections::HashMap<Uuid, Value> = last_rows
        .iter()
        .map(|m| (m.get::<Uuid, _>("conversation_id"), message_json(m)))
        .collect();
    // Positions de lecture : la sienne, et celle de l'autre seulement avec une amitié acceptée.
    let marker_rows = sqlx::query(
        "SELECT conversation_id, user_id, last_read_seq FROM read_markers \
         WHERE conversation_id = ANY($1) ORDER BY conversation_id, user_id",
    )
    .bind(&ids)
    .fetch_all(&state.pool)
    .await
    .map_err(internal)?;
    let mut markers_by_conversation: std::collections::HashMap<Uuid, Vec<(Uuid, i64)>> =
        std::collections::HashMap::new();
    for m in &marker_rows {
        markers_by_conversation
            .entry(m.get("conversation_id"))
            .or_default()
            .push((m.get("user_id"), m.get("last_read_seq")));
    }
    let mut conversations = Vec::with_capacity(rows.len());
    for r in &rows {
        let id: Uuid = r.get("id");
        let peer_id: Option<Uuid> = r.get("peer_id");
        let last = last_by_conversation.get(&id).cloned();
        let accepted: bool = r.get("accepted");
        let read_markers: Vec<Value> = markers_by_conversation
            .get(&id)
            .into_iter()
            .flatten()
            .filter(|(user, _)| *user == me || (accepted && Some(*user) == peer_id))
            .map(|(user, seq)| json!({ "user_id": user, "last_read_seq": seq }))
            .collect();
        conversations.push(json!({
            "conversation_id": id,
            "kind": "dm",
            "seq": r.get::<i64, _>("seq"),
            "peer": {
                "user_id": peer_id,
                "username": r.get::<Option<String>, _>("username"),
                "avatar_file_id": r.get::<Option<Uuid>, _>("avatar_file_id"),
            },
            "last_message": last,
            "read_markers": read_markers,
        }));
    }
    Ok(Json(json!({ "conversations": conversations })))
}
