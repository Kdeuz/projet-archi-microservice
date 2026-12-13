//! Connexion, renouvellement (AD-21) et déconnexion.

use axum::{
    extract::State,
    http::{HeaderMap, HeaderName, StatusCode, header::SET_COOKIE},
    response::{AppendHeaders, IntoResponse, Response},
};
use common::{ApiJson, AuthUser, Problem, ProblemCode, auth::cookie_value};
use serde::Deserialize;
use serde_json::json;
use sqlx::Row;
use uuid::Uuid;

use super::client_ip;
use crate::{security, state::AppState};

const ACCESS_COOKIE: &str = "access_token";
const REFRESH_COOKIE: &str = "refresh_token";
const REFRESH_PATH: &str = "/api/identity/sessions";
/// Au-delà, le mot de passe ne peut pas être valide : refus sans hachage.
pub(super) const MAX_LOGIN_PASSWORD_BYTES: usize = 256;

#[derive(Deserialize)]
pub struct LoginBody {
    identifier: String,
    password: String,
}

/// Corps unique pour « identifiant inconnu » et « mot de passe faux » (E01-REQ-10).
fn invalid_credentials() -> Problem {
    Problem::new(ProblemCode::InvalidCredentials)
}

fn unauthenticated() -> Problem {
    Problem::new(ProblemCode::Unauthenticated)
}

type Cookies = AppendHeaders<[(HeaderName, String); 2]>;

fn cookie(state: &AppState, name: &str, value: &str, path: &str, max_age: u64) -> String {
    let secure = if state.config.cookie_secure {
        "; Secure"
    } else {
        ""
    };
    format!("{name}={value}; Path={path}; HttpOnly; SameSite=Strict; Max-Age={max_age}{secure}")
}

fn session_cookies(state: &AppState, access: &str, refresh: &str) -> Cookies {
    AppendHeaders([
        (
            SET_COOKIE,
            cookie(
                state,
                ACCESS_COOKIE,
                access,
                "/",
                state.config.access_token_ttl.as_secs(),
            ),
        ),
        (
            SET_COOKIE,
            cookie(
                state,
                REFRESH_COOKIE,
                refresh,
                REFRESH_PATH,
                state.config.refresh_token_ttl.as_secs(),
            ),
        ),
    ])
}

pub(super) fn cleared_cookies(state: &AppState) -> Cookies {
    AppendHeaders([
        (SET_COOKIE, cookie(state, ACCESS_COOKIE, "", "/", 0)),
        (
            SET_COOKIE,
            cookie(state, REFRESH_COOKIE, "", REFRESH_PATH, 0),
        ),
    ])
}

/// `POST /sessions`
pub async fn login(
    State(state): State<AppState>,
    headers: HeaderMap,
    ApiJson(body): ApiJson<LoginBody>,
) -> Result<Response, Problem> {
    let identifier = body.identifier.trim().to_owned();
    state
        .limiters
        .check_login(&client_ip(&headers), &identifier)?;
    if body.password.len() > MAX_LOGIN_PASSWORD_BYTES {
        return Err(invalid_credentials());
    }

    let account = sqlx::query(
        "SELECT id, password_hash, status FROM users \
         WHERE status <> 'deleted' AND (lower(email) = lower($1) OR username = lower($1))",
    )
    .bind(&identifier)
    .fetch_optional(&state.pool)
    .await
    .map_err(Problem::internal)?;

    // Identifiant inconnu : on vérifie un hachage factice, pour le même coût (AD-24).
    let Some(account) = account else {
        security::verify_password(body.password, (*state.dummy_hash).clone()).await?;
        return Err(invalid_credentials());
    };
    let user_id: Uuid = account.get("id");
    let status: String = account.get("status");
    let phc: String = account.get("password_hash");
    if !security::verify_password(body.password, phc).await? {
        return Err(invalid_credentials());
    }
    if status == "unverified" {
        // Seulement après un mot de passe juste (AD-24).
        return Err(Problem::new(ProblemCode::AccountUnverified).with("can_resend", json!(true)));
    }

    let (refresh, refresh_hash) = security::random_token();
    let session_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO sessions (id, user_id, refresh_hash, expires_at) \
         VALUES ($1, $2, $3, now() + make_interval(secs => $4))",
    )
    .bind(session_id)
    .bind(user_id)
    .bind(refresh_hash)
    .bind(state.config.refresh_token_ttl.as_secs_f64())
    .execute(&state.pool)
    .await
    .map_err(Problem::internal)?;
    let access = state.signer.sign(user_id, session_id)?;
    Ok((
        StatusCode::NO_CONTENT,
        session_cookies(&state, &access, &refresh),
    )
        .into_response())
}

