use std::{path::PathBuf, sync::Arc};

use axum::extract::FromRef;
use common::{TokenVerifier, ticket::TicketVerifier};
use sqlx::PgPool;

use crate::config::Config;

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub verifier: TokenVerifier,
    pub tickets: TicketVerifier,
    pub files_dir: Arc<PathBuf>,
}

impl AppState {
    pub fn new(pool: PgPool, config: &Config) -> Result<Self, String> {
        Ok(Self {
            pool,
            verifier: TokenVerifier::from_env_value(&config.identity_jwt_public_keys)?,
            tickets: TicketVerifier::from_env_value(&config.ticket_public_keys)?,
            files_dir: Arc::new(config.files_dir.clone()),
        })
    }
}

impl FromRef<AppState> for TokenVerifier {
    fn from_ref(state: &AppState) -> Self {
        state.verifier.clone()
    }
}
