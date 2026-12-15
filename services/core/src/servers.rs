//! Serveurs : création et organisation des salons (AD-46, AD-47). Un non-membre reçoit `404`
//! avant tout autre contrôle (INV-2).

use std::collections::{HashMap, HashSet};

use axum::{
    Json, Router,
    body::Bytes,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, patch, post},
};
use common::{ApiJson, AuthUser, Problem, ProblemCode};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::{
    audit,
    conversations::{internal, not_found, reads_channel_sql},
    delivery::Deliveries,
    messages::parse_body,
    profiles,
    spaces::{
        check_name, lock_space, member_ids, parse_space_id, push_space_updated, require_owner,
        space_json, validation,
    },
    state::AppState,
};

/// Nom du salon créé avec le serveur.
pub const DEFAULT_CHANNEL_NAME: &str = "général";

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/servers", post(create_server))
        .route("/servers/{space_id}", axum::routing::delete(remove_server))
        .route(
            "/servers/{space_id}/channels",
            get(list_channels).post(create_channel),
        )
        .route(
            "/servers/{space_id}/channels/{conversation_id}",
            patch(rename_channel).delete(remove_channel),
        )
        .route(
            "/servers/{space_id}/channels/{conversation_id}/access",
            axum::routing::put(put_access),
        )
        .route("/servers/{space_id}/categories", post(create_category))
        .route(
            "/servers/{space_id}/categories/{category_id}",
            patch(rename_category).delete(remove_category),
        )
        .route("/servers/{space_id}/layout", axum::routing::put(put_layout))
        .route(
            "/servers/{space_id}/owner",
            axum::routing::put(transfer_owner),
        )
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
    let space = space_json(&mut tx, &[space_id], me)
        .await?
        .pop()
        .ok_or_else(|| Problem::internal("espace créé introuvable"))?;
    let mut deliveries = Deliveries::default();
    push_space_updated(&mut tx, &mut deliveries, space_id, &[me]).await?;
    tx.commit().await.map_err(internal)?;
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
        "SELECT ch.conversation_id, ch.name, ch.category_id, ch.position, ch.private, \
                COALESCE((SELECT array_agg(cr.role_id ORDER BY cr.role_id) FROM channel_roles cr \
                          WHERE cr.conversation_id = ch.conversation_id), '{}') AS role_ids \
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
            "private": r.get::<bool, _>("private"),
            "role_ids": r.get::<Vec<Uuid>, _>("role_ids"),
        })).collect::<Vec<_>>(),
    }))
}

/// Organisation réduite aux salons de `readable` ; les catégories restent toutes visibles.
fn filter_layout(layout: &Value, readable: &HashSet<Uuid>) -> Value {
    let mut out = layout.clone();
    if let Some(channels) = out["channels"].as_array_mut() {
        channels.retain(|c| {
            c["conversation_id"]
                .as_str()
                .and_then(|id| id.parse::<Uuid>().ok())
                .is_some_and(|id| readable.contains(&id))
        });
    }
    out
}

/// Comme `push_layouts`, seulement si le serveur a un salon privé : sans lui, ni un rôle, ni un
/// droit, ni un transfert de propriété ne change ce que lit un membre.
pub(crate) async fn push_layouts_if_private(
    tx: &mut PgConnection,
    deliveries: &mut Deliveries,
    space_id: Uuid,
) -> Result<(), Problem> {
    let has_private: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM channels ch JOIN conversations c ON c.id = ch.conversation_id \
         WHERE c.space_id = $1 AND ch.private)",
    )
    .bind(space_id)
    .fetch_one(&mut *tx)
    .await
    .map_err(internal)?;
    if has_private {
        push_layouts(tx, deliveries, space_id).await?;
    }
    Ok(())
}

