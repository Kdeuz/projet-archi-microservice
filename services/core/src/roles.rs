//! Rôles d'un serveur, droits par défaut, rôles et droits en propre d'un membre (AD-58, AD-59,
//! AD-64, AD-65). Chaque écriture prend `spaces` en `FOR UPDATE`, puis l'appartenance de
//! l'appelant (`404`, INV-2), lit les droits sous ce verrou (INV-1) et écrit sa ligne
//! `audit_log` dans sa transaction (INV-8). Les trames partent après le commit.
//!
//! Ordre des contrôles : espace et appartenance `404` → serveur `404` → soi `422` → droit `403`
//! → objet visé `404` → cible au sommet et hiérarchie `403` → corps `422` → droits ajoutés non
//! détenus `403` → plafond `409`.

use std::collections::{BTreeSet, HashMap};

use axum::{
    Json, Router,
    body::Bytes,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, patch, put},
};
use common::{AuthUser, Problem, ProblemCode};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::{
    audit,
    conversations::{internal, not_found},
    delivery::Deliveries,
    members::{is_member, one_member},
    messages::parse_body,
    permissions::{self, Effective, Rank},
    servers::{push_layouts_if_private, same_set},
    spaces::{
        lock_space, member_ids, parse_space_id, push_space_updated, require_owner, space_json,
        validation,
    },
    state::AppState,
};

type Tx = sqlx::Transaction<'static, sqlx::Postgres>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/servers/{space_id}/roles",
            get(list_roles).post(create_role),
        )
        .route("/servers/{space_id}/roles/order", put(put_order))
        .route(
            "/servers/{space_id}/roles/{role_id}",
            patch(update_role).delete(delete_role),
        )
        .route(
            "/servers/{space_id}/default-permissions",
            patch(set_default_permissions),
        )
        .route(
            "/spaces/{space_id}/members/{user_id}/roles",
            put(set_member_roles),
        )
        .route(
            "/spaces/{space_id}/members/{user_id}/permissions",
            put(set_member_permissions),
        )
}

fn denied() -> Problem {
    Problem::new(ProblemCode::PermissionDenied)
}

async fn is_server(conn: &mut PgConnection, space_id: Uuid) -> Result<bool, Problem> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM servers WHERE space_id = $1)")
        .bind(space_id)
        .fetch_one(conn)
        .await
        .map_err(internal)
}

/// Transaction qui tient `spaces` en `FOR UPDATE`, appelant membre d'un serveur (sinon `404`).
async fn begin(state: &AppState, raw: &str, me: Uuid) -> Result<(Tx, Uuid), Problem> {
    let space_id = parse_space_id(raw)?;
    let mut tx = state.pool.begin().await.map_err(internal)?;
    lock_space(&mut tx, space_id, me).await?;
    if !is_server(&mut tx, space_id).await? {
        return Err(not_found());
    }
    Ok((tx, space_id))
}

/// Rôles du serveur au format `role`, par position croissante.
async fn roles_json(conn: &mut PgConnection, space_id: Uuid) -> Result<Vec<Value>, Problem> {
    let rows = sqlx::query(
        "SELECT id, name, position, permissions FROM roles WHERE space_id = $1 ORDER BY position",
    )
    .bind(space_id)
    .fetch_all(conn)
    .await
    .map_err(internal)?;
    Ok(rows
        .iter()
        .map(|r| {
            json!({
                "role_id": r.get::<Uuid, _>("id"),
                "space_id": space_id,
                "name": r.get::<String, _>("name"),
                "position": r.get::<i32, _>("position"),
                "permissions": r.get::<Vec<String>, _>("permissions"),
            })
        })
        .collect())
}

async fn one_role(conn: &mut PgConnection, space_id: Uuid, role: Uuid) -> Result<Value, Problem> {
    roles_json(conn, space_id)
        .await?
        .into_iter()
        .find(|r| r["role_id"] == json!(role))
        .ok_or_else(not_found)
}

/// Nom rogné, de 1 à `max` valeurs scalaires, sans caractère de contrôle.
fn check_role_name(name: &str, max: usize) -> Result<String, Problem> {
    let name = name.trim();
    let length = name.chars().count();
    if length == 0 || length > max || name.chars().any(char::is_control) {
        return Err(validation("name"));
    }
    Ok(name.to_owned())
}

/// `403` si `added` contient un droit que `actor` ne détient pas.
fn require_held(actor: &Effective, added: &[String]) -> Result<(), Problem> {
    if added.iter().all(|p| actor.has(p)) {
        Ok(())
    } else {
        Err(denied())
    }
}

