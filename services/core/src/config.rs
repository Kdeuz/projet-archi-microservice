//! Configuration par variables d'environnement.

use std::time::Duration;

#[derive(Debug, Clone)]
pub struct Config {
    pub database_url: String,
    pub bind_addr: String,
    pub nats_url: String,
    /// `kid1=<clé publique brute en base64>,...` : vérifie les jetons d'accès.
    pub identity_jwt_public_keys: String,
    /// Clé privée Ed25519 des billets de média, PKCS#8 DER en base64.
    pub media_ticket_private_key: String,
    pub media_ticket_kid: String,
    pub media_upload_ticket_ttl: Duration,
    pub space_icon_max_bytes: u64,
    pub space_background_max_bytes: u64,
    pub outbox_poll_interval: Duration,
    pub outbox_published_retention: Duration,
    /// Attente de la réponse à `rpc.gateway.presence.query`.
    pub presence_query_timeout: Duration,
    /// Longueur maximale d'un message, en valeurs scalaires Unicode.
    pub message_max_chars: usize,
    /// Membres d'un groupe, administrateur compris.
    pub group_max_members: usize,
    /// Membres d'un serveur.
    pub server_max_members: usize,
    /// Serveurs auxquels un utilisateur appartient.
    pub server_max_per_user: usize,
    pub server_max_channels: usize,
    pub server_max_categories: usize,
    pub layout_name_max_chars: usize,
    /// Rôles d'un serveur.
    pub server_max_roles: usize,
    /// Longueur maximale du nom d'un rôle, en valeurs scalaires Unicode.
    pub role_name_max_chars: usize,
    /// Longueur maximale du nom d'un espace, en valeurs scalaires Unicode.
    pub space_name_max_chars: usize,
    /// Longueur maximale d'un pseudo de groupe, en valeurs scalaires Unicode.
    pub nickname_max_chars: usize,
    /// Emoji distincts d'un message.
    pub message_max_reactions: usize,
    /// Messages épinglés d'une conversation.
    pub conversation_max_pins: usize,
    /// Cibles de mention retenues (utilisateurs et rôles distincts) d'un message.
    pub message_max_mentions: usize,
    pub history_page_default: i64,
    pub history_page_max: i64,
    pub threads_page_default: i64,
    pub threads_page_max: i64,
    pub alerts_page_default: i64,
    pub alerts_page_max: i64,
    pub audit_log_page_default: i64,
    pub audit_log_page_max: i64,
    /// Plus de messages changés que cette borne : `/changes` répond `reset: true`.
    pub changes_reset_after: i64,
    pub latency_batch_max: usize,
    pub latency_batch_interval: Duration,
    pub latency_sample_retention: Duration,
    pub purge_interval: Duration,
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
            media_ticket_private_key: req("CORE_MEDIA_TICKET_PRIVATE_KEY")?,
            media_ticket_kid: get("CORE_MEDIA_TICKET_KID")
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| "core-1".into()),
            media_upload_ticket_ttl: Duration::from_secs(number(
                "MEDIA_UPLOAD_TICKET_TTL_SECONDS",
                300,
            )?),
            space_icon_max_bytes: number("SPACE_ICON_MAX_BYTES", 2_097_152)?,
            space_background_max_bytes: number("SPACE_BACKGROUND_MAX_BYTES", 5_242_880)?,
            outbox_poll_interval: Duration::from_secs(number("OUTBOX_POLL_INTERVAL_SECONDS", 5)?),
            outbox_published_retention: Duration::from_secs(number(
                "OUTBOX_PUBLISHED_RETENTION_SECONDS",
                7 * 24 * 3600,
            )?),
            presence_query_timeout: Duration::from_millis(number(
                "PRESENCE_QUERY_TIMEOUT_MS",
                500,
            )?),
            message_max_chars: number("MESSAGE_MAX_CHARS", 2000)? as usize,
            group_max_members: number("GROUP_MAX_MEMBERS", 10)? as usize,
            server_max_members: number("SERVER_MAX_MEMBERS", 1000)? as usize,
            server_max_per_user: number("SERVER_MAX_PER_USER", 100)? as usize,
            server_max_channels: number("SERVER_MAX_CHANNELS", 100)? as usize,
            server_max_categories: number("SERVER_MAX_CATEGORIES", 50)? as usize,
            layout_name_max_chars: number("LAYOUT_NAME_MAX_CHARS", 100)? as usize,
            server_max_roles: number("SERVER_MAX_ROLES", 50)? as usize,
            role_name_max_chars: number("ROLE_NAME_MAX_CHARS", 100)? as usize,
            space_name_max_chars: number("SPACE_NAME_MAX_CHARS", 100)? as usize,
            nickname_max_chars: number("NICKNAME_MAX_CHARS", 32)? as usize,
            message_max_reactions: number("MESSAGE_MAX_REACTIONS", 20)? as usize,
            conversation_max_pins: number("CONVERSATION_MAX_PINS", 50)? as usize,
            message_max_mentions: number("MESSAGE_MAX_MENTIONS", 20)? as usize,
            history_page_default: number("HISTORY_PAGE_DEFAULT", 50)? as i64,
            history_page_max: number("HISTORY_PAGE_MAX", 100)? as i64,
            threads_page_default: number("THREADS_PAGE_DEFAULT", 50)? as i64,
            threads_page_max: number("THREADS_PAGE_MAX", 100)? as i64,
            alerts_page_default: number("ALERTS_PAGE_DEFAULT", 50)? as i64,
            alerts_page_max: number("ALERTS_PAGE_MAX", 100)? as i64,
            audit_log_page_default: number("AUDIT_LOG_PAGE_DEFAULT", 50)? as i64,
            audit_log_page_max: number("AUDIT_LOG_PAGE_MAX", 100)? as i64,
            changes_reset_after: number("CHANGES_RESET_AFTER", 500)? as i64,
            latency_batch_max: number("LATENCY_BATCH_MAX", 50)? as usize,
            latency_batch_interval: Duration::from_secs(number(
                "LATENCY_BATCH_INTERVAL_SECONDS",
                60,
            )?),
            latency_sample_retention: Duration::from_secs(number(
                "LATENCY_SAMPLE_RETENTION_SECONDS",
                30 * 24 * 3600,
            )?),
            purge_interval: Duration::from_secs(number("PURGE_INTERVAL_SECONDS", 3600)?),
        })
    }
}
