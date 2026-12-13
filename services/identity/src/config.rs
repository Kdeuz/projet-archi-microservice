//! Configuration par variables d'environnement. Chaque borne chiffrée du contrat (`limits`)
//! a ici sa variable et pour défaut la valeur du contrat.

use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SmtpTls {
    None,
    StartTls,
    Tls,
}

#[derive(Debug, Clone)]
pub struct Config {
    pub database_url: String,
    pub bind_addr: String,
    pub nats_url: String,
    pub public_base_url: String,

    pub jwt_kid: String,
    /// Clé privée Ed25519 au format PKCS#8 DER, en base64 standard.
    pub jwt_private_key: String,
    /// `kid1=<clé publique brute en base64>,kid2=...`
    pub jwt_public_keys: String,
    pub cookie_secure: bool,

    pub smtp_host: String,
    pub smtp_port: u16,
    pub smtp_tls: SmtpTls,
    pub smtp_username: Option<String>,
    pub smtp_password: Option<String>,
    pub smtp_from: String,

    pub username_min: usize,
    pub username_max: usize,
    pub password_min: usize,
    pub password_max: usize,

    pub access_token_ttl: Duration,
    pub refresh_token_ttl: Duration,
    pub refresh_grace: Duration,
    pub verify_link_ttl: Duration,
    pub reset_link_ttl: Duration,
    pub change_password_link_ttl: Duration,
    pub change_email_link_ttl: Duration,
    pub unverified_purge_after: Duration,
    pub avatar_max_bytes: u64,
    pub avatar_types: Vec<String>,
    pub media_upload_ticket_ttl: Duration,
    pub media_read_ticket_ttl: Duration,
    pub export_deadline: Duration,
    pub export_file_retention: Duration,
    pub export_worker_interval: Duration,
    /// Parts attendues d'un export (`EXPORT_PARTS`, E02 ajoute celles de `core`).
    pub export_parts: Vec<String>,

    pub login_per_identifier: (u32, Duration),
    pub login_per_ip: (u32, Duration),
    pub email_per_address: (u32, Duration),

    pub email_max_attempts: i32,
    pub email_retry_base: Duration,
    pub email_poll_interval: Duration,
    pub email_sent_retention: Duration,
    pub purge_interval: Duration,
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
        fn num<T: std::str::FromStr>(
            get: &impl Fn(&str) -> Option<String>,
            k: &str,
            default: T,
        ) -> Result<T, String> {
            match get(k).filter(|v| !v.is_empty()) {
                None => Ok(default),
                Some(v) => v.parse().map_err(|_| format!("{k} : valeur invalide")),
            }
        }
        let secs = |k: &str, default: u64| num(&get, k, default).map(Duration::from_secs);

        let smtp_tls = match get("SMTP_TLS").as_deref() {
            None | Some("") | Some("none") => SmtpTls::None,
            Some("starttls") => SmtpTls::StartTls,
            Some("tls") => SmtpTls::Tls,
            Some(_) => return Err("SMTP_TLS : none, starttls ou tls".into()),
        };

