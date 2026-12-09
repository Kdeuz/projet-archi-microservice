use axum::{Json, extract::State, http::StatusCode};
use common::{ApiJson, AuthUser, Problem, ProblemCode};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{PgPool, Row};
use uuid::Uuid;

use crate::{state::AppState, validation};

#[derive(Deserialize)]
pub struct PatchBody {
    username: String,
}

/// États choisis (`contract.yaml`, `enums.presence_status`).
#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum PresenceStatus {
    Online,
    Away,
    Dnd,
    Offline,
}

impl PresenceStatus {
    fn as_str(self) -> &'static str {
        match self {
            Self::Online => "online",
            Self::Away => "away",
            Self::Dnd => "dnd",
            Self::Offline => "offline",
        }
    }
}

#[derive(Deserialize)]
pub struct PresenceBody {
    status: PresenceStatus,
}

/// Profil d'un compte actif, corps de `GET /me` ; `401` si le compte n'est pas actif.
async fn read_profile(pool: &PgPool, user_id: Uuid) -> Result<Value, Problem> {
    let row = sqlx::query(
        "SELECT id, email, username, avatar_file_id, chosen_presence FROM users \
         WHERE id = $1 AND status = 'active'",
    )
    .bind(user_id)
    .fetch_optional(pool)
    .await
    .map_err(Problem::internal)?
    .ok_or_else(|| Problem::new(ProblemCode::Unauthenticated))?;
    Ok(json!({
        "id": row.get::<Uuid, _>("id"),
        "email": row.get::<String, _>("email"),
        "username": row.get::<String, _>("username"),
        "avatar_file_id": row.get::<Option<Uuid>, _>("avatar_file_id"),
        "chosen_presence": row.get::<String, _>("chosen_presence"),
    }))
}

/// `GET /me`
pub async fn get_me(State(state): State<AppState>, auth: AuthUser) -> Result<Json<Value>, Problem> {
    read_profile(&state.pool, auth.user_id).await.map(Json)
}

/// `PATCH /me` : change le pseudo ; écrit `identity.profile.updated` dans la même transaction.
pub async fn patch_me(
    State(state): State<AppState>,
    auth: AuthUser,
    ApiJson(body): ApiJson<PatchBody>,
) -> Result<Json<Value>, Problem> {
    validation::username(&body.username, &state.config)?;
    let mut tx = state.pool.begin().await.map_err(Problem::internal)?;
    let updated = sqlx::query(
        "UPDATE users SET username = $2 WHERE id = $1 AND status = 'active' \
         RETURNING avatar_file_id",
    )
    .bind(auth.user_id)
    .bind(&body.username)
    .fetch_optional(&mut *tx)
    .await;
    let row = match updated {
        Ok(Some(row)) => row,
        Ok(None) => return Err(Problem::new(ProblemCode::Unauthenticated)),
        Err(error) => {
            return match super::accounts::constraint_of(&error).as_deref() {
                Some("users_username_key") => Err(Problem::new(ProblemCode::UsernameTaken)),
                _ => Err(Problem::internal(error)),
            };
        }
    };
    common::outbox::write(
        &mut tx,
        "identity.profile.updated",
        json!({
            "user_id": auth.user_id,
            "username": body.username,
            "avatar_file_id": row.get::<Option<Uuid>, _>("avatar_file_id"),
        }),
    )
    .await
    .map_err(Problem::internal)?;
    tx.commit().await.map_err(Problem::internal)?;
    read_profile(&state.pool, auth.user_id).await.map(Json)
}

/// `PUT /me/presence` : enregistre l'état choisi ; écrit `identity.presence.chosen` dans la même
/// transaction. Un état hors enum est refusé par `ApiJson` en `422 validation_failed`.
pub async fn put_presence(
    State(state): State<AppState>,
    auth: AuthUser,
    ApiJson(body): ApiJson<PresenceBody>,
) -> Result<StatusCode, Problem> {
    let mut tx = state.pool.begin().await.map_err(Problem::internal)?;
    let updated =
        sqlx::query("UPDATE users SET chosen_presence = $2 WHERE id = $1 AND status = 'active'")
            .bind(auth.user_id)
            .bind(body.status.as_str())
            .execute(&mut *tx)
            .await
            .map_err(Problem::internal)?;
    if updated.rows_affected() == 0 {
        return Err(Problem::new(ProblemCode::Unauthenticated));
    }
    common::outbox::write(
        &mut tx,
        "identity.presence.chosen",
        json!({ "user_id": auth.user_id, "status": body.status.as_str() }),
    )
    .await
    .map_err(Problem::internal)?;
    tx.commit().await.map_err(Problem::internal)?;
    Ok(StatusCode::NO_CONTENT)
}