/// Droits de `new` absents de `old`.
fn added_to(new: &[String], old: &[String]) -> Vec<String> {
    new.iter().filter(|p| !old.contains(p)).cloned().collect()
}

/// Trame `server.roles.updated` vers chaque membre, puis `space.updated` vers ceux dont les droits
/// ou le rang diffèrent de `before`.
async fn deliver(
    tx: &mut PgConnection,
    space_id: Uuid,
    before: &HashMap<Uuid, Effective>,
    deliveries: &mut Deliveries,
    with_roles: bool,
) -> Result<(), Problem> {
    let users = member_ids(tx, space_id).await?;
    if with_roles {
        let roles = roles_json(tx, space_id).await?;
        for user in &users {
            deliveries.push(
                *user,
                "server.roles.updated",
                json!({ "space_id": space_id, "roles": roles }),
            );
        }
    }
    let after = permissions::all_members(tx, space_id).await?;
    let changed = permissions::changed(before, &after);
    push_space_updated(tx, deliveries, space_id, &changed).await?;
    // Un rôle ou une attribution change ce que chaque membre lit (AD-60, E05-REQ-31).
    push_layouts_if_private(tx, deliveries, space_id).await
}

/// `member.updated` vers chaque membre.
async fn deliver_member(
    tx: &mut PgConnection,
    space_id: Uuid,
    member: &Value,
    deliveries: &mut Deliveries,
) -> Result<(), Problem> {
    for user in member_ids(tx, space_id).await? {
        deliveries.push(user, "member.updated", json!({ "member": member }));
    }
    Ok(())
}

/// `GET /servers/{space_id}/roles`.
async fn list_roles(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(raw): Path<String>,
) -> Result<Json<Value>, Problem> {
    let space_id = parse_space_id(&raw)?;
    let mut conn = state.pool.acquire().await.map_err(internal)?;
    if !is_member(&mut conn, space_id, auth.user_id).await?
        || !is_server(&mut conn, space_id).await?
    {
        return Err(not_found());
    }
    Ok(Json(
        json!({ "roles": roles_json(&mut conn, space_id).await? }),
    ))
}

#[derive(Deserialize)]
struct CreateBody {
    name: String,
    #[serde(default)]
    permissions: Vec<String>,
}

/// `POST /servers/{space_id}/roles` : position 1, les autres montent d'un cran.
async fn create_role(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(raw): Path<String>,
    body: Bytes,
) -> Result<Response, Problem> {
    let me = auth.user_id;
    let (mut tx, space_id) = begin(&state, &raw, me).await?;
    let actor = permissions::require(&mut tx, space_id, me, "manage_roles").await?;
    let body: CreateBody = parse_body(&body)?;
    let name = check_role_name(&body.name, state.config.role_name_max_chars)?;
    let granted = permissions::parse(&body.permissions, "permissions")?;
    require_held(&actor, &granted)?;
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM roles WHERE space_id = $1")
        .bind(space_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(internal)?;
    if count >= state.config.server_max_roles as i64 {
        return Err(Problem::new(ProblemCode::RolesFull));
    }
    let before = permissions::all_members(&mut tx, space_id).await?;
    sqlx::query("UPDATE roles SET position = position + 1 WHERE space_id = $1")
        .bind(space_id)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    let role_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO roles (id, space_id, name, position, permissions) VALUES ($1, $2, $3, 1, $4)",
    )
    .bind(role_id)
    .bind(space_id)
    .bind(&name)
    .bind(&granted)
    .execute(&mut *tx)
    .await
    .map_err(internal)?;
    audit::record_details(
        &mut tx,
        space_id,
        me,
        "role.created",
        None,
        None,
        json!({ "role_id": role_id, "permissions": granted }),
    )
    .await?;
    let role = one_role(&mut tx, space_id, role_id).await?;
    let mut deliveries = Deliveries::default();
    deliver(&mut tx, space_id, &before, &mut deliveries, true).await?;
    tx.commit().await.map_err(internal)?;
    deliveries.publish(&state.nats).await;
    Ok((StatusCode::CREATED, Json(role)).into_response())
}

/// Position et droits du rôle `raw` du serveur ; absent ou illisible : `404`.
async fn find_role(
    conn: &mut PgConnection,
    space_id: Uuid,
    raw: &str,
) -> Result<(Uuid, i32, Vec<String>), Problem> {
    let id: Uuid = raw.parse().map_err(|_| not_found())?;
    let row =
        sqlx::query("SELECT position, permissions FROM roles WHERE id = $1 AND space_id = $2")
            .bind(id)
            .bind(space_id)
            .fetch_optional(conn)
            .await
            .map_err(internal)?
            .ok_or_else(not_found)?;
    Ok((id, row.get("position"), row.get("permissions")))
}

