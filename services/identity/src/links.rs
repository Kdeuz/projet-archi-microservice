//! Liens à usage unique envoyés par e-mail (AD-22) : 32 octets aléatoires, SHA-256 stocké,
//! consommation par un seul `UPDATE … WHERE used_at IS NULL AND expires_at > now() RETURNING`.

use std::time::Duration;

use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::security;

pub const VERIFY_EMAIL: &str = "verify_email";
pub const RESET_PASSWORD: &str = "reset_password";
pub const CHANGE_PASSWORD: &str = "change_password";
pub const CHANGE_EMAIL: &str = "change_email";

/// Lien consommé.
pub struct Link {
    pub user_id: Uuid,
    pub purpose: String,
    pub session_id: Option<Uuid>,
    pub new_email: Option<String>,
}

/// Crée un lien : invalide les liens non servis du même but et du même compte, écrit le jeton
/// dans la transaction de l'appelant. Retourne le jeton en clair, à mettre dans l'e-mail.
pub async fn issue(
    conn: &mut PgConnection,
    user_id: Uuid,
    purpose: &str,
    session_id: Option<Uuid>,
    new_email: Option<&str>,
    ttl: Duration,
) -> Result<String, sqlx::Error> {
    sqlx::query(
        "UPDATE email_tokens SET used_at = now() \
         WHERE user_id = $1 AND purpose = $2 AND used_at IS NULL",
    )
    .bind(user_id)
    .bind(purpose)
    .execute(&mut *conn)
    .await?;
    let (token, hash) = security::random_token();
    sqlx::query(
        "INSERT INTO email_tokens (id, user_id, session_id, purpose, token_hash, new_email, expires_at) \
         VALUES ($1, $2, $3, $4, $5, $6, now() + make_interval(secs => $7))",
    )
    .bind(Uuid::now_v7())
    .bind(user_id)
    .bind(session_id)
    .bind(purpose)
    .bind(hash)
    .bind(new_email)
    .bind(ttl.as_secs_f64())
    .execute(conn)
    .await?;
    Ok(token)
}

/// Marque comme servis tous les liens non servis d'un compte (après un nouveau mot de passe ou
/// une nouvelle adresse).
pub async fn revoke_all(conn: &mut PgConnection, user_id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE email_tokens SET used_at = now() WHERE user_id = $1 AND used_at IS NULL")
        .bind(user_id)
        .execute(conn)
        .await?;
    Ok(())
}

/// Consomme un lien d'un des buts admis. `None` : jeton mal formé, inconnu, servi, expiré,
/// remplacé ou d'un autre but.
pub async fn consume(
    conn: &mut PgConnection,
    token: &str,
    purposes: &[&str],
) -> Result<Option<Link>, sqlx::Error> {
    let Some(hash) = security::hash_presented_token(token) else {
        return Ok(None);
    };
    let purposes: Vec<String> = purposes.iter().map(|p| (*p).to_owned()).collect();
    let row = sqlx::query(
        "UPDATE email_tokens SET used_at = now() \
         WHERE token_hash = $1 AND purpose = ANY($2) AND used_at IS NULL AND expires_at > now() \
         RETURNING user_id, purpose, session_id, new_email",
    )
    .bind(hash)
    .bind(&purposes)
    .fetch_optional(conn)
    .await?;
    Ok(row.map(|r| Link {
        user_id: r.get("user_id"),
        purpose: r.get("purpose"),
        session_id: r.get("session_id"),
        new_email: r.get("new_email"),
    }))
}
