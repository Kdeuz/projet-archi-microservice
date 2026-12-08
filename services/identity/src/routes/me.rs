use axum::{Json, extract::State};
use common::{AuthUser, Problem, ProblemCode};
use serde_json::{Value, json};
use sqlx::Row;
use uuid::Uuid;

use crate::state::AppState;

/// `GET /me`
pub async fn get_me(State(state): State<AppState>, auth: AuthUser) -> Result<Json<Value>, Problem> {
    let row = sqlx::query(
        "SELECT id, email, username, avatar_file_id, chosen_presence FROM users \
         WHERE id = $1 AND status = 'active'",
    )
    .bind(auth.user_id)
    .fetch_optional(&state.pool)
    .await
    .map_err(Problem::internal)?
    .ok_or_else(|| Problem::new(ProblemCode::Unauthenticated))?;
    Ok(Json(json!({
        "id": row.get::<Uuid, _>("id"),
        "email": row.get::<String, _>("email"),
        "username": row.get::<String, _>("username"),
        "avatar_file_id": row.get::<Option<Uuid>, _>("avatar_file_id"),
        "chosen_presence": row.get::<String, _>("chosen_presence"),
    })))
}
