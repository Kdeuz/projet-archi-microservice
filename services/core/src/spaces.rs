//! Espaces : création d'un groupe, liste et lecture (AD-37, AD-40, AD-45). Un non-membre reçoit
//! `404` avant tout autre contrôle (INV-2).

use axum::{
    Json, Router,
    body::Bytes,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, patch, post, put},
};
use common::{ApiJson, AuthUser, Problem, ProblemCode};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::{
    audit,
    conversations::{internal, not_found},
    delivery::Deliveries,
    messages::parse_body,
    pairs::Pair,
    permissions::{self, Effective},
    profiles,
    state::AppState,
};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/groups", post(create_group))
        .route("/groups/{space_id}", patch(update_group))
        .route("/groups/{space_id}/admin", put(transfer_admin))
        .route("/spaces", get(list_spaces))
        .route(
            "/spaces/{space_id}",
            get(get_space).patch(crate::settings::update_space),
        )
        .route(
            "/spaces/{space_id}/image-upload-tickets",
            post(crate::settings::create_image_ticket),
        )
}

pub(crate) fn validation(field: &str) -> Problem {
    Problem::new(ProblemCode::ValidationFailed).with_field_error(field, "invalid")
}

/// `403 permission_denied` sauf si `me` est l'administrateur du groupe `space_id`.
pub(crate) async fn require_admin(
    conn: &mut PgConnection,
    space_id: Uuid,
    me: Uuid,
) -> Result<(), Problem> {
    let admin: Option<Uuid> = sqlx::query_scalar("SELECT admin_id FROM groups WHERE space_id = $1")
        .bind(space_id)
        .fetch_optional(conn)
        .await
        .map_err(internal)?;
    if admin == Some(me) {
        Ok(())
    } else {
        Err(Problem::new(ProblemCode::PermissionDenied))
    }
}

/// `403 permission_denied` sauf si `me` est le propriétaire du serveur `space_id`.
pub(crate) async fn require_owner(
    conn: &mut PgConnection,
    space_id: Uuid,
    me: Uuid,
) -> Result<(), Problem> {
    let owner: Option<Uuid> =
        sqlx::query_scalar("SELECT owner_id FROM servers WHERE space_id = $1")
            .bind(space_id)
            .fetch_optional(conn)
            .await
            .map_err(internal)?;
    if owner == Some(me) {
        Ok(())
    } else {
        Err(Problem::new(ProblemCode::PermissionDenied))
    }
}