/// `server.layout.updated` à chaque membre, avec les seuls salons qu'il lit (AD-60). Une lecture
/// de l'organisation, une lecture des couples `(membre, salon)` lus.
pub(crate) async fn push_layouts(
    tx: &mut PgConnection,
    deliveries: &mut Deliveries,
    space_id: Uuid,
) -> Result<(), Problem> {
    // Un groupe n'a ni salon ni organisation.
    let server: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM servers WHERE space_id = $1)")
            .bind(space_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(internal)?;
    if !server {
        return Ok(());
    }
    let layout = layout_json(&mut *tx, space_id).await?;
    let users = member_ids(&mut *tx, space_id).await?;
    let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT m.user_id, ch.conversation_id FROM members m \
         JOIN conversations c ON c.space_id = m.space_id \
         JOIN channels ch ON ch.conversation_id = c.id \
         WHERE m.space_id = $1 AND {}",
        reads_channel_sql("ch", "m.user_id")
    )))
    .bind(space_id)
    .fetch_all(&mut *tx)
    .await
    .map_err(internal)?;
    let mut readable: HashMap<Uuid, HashSet<Uuid>> = HashMap::new();
    for r in &rows {
        readable
            .entry(r.get("user_id"))
            .or_default()
            .insert(r.get("conversation_id"));
    }
    let none = HashSet::new();
    for user in users {
        let view = filter_layout(&layout, readable.get(&user).unwrap_or(&none));
        deliveries.push(user, "server.layout.updated", json!({ "layout": view }));
    }
    Ok(())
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
    let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT c.id, c.seq, COALESCE(rm.last_read_seq, 0) AS last_read_seq \
         FROM conversations c JOIN channels ch ON ch.conversation_id = c.id \
         LEFT JOIN read_markers rm ON rm.conversation_id = c.id AND rm.user_id = $2 \
         WHERE c.space_id = $1 AND {} ORDER BY c.id",
        reads_channel_sql("ch", "$2")
    )))
    .bind(space_id)
    .bind(auth.user_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(internal)?;
    let readable: HashSet<Uuid> = rows.iter().map(|r| r.get("id")).collect();
    let layout = filter_layout(&layout_json(&mut conn, space_id).await?, &readable);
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

// ---------------------------------------------------------------------------------------------
// Organisation du serveur (AD-47) : propriétaire seul, sous `spaces` `FOR UPDATE` (AD-39).
// ---------------------------------------------------------------------------------------------

/// Transaction ouverte, espace verrouillé, appelant membre (`404`), serveur (`404`), propriétaire
/// (`403`).
async fn owner_tx(
    state: &AppState,
    raw: &str,
    me: Uuid,
) -> Result<(sqlx::Transaction<'static, sqlx::Postgres>, Uuid), Problem> {
    let space_id = parse_space_id(raw)?;
    let mut tx = state.pool.begin().await.map_err(internal)?;
    lock_space(&mut tx, space_id, me).await?;
    let server: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM servers WHERE space_id = $1)")
            .bind(space_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(internal)?;
    if !server {
        return Err(not_found());
    }
    require_owner(&mut tx, space_id, me).await?;
    Ok((tx, space_id))
}

/// Nom de catégorie ou de salon : sans caractère de contrôle, rogné, de 1 à N valeurs scalaires.
fn check_layout_name(name: &str, max: usize) -> Result<String, Problem> {
    if name.chars().any(char::is_control) {
        return Err(validation("name"));
    }
    check_name(Some(name), max)?.ok_or_else(|| validation("name"))
}

fn path_id(raw: &str) -> Result<Uuid, Problem> {
    raw.parse().map_err(|_| not_found())
}

/// Relit l'organisation et les membres, commite, puis livre `server.layout.updated`.
async fn commit_layout(
    state: &AppState,
    mut tx: sqlx::Transaction<'static, sqlx::Postgres>,
    space_id: Uuid,
) -> Result<Value, Problem> {
    let layout = layout_json(&mut tx, space_id).await?;
    let mut deliveries = Deliveries::default();
    push_layouts(&mut tx, &mut deliveries, space_id).await?;
    tx.commit().await.map_err(internal)?;
    deliveries.publish(&state.nats).await;
    Ok(layout)
}

/// L'élément de `layout[list]` dont `key` vaut `id`.
fn pick(layout: &Value, list: &str, key: &str, id: Uuid) -> Result<Value, Problem> {
    let wanted = json!(id);
    layout[list]
        .as_array()
        .and_then(|items| items.iter().find(|i| i[key] == wanted))
        .cloned()
        .ok_or_else(|| Problem::internal("élément d'organisation introuvable"))
}

async fn category_exists(
    tx: &mut PgConnection,
    space_id: Uuid,
    category_id: Uuid,
) -> Result<bool, Problem> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM categories WHERE id = $1 AND space_id = $2)")
        .bind(category_id)
        .bind(space_id)
        .fetch_one(tx)
        .await
        .map_err(internal)
}

