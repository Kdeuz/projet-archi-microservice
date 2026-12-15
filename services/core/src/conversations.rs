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

/// Nature de la conversation vue par `me`.
#[derive(Debug, Clone, Copy)]
pub enum Scope {
    /// MP ; l'autre participant vaut `None` quand son compte est supprimé.
    Dm { other: Option<Uuid> },
    /// Conversation d'un groupe : l'accès est l'appartenance à l'espace.
    Group { space_id: Uuid },
    /// Salon d'un serveur : l'accès est l'appartenance au serveur.
    Channel { space_id: Uuid },
}

/// Participation de `me` à une conversation. Toute route de conversation commence par là.
#[derive(Debug, Clone, Copy)]
pub struct Access {
    pub conversation_id: Uuid,
    pub me: Uuid,
    pub scope: Scope,
    /// Salon qui décide la lecture : le salon lui-même, ou le parent d'un fil de salon (AD-73).
    pub channel_id: Option<Uuid>,
    /// Parent d'un fil ; `None` pour une conversation qui n'est pas un fil.
    pub parent_id: Option<Uuid>,
}

impl Access {
    /// `raw` : l'identifiant du chemin. Illisible, inconnu ou hors participation : `404`.
    pub async fn load(pool: &PgPool, raw: &str, me: Uuid) -> Result<Self, Problem> {
        let conversation_id: Uuid = raw.parse().map_err(|_| not_found())?;
        Self::of(pool, conversation_id, me).await
    }

    /// Comme `load`, pour un identifiant déjà lu (signaux reçus de NATS).
    pub async fn of(pool: &PgPool, conversation_id: Uuid, me: Uuid) -> Result<Self, Problem> {
        let row = sqlx::query(
            "SELECT c.kind, c.space_id, c.parent_id, p.kind AS parent_kind, d.user_low, d.user_high \
             FROM conversations c LEFT JOIN conversations p ON p.id = c.parent_id \
             LEFT JOIN dm_pairs d ON d.conversation_id = COALESCE(c.parent_id, c.id) \
             WHERE c.id = $1",
        )
        .bind(conversation_id)
        .fetch_optional(pool)
        .await
        .map_err(internal)?
        .ok_or_else(not_found)?;
        let space_id: Option<Uuid> = row.get("space_id");
        let parent_id: Option<Uuid> = row.get("parent_id");
        let base: String = row
            .get::<Option<String>, _>("parent_kind")
            .unwrap_or_else(|| row.get("kind"));
        let mut channel_id = None;
        let scope = if let Some(space_id) = space_id {
            if !is_member(pool, space_id, me).await? {
                return Err(not_found());
            }
            if base == "channel" {
                let channel = parent_id.unwrap_or(conversation_id);
                if !reads_channel(pool, channel, me).await? {
                    return Err(not_found());
                }
                channel_id = Some(channel);
                Scope::Channel { space_id }
            } else {
                Scope::Group { space_id }
            }
        } else {
            let (low, high): (Option<Uuid>, Option<Uuid>) =
                (row.get("user_low"), row.get("user_high"));
            let other = if low == Some(me) {
                high
            } else if high == Some(me) {
                low
            } else {
                return Err(not_found());
            };
            Scope::Dm { other }
        };
        Ok(Self {
            conversation_id,
            me,
            scope,
            channel_id,
            parent_id,
        })
    }

    /// L'autre participant d'un MP.
    pub fn other(&self) -> Option<Uuid> {
        match self.scope {
            Scope::Dm { other } => other,
            Scope::Group { .. } | Scope::Channel { .. } => None,
        }
    }

    /// Paire d'un MP dont l'autre compte existe ; jamais pour un groupe.
    pub fn pair(&self) -> Option<Pair> {
        self.other().map(|o| Pair::new(self.me, o))
    }

    pub fn space_id(&self) -> Option<Uuid> {
        match self.scope {
            Scope::Group { space_id } | Scope::Channel { space_id } => Some(space_id),
            Scope::Dm { .. } => None,
        }
    }
}

/// Fragment SQL unique de la règle « lit le salon » (AD-60) : salon public, propriétaire du
/// serveur, ou porteur d'un rôle de `channel_roles`. `channel` : alias de `channels` ; `user` :
/// expression SQL du lecteur (paramètre ou colonne).
pub(crate) fn reads_channel_sql(channel: &str, user: &str) -> String {
    format!(
        "(NOT {ch}.private \
         OR EXISTS (SELECT 1 FROM conversations rc JOIN servers rs ON rs.space_id = rc.space_id \
                    WHERE rc.id = {ch}.conversation_id AND rs.owner_id = {u}) \
         OR EXISTS (SELECT 1 FROM channel_roles cr \
                    JOIN conversations rc2 ON rc2.id = cr.conversation_id \
                    JOIN member_roles mr ON mr.role_id = cr.role_id AND mr.space_id = rc2.space_id \
                    WHERE cr.conversation_id = {ch}.conversation_id AND mr.user_id = {u}))",
        ch = channel,
        u = user,
    )
}