        Ok(Self {
            database_url: req("DATABASE_URL")?,
            nats_url: req("NATS_URL")?,
            bind_addr: get("BIND_ADDR").unwrap_or_else(|| "0.0.0.0:8080".into()),
            public_base_url: get("PUBLIC_BASE_URL")
                .unwrap_or_else(|| "http://localhost:8080".into())
                .trim_end_matches('/')
                .to_owned(),
            jwt_kid: req("IDENTITY_JWT_KID")?,
            jwt_private_key: req("IDENTITY_JWT_PRIVATE_KEY")?,
            jwt_public_keys: req("IDENTITY_JWT_PUBLIC_KEYS")?,
            cookie_secure: num(&get, "COOKIE_SECURE", true)?,
            smtp_host: req("SMTP_HOST")?,
            smtp_port: num(&get, "SMTP_PORT", 1025)?,
            smtp_tls,
            smtp_username: get("SMTP_USERNAME").filter(|v| !v.is_empty()),
            smtp_password: get("SMTP_PASSWORD").filter(|v| !v.is_empty()),
            smtp_from: get("SMTP_FROM")
                .unwrap_or_else(|| "Messagerie <no-reply@messagerie.local>".into()),
            username_min: num(&get, "USERNAME_MIN", 3)?,
            username_max: num(&get, "USERNAME_MAX", 15)?,
            password_min: num(&get, "PASSWORD_MIN", 4)?,
            password_max: num(&get, "PASSWORD_MAX", 15)?,
            access_token_ttl: secs("ACCESS_TOKEN_TTL_SECONDS", 900)?,
            refresh_token_ttl: secs("REFRESH_TOKEN_TTL_SECONDS", 30 * 24 * 3600)?,
            refresh_grace: secs("REFRESH_GRACE_SECONDS", 30)?,
            verify_link_ttl: secs("VERIFY_LINK_TTL_SECONDS", 24 * 3600)?,
            reset_link_ttl: secs("RESET_LINK_TTL_SECONDS", 15 * 60)?,
            change_password_link_ttl: secs("CHANGE_PASSWORD_LINK_TTL_SECONDS", 3600)?,
            change_email_link_ttl: secs("CHANGE_EMAIL_LINK_TTL_SECONDS", 3600)?,
            unverified_purge_after: secs("UNVERIFIED_ACCOUNT_PURGE_AFTER_SECONDS", 7 * 24 * 3600)?,
            avatar_max_bytes: num(&get, "AVATAR_MAX_BYTES", 2_097_152)?,
            avatar_types: get("AVATAR_TYPES")
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| "image/jpeg,image/png".into())
                .split(',')
                .map(|t| t.trim().to_owned())
                .filter(|t| !t.is_empty())
                .collect(),
            media_upload_ticket_ttl: secs("MEDIA_UPLOAD_TICKET_TTL_SECONDS", 5 * 60)?,
            media_read_ticket_ttl: secs("MEDIA_READ_TICKET_TTL_SECONDS", 15 * 60)?,
            export_deadline: secs("EXPORT_DEADLINE_SECONDS", 72 * 3600)?,
            export_file_retention: secs("EXPORT_FILE_RETENTION_SECONDS", 7 * 24 * 3600)?,
            export_worker_interval: secs("EXPORT_WORKER_INTERVAL_SECONDS", 15 * 60)?,
            export_parts: get("EXPORT_PARTS")
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| "identity.account,identity.sessions,media.files,core.friendships,core.blocks,core.messages".into())
                .split(',')
                .map(|t| t.trim().to_owned())
                .filter(|t| !t.is_empty())
                .collect(),
            login_per_identifier: (
                num(&get, "RATE_LOGIN_PER_IDENTIFIER_COUNT", 5)?,
                secs("RATE_LOGIN_PER_IDENTIFIER_WINDOW_SECONDS", 15 * 60)?,
            ),
            login_per_ip: (
                num(&get, "RATE_LOGIN_PER_IP_COUNT", 20)?,
                secs("RATE_LOGIN_PER_IP_WINDOW_SECONDS", 15 * 60)?,
            ),
            email_per_address: (
                num(&get, "RATE_EMAIL_PER_ADDRESS_COUNT", 3)?,
                secs("RATE_EMAIL_PER_ADDRESS_WINDOW_SECONDS", 3600)?,
            ),
            email_max_attempts: num(&get, "OUTBOUND_EMAIL_MAX_ATTEMPTS", 5)?,
            email_retry_base: secs("OUTBOUND_EMAIL_RETRY_BASE_SECONDS", 30)?,
            email_poll_interval: secs("OUTBOUND_EMAIL_POLL_INTERVAL_SECONDS", 2)?,
            email_sent_retention: secs("OUTBOUND_EMAIL_SENT_RETENTION_SECONDS", 7 * 24 * 3600)?,
            purge_interval: secs("PURGE_INTERVAL_SECONDS", 3600)?,
            outbox_poll_interval: secs("OUTBOX_POLL_INTERVAL_SECONDS", 5)?,
            outbox_published_retention: secs("OUTBOX_PUBLISHED_RETENTION_SECONDS", 7 * 24 * 3600)?,
        })
    }
}
