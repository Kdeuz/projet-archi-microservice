//! Changement d'adresse e-mail (E01-REQ-19 à 22).

use axum::{extract::State, http::StatusCode};
use common::{ApiJson, AuthUser, Problem, ProblemCode};
use serde::Deserialize;
use serde_json::json;
use sqlx::Row;

use crate::{links, mail, state::AppState, validation};

use super::accounts::constraint_of;

#[derive(Deserialize)]
pub struct ChangeBody {
    new_email: String,
}

#[derive(Deserialize)]
pub struct ConfirmBody {
    token: String,
}

/// `POST /me/email-changes` : lien vers la nouvelle adresse ; `409` si un compte, le demandeur
/// compris, l'a déjà.
pub async fn request_change(
    State(state): State<AppState>,
    auth: AuthUser,
    ApiJson(body): ApiJson<ChangeBody>,
) -> Result<StatusCode, Problem> {
    let new_email = body.new_email.trim().to_owned();
    validation::email(&new_email)?;
    state.limiters.check_email(&new_email)?;

    let mut tx = state.pool.begin().await.map_err(Problem::internal)?;
    let username: String =
        sqlx::query("SELECT username FROM users WHERE id = $1 AND status = 'active' FOR UPDATE")
            .bind(auth.user_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(Problem::internal)?
            .ok_or_else(|| Problem::new(ProblemCode::Unauthenticated))?
            .get("username");
    let taken = sqlx::query("SELECT 1 FROM users WHERE lower(email) = lower($1)")
        .bind(&new_email)
        .fetch_optional(&mut *tx)
        .await
        .map_err(Problem::internal)?
        .is_some();
    if taken {
        return Err(Problem::new(ProblemCode::EmailTaken));
    }
    let token = links::issue(
        &mut tx,
        auth.user_id,
        links::CHANGE_EMAIL,
        None,
        Some(&new_email),
        state.config.change_email_link_ttl,
    )
    .await
    .map_err(Problem::internal)?;
    mail::enqueue(
        &mut tx,
        Some(auth.user_id),
        &new_email,
        "change_email",
        json!({ "token": token, "username": username }),
    )
    .await
    .map_err(Problem::internal)?;
    tx.commit().await.map_err(Problem::internal)?;
    Ok(StatusCode::ACCEPTED)
}

/// `POST /email-changes/confirm` : remplace l'adresse et prévient l'ancienne. L'index
/// `users_email_key` tranche une course : sa violation annule la transaction (`409`).
pub async fn confirm_change(
    State(state): State<AppState>,
    ApiJson(body): ApiJson<ConfirmBody>,
) -> Result<StatusCode, Problem> {
    let invalid = || Problem::new(ProblemCode::LinkInvalid);
    let mut tx = state.pool.begin().await.map_err(Problem::internal)?;
    let link = links::consume(&mut tx, &body.token, &[links::CHANGE_EMAIL])
        .await
        .map_err(Problem::internal)?
        .ok_or_else(invalid)?;
    let new_email = link.new_email.ok_or_else(invalid)?;

    let old_email: String =
        sqlx::query("SELECT email FROM users WHERE id = $1 AND status = 'active' FOR UPDATE")
            .bind(link.user_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(Problem::internal)?
            .ok_or_else(invalid)?
            .get("email");
    if let Err(error) = sqlx::query("UPDATE users SET email = $2 WHERE id = $1")
        .bind(link.user_id)
        .bind(&new_email)
        .execute(&mut *tx)
        .await
    {
        return match constraint_of(&error).as_deref() {
            Some("users_email_key") => Err(Problem::new(ProblemCode::EmailTaken)),
            _ => Err(Problem::internal(error)),
        };
    }
    links::revoke_all(&mut tx, link.user_id)
        .await
        .map_err(Problem::internal)?;
    // L'avis ne cite pas la nouvelle adresse.
    mail::enqueue(
        &mut tx,
        Some(link.user_id),
        &old_email,
        "email_changed_notice",
        json!({}),
    )
    .await
    .map_err(Problem::internal)?;
    tx.commit().await.map_err(Problem::internal)?;
    Ok(StatusCode::NO_CONTENT)
}
