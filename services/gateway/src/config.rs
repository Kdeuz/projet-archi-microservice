//! Configuration par variables d'environnement.

use std::time::Duration;

#[derive(Debug, Clone)]
pub struct Config {
    pub bind_addr: String,
    pub nats_url: String,
    /// `kid1=<clé publique brute en base64>,...` : vérifie les jetons d'accès.
    pub identity_jwt_public_keys: String,
    /// Origine de `web` : seule `Origin` admise à l'ouverture de `/ws`.
    pub web_origin: String,
    /// Inactivité après laquelle un état choisi `online` devient `away` (`contract.yaml`, `limits`).
    pub idle_after: Duration,
    /// Écart minimal entre deux trames `typing` publiées par une connexion (AD-32).
    pub typing_min_interval: Duration,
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
        let idle_after = match get("IDLE_AFTER_SECONDS").filter(|v| !v.is_empty()) {
            None => Duration::from_secs(300),
            Some(v) => v
                .parse()
                .map(Duration::from_secs)
                .map_err(|_| "IDLE_AFTER_SECONDS : valeur invalide".to_owned())?,
        };
        let typing_min_interval = match get("TYPING_MIN_INTERVAL_SECONDS").filter(|v| !v.is_empty())
        {
            None => Duration::from_secs(3),
            Some(v) => v
                .parse()
                .map(Duration::from_secs)
                .map_err(|_| "TYPING_MIN_INTERVAL_SECONDS : valeur invalide".to_owned())?,
        };
        Ok(Self {
            nats_url: req("NATS_URL")?,
            bind_addr: get("BIND_ADDR").unwrap_or_else(|| "0.0.0.0:8080".into()),
            identity_jwt_public_keys: req("IDENTITY_JWT_PUBLIC_KEYS")?,
            web_origin: req("WEB_ORIGIN")?,
            idle_after,
            typing_min_interval,
        })
    }
}
