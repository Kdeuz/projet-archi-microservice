//! Alertes de modération (AD-62, AD-63). Un signalement ouvre une alerte ou se rattache à celle
//! du message ; un détenteur de `manage_messages` qui lit le salon la confirme (retrait AD-41) ou
//! la rejette. Les fonctions `open`, `attach_late_score`, `confirm` et `reject` écrivent dans la
//! transaction de l'appelant, sans commit ni trame : E09 les appelle. Les routes envoient les
//! trames après leur commit. Un reporter n'est jamais lu ni montré (AD-62).

use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use common::{ApiQuery, AuthUser, Problem, ProblemCode};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::{
    audit,
    conversations::{
        Access, Message, Scope, channel_of, internal, not_found, reads_channel, recipients,
    },
    delivery::Deliveries,
    messages::{Write, begin, fetch_message, lock_message, publish, remove_message},
    permissions,
    spaces::{lock_space, parse_space_id},
    state::AppState,
    ts,
};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/conversations/{conversation_id}/messages/{message_id}/reports",
            post(report),
        )
        .route("/spaces/{space_id}/alerts", get(list))
        .route("/spaces/{space_id}/alerts/{alert_id}", get(read))
        .route(
            "/spaces/{space_id}/alerts/{alert_id}/confirm",
            post(confirm_route),
        )
        .route(
            "/spaces/{space_id}/alerts/{alert_id}/reject",
            post(reject_route),
        )
}

/// Alerte à ouvrir (contrat `internal.open`).
pub struct NewAlert<'a> {
    pub space_id: Uuid,
    pub conversation_id: Uuid,
    pub message_id: Uuid,
    /// `report` ou `classifier`.
    pub source: &'a str,
    /// `report`, `score` ou `no_verdict`.
    pub reason: &'a str,
    pub classes: &'a [String],
    pub max_score: Option<f32>,
    pub model_version: Option<&'a str>,
    /// Signalement seulement.
    pub reporter_id: Option<Uuid>,
}

/// Résultat de `open` : `opened` si la ligne vient d'être insérée, `attached` si `reporter_id`
/// vient d'être rattaché.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Opened {
    pub alert_id: Uuid,
    pub opened: bool,
    pub attached: bool,
}

/// Rend l'alerte ouverte du message, ou l'insère ; rattache `reporter_id` quand il est donné.
/// Un message n'a qu'une alerte ouverte (index unique partiel) : si une alerte se ferme entre
/// l'insertion refusée et sa lecture, la fonction repart une fois.
pub async fn open(conn: &mut PgConnection, new: &NewAlert<'_>) -> Result<Opened, Problem> {
    for _ in 0..2 {
        let inserted: Option<Uuid> = sqlx::query_scalar(
            "INSERT INTO moderation_alerts \
                 (id, space_id, conversation_id, message_id, source, reason, classes, max_score, model_version) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) \
             ON CONFLICT (message_id) WHERE status = 'open' DO NOTHING RETURNING id",
        )
        .bind(Uuid::now_v7())
        .bind(new.space_id)
        .bind(new.conversation_id)
        .bind(new.message_id)
        .bind(new.source)
        .bind(new.reason)
        .bind(new.classes)
        .bind(new.max_score)
        .bind(new.model_version)
        .fetch_optional(&mut *conn)
        .await
        .map_err(internal)?;
        let (alert_id, opened) = match inserted {
            Some(id) => (id, true),
            None => {
                let existing: Option<Uuid> = sqlx::query_scalar(
                    "SELECT id FROM moderation_alerts WHERE message_id = $1 AND status = 'open' FOR UPDATE",
                )
                .bind(new.message_id)
                .fetch_optional(&mut *conn)
                .await
                .map_err(internal)?;
                match existing {
                    Some(id) => (id, false),
                    None => continue,
                }
            }
        };
        let attached = match new.reporter_id {
            Some(reporter) => {
                sqlx::query(
                    "INSERT INTO alert_reports (alert_id, reporter_id) VALUES ($1, $2) \
                     ON CONFLICT DO NOTHING",
                )
                .bind(alert_id)
                .bind(reporter)
                .execute(&mut *conn)
                .await
                .map_err(internal)?
                .rows_affected()
                    == 1
            }
            None => false,
        };
        return Ok(Opened {
            alert_id,
            opened,
            attached,
        });
    }
    Err(Problem::internal(
        "alerte ouverte introuvable après deux tours",
    ))
}