/// `POST /sessions/refresh` : rotation avec période de grâce (AD-21).
pub async fn refresh(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Response, Problem> {
    let presented = cookie_value(&headers, REFRESH_COOKIE)
        .and_then(|t| security::hash_presented_token(&t))
        .ok_or_else(unauthenticated)?;

    let mut tx = state.pool.begin().await.map_err(Problem::internal)?;
    let row = sqlx::query(
        "SELECT s.id, s.user_id, \
                s.expires_at > now() AS live, \
                s.refresh_hash = $1 AS is_current, \
                COALESCE(s.rotated_at > now() - make_interval(secs => $2), false) AS in_grace \
         FROM sessions s JOIN users u ON u.id = s.user_id AND u.status = 'active' \
         WHERE s.refresh_hash = $1 OR s.previous_hash = $1 \
         FOR UPDATE OF s",
    )
    .bind(&presented)
    .bind(state.config.refresh_grace.as_secs_f64())
    .fetch_optional(&mut *tx)
    .await
    .map_err(Problem::internal)?
    .ok_or_else(unauthenticated)?;
    let session_id: Uuid = row.get("id");
    let user_id: Uuid = row.get("user_id");
    let live: bool = row.get("live");
    let is_current: bool = row.get("is_current");
    let in_grace: bool = row.get("in_grace");

    if !live || (!is_current && !in_grace) {
        // Session expirée, ou ancien jeton hors grâce : vol présumé. La suppression et
        // l'événement de révocation partent dans la même transaction.
        sqlx::query("DELETE FROM sessions WHERE id = $1")
            .bind(session_id)
            .execute(&mut *tx)
            .await
            .map_err(Problem::internal)?;
        if live {
            common::outbox::write(
                &mut tx,
                "identity.session.revoked",
                json!({ "user_id": user_id, "session_ids": [session_id] }),
            )
            .await
            .map_err(Problem::internal)?;
        }
        tx.commit().await.map_err(Problem::internal)?;
        return Err(unauthenticated());
    }

    let (refresh, refresh_hash) = security::random_token();
    sqlx::query(
        "UPDATE sessions SET previous_hash = refresh_hash, refresh_hash = $2, rotated_at = now(), \
         expires_at = now() + make_interval(secs => $3) WHERE id = $1",
    )
    .bind(session_id)
    .bind(refresh_hash)
    .bind(state.config.refresh_token_ttl.as_secs_f64())
    .execute(&mut *tx)
    .await
    .map_err(Problem::internal)?;
    tx.commit().await.map_err(Problem::internal)?;
    let access = state.signer.sign(user_id, session_id)?;
    Ok((
        StatusCode::NO_CONTENT,
        session_cookies(&state, &access, &refresh),
    )
        .into_response())
}

/// `DELETE /sessions/current` : cette session seule.
pub async fn logout(State(state): State<AppState>, auth: AuthUser) -> Result<Response, Problem> {
    let mut tx = state.pool.begin().await.map_err(Problem::internal)?;
    let deleted = sqlx::query("DELETE FROM sessions WHERE id = $1 AND user_id = $2 RETURNING id")
        .bind(auth.session_id)
        .bind(auth.user_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(Problem::internal)?;
    // Session déjà supprimée : rien à révoquer, donc aucun événement.
    if deleted.is_some() {
        common::outbox::write(
            &mut tx,
            "identity.session.revoked",
            json!({ "user_id": auth.user_id, "session_ids": [auth.session_id] }),
        )
        .await
        .map_err(Problem::internal)?;
    }
    tx.commit().await.map_err(Problem::internal)?;
    Ok((StatusCode::NO_CONTENT, cleared_cookies(&state)).into_response())
}