/// Catégorie du salon ; `404` si le salon n'est pas dans ce serveur.
async fn channel_category(
    tx: &mut PgConnection,
    space_id: Uuid,
    conversation_id: Uuid,
) -> Result<Option<Uuid>, Problem> {
    let row: Option<Option<Uuid>> = sqlx::query_scalar(
        "SELECT ch.category_id FROM channels ch JOIN conversations c ON c.id = ch.conversation_id \
         WHERE c.id = $1 AND c.space_id = $2",
    )
    .bind(conversation_id)
    .bind(space_id)
    .fetch_optional(tx)
    .await
    .map_err(internal)?;
    row.ok_or_else(not_found)
}

async fn compact_categories(tx: &mut PgConnection, space_id: Uuid) -> Result<(), Problem> {
    sqlx::query(
        "UPDATE categories SET position = r.n::int FROM (SELECT id, \
         ROW_NUMBER() OVER (ORDER BY position, id) - 1 AS n FROM categories WHERE space_id = $1) r \
         WHERE categories.id = r.id",
    )
    .bind(space_id)
    .execute(tx)
    .await
    .map_err(internal)?;
    Ok(())
}

async fn compact_channels(
    tx: &mut PgConnection,
    space_id: Uuid,
    category_id: Option<Uuid>,
) -> Result<(), Problem> {
    sqlx::query(
        "UPDATE channels SET position = r.n::int FROM (SELECT ch.conversation_id, \
         ROW_NUMBER() OVER (ORDER BY ch.position, ch.conversation_id) - 1 AS n \
         FROM channels ch JOIN conversations c ON c.id = ch.conversation_id \
         WHERE c.space_id = $1 AND ch.category_id IS NOT DISTINCT FROM $2) r \
         WHERE channels.conversation_id = r.conversation_id",
    )
    .bind(space_id)
    .bind(category_id)
    .execute(tx)
    .await
    .map_err(internal)?;
    Ok(())
}

#[derive(Deserialize)]
struct NameBody {
    name: String,
}

/// `POST /servers/{id}/categories`.
async fn create_category(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(raw): Path<String>,
    body: Bytes,
) -> Result<Response, Problem> {
    let (mut tx, space_id) = owner_tx(&state, &raw, auth.user_id).await?;
    let NameBody { name } = parse_body(&body)?;
    let name = check_layout_name(&name, state.config.layout_name_max_chars)?;
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM categories WHERE space_id = $1")
        .bind(space_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(internal)?;
    if count >= state.config.server_max_categories as i64 {
        return Err(Problem::new(ProblemCode::LayoutFull));
    }
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO categories (id, space_id, name, position) VALUES ($1, $2, $3, \
         (SELECT COALESCE(max(position) + 1, 0) FROM categories WHERE space_id = $2))",
    )
    .bind(id)
    .bind(space_id)
    .bind(&name)
    .execute(&mut *tx)
    .await
    .map_err(internal)?;
    let layout = commit_layout(&state, tx, space_id).await?;
    let category = pick(&layout, "categories", "category_id", id)?;
    Ok((StatusCode::CREATED, Json(category)).into_response())
}

/// `PATCH /servers/{id}/categories/{category_id}`.
async fn rename_category(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((raw, category)): Path<(String, String)>,
    body: Bytes,
) -> Result<Json<Value>, Problem> {
    let (mut tx, space_id) = owner_tx(&state, &raw, auth.user_id).await?;
    let NameBody { name } = parse_body(&body)?;
    let name = check_layout_name(&name, state.config.layout_name_max_chars)?;
    let id = path_id(&category)?;
    if !category_exists(&mut tx, space_id, id).await? {
        return Err(not_found());
    }
    sqlx::query("UPDATE categories SET name = $2 WHERE id = $1")
        .bind(id)
        .bind(&name)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    let layout = commit_layout(&state, tx, space_id).await?;
    Ok(Json(pick(&layout, "categories", "category_id", id)?))
}