/// Pose le score tardif sur l'alerte ouverte `no_verdict` du message ; sinon aucune écriture.
/// Rend `true` quand une ligne a changé.
pub async fn attach_late_score(
    conn: &mut PgConnection,
    message_id: Uuid,
    classes: &[String],
    max_score: f32,
    model_version: &str,
) -> Result<bool, Problem> {
    let done = sqlx::query(
        "UPDATE moderation_alerts SET classes = $2, max_score = $3, model_version = $4 \
         WHERE message_id = $1 AND status = 'open' AND reason = 'no_verdict'",
    )
    .bind(message_id)
    .bind(classes)
    .bind(max_score)
    .bind(model_version)
    .execute(conn)
    .await
    .map_err(internal)?;
    Ok(done.rows_affected() == 1)
}

/// Alerte lue `FOR UPDATE`, prête à décider.
struct Locked {
    space_id: Uuid,
    conversation_id: Uuid,
    message_id: Uuid,
    author_id: Option<Uuid>,
    status: String,
    source: String,
    reason: String,
    opened_at: String,
}

/// `space_id` : restreint l'alerte à l'espace du chemin (`404` sinon).
async fn lock_alert(
    conn: &mut PgConnection,
    alert_id: Uuid,
    space_id: Option<Uuid>,
) -> Result<Locked, Problem> {
    let row = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT a.space_id, a.conversation_id, a.message_id, m.author_id, a.status, a.source, \
                a.reason, {} AS opened_at \
         FROM moderation_alerts a JOIN messages m ON m.id = a.message_id \
         WHERE a.id = $1 AND ($2::uuid IS NULL OR a.space_id = $2) FOR UPDATE OF a",
        ts("a.opened_at")
    )))
    .bind(alert_id)
    .bind(space_id)
    .fetch_optional(conn)
    .await
    .map_err(internal)?
    .ok_or_else(not_found)?;
    Ok(Locked {
        space_id: row.get("space_id"),
        conversation_id: row.get("conversation_id"),
        message_id: row.get("message_id"),
        author_id: row.get("author_id"),
        status: row.get("status"),
        source: row.get("source"),
        reason: row.get("reason"),
        opened_at: row.get("opened_at"),
    })
}

/// Issue d'une décision, pour les trames que l'appelant envoie après son commit.
pub struct Decided {
    pub space_id: Uuid,
    pub conversation_id: Uuid,
    pub message_id: Uuid,
    /// `(seq, message)` quand le message vient d'être retiré.
    pub removed: Option<(i64, Message)>,
}

async fn decide(
    conn: &mut PgConnection,
    alert_id: Uuid,
    actor_id: Uuid,
    confirm: bool,
) -> Result<Decided, Problem> {
    let alert = lock_alert(conn, alert_id, None).await?;
    if alert.status != "open" {
        return Err(Problem::new(ProblemCode::AlertClosed));
    }
    let removed = if confirm {
        remove_message(
            conn,
            alert.space_id,
            alert.conversation_id,
            alert.message_id,
            actor_id,
        )
        .await?
    } else {
        None
    };
    let (status, action) = if confirm {
        ("confirmed", "alert.confirmed")
    } else {
        ("rejected", "alert.rejected")
    };
    sqlx::query(
        "UPDATE moderation_alerts SET status = $2, decided_at = now(), decided_by = $3 WHERE id = $1",
    )
    .bind(alert_id)
    .bind(status)
    .bind(actor_id)
    .execute(&mut *conn)
    .await
    .map_err(internal)?;
    audit::record_details(
        conn,
        alert.space_id,
        actor_id,
        action,
        None,
        Some(alert.message_id),
        json!({
            "alert_id": alert_id,
            "source": alert.source,
            "reason": alert.reason,
            "opened_at": alert.opened_at,
        }),
    )
    .await?;
    Ok(Decided {
        space_id: alert.space_id,
        conversation_id: alert.conversation_id,
        message_id: alert.message_id,
        removed,
    })
}

