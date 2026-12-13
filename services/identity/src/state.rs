use std::sync::Arc;

use async_nats::jetstream::object_store::ObjectStore;
use axum::extract::FromRef;
use common::TokenVerifier;
use sqlx::PgPool;

use crate::{
    config::Config,
    limits::Limiters,
    security::{self, TokenSigner},
};

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub config: Arc<Config>,
    pub verifier: TokenVerifier,
    pub signer: Arc<TokenSigner>,
    pub limiters: Arc<Limiters>,
    /// Hachage Argon2id vérifié quand l'identifiant de connexion est inconnu (AD-24).
    pub dummy_hash: Arc<String>,
    /// Seau Object Store `export-parts` (AD-28).
    pub store: ObjectStore,
}

impl AppState {
    pub async fn new(pool: PgPool, config: Config, store: ObjectStore) -> Result<Self, String> {
        let verifier = TokenVerifier::from_env_value(&config.jwt_public_keys)?;
        let signer = TokenSigner::new(
            config.jwt_kid.clone(),
            &config.jwt_private_key,
            config.access_token_ttl.as_secs(),
        )?;
        // Démarrage en échec franc si la clé privée n'a pas sa paire publique dans la liste.
        let probe = signer
            .sign(uuid::Uuid::now_v7(), uuid::Uuid::now_v7())
            .map_err(|_| "IDENTITY_JWT_PRIVATE_KEY : signature impossible (clé malformée ?)")?;
        verifier.verify(&probe).map_err(|_| {
            "IDENTITY_JWT_PRIVATE_KEY ne correspond à aucune clé de IDENTITY_JWT_PUBLIC_KEYS pour IDENTITY_JWT_KID"
        })?;
        let dummy_hash = security::hash_password("mot de passe factice".into())
            .await
            .map_err(|_| "hachage factice impossible".to_owned())?;
        Ok(Self {
            pool,
            limiters: Arc::new(Limiters::new(&config)),
            config: Arc::new(config),
            verifier,
            signer: Arc::new(signer),
            dummy_hash: Arc::new(dummy_hash),
            store,
        })
    }
}

impl FromRef<AppState> for TokenVerifier {
    fn from_ref(state: &AppState) -> Self {
        state.verifier.clone()
    }
}
