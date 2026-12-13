use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use common::{AuthUser, Problem, ProblemCode, outbox};
use serde_json::{Value, json};
use sqlx::Row;
use uuid::Uuid;

use crate::{exports, state::AppState};

/// `POST /me/exports` : crée l'export (`202`) ou rend l'export en cours (E01-REQ-34).
pub async fn create(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<(StatusCode, Json<Value>), Problem> {
    let active: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM users WHERE id = $1 AND status = 'active')",
    )
    .bind(auth.user_id)
    .fetch_one(&state.pool)
    .await
    .map_err(Problem::internal)?;
    if !active {
        return Err(Problem::new(ProblemCode::Unauthenticated));
    }

    let mut tx = state.pool.begin().await.map_err(Problem::internal)?;
    let export_id = Uuid::now_v7();
    let created = sqlx::query("INSERT INTO exports (id, user_id, status, deadline_at) \
         VALUES ($1, $2, 'requested', now() + make_interval(secs => $3)) \
         ON CONFLICT DO NOTHING \
         RETURNING to_char(deadline_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS.US\"Z\"') AS deadline_at")
    .bind(export_id)
    .bind(auth.user_id)
    .bind(state.config.export_deadline.as_secs_f64())
    .fetch_optional(&mut *tx)
    .await
    .map_err(Problem::internal)?;

    let Some(created) = created else {
        drop(tx);
        let row = sqlx::query("SELECT id, to_char(deadline_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS.US\"Z\"') AS deadline_at \
             FROM exports WHERE user_id = $1 AND status IN ('requested', 'assembling')")
        .bind(auth.user_id)
        .fetch_optional(&state.pool)
        .await
        .map_err(Problem::internal)?
        .ok_or_else(|| Problem::internal("export en cours introuvable"))?;
        return Ok((
            StatusCode::ACCEPTED,
            Json(json!({
                "export_id": row.get::<Uuid, _>("id"),
                "deadline_at": row.get::<String, _>("deadline_at"),
            })),
        ));
    };
    let deadline_at: String = created.get("deadline_at");
    outbox::write(
        &mut tx,
        "identity.export.requested",
        json!({
            "export_id": export_id,
            "user_id": auth.user_id,
            "deadline_at": deadline_at,
        }),
    )
    .await
    .map_err(Problem::internal)?;
    tx.commit().await.map_err(Problem::internal)?;

    // Après le commit : un échec se journalise, la mi-délai rattrape.
    if let Err(error) = exports::write_own_parts(
        &state.pool,
        &state.store,
        export_id,
        auth.user_id,
        &state.config.export_parts,
    )
    .await
    {
        tracing::error!(%error, %export_id, "écriture des parts de identity");
    }
    Ok((
        StatusCode::ACCEPTED,
        Json(json!({ "export_id": export_id, "deadline_at": deadline_at })),
    ))
}

/// `GET /me/exports` : les exports du demandeur.
pub async fn list(State(state): State<AppState>, auth: AuthUser) -> Result<Json<Value>, Problem> {
    let rows = sqlx::query("SELECT id, status, to_char(requested_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS.US\"Z\"') AS requested_at, \
                to_char(deadline_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS.US\"Z\"') AS deadline_at \
         FROM exports WHERE user_id = $1 ORDER BY requested_at DESC, id DESC")
    .bind(auth.user_id)
    .fetch_all(&state.pool)
    .await
    .map_err(Problem::internal)?;
    let exports: Vec<Value> = rows
        .iter()
        .map(|r| {
            json!({
                "export_id": r.get::<Uuid, _>("id"),
                "status": r.get::<String, _>("status"),
                "requested_at": r.get::<String, _>("requested_at"),
                "deadline_at": r.get::<String, _>("deadline_at"),
            })
        })
        .collect();
    Ok(Json(json!({ "exports": exports })))
}

/// `GET /me/exports/{export_id}/download` : `302` vers le ZIP avec un billet `read` (E01-REQ-37).
/// Le titulaire est comparé avant de signer (E01-REQ-38).
pub async fn download(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(export_id): Path<String>,
) -> Result<Response, Problem> {
    let not_found = || Problem::new(ProblemCode::NotFound);
    let export_id: Uuid = export_id.parse().map_err(|_| not_found())?;
    let row = sqlx::query("SELECT user_id, status, file_id FROM exports WHERE id = $1")
        .bind(export_id)
        .fetch_optional(&state.pool)
        .await
        .map_err(Problem::internal)?
        .ok_or_else(not_found)?;
    if row.get::<Uuid, _>("user_id") != auth.user_id {
        return Err(Problem::new(ProblemCode::Forbidden));
    }
    let status: String = row.get("status");
    match status.as_str() {
        "requested" | "assembling" => return Err(Problem::new(ProblemCode::ExportNotReady)),
        "ready" => {}
        _ => return Err(Problem::new(ProblemCode::ExportUnavailable)),
    }
    let file_id: Uuid = row
        .get::<Option<Uuid>, _>("file_id")
        .ok_or_else(|| Problem::internal("export prêt sans fichier"))?;
    let (ticket, _) = state
        .signer
        .sign_read_ticket(file_id, state.config.media_read_ticket_ttl.as_secs())?;
    let location = format!("/api/media/files/{file_id}?ticket={ticket}");
    let mut response = StatusCode::FOUND.into_response();
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    response.headers_mut().insert(
        header::LOCATION,
        HeaderValue::from_str(&location).map_err(Problem::internal)?,
    );
    Ok(response)
}