/// Confirme l'alerte : retire le message `sent` ou `edited` (AD-41), écrit `message.removed` puis
/// `alert.confirmed`. Alerte fermée : `409 alert_closed`.
pub async fn confirm(
    conn: &mut PgConnection,
    alert_id: Uuid,
    actor_id: Uuid,
) -> Result<Decided, Problem> {
    decide(conn, alert_id, actor_id, true).await
}

/// Rejette l'alerte : le message ne change pas, `alert.rejected` s'écrit. Alerte fermée : `409`.
pub async fn reject(
    conn: &mut PgConnection,
    alert_id: Uuid,
    actor_id: Uuid,
) -> Result<Decided, Problem> {
    decide(conn, alert_id, actor_id, false).await
}

/// Alerte au format du contrat. Aucun identifiant de reporter : seulement leur nombre.
pub(crate) async fn alert_json(
    conn: &mut PgConnection,
    alert_id: Uuid,
    viewer: Uuid,
) -> Result<Value, Problem> {
    let row = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT a.id, a.space_id, a.conversation_id, a.message_id, a.source, a.reason, a.classes, \
                a.max_score, a.model_version, a.status, a.decided_by, \
                {} AS opened_at, {} AS decided_at, \
                (SELECT count(*) FROM alert_reports r WHERE r.alert_id = a.id) AS report_count \
         FROM moderation_alerts a WHERE a.id = $1",
        ts("a.opened_at"),
        ts("a.decided_at")
    )))
    .bind(alert_id)
    .fetch_one(&mut *conn)
    .await
    .map_err(internal)?;
    let message = fetch_message(conn, row.get("message_id")).await?;
    Ok(json!({
        "alert_id": row.get::<Uuid, _>("id"),
        "space_id": row.get::<Uuid, _>("space_id"),
        "conversation_id": row.get::<Uuid, _>("conversation_id"),
        "message": message.view(viewer),
        "source": row.get::<String, _>("source"),
        "reason": row.get::<String, _>("reason"),
        "classes": row.get::<Vec<String>, _>("classes"),
        "max_score": row.get::<Option<f32>, _>("max_score"),
        "model_version": row.get::<Option<String>, _>("model_version"),
        "report_count": row.get::<i64, _>("report_count"),
        "status": row.get::<String, _>("status"),
        "opened_at": row.get::<String, _>("opened_at"),
        "decided_at": row.get::<Option<String>, _>("decided_at"),
        "decided_by": row.get::<Option<Uuid>, _>("decided_by"),
    }))
}

/// Le salon `conversation_id` est-il lu par `user` ? Un groupe n'a pas de salon : toujours vrai.
async fn reads_conversation(
    conn: &mut PgConnection,
    conversation_id: Uuid,
    user: Uuid,
) -> Result<bool, Problem> {
    match channel_of(&mut *conn, conversation_id).await? {
        None => Ok(true),
        Some(channel_id) => reads_channel(&mut *conn, channel_id, user).await,
    }
}

/// Détenteurs de `manage_messages` qui lisent le salon, lus dans la transaction ; les trames
/// partent après le commit.
pub(crate) async fn moderators(
    conn: &mut PgConnection,
    space_id: Uuid,
    conversation_id: Uuid,
) -> Result<Vec<Uuid>, Problem> {
    let mut users: Vec<Uuid> = permissions::all_members(conn, space_id)
        .await?
        .into_iter()
        .filter(|(_, e)| e.has("manage_messages"))
        .map(|(user, _)| user)
        .collect();
    users.sort();
    let mut readers = Vec::with_capacity(users.len());
    for user in users {
        if reads_conversation(conn, conversation_id, user).await? {
            readers.push(user);
        }
    }
    Ok(readers)
}

async fn alert_frames(
    conn: &mut PgConnection,
    space_id: Uuid,
    conversation_id: Uuid,
    alert_id: Uuid,
) -> Result<Deliveries, Problem> {
    let mut deliveries = Deliveries::default();
    for user in moderators(conn, space_id, conversation_id).await? {
        let alert = alert_json(conn, alert_id, user).await?;
        deliveries.push(user, "alert.updated", json!({ "alert": alert }));
    }
    Ok(deliveries)
}

