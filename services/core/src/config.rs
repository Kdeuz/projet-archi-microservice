//! Configuration par variables d'environnement.

use std::time::Duration;

#[derive(Debug, Clone)]
pub struct Config {
    pub database_url: String,
    pub bind_addr: String,
    pub nats_url: String,
    /// `kid1=<clé publique brute en base64>,...` : vérifie les jetons d'accès.
    pub identity_jwt_public_keys: String,
    pub outbox_poll_interval: Duration,
    pub outbox_published_retention: Duration,
    /// Attente de la réponse à `rpc.gateway.presence.query`.
    pub presence_query_timeout: Duration,
}

impl Config {
    pub fn from_env() -> Result<Self, String> {
        Self::from_lookup(|k| std::env::var(k).ok())
    }

    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let req = |k: &str| {
            get(k)
                .filter(|v| !v.is_empty())
                .ok_or(format!("{k} est requis"))
        };
        let number = |k: &str, default: u64| -> Result<u64, String> {
            match get(k).filter(|v| !v.is_empty()) {
                None => Ok(default),
                Some(v) => v.parse().map_err(|_| format!("{k} : valeur invalide")),
            }
        };
        Ok(Self {
            database_url: req("DATABASE_URL")?,
            nats_url: req("NATS_URL")?,
            bind_addr: get("BIND_ADDR").unwrap_or_else(|| "0.0.0.0:8080".into()),
            identity_jwt_public_keys: req("IDENTITY_JWT_PUBLIC_KEYS")?,
            outbox_poll_interval: Duration::from_secs(number("OUTBOX_POLL_INTERVAL_SECONDS", 5)?),
            outbox_published_retention: Duration::from_secs(number(
                "OUTBOX_PUBLISHED_RETENTION_SECONDS",
                7 * 24 * 3600,
            )?),
            presence_query_timeout: Duration::from_millis(number(
                "PRESENCE_QUERY_TIMEOUT_MS",
                500,
            )?),
        })
    }
}