/// `user` lit-il le salon ? Sur `conn` : sous le verrou de l'appelant, la lecture est stable.
pub(crate) async fn reads_channel<'e, E>(
    conn: E,
    conversation_id: Uuid,
    user: Uuid,
) -> Result<bool, Problem>
where
    E: sqlx::Executor<'e, Database = sqlx::Postgres>,
{
    sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT EXISTS (SELECT 1 FROM channels ch WHERE ch.conversation_id = $1 AND {})",
        reads_channel_sql("ch", "$2")
    )))
    .bind(conversation_id)
    .bind(user)
    .fetch_one(conn)
    .await
    .map_err(internal)
}

async fn is_member(pool: &PgPool, space_id: Uuid, user: Uuid) -> Result<bool, Problem> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM members WHERE space_id = $1 AND user_id = $2)")
        .bind(space_id)
        .bind(user)
        .fetch_one(pool)
        .await
        .map_err(internal)
}

/// Destinataires des trames : MP, les deux participants ; groupe, les membres lus sur `conn`.
pub(crate) async fn recipients(
    conn: &mut PgConnection,
    access: &Access,
) -> Result<Vec<Uuid>, Problem> {
    match access.scope {
        Scope::Dm { other } => Ok(std::iter::once(access.me).chain(other).collect()),
        Scope::Group { space_id } => members_of(conn, space_id).await,
        Scope::Channel { space_id } => {
            let channel_id = access.channel_id.ok_or_else(not_found)?;
            let private: bool =
                sqlx::query_scalar("SELECT private FROM channels WHERE conversation_id = $1")
                    .bind(channel_id)
                    .fetch_optional(&mut *conn)
                    .await
                    .map_err(internal)?
                    .ok_or_else(not_found)?;
            if !private {
                return members_of(conn, space_id).await;
            }
            sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
                "SELECT m.user_id FROM members m JOIN channels ch ON ch.conversation_id = $2 \
                 WHERE m.space_id = $1 AND {} ORDER BY m.user_id",
                reads_channel_sql("ch", "m.user_id")
            )))
            .bind(space_id)
            .bind(channel_id)
            .fetch_all(conn)
            .await
            .map_err(internal)
        }
    }
}

async fn members_of(conn: &mut PgConnection, space_id: Uuid) -> Result<Vec<Uuid>, Problem> {
    sqlx::query_scalar("SELECT user_id FROM members WHERE space_id = $1 ORDER BY user_id")
        .bind(space_id)
        .fetch_all(conn)
        .await
        .map_err(internal)
}