#[derive(Deserialize)]
struct UpdateBody {
    name: Option<String>,
    permissions: Option<Vec<String>>,
}

/// `PATCH /servers/{space_id}/roles/{role_id}`.
async fn update_role(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((raw, role_raw)): Path<(String, String)>,
    body: Bytes,
) -> Result<Json<Value>, Problem> {
    let me = auth.user_id;
    let (mut tx, space_id) = begin(&state, &raw, me).await?;
    let actor = permissions::require(&mut tx, space_id, me, "manage_roles").await?;
    let (role_id, position, current) = find_role(&mut tx, space_id, &role_raw).await?;
    if !actor.rank.manages_role(position) {
        return Err(denied());
    }
    let body: UpdateBody = parse_body(&body)?;
    if body.name.is_none() && body.permissions.is_none() {
        return Err(validation("body"));
    }
    let name = body
        .name
        .as_deref()
        .map(|n| check_role_name(n, state.config.role_name_max_chars))
        .transpose()?;
    let granted = body
        .permissions
        .as_deref()
        .map(|p| permissions::parse(p, "permissions"))
        .transpose()?;
    if let Some(granted) = &granted {
        require_held(&actor, &added_to(granted, &current))?;
    }
    let before = permissions::all_members(&mut tx, space_id).await?;
    sqlx::query(
        "UPDATE roles SET name = COALESCE($2, name), permissions = COALESCE($3, permissions) \
         WHERE id = $1",
    )
    .bind(role_id)
    .bind(&name)
    .bind(&granted)
    .execute(&mut *tx)
    .await
    .map_err(internal)?;
    let role = one_role(&mut tx, space_id, role_id).await?;
    audit::record_details(
        &mut tx,
        space_id,
        me,
        "role.updated",
        None,
        None,
        json!({ "role_id": role_id, "permissions": role["permissions"] }),
    )
    .await?;
    let mut deliveries = Deliveries::default();
    deliver(&mut tx, space_id, &before, &mut deliveries, true).await?;
    tx.commit().await.map_err(internal)?;
    deliveries.publish(&state.nats).await;
    Ok(Json(role))
}

