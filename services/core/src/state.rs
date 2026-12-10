use std::{sync::Arc, time::Duration};

use axum::extract::FromRef;
use common::TokenVerifier;
use sqlx::PgPool;

use crate::{config::Config, probe::Limiter};

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub verifier: TokenVerifier,
    pub nats: async_nats::Client,
    pub presence_timeout: Duration,
    pub config: Arc<Config>,
    /// Un lot de latence par utilisateur et par fenêtre ; en mémoire, une instance de `core` (AD-25).
    pub latency_limiter: Arc<Limiter>,
}

impl AppState {
    pub fn new(pool: PgPool, config: &Config, nats: async_nats::Client) -> Result<Self, String> {
        Ok(Self {
            pool,
            verifier: TokenVerifier::from_env_value(&config.identity_jwt_public_keys)?,
            nats,
            presence_timeout: config.presence_query_timeout,
            config: Arc::new(config.clone()),
            latency_limiter: Arc::new(Limiter::new(config.latency_batch_interval)),
        })
    }
}

impl FromRef<AppState> for TokenVerifier {
    fn from_ref(state: &AppState) -> Self {
        state.verifier.clone()
    }
}