/// Groupe : `require_admin` ; serveur : `require_owner`.
pub(crate) async fn require_manager(
    conn: &mut PgConnection,
    space_id: Uuid,
    me: Uuid,
) -> Result<(), Problem> {
    let kind: Option<String> = sqlx::query_scalar("SELECT kind FROM spaces WHERE id = $1")
        .bind(space_id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(internal)?;
    if kind.as_deref() == Some("server") {
        require_owner(conn, space_id, me).await
    } else {
        require_admin(conn, space_id, me).await
    }
}

/// `404` si l'espace n'est pas un groupe : les routes `/groups` ne servent pas un serveur.
pub(crate) async fn require_group(conn: &mut PgConnection, space_id: Uuid) -> Result<(), Problem> {
    let kind: Option<String> = sqlx::query_scalar("SELECT kind FROM spaces WHERE id = $1")
        .bind(space_id)
        .fetch_optional(conn)
        .await
        .map_err(internal)?;
    if kind.as_deref() == Some("group") {
        Ok(())
    } else {
        Err(not_found())
    }
}

/// Les espaces `ids`, au format `space` vu par `viewer` (`my_permissions`, `my_rank`, AD-65), dans
/// l'ordre de création (`spaces.id`, UUIDv7).
pub(crate) async fn space_json(
    conn: &mut PgConnection,
    ids: &[Uuid],
    viewer: Uuid,
) -> Result<Vec<Value>, Problem> {
    let mut spaces = space_base(conn, ids).await?;
    let rights = permissions::effective_in(conn, ids, viewer).await?;
    for space in &mut spaces {
        let id: Option<Uuid> = space["space_id"].as_str().and_then(|s| s.parse().ok());
        decorate(space, id.and_then(|id| rights.get(&id)));
    }
    Ok(spaces)
}

/// Ajoute `my_permissions` et `my_rank` ; sans droit connu : aucun droit, rang 0.
fn decorate(space: &mut Value, effective: Option<&Effective>) {
    match effective {
        Some(e) => {
            space["my_permissions"] = json!(e.permissions);
            space["my_rank"] = e.rank.json();
        }
        None => {
            space["my_permissions"] = json!([]);
            space["my_rank"] = json!(0);
        }
    }
}

/// Trame `space.updated` vers chaque membre de `users`, avec ses propres droits. Les droits se
/// lisent sur `conn`, dans la transaction qui a écrit.
pub(crate) async fn push_space_updated(
    conn: &mut PgConnection,
    deliveries: &mut Deliveries,
    space_id: Uuid,
    users: &[Uuid],
) -> Result<(), Problem> {
    if users.is_empty() {
        return Ok(());
    }
    let base = space_base(conn, &[space_id])
        .await?
        .pop()
        .ok_or_else(not_found)?;
    let rights = permissions::all_members(conn, space_id).await?;
    for user in users {
        let mut space = base.clone();
        decorate(&mut space, rights.get(user));
        deliveries.push(*user, "space.updated", json!({ "space": space }));
    }
    Ok(())
}

/// `space` sans les droits du spectateur.
async fn space_base(conn: &mut PgConnection, ids: &[Uuid]) -> Result<Vec<Value>, Problem> {
    let rows = sqlx::query(
        "SELECT s.id, s.kind, s.name, s.icon_file_id, s.background_file_id, \
                c.id AS conversation_id, g.admin_id, g.add_policy, sv.owner_id, \
                sv.default_permissions, \
                (SELECT count(*) FROM members m WHERE m.space_id = s.id) AS member_count \
         FROM spaces s LEFT JOIN groups g ON g.space_id = s.id \
         LEFT JOIN servers sv ON sv.space_id = s.id \
         LEFT JOIN conversations c ON c.space_id = s.id AND c.kind = 'group' \
         WHERE s.id = ANY($1) ORDER BY s.id",
    )
    .bind(ids)
    .fetch_all(conn)
    .await
    .map_err(internal)?;
    Ok(rows
        .iter()
        .map(|r| {
            let mut space = json!({
                "space_id": r.get::<Uuid, _>("id"),
                "kind": r.get::<String, _>("kind"),
                "name": r.get::<Option<String>, _>("name"),
                "icon_file_id": r.get::<Option<Uuid>, _>("icon_file_id"),
                "background_file_id": r.get::<Option<Uuid>, _>("background_file_id"),
                "conversation_id": r.get::<Option<Uuid>, _>("conversation_id"),
                "member_count": r.get::<i64, _>("member_count"),
            });
            if let Some(owner_id) = r.get::<Option<Uuid>, _>("owner_id") {
                space["server"] = json!({
                    "owner_id": owner_id,
                    "default_permissions": r.get::<Option<Vec<String>>, _>("default_permissions"),
                });
            } else {
                space["group"] = json!({
                    "admin_id": r.get::<Option<Uuid>, _>("admin_id"),
                    "add_policy": r.get::<Option<String>, _>("add_policy"),
                });
            }
            space
        })
        .collect())
}

#[derive(Deserialize)]
struct CreateBody {
    member_ids: Vec<Uuid>,
    #[serde(default)]
    name: Option<String>,
}

/// Nom rogné, de 1 à `max` valeurs scalaires ; `None` : pas de nom.
pub(crate) fn check_name(name: Option<&str>, max: usize) -> Result<Option<String>, Problem> {
    let Some(name) = name else { return Ok(None) };
    let name = name.trim();
    if name.is_empty() || name.contains('\0') || name.chars().count() > max {
        return Err(validation("name"));
    }
    Ok(Some(name.to_owned()))
}

/// `POST /groups`.
async fn create_group(
    State(state): State<AppState>,
    auth: AuthUser,
    ApiJson(body): ApiJson<CreateBody>,
) -> Result<Response, Problem> {
    let me = auth.user_id;
    let max_members = state.config.group_max_members;
    if body.member_ids.is_empty() || body.member_ids.len() > max_members.saturating_sub(1) {
        return Err(validation("member_ids"));
    }
    let mut members = body.member_ids.clone();
    members.sort();
    if members.windows(2).any(|w| w[0] == w[1]) {
        return Err(validation("member_ids"));
    }
    if members.contains(&me) {
        return Err(Problem::new(ProblemCode::CannotTargetSelf));
    }
    let name = check_name(body.name.as_deref(), state.config.space_name_max_chars)?;

    let mut tx = state.pool.begin().await.map_err(internal)?;
    // Même ordre que `open_dm` : verrous de paire triés, copie de l'acteur, copies des cibles.
    let mut pairs: Vec<Pair> = members.iter().map(|m| Pair::new(me, *m)).collect();
    pairs.sort_by_key(|p| (p.low, p.high));
    for pair in pairs {
        pair.lock(&mut tx).await?;
    }
    profiles::lock_actor(&mut tx, me).await?;
    for member in &members {
        profiles::lock_target(&mut tx, *member).await?;
    }
    let friends: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM friendships f WHERE f.status = 'accepted' AND \
         ((f.user_low = $1 AND f.user_high = ANY($2)) OR (f.user_high = $1 AND f.user_low = ANY($2)))",
    )
    .bind(me)
    .bind(&members)
    .fetch_one(&mut *tx)
    .await
    .map_err(internal)?;
    if friends != members.len() as i64 {
        return Err(Problem::new(ProblemCode::MemberAddRefused));
    }

    let space_id = Uuid::now_v7();
    sqlx::query("INSERT INTO spaces (id, kind, name) VALUES ($1, 'group', $2)")
        .bind(space_id)
        .bind(&name)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    sqlx::query(
        "INSERT INTO groups (space_id, admin_id, add_policy) VALUES ($1, $2, 'admin_only')",
    )
    .bind(space_id)
    .bind(me)
    .execute(&mut *tx)
    .await
    .map_err(internal)?;
    let mut everyone = members.clone();
    everyone.push(me);
    sqlx::query("INSERT INTO members (space_id, user_id) SELECT $1, unnest($2::uuid[])")
        .bind(space_id)
        .bind(&everyone)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    sqlx::query("INSERT INTO conversations (id, kind, space_id) VALUES ($1, 'group', $2)")
        .bind(Uuid::now_v7())
        .bind(space_id)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    let space = space_json(&mut tx, &[space_id], me)
        .await?
        .pop()
        .ok_or_else(|| Problem::internal("espace créé introuvable"))?;
    let mut deliveries = Deliveries::default();
    push_space_updated(&mut tx, &mut deliveries, space_id, &everyone).await?;
    tx.commit().await.map_err(internal)?;
    deliveries.publish(&state.nats).await;
    Ok((StatusCode::CREATED, Json(space)).into_response())
}

