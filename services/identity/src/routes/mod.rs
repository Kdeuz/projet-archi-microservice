use axum::{
    Router,
    http::HeaderMap,
    routing::{delete, get, post},
};
use common::{Problem, ProblemCode};

use crate::state::AppState;

mod accounts;
mod me;
mod sessions;

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/health", get(|| async {}))
        .route("/accounts", post(accounts::register))
        .route("/accounts/verify", post(accounts::verify))
        .route("/verification-emails", post(accounts::resend_verification))
        .route("/sessions", post(sessions::login))
        .route("/sessions/refresh", post(sessions::refresh))
        .route("/sessions/current", delete(sessions::logout))
        .route("/me", get(me::get_me))
        .fallback(|| async { Problem::new(ProblemCode::NotFound) })
        .with_state(state)
}

/// IP du client : `X-Forwarded-For`, que seul `web` pose (AD-25).
pub(crate) fn client_ip(headers: &HeaderMap) -> String {
    headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(',').next())
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "unknown".to_owned())
}