/// `POST /conversations/{id}/messages/{message_id}/reports`.
async fn report(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((conversation_id, message_id)): Path<(String, String)>,
) -> Result<Response, Problem> {
    let access = Access::load(&state.pool, &conversation_id, auth.user_id).await?;
    let (Scope::Group { space_id } | Scope::Channel { space_id }) = access.scope else {
        return Err(not_found());
    };
    let mut tx = begin(&state, &access, Write::Other).await?;
    let (id, author, message_state) = lock_message(&mut tx, &access, &message_id).await?;
    if author == Some(access.me) {
        return Err(Problem::new(ProblemCode::CannotTargetSelf));
    }
    match message_state.as_str() {
        "removed" => return Err(Problem::new(ProblemCode::MessageRemoved)),
        "deleted" => return Err(Problem::new(ProblemCode::MessageDeleted)),
        _ => {}
    }
    let opened = open(
        &mut tx,
        &NewAlert {
            space_id,
            conversation_id: access.conversation_id,
            message_id: id,
            source: "report",
            reason: "report",
            classes: &[],
            max_score: None,
            model_version: None,
            reporter_id: Some(access.me),
        },
    )
    .await?;
    let changed = opened.opened || opened.attached;
    let frames = if changed {
        Some(alert_frames(&mut tx, space_id, access.conversation_id, opened.alert_id).await?)
    } else {
        None
    };
    tx.commit().await.map_err(internal)?;
    if let Some(frames) = frames {
        frames.publish(&state.nats).await;
    }
    let status = if changed {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    Ok((status, Json(json!({ "alert_id": opened.alert_id }))).into_response())
}

#[derive(Deserialize)]
struct ListQuery {
    status: Option<String>,
    before: Option<String>,
    limit: Option<String>,
}

fn validation(field: &str) -> Problem {
    Problem::new(ProblemCode::ValidationFailed).with_field_error(field, "invalid")
}

/// `GET /spaces/{space_id}/alerts`.
async fn list(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(space_raw): Path<String>,
    ApiQuery(query): ApiQuery<ListQuery>,
) -> Result<Json<Value>, Problem> {
    let space_id = parse_space_id(&space_raw)?;
    let mut conn = state.pool.acquire().await.map_err(internal)?;
    permissions::require(&mut conn, space_id, auth.user_id, "manage_messages").await?;
    let status = query.status.as_deref().unwrap_or("open");
    if !["open", "confirmed", "rejected"].contains(&status) {
        return Err(validation("status"));
    }
    let before: Option<Uuid> = query
        .before
        .as_deref()
        .map(|v| v.parse().map_err(|_| validation("before")))
        .transpose()?;
    let limit = match query.limit.as_deref() {
        None => state.config.alerts_page_default,
        Some(v) => v.parse::<i64>().map_err(|_| validation("limit"))?,
    };
    if !(1..=state.config.alerts_page_max).contains(&limit) {
        return Err(validation("limit"));
    }
    let ids: Vec<Uuid> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT a.id FROM moderation_alerts a \
         JOIN conversations ac ON ac.id = a.conversation_id \
         LEFT JOIN channels ch ON ch.conversation_id = COALESCE(ac.parent_id, ac.id) \
         WHERE a.space_id = $1 AND a.status = $2 \
           AND (ch.conversation_id IS NULL OR {}) \
           AND ($4::uuid IS NULL OR (a.opened_at, a.id) < \
                (SELECT b.opened_at, b.id FROM moderation_alerts b WHERE b.id = $4 AND b.space_id = $1)) \
         ORDER BY a.opened_at DESC, a.id DESC LIMIT $5",
        crate::conversations::reads_channel_sql("ch", "$3")
    )))
    .bind(space_id)
    .bind(status)
    .bind(auth.user_id)
    .bind(before)
    .bind(limit)
    .fetch_all(&mut *conn)
    .await
    .map_err(internal)?;
    let mut alerts = Vec::with_capacity(ids.len());
    for id in ids {
        alerts.push(alert_json(&mut conn, id, auth.user_id).await?);
    }
    Ok(Json(json!({ "alerts": alerts })))
}

