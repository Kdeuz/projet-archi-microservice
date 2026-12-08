//! Inscription, activation, nouveau lien de vérification.

use axum::{extract::State, http::StatusCode};
use common::{ApiJson, Problem, ProblemCode};
use serde::Deserialize;
use serde_json::json;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::{mail, outbox, security, state::AppState, validation};

#[derive(Deserialize)]
pub struct RegisterBody {
    email: String,
    username: String,
    password: String,
}

#[derive(Deserialize)]
pub struct VerifyBody {
    token: String,
}

#[derive(Deserialize)]
pub struct ResendBody {
    email: String,
}

/// Crée un lien de vérification : invalide les liens non servis du même but et du même compte
/// (AD-22), écrit le jeton et l'e-mail dans la transaction de l'appelant.
async fn issue_verification(
    conn: &mut PgConnection,
    state: &AppState,
    user_id: Uuid,
    to_address: &str,
    username: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE email_tokens SET used_at = now() \
         WHERE user_id = $1 AND purpose = 'verify_email' AND used_at IS NULL",
    )
    .bind(user_id)
    .execute(&mut *conn)
    .await?;
    let (token, hash) = security::random_token();
    sqlx::query(
        "INSERT INTO email_tokens (id, user_id, purpose, token_hash, expires_at) \
         VALUES ($1, $2, 'verify_email', $3, now() + make_interval(secs => $4))",
    )
    .bind(Uuid::now_v7())
    .bind(user_id)
    .bind(hash)
    .bind(state.config.verify_link_ttl.as_secs_f64())
    .execute(&mut *conn)
    .await?;
    mail::enqueue(
        conn,
        Some(user_id),
        to_address,
        "verify_email",
        json!({ "token": token, "username": username }),
    )
    .await
}

fn constraint_of(error: &sqlx::Error) -> Option<String> {
    error
        .as_database_error()
        .and_then(|d| d.constraint())
        .map(str::to_owned)
}

/// `POST /accounts` : même réponse `202` que l'e-mail ait un compte ou non (AD-24).
pub async fn register(
    State(state): State<AppState>,
    ApiJson(body): ApiJson<RegisterBody>,
) -> Result<StatusCode, Problem> {
    let email = body.email.trim().to_owned();
    validation::username(&body.username, &state.config)?;
    validation::password(&body.password, &state.config)?;
    validation::email(&email)?;
    state.limiters.check_email(&email)?;

    // Hachage sur chaque branche, avant toute lecture : le temps de réponse ne dépend pas
    // de l'existence de l'e-mail (AD-24, INV-12).
    let password_hash = security::hash_password(body.password).await?;

    let mut tx = state.pool.begin().await.map_err(Problem::internal)?;
    let by_username: Option<Uuid> = sqlx::query("SELECT id FROM users WHERE username = $1")
        .bind(&body.username)
        .fetch_optional(&mut *tx)
        .await
        .map_err(Problem::internal)?
        .map(|r| r.get("id"));
    let by_email = sqlx::query("SELECT id, email FROM users WHERE lower(email) = lower($1)")
        .bind(&email)
        .fetch_optional(&mut *tx)
        .await
        .map_err(Problem::internal)?
        .map(|r| (r.get::<Uuid, _>("id"), r.get::<String, _>("email")));

    // Un pseudo pris répond 409 quel que soit l'e-mail, y compris celui de son titulaire : le
    // pseudo est public, la réponse ne révèle donc pas l'e-mail.
    if by_username.is_some() {
        return Err(Problem::new(ProblemCode::UsernameTaken));
    }
    if let Some((id, address)) = by_email {
        mail::enqueue(
            &mut tx,
            Some(id),
            &address,
            "account_exists_notice",
            json!({}),
        )
        .await
        .map_err(Problem::internal)?;
        tx.commit().await.map_err(Problem::internal)?;
        return Ok(StatusCode::ACCEPTED);
    }

    let user_id = Uuid::now_v7();
    let inserted = sqlx::query(
        "INSERT INTO users (id, email, username, password_hash, status) \
         VALUES ($1, $2, $3, $4, 'unverified')",
    )
    .bind(user_id)
    .bind(&email)
    .bind(&body.username)
    .bind(&password_hash)
    .execute(&mut *tx)
    .await;
    if let Err(error) = inserted {
        // Course entre deux inscriptions : l'index unique tranche.
        return match constraint_of(&error).as_deref() {
            Some("users_username_key") => Err(Problem::new(ProblemCode::UsernameTaken)),
            Some("users_email_key") => Ok(StatusCode::ACCEPTED),
            _ => Err(Problem::internal(error)),
        };
    }
    issue_verification(&mut tx, &state, user_id, &email, &body.username)
        .await
        .map_err(Problem::internal)?;
    tx.commit().await.map_err(Problem::internal)?;
    Ok(StatusCode::ACCEPTED)
}

/// `POST /accounts/verify` : consomme le lien d'un seul `UPDATE … RETURNING` (AD-22).
pub async fn verify(
    State(state): State<AppState>,
    ApiJson(body): ApiJson<VerifyBody>,
) -> Result<StatusCode, Problem> {
    let invalid = || Problem::new(ProblemCode::LinkInvalid);
    let hash = security::hash_presented_token(&body.token).ok_or_else(invalid)?;
    let mut tx = state.pool.begin().await.map_err(Problem::internal)?;
    let user_id: Uuid = sqlx::query(
        "UPDATE email_tokens SET used_at = now() \
         WHERE token_hash = $1 AND purpose = 'verify_email' \
           AND used_at IS NULL AND expires_at > now() RETURNING user_id",
    )
    .bind(hash)
    .fetch_optional(&mut *tx)
    .await
    .map_err(Problem::internal)?
    .map(|r| r.get("user_id"))
    .ok_or_else(invalid)?;

    let user = sqlx::query(
        "UPDATE users SET status = 'active', verified_at = now() \
         WHERE id = $1 AND status = 'unverified' RETURNING username, avatar_file_id",
    )
    .bind(user_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(Problem::internal)?
    .ok_or_else(invalid)?;
    let username: String = user.get("username");
    let avatar_file_id: Option<Uuid> = user.get("avatar_file_id");
    outbox::write(
        &mut tx,
        "identity.profile.updated",
        json!({ "user_id": user_id, "username": username, "avatar_file_id": avatar_file_id }),
    )
    .await
    .map_err(Problem::internal)?;
    tx.commit().await.map_err(Problem::internal)?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /verification-emails` : `202` pour toute forme valide (AD-24).
pub async fn resend_verification(
    State(state): State<AppState>,
    ApiJson(body): ApiJson<ResendBody>,
) -> Result<StatusCode, Problem> {
    let email = body.email.trim().to_owned();
    validation::email(&email)?;
    state.limiters.check_email(&email)?;

    let mut tx = state.pool.begin().await.map_err(Problem::internal)?;
    let account = sqlx::query(
        "SELECT id, email, username FROM users \
         WHERE lower(email) = lower($1) AND status = 'unverified' FOR UPDATE",
    )
    .bind(&email)
    .fetch_optional(&mut *tx)
    .await
    .map_err(Problem::internal)?;
    if let Some(row) = account {
        let id: Uuid = row.get("id");
        let address: String = row.get("email");
        let username: String = row.get("username");
        issue_verification(&mut tx, &state, id, &address, &username)
            .await
            .map_err(Problem::internal)?;
    }
    tx.commit().await.map_err(Problem::internal)?;
    Ok(StatusCode::ACCEPTED)
}
