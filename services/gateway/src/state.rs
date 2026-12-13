use std::{sync::Arc, time::Duration};

use axum::extract::FromRef;
use common::TokenVerifier;

use crate::{config::Config, presence::Registry};

#[derive(Clone)]
pub struct AppState {
    pub verifier: TokenVerifier,
    pub registry: Arc<Registry>,
    pub nats: async_nats::Client,
    pub web_origin: Arc<str>,
    pub typing_min_interval: Duration,
}

impl AppState {
    pub fn new(
        config: &Config,
        registry: Arc<Registry>,
        nats: async_nats::Client,
    ) -> Result<Self, String> {
        Ok(Self {
            verifier: TokenVerifier::from_env_value(&config.identity_jwt_public_keys)?,
            registry,
            nats,
            web_origin: config.web_origin.as_str().into(),
            typing_min_interval: config.typing_min_interval,
        })
    }
}

impl FromRef<AppState> for TokenVerifier {
    fn from_ref(state: &AppState) -> Self {
        state.verifier.clone()
    }
}
