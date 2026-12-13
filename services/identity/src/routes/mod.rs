use axum::{
    Router,
    http::HeaderMap,
    routing::{delete, get, post, put},
};
use common::{Problem, ProblemCode};

use crate::state::AppState;

mod accounts;
mod avatar;
mod emails;
mod exports;
mod me;
mod passwords;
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
        .route("/password-resets", post(passwords::request_reset))
        .route("/me/password-changes", post(passwords::request_change))
        .route("/passwords", post(passwords::set_password))
        .route("/me/email-changes", post(emails::request_change))
        .route("/email-changes/confirm", post(emails::confirm_change))
        .route(
            "/me",
            get(me::get_me).patch(me::patch_me).delete(me::delete_me),
        )
        .route("/me/presence", put(me::put_presence))
        .route(
            "/me/avatar-upload-tickets",
            post(avatar::create_upload_ticket),
        )
        .route("/me/exports", post(exports::create).get(exports::list))
        .route("/me/exports/{export_id}/download", get(exports::download))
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
