//! Sanctions d'un espace : muet, exclusion (dans `members`), bannissement (AD-61, AD-65, AD-66).
//! Chaque écriture prend `spaces` en `FOR UPDATE`, puis l'appartenance de l'appelant (`404`,
//! INV-2), lit droit et rang sous ce verrou (INV-1) et écrit sa ligne `audit_log` dans sa
//! transaction (INV-8). Les trames partent après le commit.
//!
//! Ordre des contrôles d'un muet ou d'un bannissement : espace et appartenance `404` → soi `422`
//! → droit `403` → cible illisible `404` → rang de la cible (non-membre : `404` pour un muet,
//! rang 0 pour un bannissement) → hiérarchie `403` → corps `422` → écriture.

use axum::{
    Json, Router,
    body::Bytes,
    extract::{Path, State},
    http::StatusCode,
    routing::{get, put},
};
use common::{AuthUser, Problem, ProblemCode};
use serde_json::{Map, Value, json};
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::{
    audit,
    conversations::{internal, not_found},
    delivery::Deliveries,
    members::{evict, is_member, one_member},
    messages::parse_body,
    permissions::{self, Rank},
    spaces::{lock_space, member_ids, parse_space_id},
    state::AppState,
    ts,
};

/// Durées de mute admises, en secondes (contrat `limits.mute_duration_seconds`).
const MUTE_DURATIONS: [i64; 5] = [300, 3600, 21600, 86400, 604800];

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/spaces/{space_id}/members/{user_id}/mute",
            put(mute).delete(unmute),
        )
        .route("/spaces/{space_id}/bans", get(list_bans))
        .route("/spaces/{space_id}/bans/{user_id}", put(ban).delete(unban))
}

fn denied() -> Problem {
    Problem::new(ProblemCode::PermissionDenied)
}

/// Ouvre la transaction, verrouille l'espace, contrôle soi puis le droit `permission`.
/// Rend la transaction, l'espace, la cible lue et le rang de l'appelant.
async fn begin_sanction(
    state: &AppState,
    me: Uuid,
    raw: &str,
    target_raw: &str,
    permission: &str,
    forbid_self: bool,
) -> Result<(sqlx::Transaction<'static, sqlx::Postgres>, Uuid, Uuid, Rank), Problem> {
    let space_id = parse_space_id(raw)?;
    let mut tx = state.pool.begin().await.map_err(internal)?;
    lock_space(&mut tx, space_id, me).await?;
    let target: Result<Uuid, _> = target_raw.parse();
    if forbid_self && target == Ok(me) {
        return Err(Problem::new(ProblemCode::CannotTargetSelf));
    }
    let actor = permissions::require(&mut tx, space_id, me, permission).await?;
    let target = target.map_err(|_| not_found())?;
    Ok((tx, space_id, target, actor.rank))
}

/// Rang de la cible ; non-membre : `404`, ou rang 0 si `absent_is_zero`.
async fn target_rank(
    conn: &mut PgConnection,
    space_id: Uuid,
    target: Uuid,
    absent_is_zero: bool,
) -> Result<Rank, Problem> {
    if !is_member(conn, space_id, target).await? {
        return if absent_is_zero {
            Ok(Rank::Level(0))
        } else {
            Err(not_found())
        };
    }
    Ok(permissions::effective(conn, space_id, target).await?.rank)
}

async fn push_member_updated(
    conn: &mut PgConnection,
    deliveries: &mut Deliveries,
    space_id: Uuid,
    member: &Value,
) -> Result<(), Problem> {
    for user in member_ids(conn, space_id).await? {
        deliveries.push(user, "member.updated", json!({ "member": member }));
    }
    Ok(())
}

/// `PUT /spaces/{space_id}/members/{user_id}/mute`.
async fn mute(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((raw, target_raw)): Path<(String, String)>,
    body: Bytes,
) -> Result<Json<Value>, Problem> {
    let me = auth.user_id;
    let (mut tx, space_id, target, rank) =
        begin_sanction(&state, me, &raw, &target_raw, "mute_members", true).await?;
    let target_rank = target_rank(&mut tx, space_id, target, false).await?;
    if !Rank::acts_on(rank, target_rank) {
        return Err(denied());
    }
    let fields: Map<String, Value> = parse_body(&body)?;
    let duration = fields
        .get("duration_seconds")
        .and_then(Value::as_i64)
        .filter(|d| MUTE_DURATIONS.contains(d))
        .ok_or_else(|| {
            Problem::new(ProblemCode::ValidationFailed)
                .with_field_error("duration_seconds", "invalid")
        })?;
    let until: String = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "UPDATE members SET muted_until = now() + make_interval(secs => $3) \
         WHERE space_id = $1 AND user_id = $2 RETURNING {}",
        ts("muted_until")
    )))
    .bind(space_id)
    .bind(target)
    .bind(duration as f64)
    .fetch_one(&mut *tx)
    .await
    .map_err(internal)?;
    audit::record_details(
        &mut tx,
        space_id,
        me,
        "member.muted",
        Some(target),
        None,
        json!({ "duration_seconds": duration, "muted_until": until }),
    )
    .await?;
    let member = one_member(&mut tx, space_id, target).await?;
    let mut deliveries = Deliveries::default();
    push_member_updated(&mut tx, &mut deliveries, space_id, &member).await?;
    tx.commit().await.map_err(internal)?;
    deliveries.publish(&state.nats).await;
    Ok(Json(member))
}

