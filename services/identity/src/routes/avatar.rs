use axum::{Json, extract::State, http::StatusCode};
use common::{AuthUser, Problem, ProblemCode};
use serde_json::{Value, json};

use crate::state::AppState;

/// `POST /me/avatar-upload-tickets` : billet `upload` de 5 minutes (E01-REQ-25, AD-10).
pub async fn create_upload_ticket(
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
    let (ticket, claims) = state.signer.sign_upload_ticket(
        auth.user_id,
        state.config.avatar_max_bytes,
        state.config.avatar_types.clone(),
        state.config.media_upload_ticket_ttl.as_secs(),
    )?;
    let expires_at: String = sqlx::query_scalar(
        "SELECT to_char(to_timestamp($1) AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"')",
    )
    .bind(claims.exp as f64)
    .fetch_one(&state.pool)
    .await
    .map_err(Problem::internal)?;
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "ticket": ticket,
            "upload_url": format!("/api/media/files?ticket={ticket}"),
            "expires_at": expires_at,
        })),
    ))
}
