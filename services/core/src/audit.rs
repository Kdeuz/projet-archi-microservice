//! Journal d'audit (AD-42). Une ligne par action d'administration, écrite dans la transaction
//! qui change l'état (INV-8). `details` ne porte jamais de texte, de nom ni d'identifiant
//! d'utilisateur.

use axum::{
    Json, Router,
    extract::{Path, State},
    routing::get,
};
use common::{ApiQuery, AuthUser, Problem, ProblemCode};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::{conversations::internal, permissions, spaces::parse_space_id, state::AppState, ts};

/// Ajoute une ligne `actor_kind = 'user'`, `details = {}`.
pub(crate) async fn record(
    conn: &mut PgConnection,
    space_id: Uuid,
    actor_id: Uuid,
    action: &str,
    target_user_id: Option<Uuid>,
    target_message_id: Option<Uuid>,
) -> Result<(), Problem> {
    record_details(
        conn,
        space_id,
        actor_id,
        action,
        target_user_id,
        target_message_id,
        json!({}),
    )
    .await
}

/// Comme `record`, avec `details` (identifiants de rôle, noms de droit ; jamais de nom ni
/// d'identifiant d'utilisateur).
pub(crate) async fn record_details(
    conn: &mut PgConnection,
    space_id: Uuid,
    actor_id: Uuid,
    action: &str,
    target_user_id: Option<Uuid>,
    target_message_id: Option<Uuid>,
    details: Value,
) -> Result<(), Problem> {
    sqlx::query(
        "INSERT INTO audit_log (id, space_id, actor_kind, actor_id, action, target_user_id, target_message_id, details) \
         VALUES ($1, $2, 'user', $3, $4, $5, $6, $7)",
    )
    .bind(Uuid::now_v7())
    .bind(space_id)
    .bind(actor_id)
    .bind(action)
    .bind(target_user_id)
    .bind(target_message_id)
    .bind(details)
    .execute(conn)
    .await
    .map_err(internal)?;
    Ok(())
}

/// Remplace l'identifiant `user` par `pseudonym` dans `actor_id` et `target_user_id` (E03-REQ-42).
/// Le pseudonyme ne survit pas à l'appel de l'appelant : il n'est jamais stocké.
pub(crate) async fn pseudonymize(
    conn: &mut PgConnection,
    user: Uuid,
    pseudonym: Uuid,
) -> Result<(), Problem> {
    for sql in [
        "UPDATE audit_log SET actor_id = $2 WHERE actor_id = $1",
        "UPDATE audit_log SET target_user_id = $2 WHERE target_user_id = $1",
    ] {
        sqlx::query(sql)
            .bind(user)
            .bind(pseudonym)
            .execute(&mut *conn)
            .await
            .map_err(internal)?;
    }
    Ok(())
}

pub fn routes() -> Router<AppState> {
    Router::new().route("/spaces/{space_id}/audit-log", get(list))
}

#[derive(Deserialize)]
struct ListQuery {
    before: Option<String>,
    limit: Option<String>,
}

fn validation(field: &str) -> Problem {
    Problem::new(ProblemCode::ValidationFailed).with_field_error(field, "invalid")
}

/// `GET /spaces/{space_id}/audit-log` : les plus récentes d'abord, pseudos courants (`null` pour
/// un pseudonyme). `before` illisible : `422` ; inconnu : page vide.
async fn list(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(space_raw): Path<String>,
    ApiQuery(query): ApiQuery<ListQuery>,
) -> Result<Json<Value>, Problem> {
    let space_id = parse_space_id(&space_raw)?;
    let mut conn = state.pool.acquire().await.map_err(internal)?;
    permissions::require(&mut conn, space_id, auth.user_id, "view_audit_log").await?;
    let before: Option<Uuid> = query
        .before
        .as_deref()
        .map(|v| v.parse().map_err(|_| validation("before")))
        .transpose()?;
    let limit = match query.limit.as_deref() {
        None => state.config.audit_log_page_default,
        Some(v) => v.parse::<i64>().map_err(|_| validation("limit"))?,
    };
    if !(1..=state.config.audit_log_page_max).contains(&limit) {
        return Err(validation("limit"));
    }
    let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT a.id, a.action, a.actor_kind, a.actor_id, pa.username AS actor_username, \
                a.target_user_id, pt.username AS target_username, a.target_message_id, \
                a.details, {} AS created_at \
         FROM audit_log a \
         LEFT JOIN profile_copies pa ON pa.user_id = a.actor_id \
         LEFT JOIN profile_copies pt ON pt.user_id = a.target_user_id \
         WHERE a.space_id = $1 \
           AND ($2::uuid IS NULL OR (a.created_at, a.id) < \
                (SELECT b.created_at, b.id FROM audit_log b WHERE b.id = $2 AND b.space_id = $1)) \
         ORDER BY a.created_at DESC, a.id DESC LIMIT $3",
        ts("a.created_at")
    )))
    .bind(space_id)
    .bind(before)
    .bind(limit)
    .fetch_all(&mut *conn)
    .await
    .map_err(internal)?;
    let entries: Vec<Value> = rows
        .iter()
        .map(|r| {
            json!({
                "id": r.get::<Uuid, _>("id"),
                "action": r.get::<String, _>("action"),
                "actor_kind": r.get::<String, _>("actor_kind"),
                "actor_id": r.get::<Uuid, _>("actor_id"),
                "actor_username": r.get::<Option<String>, _>("actor_username"),
                "target_user_id": r.get::<Option<Uuid>, _>("target_user_id"),
                "target_username": r.get::<Option<String>, _>("target_username"),
                "target_message_id": r.get::<Option<Uuid>, _>("target_message_id"),
                "details": r.get::<Value, _>("details"),
                "created_at": r.get::<String, _>("created_at"),
            })
        })
        .collect();
    Ok(Json(json!({ "entries": entries })))
}