/// `DELETE /servers/{space_id}/roles/{role_id}` : retiré de chaque membre, positions sans trou.
async fn delete_role(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((raw, role_raw)): Path<(String, String)>,
) -> Result<StatusCode, Problem> {
    let me = auth.user_id;
    let (mut tx, space_id) = begin(&state, &raw, me).await?;
    let actor = permissions::require(&mut tx, space_id, me, "manage_roles").await?;
    let (role_id, position, _) = find_role(&mut tx, space_id, &role_raw).await?;
    if !actor.rank.manages_role(position) {
        return Err(denied());
    }
    let before = permissions::all_members(&mut tx, space_id).await?;
    sqlx::query("DELETE FROM roles WHERE id = $1")
        .bind(role_id)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    sqlx::query("UPDATE roles SET position = position - 1 WHERE space_id = $1 AND position > $2")
        .bind(space_id)
        .bind(position)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    audit::record_details(
        &mut tx,
        space_id,
        me,
        "role.deleted",
        None,
        None,
        json!({ "role_id": role_id }),
    )
    .await?;
    let mut deliveries = Deliveries::default();
    deliver(&mut tx, space_id, &before, &mut deliveries, true).await?;
    tx.commit().await.map_err(internal)?;
    deliveries.publish(&state.nats).await;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct OrderBody {
    role_ids: Vec<Uuid>,
}

/// `PUT /servers/{space_id}/roles/order` : propriétaire seul, chaque rôle une fois, du plus bas
/// au plus haut.
async fn put_order(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(raw): Path<String>,
    body: Bytes,
) -> Result<Json<Value>, Problem> {
    let me = auth.user_id;
    let (mut tx, space_id) = begin(&state, &raw, me).await?;
    require_owner(&mut tx, space_id, me).await?;
    let body: OrderBody = parse_body(&body)?;
    let current: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM roles WHERE space_id = $1")
        .bind(space_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(internal)?;
    if !same_set(current, body.role_ids.clone()) {
        return Err(Problem::new(ProblemCode::RolesOutdated));
    }
    let before = permissions::all_members(&mut tx, space_id).await?;
    for (index, id) in body.role_ids.iter().enumerate() {
        sqlx::query("UPDATE roles SET position = $2 WHERE id = $1")
            .bind(id)
            .bind(index as i32 + 1)
            .execute(&mut *tx)
            .await
            .map_err(internal)?;
    }
    audit::record_details(
        &mut tx,
        space_id,
        me,
        "roles.reordered",
        None,
        None,
        json!({}),
    )
    .await?;
    let roles = roles_json(&mut tx, space_id).await?;
    let mut deliveries = Deliveries::default();
    deliver(&mut tx, space_id, &before, &mut deliveries, true).await?;
    tx.commit().await.map_err(internal)?;
    deliveries.publish(&state.nats).await;
    Ok(Json(json!({ "roles": roles })))
}

#[derive(Deserialize)]
struct PermissionsBody {
    permissions: Vec<String>,
}

/// `PATCH /servers/{space_id}/default-permissions` : propriétaire seul.
async fn set_default_permissions(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(raw): Path<String>,
    body: Bytes,
) -> Result<Json<Value>, Problem> {
    let me = auth.user_id;
    let (mut tx, space_id) = begin(&state, &raw, me).await?;
    require_owner(&mut tx, space_id, me).await?;
    let body: PermissionsBody = parse_body(&body)?;
    let granted = permissions::parse(&body.permissions, "permissions")?;
    let current: Vec<String> =
        sqlx::query_scalar("SELECT default_permissions FROM servers WHERE space_id = $1")
            .bind(space_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(internal)?;
    let mut deliveries = Deliveries::default();
    if current != granted {
        sqlx::query("UPDATE servers SET default_permissions = $2 WHERE space_id = $1")
            .bind(space_id)
            .bind(&granted)
            .execute(&mut *tx)
            .await
            .map_err(internal)?;
        audit::record_details(
            &mut tx,
            space_id,
            me,
            "server.permissions_changed",
            None,
            None,
            json!({ "permissions": granted }),
        )
        .await?;
        // `server.default_permissions` change pour tous : chaque membre reçoit `space.updated`.
        let users = member_ids(&mut tx, space_id).await?;
        push_space_updated(&mut tx, &mut deliveries, space_id, &users).await?;
        push_layouts_if_private(&mut tx, &mut deliveries, space_id).await?;
    }
    let space = space_json(&mut tx, &[space_id], me)
        .await?
        .pop()
        .ok_or_else(not_found)?;
    tx.commit().await.map_err(internal)?;
    deliveries.publish(&state.nats).await;
    Ok(Json(space))
}

/// Préambule des routes d'un membre : soi `422`, `manage_roles` `403`, cible membre `404`,
/// hiérarchie `403` (le sommet n'est jamais atteint). Rend l'acteur et la cible.
async fn target_member(
    tx: &mut PgConnection,
    space_id: Uuid,
    me: Uuid,
    target_raw: &str,
) -> Result<(Effective, Uuid), Problem> {
    let target: Result<Uuid, _> = target_raw.parse();
    if target == Ok(me) {
        return Err(Problem::new(ProblemCode::CannotTargetSelf));
    }
    let actor = permissions::require(tx, space_id, me, "manage_roles").await?;
    let target = target.map_err(|_| not_found())?;
    let target_rights = permissions::effective(tx, space_id, target).await?;
    if !Rank::acts_on(actor.rank, target_rights.rank) {
        return Err(denied());
    }
    Ok((actor, target))
}

#[derive(Deserialize)]
struct MemberRolesBody {
    role_ids: Vec<Uuid>,
}

/// `PUT /spaces/{space_id}/members/{user_id}/roles`.
async fn set_member_roles(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((raw, target_raw)): Path<(String, String)>,
    body: Bytes,
) -> Result<Json<Value>, Problem> {
    let me = auth.user_id;
    let (mut tx, space_id) = begin(&state, &raw, me).await?;
    let (actor, target) = target_member(&mut tx, space_id, me, &target_raw).await?;
    let body: MemberRolesBody = parse_body(&body)?;
    let rows = sqlx::query("SELECT id, position, permissions FROM roles WHERE space_id = $1")
        .bind(space_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(internal)?;
    let known: HashMap<Uuid, (i32, Vec<String>)> = rows
        .iter()
        .map(|r| (r.get("id"), (r.get("position"), r.get("permissions"))))
        .collect();
    let wanted: BTreeSet<Uuid> = body.role_ids.iter().copied().collect();
    if wanted.iter().any(|id| !known.contains_key(id)) {
        return Err(validation("role_ids"));
    }
    let held: BTreeSet<Uuid> =
        sqlx::query_scalar("SELECT role_id FROM member_roles WHERE space_id = $1 AND user_id = $2")
            .bind(space_id)
            .bind(target)
            .fetch_all(&mut *tx)
            .await
            .map_err(internal)?
            .into_iter()
            .collect();
    let added: Vec<Uuid> = wanted.difference(&held).copied().collect();
    let removed: Vec<Uuid> = held.difference(&wanted).copied().collect();
    if added
        .iter()
        .chain(&removed)
        .any(|id| !actor.rank.manages_role(known[id].0))
    {
        return Err(denied());
    }
    let granted: Vec<String> = added.iter().flat_map(|id| known[id].1.clone()).collect();
    require_held(&actor, &granted)?;
    if added.is_empty() && removed.is_empty() {
        let member = one_member(&mut tx, space_id, target).await?;
        return Ok(Json(member));
    }
    let before = permissions::all_members(&mut tx, space_id).await?;
    sqlx::query(
        "DELETE FROM member_roles WHERE space_id = $1 AND user_id = $2 AND role_id = ANY($3)",
    )
    .bind(space_id)
    .bind(target)
    .bind(&removed)
    .execute(&mut *tx)
    .await
    .map_err(internal)?;
    sqlx::query(
        "INSERT INTO member_roles (space_id, user_id, role_id) SELECT $1, $2, unnest($3::uuid[])",
    )
    .bind(space_id)
    .bind(target)
    .bind(&added)
    .execute(&mut *tx)
    .await
    .map_err(internal)?;
    audit::record_details(
        &mut tx,
        space_id,
        me,
        "member.roles_changed",
        Some(target),
        None,
        json!({ "added": added, "removed": removed }),
    )
    .await?;
    let member = one_member(&mut tx, space_id, target).await?;
    let mut deliveries = Deliveries::default();
    deliver_member(&mut tx, space_id, &member, &mut deliveries).await?;
    deliver(&mut tx, space_id, &before, &mut deliveries, false).await?;
    tx.commit().await.map_err(internal)?;
    deliveries.publish(&state.nats).await;
    Ok(Json(member))
}

/// `PUT /spaces/{space_id}/members/{user_id}/permissions` : serveur (`manage_roles`) ou groupe
/// (admin seul, sans `manage_roles` ni `manage_webhooks`).
async fn set_member_permissions(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((raw, target_raw)): Path<(String, String)>,
    body: Bytes,
) -> Result<Json<Value>, Problem> {
    let me = auth.user_id;
    let space_id = parse_space_id(&raw)?;
    let mut tx = state.pool.begin().await.map_err(internal)?;
    lock_space(&mut tx, space_id, me).await?;
    let (actor, target) = if is_server(&mut tx, space_id).await? {
        target_member(&mut tx, space_id, me, &target_raw).await?
    } else {
        let target: Result<Uuid, _> = target_raw.parse();
        if target == Ok(me) {
            return Err(Problem::new(ProblemCode::CannotTargetSelf));
        }
        let actor = permissions::effective(&mut tx, space_id, me).await?;
        if actor.rank != Rank::Top {
            return Err(denied());
        }
        let target = target.map_err(|_| not_found())?;
        if !is_member(&mut tx, space_id, target).await? {
            return Err(not_found());
        }
        (actor, target)
    };
    let body: PermissionsBody = parse_body(&body)?;
    let granted = permissions::parse(&body.permissions, "permissions")?;
    if !is_server(&mut tx, space_id).await?
        && granted
            .iter()
            .any(|p| p == "manage_roles" || p == "manage_webhooks")
    {
        return Err(validation("permissions"));
    }
    let current: Vec<String> =
        sqlx::query_scalar("SELECT permissions FROM members WHERE space_id = $1 AND user_id = $2")
            .bind(space_id)
            .bind(target)
            .fetch_one(&mut *tx)
            .await
            .map_err(internal)?;
    require_held(&actor, &added_to(&granted, &current))?;
    if granted == current {
        let member = one_member(&mut tx, space_id, target).await?;
        return Ok(Json(member));
    }
    let before = permissions::all_members(&mut tx, space_id).await?;
    sqlx::query("UPDATE members SET permissions = $3 WHERE space_id = $1 AND user_id = $2")
        .bind(space_id)
        .bind(target)
        .bind(&granted)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    audit::record_details(
        &mut tx,
        space_id,
        me,
        "member.permissions_changed",
        Some(target),
        None,
        json!({ "permissions": granted }),
    )
    .await?;
    let member = one_member(&mut tx, space_id, target).await?;
    let mut deliveries = Deliveries::default();
    deliver_member(&mut tx, space_id, &member, &mut deliveries).await?;
    deliver(&mut tx, space_id, &before, &mut deliveries, false).await?;
    tx.commit().await.map_err(internal)?;
    deliveries.publish(&state.nats).await;
    Ok(Json(member))
}
