use std::time::Duration;

use axum::extract::FromRef;
use common::TokenVerifier;
use sqlx::PgPool;

use crate::config::Config;

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub verifier: TokenVerifier,
    pub nats: async_nats::Client,
    pub presence_timeout: Duration,
}

impl AppState {
    pub fn new(pool: PgPool, config: &Config, nats: async_nats::Client) -> Result<Self, String> {
        Ok(Self {
            pool,
            verifier: TokenVerifier::from_env_value(&config.identity_jwt_public_keys)?,
            nats,
            presence_timeout: config.presence_query_timeout,
        })
    }
}

impl FromRef<AppState> for TokenVerifier {
    fn from_ref(state: &AppState) -> Self {
        state.verifier.clone()
    }
}