/// Salon d'une conversation : elle-même pour un salon, son parent pour un fil de salon ; `None`
/// pour un MP, un groupe et leurs fils.
pub(crate) async fn channel_of(
    conn: &mut PgConnection,
    conversation_id: Uuid,
) -> Result<Option<Uuid>, Problem> {
    sqlx::query_scalar(
        "SELECT ch.conversation_id FROM conversations c \
         JOIN channels ch ON ch.conversation_id = COALESCE(c.parent_id, c.id) WHERE c.id = $1",
    )
    .bind(conversation_id)
    .fetch_optional(conn)
    .await
    .map_err(internal)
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

/// Valeurs scalaires Unicode de `reply_to.content` (contrat : `reply_excerpt_chars`).
const REPLY_EXCERPT_CHARS: usize = 200;

/// Colonnes d'un message, à lire avec `Message::from_row`. Le contenu d'un message supprimé ou
/// retiré est forcé à `NULL` même si la contrainte de la table l'interdit déjà (INV-7).
/// `reactions` : `[{ emoji, count, users }]` en texte JSON, trié par la première réaction de
/// chaque emoji puis par emoji.
pub(crate) fn message_columns(alias: &str) -> String {
    format!(
        "{a}.id, {a}.conversation_id, {a}.seq, {a}.last_change_seq, {a}.author_id, {a}.state, \
         CASE WHEN {a}.state IN ('deleted', 'removed') THEN NULL ELSE {a}.content END AS content, \
         {c} AS created_at, {e} AS edited_at, {d} AS deleted_at, {p} AS pinned_at, \
         (SELECT COALESCE(jsonb_agg(jsonb_build_object('emoji', g.emoji, 'count', g.n, 'users', g.users) \
                                    ORDER BY g.first_at, g.emoji), '[]'::jsonb)::text \
          FROM (SELECT r.emoji, count(*) AS n, min(r.created_at) AS first_at, \
                       jsonb_agg(r.user_id) AS users \
                FROM message_reactions r WHERE r.message_id = {a}.id GROUP BY r.emoji) g) AS reactions, \
         (SELECT jsonb_build_object('id', q.id, 'author_id', q.author_id, 'state', q.state, \
                 'content', CASE WHEN q.state IN ('deleted', 'removed') THEN NULL \
                                 ELSE left(q.content, {n}) END)::text \
          FROM messages q WHERE q.id = {a}.reply_to_id) AS reply_to, \
         (SELECT jsonb_build_object('conversation_id', t.id, 'name', t.thread_name)::text \
          FROM conversations t WHERE t.root_message_id = {a}.id) AS thread, \
         {a}.mention_user_ids, {a}.mention_role_ids, {a}.mention_everyone",
        a = alias,
        n = REPLY_EXCERPT_CHARS,
        c = ts(&format!("{alias}.created_at")),
        e = ts(&format!("{alias}.edited_at")),
        d = ts(&format!("{alias}.deleted_at")),
        p = ts(&format!("{alias}.pinned_at")),
    )
}

/// Message sous sa forme brute : `reactions` porte encore les réacteurs. Sans `Serialize` : aucun
/// chemin ne l'envoie tel quel, tous passent par `view` (pas de fuite des réacteurs).
#[derive(Debug, Clone)]
pub struct Message(Value);

impl Message {
    pub(crate) fn from_row(row: &PgRow) -> Self {
        let state: String = row.get("state");
        let content: Option<String> = if state == "deleted" || state == "removed" {
            None
        } else {
            row.get("content")
        };
        let reactions: Value = row
            .get::<Option<String>, _>("reactions")
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_else(|| json!([]));
        let reply_to: Value = row
            .get::<Option<String>, _>("reply_to")
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or(Value::Null);
        let thread: Value = row
            .get::<Option<String>, _>("thread")
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or(Value::Null);
        Self(json!({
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
            "reactions": reactions,
            "pinned_at": row.get::<Option<String>, _>("pinned_at"),
            "reply_to": reply_to,
            "thread": thread,
            "mentions": {
                "user_ids": row.get::<Vec<Uuid>, _>("mention_user_ids"),
                "role_ids": row.get::<Vec<Uuid>, _>("mention_role_ids"),
                "everyone": row.get::<bool, _>("mention_everyone"),
            },
        }))
    }

    /// JSON du contrat pour `viewer` : `reactions[] = { emoji, count, me }`.
    pub fn view(&self, viewer: Uuid) -> Value {
        let mut out = self.0.clone();
        let viewer = viewer.to_string();
        let reactions: Vec<Value> = self.0["reactions"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|r| {
                let me = r["users"]
                    .as_array()
                    .is_some_and(|users| users.iter().any(|u| u.as_str() == Some(&viewer)));
                json!({ "emoji": r["emoji"], "count": r["count"], "me": me })
            })
            .collect();
        out["reactions"] = Value::Array(reactions);
        out
    }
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
        "SELECT c.id, c.seq, c.kind, c.space_id, \
                CASE WHEN d.user_low = $1 THEN d.user_high ELSE d.user_low END AS peer_id, \
                p.username, p.avatar_file_id, \
                EXISTS (SELECT 1 FROM friendships f WHERE f.user_low = d.user_low \
                        AND f.user_high = d.user_high AND f.status = 'accepted') AS accepted \
         FROM conversations c LEFT JOIN dm_pairs d ON d.conversation_id = c.id \
         LEFT JOIN profile_copies p ON p.user_id = \
             CASE WHEN d.user_low = $1 THEN d.user_high ELSE d.user_low END \
         WHERE c.id IN (SELECT conversation_id FROM dm_pairs WHERE user_low = $1 \
                        UNION ALL SELECT conversation_id FROM dm_pairs WHERE user_high = $1 \
                        UNION ALL SELECT gc.id FROM members mm JOIN conversations gc \
                            ON gc.space_id = mm.space_id AND gc.kind = 'group' \
                            WHERE mm.user_id = $1) \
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
        .map(|m| {
            (
                m.get::<Uuid, _>("conversation_id"),
                Message::from_row(m).view(me),
            )
        })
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
    let space_ids: Vec<Uuid> = rows
        .iter()
        .filter_map(|r| r.get::<Option<Uuid>, _>("space_id"))
        .collect();
    let member_rows = sqlx::query(
        "SELECT space_id, user_id FROM members WHERE space_id = ANY($1) ORDER BY space_id, user_id",
    )
    .bind(&space_ids)
    .fetch_all(&state.pool)
    .await
    .map_err(internal)?;
    let mut members_by_space: std::collections::HashMap<Uuid, Vec<Uuid>> =
        std::collections::HashMap::new();
    for m in &member_rows {
        members_by_space
            .entry(m.get("space_id"))
            .or_default()
            .push(m.get("user_id"));
    }
    let mut conversations = Vec::with_capacity(rows.len());
    for r in &rows {
        let id: Uuid = r.get("id");
        if let Some(space_id) = r.get::<Option<Uuid>, _>("space_id") {
            let positions: std::collections::HashMap<Uuid, i64> = markers_by_conversation
                .get(&id)
                .into_iter()
                .flatten()
                .copied()
                .collect();
            let read_markers: Vec<Value> = members_by_space
                .get(&space_id)
                .into_iter()
                .flatten()
                .map(|user| {
                    json!({ "user_id": user, "last_read_seq": positions.get(user).copied().unwrap_or(0) })
                })
                .collect();
            conversations.push(json!({
                "conversation_id": id,
                "kind": "group",
                "space_id": space_id,
                "seq": r.get::<i64, _>("seq"),
                "last_message": last_by_conversation.get(&id).cloned(),
                "read_markers": read_markers,
            }));
            continue;
        }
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
