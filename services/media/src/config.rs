//! Configuration par variables d'environnement. Les bornes d'un envoi (taille, types) viennent
//! du billet, signé par le service émetteur.

use std::{path::PathBuf, time::Duration};

#[derive(Debug, Clone)]
pub struct Config {
    pub database_url: String,
    pub bind_addr: String,
    pub nats_url: String,
    /// `kid1=<clé publique brute en base64>,...` : vérifie les jetons d'accès.
    pub identity_jwt_public_keys: String,
    /// `kid1=<clé publique brute en base64>,...` : vérifie les billets de média.
    pub ticket_public_keys: String,
    pub files_dir: PathBuf,
    pub outbox_poll_interval: Duration,
    pub outbox_published_retention: Duration,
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
        let secs = |k: &str, default: u64| -> Result<Duration, String> {
            match get(k).filter(|v| !v.is_empty()) {
                None => Ok(Duration::from_secs(default)),
                Some(v) => v
                    .parse()
                    .map(Duration::from_secs)
                    .map_err(|_| format!("{k} : valeur invalide")),
            }
        };
        Ok(Self {
            database_url: req("DATABASE_URL")?,
            nats_url: req("NATS_URL")?,
            bind_addr: get("BIND_ADDR").unwrap_or_else(|| "0.0.0.0:8080".into()),
            identity_jwt_public_keys: req("IDENTITY_JWT_PUBLIC_KEYS")?,
            ticket_public_keys: req("MEDIA_TICKET_PUBLIC_KEYS")?,
            files_dir: get("FILES_DIR")
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| "/data/files".into())
                .into(),
            outbox_poll_interval: secs("OUTBOX_POLL_INTERVAL_SECONDS", 5)?,
            outbox_published_retention: secs("OUTBOX_PUBLISHED_RETENTION_SECONDS", 7 * 24 * 3600)?,
        })
    }
}