/// `DELETE /spaces/{space_id}/members/{user_id}/mute`.
async fn unmute(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((raw, target_raw)): Path<(String, String)>,
) -> Result<StatusCode, Problem> {
    let me = auth.user_id;
    let (mut tx, space_id, target, rank) =
        begin_sanction(&state, me, &raw, &target_raw, "mute_members", true).await?;
    let target_rank = target_rank(&mut tx, space_id, target, false).await?;
    if !Rank::acts_on(rank, target_rank) {
        return Err(denied());
    }
    let lifted = sqlx::query(
        "UPDATE members SET muted_until = NULL \
         WHERE space_id = $1 AND user_id = $2 AND muted_until IS NOT NULL",
    )
    .bind(space_id)
    .bind(target)
    .execute(&mut *tx)
    .await
    .map_err(internal)?
    .rows_affected();
    if lifted == 0 {
        return Ok(StatusCode::NO_CONTENT);
    }
    audit::record(&mut tx, space_id, me, "member.unmuted", Some(target), None).await?;
    let member = one_member(&mut tx, space_id, target).await?;
    let mut deliveries = Deliveries::default();
    push_member_updated(&mut tx, &mut deliveries, space_id, &member).await?;
    tx.commit().await.map_err(internal)?;
    deliveries.publish(&state.nats).await;
    Ok(StatusCode::NO_CONTENT)
}

/// `GET /spaces/{space_id}/bans`.
async fn list_bans(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(raw): Path<String>,
) -> Result<Json<Value>, Problem> {
    let space_id = parse_space_id(&raw)?;
    let mut conn = state.pool.acquire().await.map_err(internal)?;
    if !is_member(&mut conn, space_id, auth.user_id).await? {
        return Err(not_found());
    }
    permissions::require(&mut conn, space_id, auth.user_id, "ban_members").await?;
    let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT b.user_id, p.username, {} AS created_at \
         FROM bans b LEFT JOIN profile_copies p ON p.user_id = b.user_id \
         WHERE b.space_id = $1 ORDER BY b.created_at, b.user_id",
        ts("b.created_at")
    )))
    .bind(space_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(internal)?;
    let bans: Vec<Value> = rows
        .iter()
        .map(|r| {
            json!({
                "user_id": r.get::<Uuid, _>("user_id"),
                "username": r.get::<Option<String>, _>("username"),
                "created_at": r.get::<String, _>("created_at"),
            })
        })
        .collect();
    Ok(Json(json!({ "bans": bans })))
}

/// `PUT /spaces/{space_id}/bans/{user_id}` : un membre est retiré d'abord ;
/// rejoué : sans effet ; compte supprimé : `204` sans écriture.
async fn ban(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((raw, target_raw)): Path<(String, String)>,
) -> Result<StatusCode, Problem> {
    let me = auth.user_id;
    let (mut tx, space_id, target, rank) =
        begin_sanction(&state, me, &raw, &target_raw, "ban_members", true).await?;
    let target_rank = target_rank(&mut tx, space_id, target, true).await?;
    if !Rank::acts_on(rank, target_rank) {
        return Err(denied());
    }
    // Course avec la suppression du compte : même ordre de verrous (espace, puis copie de profil).
    // Compte supprimé : rien à écrire.
    let deleted: Option<bool> = sqlx::query_scalar(
        "SELECT deleted_at IS NOT NULL FROM profile_copies WHERE user_id = $1 FOR SHARE",
    )
    .bind(target)
    .fetch_optional(&mut *tx)
    .await
    .map_err(internal)?;
    if deleted == Some(true) {
        return Ok(StatusCode::NO_CONTENT);
    }
    let inserted =
        sqlx::query("INSERT INTO bans (space_id, user_id) VALUES ($1, $2) ON CONFLICT DO NOTHING")
            .bind(space_id)
            .bind(target)
            .execute(&mut *tx)
            .await
            .map_err(internal)?
            .rows_affected();
    if inserted == 0 {
        return Ok(StatusCode::NO_CONTENT);
    }
    let mut deliveries = Deliveries::default();
    if is_member(&mut tx, space_id, target).await? {
        evict(&mut tx, space_id, target, &mut deliveries).await?;
    }
    audit::record(&mut tx, space_id, me, "member.banned", Some(target), None).await?;
    tx.commit().await.map_err(internal)?;
    deliveries.publish(&state.nats).await;
    Ok(StatusCode::NO_CONTENT)
}

/// `DELETE /spaces/{space_id}/bans/{user_id}`.
async fn unban(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((raw, target_raw)): Path<(String, String)>,
) -> Result<StatusCode, Problem> {
    let me = auth.user_id;
    let (mut tx, space_id, target, _) =
        begin_sanction(&state, me, &raw, &target_raw, "ban_members", false).await?;
    let lifted = sqlx::query("DELETE FROM bans WHERE space_id = $1 AND user_id = $2")
        .bind(space_id)
        .bind(target)
        .execute(&mut *tx)
        .await
        .map_err(internal)?
        .rows_affected();
    if lifted > 0 {
        audit::record(&mut tx, space_id, me, "member.unbanned", Some(target), None).await?;
    }
    tx.commit().await.map_err(internal)?;
    Ok(StatusCode::NO_CONTENT)
}
