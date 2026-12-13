//! Réinitialisation et changement de mot de passe (E01-REQ-14 à 18, INV-12).

use axum::{extract::State, http::StatusCode};
use common::{ApiJson, AuthUser, Problem, ProblemCode};
use serde::Deserialize;
use serde_json::json;
use sqlx::Row;
use uuid::Uuid;

use crate::{links, mail, security, state::AppState, validation};

#[derive(Deserialize)]
pub struct ResetBody {
    email: String,
}

#[derive(Deserialize)]
pub struct SetPasswordBody {
    token: String,
    new_password: String,
}

/// `POST /password-resets` : `202` pour toute forme valide, que l'e-mail ait un compte ou non
/// (AD-24). Seuls les comptes `active` reçoivent un lien.
pub async fn request_reset(
    State(state): State<AppState>,
    ApiJson(body): ApiJson<ResetBody>,
) -> Result<StatusCode, Problem> {
    let email = body.email.trim().to_owned();
    validation::email(&email)?;
    state.limiters.check_email(&email)?;

    let mut tx = state.pool.begin().await.map_err(Problem::internal)?;
    let account = sqlx::query(
        "SELECT id, email, username FROM users \
         WHERE lower(email) = lower($1) AND status = 'active' FOR UPDATE",
    )
    .bind(&email)
    .fetch_optional(&mut *tx)
    .await
    .map_err(Problem::internal)?;
    if let Some(row) = account {
        let id: Uuid = row.get("id");
        let address: String = row.get("email");
        let username: String = row.get("username");
        let token = links::issue(
            &mut tx,
            id,
            links::RESET_PASSWORD,
            None,
            None,
            state.config.reset_link_ttl,
        )
        .await
        .map_err(Problem::internal)?;
        mail::enqueue(
            &mut tx,
            Some(id),
            &address,
            "reset_password",
            json!({ "token": token, "username": username }),
        )
        .await
        .map_err(Problem::internal)?;
    }
    tx.commit().await.map_err(Problem::internal)?;
    Ok(StatusCode::ACCEPTED)
}

/// `POST /me/password-changes` : lien vers l'e-mail du compte ; le jeton garde la session
/// demandeuse.
pub async fn request_change(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<StatusCode, Problem> {
    let mut tx = state.pool.begin().await.map_err(Problem::internal)?;
    let row = sqlx::query(
        "SELECT email, username FROM users WHERE id = $1 AND status = 'active' FOR UPDATE",
    )
    .bind(auth.user_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(Problem::internal)?
    .ok_or_else(|| Problem::new(ProblemCode::Unauthenticated))?;
    let address: String = row.get("email");
    let username: String = row.get("username");
    state.limiters.check_email(&address)?;
    let token = links::issue(
        &mut tx,
        auth.user_id,
        links::CHANGE_PASSWORD,
        Some(auth.session_id),
        None,
        state.config.change_password_link_ttl,
    )
    .await
    .map_err(Problem::internal)?;
    mail::enqueue(
        &mut tx,
        Some(auth.user_id),
        &address,
        "change_password",
        json!({ "token": token, "username": username }),
    )
    .await
    .map_err(Problem::internal)?;
    tx.commit().await.map_err(Problem::internal)?;
    Ok(StatusCode::ACCEPTED)
}

/// `POST /passwords` : un lien `reset_password` ferme toutes les sessions ; un lien
/// `change_password` garde la session demandeuse. Le mot de passe est validé et haché avant
/// d'ouvrir la transaction : un mot de passe non conforme ne brûle pas le lien.
pub async fn set_password(
    State(state): State<AppState>,
    ApiJson(body): ApiJson<SetPasswordBody>,
) -> Result<StatusCode, Problem> {
    validation::password(&body.new_password, &state.config)?;
    let password_hash = security::hash_password(body.new_password).await?;
    let invalid = || Problem::new(ProblemCode::LinkInvalid);

    let mut tx = state.pool.begin().await.map_err(Problem::internal)?;
    let link = links::consume(
        &mut tx,
        &body.token,
        &[links::RESET_PASSWORD, links::CHANGE_PASSWORD],
    )
    .await
    .map_err(Problem::internal)?
    .ok_or_else(invalid)?;
    let keep_session = if link.purpose == links::CHANGE_PASSWORD {
        link.session_id
    } else {
        None
    };

    let updated =
        sqlx::query("UPDATE users SET password_hash = $2 WHERE id = $1 AND status = 'active'")
            .bind(link.user_id)
            .bind(&password_hash)
            .execute(&mut *tx)
            .await
            .map_err(Problem::internal)?;
    if updated.rows_affected() == 0 {
        return Err(invalid());
    }

    links::revoke_all(&mut tx, link.user_id)
        .await
        .map_err(Problem::internal)?;

    let closed: Vec<Uuid> = sqlx::query(
        "DELETE FROM sessions WHERE user_id = $1 AND ($2::uuid IS NULL OR id <> $2) RETURNING id",
    )
    .bind(link.user_id)
    .bind(keep_session)
    .fetch_all(&mut *tx)
    .await
    .map_err(Problem::internal)?
    .iter()
    .map(|r| r.get("id"))
    .collect();
    if !closed.is_empty() {
        common::outbox::write(
            &mut tx,
            "identity.session.revoked",
            json!({ "user_id": link.user_id, "session_ids": closed }),
        )
        .await
        .map_err(Problem::internal)?;
    }
    tx.commit().await.map_err(Problem::internal)?;
    Ok(StatusCode::NO_CONTENT)
}