/// `GET /spaces`.
async fn list_spaces(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Value>, Problem> {
    let ids: Vec<Uuid> = sqlx::query_scalar("SELECT space_id FROM members WHERE user_id = $1")
        .bind(auth.user_id)
        .fetch_all(&state.pool)
        .await
        .map_err(internal)?;
    let mut conn = state.pool.acquire().await.map_err(internal)?;
    let spaces = space_json(&mut conn, &ids, auth.user_id).await?;
    Ok(Json(json!({ "spaces": spaces })))
}

/// `GET /spaces/{space_id}` : identifiant illisible ou hors appartenance, `404`.
async fn get_space(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(raw): Path<String>,
) -> Result<Json<Value>, Problem> {
    let space_id = parse_space_id(&raw)?;
    let member: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM members WHERE space_id = $1 AND user_id = $2)",
    )
    .bind(space_id)
    .bind(auth.user_id)
    .fetch_one(&state.pool)
    .await
    .map_err(internal)?;
    if !member {
        return Err(not_found());
    }
    let mut conn = state.pool.acquire().await.map_err(internal)?;
    let space = space_json(&mut conn, &[space_id], auth.user_id)
        .await?
        .pop()
        .ok_or_else(not_found)?;
    Ok(Json(space))
}

/// Identifiant d'espace de l'URL ; illisible : `404`.
pub(crate) fn parse_space_id(raw: &str) -> Result<Uuid, Problem> {
    raw.parse().map_err(|_| not_found())
}