/// `GET /spaces/{space_id}/alerts/{alert_id}`.
async fn read(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((space_raw, alert_raw)): Path<(String, String)>,
) -> Result<Json<Value>, Problem> {
    let space_id = parse_space_id(&space_raw)?;
    let mut conn = state.pool.acquire().await.map_err(internal)?;
    permissions::require(&mut conn, space_id, auth.user_id, "manage_messages").await?;
    let alert_id: Uuid = alert_raw.parse().map_err(|_| not_found())?;
    let conversation_id: Uuid = sqlx::query_scalar(
        "SELECT conversation_id FROM moderation_alerts WHERE id = $1 AND space_id = $2",
    )
    .bind(alert_id)
    .bind(space_id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(internal)?
    .ok_or_else(not_found)?;
    if !reads_conversation(&mut conn, conversation_id, auth.user_id).await? {
        return Err(not_found());
    }
    Ok(Json(alert_json(&mut conn, alert_id, auth.user_id).await?))
}

async fn decision(
    state: AppState,
    me: Uuid,
    space_raw: String,
    alert_raw: String,
    confirm_it: bool,
) -> Result<StatusCode, Problem> {
    let space_id = parse_space_id(&space_raw)?;
    let mut tx = state.pool.begin().await.map_err(internal)?;
    lock_space(&mut tx, space_id, me).await?;
    permissions::require(&mut tx, space_id, me, "manage_messages").await?;
    let alert_id: Uuid = alert_raw.parse().map_err(|_| not_found())?;
    let alert = lock_alert(&mut tx, alert_id, Some(space_id)).await?;
    if !reads_conversation(&mut tx, alert.conversation_id, me).await? {
        return Err(not_found());
    }
    if alert.author_id == Some(me) {
        return Err(Problem::new(ProblemCode::CannotTargetSelf));
    }
    if alert.status != "open" {
        return Err(Problem::new(ProblemCode::AlertClosed));
    }
    let decided = if confirm_it {
        confirm(&mut tx, alert_id, me).await?
    } else {
        reject(&mut tx, alert_id, me).await?
    };
    let removed = match decided.removed {
        Some((seq, message)) => {
            let (scope, channel_id, parent_id) =
                scope_of(&mut tx, decided.conversation_id, decided.space_id).await?;
            let access = Access {
                conversation_id: decided.conversation_id,
                me,
                scope,
                channel_id,
                parent_id,
            };
            let users = recipients(&mut tx, &access).await?;
            Some((access, users, seq, message))
        }
        None => None,
    };
    let frames = alert_frames(&mut tx, space_id, decided.conversation_id, alert_id).await?;
    tx.commit().await.map_err(internal)?;
    if let Some((access, users, seq, message)) = removed {
        publish(&state, &access, users, "message.updated", seq, &message).await;
    }
    frames.publish(&state.nats).await;
    Ok(StatusCode::NO_CONTENT)
}

async fn scope_of(
    conn: &mut PgConnection,
    conversation_id: Uuid,
    space_id: Uuid,
) -> Result<(Scope, Option<Uuid>, Option<Uuid>), Problem> {
    let parent_id: Option<Uuid> =
        sqlx::query_scalar("SELECT parent_id FROM conversations WHERE id = $1")
            .bind(conversation_id)
            .fetch_one(&mut *conn)
            .await
            .map_err(internal)?;
    let channel_id = channel_of(conn, conversation_id).await?;
    Ok(match channel_id {
        Some(_) => (Scope::Channel { space_id }, channel_id, parent_id),
        None => (Scope::Group { space_id }, None, parent_id),
    })
}

/// `POST /spaces/{space_id}/alerts/{alert_id}/confirm`.
async fn confirm_route(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((space_raw, alert_raw)): Path<(String, String)>,
) -> Result<StatusCode, Problem> {
    decision(state, auth.user_id, space_raw, alert_raw, true).await
}

/// `POST /spaces/{space_id}/alerts/{alert_id}/reject`.
async fn reject_route(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((space_raw, alert_raw)): Path<(String, String)>,
) -> Result<StatusCode, Problem> {
    decision(state, auth.user_id, space_raw, alert_raw, false).await
}