/// `DELETE /servers/{id}/categories/{category_id}` : ses salons passent en fin de liste hors
/// catégorie, dans leur ordre.
async fn remove_category(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((raw, category)): Path<(String, String)>,
) -> Result<StatusCode, Problem> {
    let (mut tx, space_id) = owner_tx(&state, &raw, auth.user_id).await?;
    let id = path_id(&category)?;
    if !category_exists(&mut tx, space_id, id).await? {
        return Err(not_found());
    }
    let base: i32 = sqlx::query_scalar(
        "SELECT COALESCE(max(ch.position) + 1, 0) FROM channels ch \
         JOIN conversations c ON c.id = ch.conversation_id \
         WHERE c.space_id = $1 AND ch.category_id IS NULL",
    )
    .bind(space_id)
    .fetch_one(&mut *tx)
    .await
    .map_err(internal)?;
    sqlx::query(
        "UPDATE channels SET category_id = NULL, position = $2 + r.n::int FROM (SELECT \
         conversation_id, ROW_NUMBER() OVER (ORDER BY position, conversation_id) - 1 AS n \
         FROM channels WHERE category_id = $1) r WHERE channels.conversation_id = r.conversation_id",
    )
    .bind(id)
    .bind(base)
    .execute(&mut *tx)
    .await
    .map_err(internal)?;
    sqlx::query("DELETE FROM categories WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    compact_categories(&mut tx, space_id).await?;
    commit_layout(&state, tx, space_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct ChannelBody {
    name: String,
    #[serde(default)]
    category_id: Option<Uuid>,
}

/// `POST /servers/{id}/channels`.
async fn create_channel(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(raw): Path<String>,
    body: Bytes,
) -> Result<Response, Problem> {
    let (mut tx, space_id) = owner_tx(&state, &raw, auth.user_id).await?;
    let ChannelBody { name, category_id } = parse_body(&body)?;
    let name = check_layout_name(&name, state.config.layout_name_max_chars)?;
    if let Some(category) = category_id
        && !category_exists(&mut tx, space_id, category).await?
    {
        return Err(validation("category_id"));
    }
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM conversations WHERE space_id = $1 AND kind = 'channel'",
    )
    .bind(space_id)
    .fetch_one(&mut *tx)
    .await
    .map_err(internal)?;
    if count >= state.config.server_max_channels as i64 {
        return Err(Problem::new(ProblemCode::LayoutFull));
    }
    let id = Uuid::now_v7();
    sqlx::query("INSERT INTO conversations (id, kind, space_id) VALUES ($1, 'channel', $2)")
        .bind(id)
        .bind(space_id)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    sqlx::query(
        "INSERT INTO channels (conversation_id, category_id, name, position) VALUES ($1, $2, $3, \
         (SELECT COALESCE(max(ch.position) + 1, 0) FROM channels ch \
          JOIN conversations c ON c.id = ch.conversation_id \
          WHERE c.space_id = $4 AND ch.category_id IS NOT DISTINCT FROM $2))",
    )
    .bind(id)
    .bind(category_id)
    .bind(&name)
    .bind(space_id)
    .execute(&mut *tx)
    .await
    .map_err(internal)?;
    let layout = commit_layout(&state, tx, space_id).await?;
    let channel = pick(&layout, "channels", "conversation_id", id)?;
    Ok((StatusCode::CREATED, Json(channel)).into_response())
}

/// `PATCH /servers/{id}/channels/{conversation_id}`.
async fn rename_channel(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((raw, channel)): Path<(String, String)>,
    body: Bytes,
) -> Result<Json<Value>, Problem> {
    let (mut tx, space_id) = owner_tx(&state, &raw, auth.user_id).await?;
    let NameBody { name } = parse_body(&body)?;
    let name = check_layout_name(&name, state.config.layout_name_max_chars)?;
    let id = path_id(&channel)?;
    channel_category(&mut tx, space_id, id).await?;
    sqlx::query("UPDATE channels SET name = $2 WHERE conversation_id = $1")
        .bind(id)
        .bind(&name)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    let layout = commit_layout(&state, tx, space_id).await?;
    Ok(Json(pick(&layout, "channels", "conversation_id", id)?))
}

/// `DELETE /servers/{id}/channels/{conversation_id}` : conversation, messages et positions de
/// lecture partent par cascade ; le dernier salon peut partir.
async fn remove_channel(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((raw, channel)): Path<(String, String)>,
) -> Result<StatusCode, Problem> {
    let (mut tx, space_id) = owner_tx(&state, &raw, auth.user_id).await?;
    let id = path_id(&channel)?;
    let category = channel_category(&mut tx, space_id, id).await?;
    sqlx::query("DELETE FROM conversations WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    compact_channels(&mut tx, space_id, category).await?;
    commit_layout(&state, tx, space_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct LayoutChannel {
    conversation_id: Uuid,
    #[serde(default)]
    category_id: Option<Uuid>,
}

#[derive(Deserialize)]
struct LayoutBody {
    categories: Vec<Uuid>,
    channels: Vec<LayoutChannel>,
}

pub(crate) fn same_set(mut current: Vec<Uuid>, mut given: Vec<Uuid>) -> bool {
    current.sort();
    given.sort();
    current == given
}

/// `PUT /servers/{id}/layout` : permutation exacte des catégories et des salons courants, sinon
/// `409 layout_outdated` sans écriture.
async fn put_layout(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(raw): Path<String>,
    body: Bytes,
) -> Result<Json<Value>, Problem> {
    let (mut tx, space_id) = owner_tx(&state, &raw, auth.user_id).await?;
    let body: LayoutBody = parse_body(&body)?;
    let categories: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM categories WHERE space_id = $1")
        .bind(space_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(internal)?;
    let channels: Vec<Uuid> = sqlx::query_scalar(
        "SELECT ch.conversation_id FROM channels ch JOIN conversations c \
         ON c.id = ch.conversation_id WHERE c.space_id = $1",
    )
    .bind(space_id)
    .fetch_all(&mut *tx)
    .await
    .map_err(internal)?;
    let known: HashSet<Uuid> = body.categories.iter().copied().collect();
    let stale = !same_set(categories, body.categories.clone())
        || !same_set(
            channels,
            body.channels.iter().map(|c| c.conversation_id).collect(),
        )
        || body
            .channels
            .iter()
            .any(|c| c.category_id.is_some_and(|id| !known.contains(&id)));
    if stale {
        return Err(Problem::new(ProblemCode::LayoutOutdated));
    }
    for (index, id) in body.categories.iter().enumerate() {
        sqlx::query("UPDATE categories SET position = $2 WHERE id = $1")
            .bind(id)
            .bind(index as i32)
            .execute(&mut *tx)
            .await
            .map_err(internal)?;
    }
    let mut next: HashMap<Option<Uuid>, i32> = HashMap::new();
    for channel in &body.channels {
        let slot = next.entry(channel.category_id).or_insert(0);
        sqlx::query(
            "UPDATE channels SET category_id = $2, position = $3 WHERE conversation_id = $1",
        )
        .bind(channel.conversation_id)
        .bind(channel.category_id)
        .bind(*slot)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
        *slot += 1;
    }
    Ok(Json(commit_layout(&state, tx, space_id).await?))
}

/// Supprime le serveur et, par cascade, tout ce qui le cite. Les images partent dans l'outbox.
/// Rend les anciens membres, à prévenir après le commit. Aucune écriture d'audit (AD-42).
pub(crate) async fn delete_server(
    tx: &mut PgConnection,
    space_id: Uuid,
) -> Result<Vec<Uuid>, Problem> {
    let users = member_ids(&mut *tx, space_id).await?;
    crate::settings::release_images(&mut *tx, space_id).await?;
    sqlx::query("DELETE FROM spaces WHERE id = $1")
        .bind(space_id)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    Ok(users)
}

/// `DELETE /servers/{space_id}`.
async fn remove_server(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(raw): Path<String>,
) -> Result<StatusCode, Problem> {
    let (mut tx, space_id) = owner_tx(&state, &raw, auth.user_id).await?;
    let users = delete_server(&mut tx, space_id).await?;
    tx.commit().await.map_err(internal)?;
    let mut deliveries = Deliveries::default();
    for user in users {
        deliveries.push(user, "space.removed", json!({ "space_id": space_id }));
    }
    deliveries.publish(&state.nats).await;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct OwnerBody {
    user_id: Uuid,
}

/// `PUT /servers/{space_id}/owner` : transfère la propriété, propriétaire seul.
async fn transfer_owner(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(raw): Path<String>,
    body: Bytes,
) -> Result<Json<Value>, Problem> {
    let me = auth.user_id;
    let (mut tx, space_id) = owner_tx(&state, &raw, me).await?;
    let OwnerBody { user_id: target } = parse_body(&body)?;
    let is_member: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM members WHERE space_id = $1 AND user_id = $2)",
    )
    .bind(space_id)
    .bind(target)
    .fetch_one(&mut *tx)
    .await
    .map_err(internal)?;
    if !is_member {
        return Err(not_found());
    }
    if target == me {
        // Déjà propriétaire : rien à écrire, rien à livrer.
        let space = space_json(&mut tx, &[space_id], me)
            .await?
            .pop()
            .ok_or_else(not_found)?;
        return Ok(Json(space));
    }
    sqlx::query("UPDATE servers SET owner_id = $2 WHERE space_id = $1")
        .bind(space_id)
        .bind(target)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    audit::record(
        &mut tx,
        space_id,
        me,
        "owner.transferred",
        Some(target),
        None,
    )
    .await?;
    let space = space_json(&mut tx, &[space_id], me)
        .await?
        .pop()
        .ok_or_else(not_found)?;
    let users = member_ids(&mut tx, space_id).await?;
    let mut deliveries = Deliveries::default();
    push_space_updated(&mut tx, &mut deliveries, space_id, &users).await?;
    push_layouts_if_private(&mut tx, &mut deliveries, space_id).await?;
    tx.commit().await.map_err(internal)?;
    deliveries.publish(&state.nats).await;
    Ok(Json(space))
}

#[derive(Deserialize)]
struct AccessBody {
    private: bool,
    #[serde(default)]
    role_ids: Vec<Uuid>,
}

/// `PUT /servers/{space_id}/channels/{conversation_id}/access` : propriétaire seul (AD-60).
async fn put_access(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((raw, raw_channel)): Path<(String, String)>,
    body: Bytes,
) -> Result<Json<Value>, Problem> {
    let me = auth.user_id;
    let (mut tx, space_id) = owner_tx(&state, &raw, me).await?;
    let conversation_id = path_id(&raw_channel)?;
    channel_category(&mut tx, space_id, conversation_id).await?;
    let AccessBody { private, role_ids } = parse_body(&body)?;
    let role_ids: Vec<Uuid> = if private {
        role_ids
            .into_iter()
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect()
    } else {
        Vec::new()
    };
    if !role_ids.is_empty() {
        let found: i64 =
            sqlx::query_scalar("SELECT count(*) FROM roles WHERE space_id = $1 AND id = ANY($2)")
                .bind(space_id)
                .bind(&role_ids)
                .fetch_one(&mut *tx)
                .await
                .map_err(internal)?;
        if found != role_ids.len() as i64 {
            return Err(validation("role_ids"));
        }
    }
    sqlx::query("UPDATE channels SET private = $2 WHERE conversation_id = $1")
        .bind(conversation_id)
        .bind(private)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    sqlx::query("DELETE FROM channel_roles WHERE conversation_id = $1")
        .bind(conversation_id)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    sqlx::query(
        "INSERT INTO channel_roles (conversation_id, role_id) SELECT $1, UNNEST($2::uuid[])",
    )
    .bind(conversation_id)
    .bind(&role_ids)
    .execute(&mut *tx)
    .await
    .map_err(internal)?;
    audit::record_details(
        &mut tx,
        space_id,
        me,
        "channel.access_changed",
        None,
        None,
        json!({ "conversation_id": conversation_id, "private": private, "role_ids": role_ids }),
    )
    .await?;
    let layout = layout_json(&mut tx, space_id).await?;
    let channel = pick(&layout, "channels", "conversation_id", conversation_id)?;
    let mut deliveries = Deliveries::default();
    push_layouts(&mut tx, &mut deliveries, space_id).await?;
    tx.commit().await.map_err(internal)?;
    deliveries.publish(&state.nats).await;
    Ok(Json(channel))
}
