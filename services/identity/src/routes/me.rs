use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use common::{ApiJson, AuthUser, Problem, ProblemCode};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{PgPool, Row};
use uuid::Uuid;

use super::{
    client_ip,
    sessions::{MAX_LOGIN_PASSWORD_BYTES, cleared_cookies},
};
use crate::{security, state::AppState, validation};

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
pub struct DeleteBody {
    password: String,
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

/// `DELETE /me` : vérifie le mot de passe (INV-12), puis, dans une transaction, passe le compte à
/// `deleted`, efface ses lignes et écrit `identity.session.revoked` et `identity.user.deleted`.
/// Après le commit, les parts d'export encore dans le seau sont effacées.
pub async fn delete_me(
    State(state): State<AppState>,
    auth: AuthUser,
    headers: HeaderMap,
    ApiJson(body): ApiJson<DeleteBody>,
) -> Result<Response, Problem> {
    state
        .limiters
        .check_login(&client_ip(&headers), &auth.user_id.to_string())?;
    let incorrect = || Problem::new(ProblemCode::PasswordIncorrect);
    if body.password.len() > MAX_LOGIN_PASSWORD_BYTES {
        return Err(incorrect());
    }
    let phc: Option<String> =
        sqlx::query_scalar("SELECT password_hash FROM users WHERE id = $1 AND status = 'active'")
            .bind(auth.user_id)
            .fetch_optional(&state.pool)
            .await
            .map_err(Problem::internal)?
            .flatten();
    let phc = phc.ok_or_else(|| Problem::new(ProblemCode::Unauthenticated))?;
    if !security::verify_password(body.password, phc).await? {
        return Err(incorrect());
    }

    let mut tx = state.pool.begin().await.map_err(Problem::internal)?;
    let deleted = sqlx::query(
        "UPDATE users SET status = 'deleted', deleted_at = now(), email = NULL, username = NULL, \
         password_hash = NULL, avatar_file_id = NULL WHERE id = $1 AND status = 'active'",
    )
    .bind(auth.user_id)
    .execute(&mut *tx)
    .await
    .map_err(Problem::internal)?
    .rows_affected();
    if deleted == 0 {
        return Err(Problem::new(ProblemCode::Unauthenticated));
    }
    let session_ids: Vec<Uuid> =
        sqlx::query_scalar("DELETE FROM sessions WHERE user_id = $1 RETURNING id")
            .bind(auth.user_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(Problem::internal)?;
    sqlx::query("DELETE FROM email_tokens WHERE user_id = $1")
        .bind(auth.user_id)
        .execute(&mut *tx)
        .await
        .map_err(Problem::internal)?;
    let exports = sqlx::query("DELETE FROM exports WHERE user_id = $1 RETURNING id, status")
        .bind(auth.user_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(Problem::internal)?;
    sqlx::query("DELETE FROM outbound_emails WHERE user_id = $1 AND sent_at IS NULL")
        .bind(auth.user_id)
        .execute(&mut *tx)
        .await
        .map_err(Problem::internal)?;
    if !session_ids.is_empty() {
        common::outbox::write(
            &mut tx,
            "identity.session.revoked",
            json!({ "user_id": auth.user_id, "session_ids": session_ids }),
        )
        .await
        .map_err(Problem::internal)?;
    }
    common::outbox::write(
        &mut tx,
        "identity.user.deleted",
        json!({ "user_id": auth.user_id }),
    )
    .await
    .map_err(Problem::internal)?;
    tx.commit().await.map_err(Problem::internal)?;

    // Les exports `ready` et `expired` ont déjà effacé leurs parts du seau.
    for export in exports {
        let status: String = export.get("status");
        if matches!(status.as_str(), "requested" | "assembling" | "failed") {
            common::export::delete_parts(
                &state.store,
                export.get::<Uuid, _>("id"),
                &state.config.export_parts,
            )
            .await;
        }
    }
    Ok((StatusCode::NO_CONTENT, cleared_cookies(&state)).into_response())
}