/// Premier acte de tout changement de membre, d'admin ou de réglage (AD-39) : la ligne `spaces`
/// en `FOR UPDATE` (absente : `404`), puis l'appartenance de `me` (absente : `404`, INV-2).
pub(crate) async fn lock_space(
    tx: &mut PgConnection,
    space_id: Uuid,
    me: Uuid,
) -> Result<(), Problem> {
    let found: Option<Uuid> = sqlx::query_scalar("SELECT id FROM spaces WHERE id = $1 FOR UPDATE")
        .bind(space_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(internal)?;
    if found.is_none() {
        return Err(not_found());
    }
    let member: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM members WHERE space_id = $1 AND user_id = $2)",
    )
    .bind(space_id)
    .bind(me)
    .fetch_one(&mut *tx)
    .await
    .map_err(internal)?;
    if !member {
        return Err(not_found());
    }
    Ok(())
}

/// Membres actuels de l'espace, lus dans la transaction qui change l'appartenance.
pub(crate) async fn member_ids(
    conn: &mut PgConnection,
    space_id: Uuid,
) -> Result<Vec<Uuid>, Problem> {
    sqlx::query_scalar(
        "SELECT user_id FROM members WHERE space_id = $1 ORDER BY joined_at, user_id",
    )
    .bind(space_id)
    .fetch_all(conn)
    .await
    .map_err(internal)
}

#[derive(Deserialize)]
struct PolicyBody {
    add_policy: String,
}

/// `PATCH /groups/{space_id}` : réglage d'ajout, admin seul.
async fn update_group(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(raw): Path<String>,
    body: Bytes,
) -> Result<Json<Value>, Problem> {
    let me = auth.user_id;
    let space_id = parse_space_id(&raw)?;
    let mut tx = state.pool.begin().await.map_err(internal)?;
    lock_space(&mut tx, space_id, me).await?;
    require_group(&mut tx, space_id).await?;
    require_admin(&mut tx, space_id, me).await?;
    let PolicyBody { add_policy } = parse_body(&body)?;
    if !matches!(add_policy.as_str(), "admin_only" | "all_members") {
        return Err(validation("add_policy"));
    }
    sqlx::query("UPDATE groups SET add_policy = $2 WHERE space_id = $1")
        .bind(space_id)
        .bind(&add_policy)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    let space = space_json(&mut tx, &[space_id], me)
        .await?
        .pop()
        .ok_or_else(not_found)?;
    let users = member_ids(&mut tx, space_id).await?;
    let mut deliveries = Deliveries::default();
    push_space_updated(&mut tx, &mut deliveries, space_id, &users).await?;
    tx.commit().await.map_err(internal)?;
    deliveries.publish(&state.nats).await;
    Ok(Json(space))
}

#[derive(Deserialize)]
struct AdminBody {
    user_id: Uuid,
}

/// `PUT /groups/{space_id}/admin` : transfère le rôle, admin seul.
async fn transfer_admin(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(raw): Path<String>,
    body: Bytes,
) -> Result<Json<Value>, Problem> {
    let me = auth.user_id;
    let space_id = parse_space_id(&raw)?;
    let mut tx = state.pool.begin().await.map_err(internal)?;
    lock_space(&mut tx, space_id, me).await?;
    require_group(&mut tx, space_id).await?;
    require_admin(&mut tx, space_id, me).await?;
    let AdminBody { user_id: target } = parse_body(&body)?;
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
        // Déjà le seul admin : rien à écrire, rien à livrer.
        let space = space_json(&mut tx, &[space_id], me)
            .await?
            .pop()
            .ok_or_else(not_found)?;
        return Ok(Json(space));
    }
    sqlx::query("UPDATE groups SET admin_id = $2 WHERE space_id = $1")
        .bind(space_id)
        .bind(target)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    audit::record(
        &mut tx,
        space_id,
        me,
        "admin.transferred",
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
    tx.commit().await.map_err(internal)?;
    deliveries.publish(&state.nats).await;
    Ok(Json(space))
}
