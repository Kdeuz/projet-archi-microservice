//! File d'e-mails en base et travailleur SMTP (AD-23).

use std::time::Duration;

use lettre::{
    AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor, message::header::ContentType,
    transport::smtp::authentication::Credentials,
};
use serde_json::{Value, json};
use sqlx::{PgConnection, PgPool, Row};
use uuid::Uuid;

use crate::config::{Config, SmtpTls};

pub type Mailer = AsyncSmtpTransport<Tokio1Executor>;

pub fn build_mailer(config: &Config) -> Result<Mailer, String> {
    let builder = match config.smtp_tls {
        SmtpTls::None => Mailer::builder_dangerous(&config.smtp_host),
        SmtpTls::StartTls => {
            Mailer::starttls_relay(&config.smtp_host).map_err(|e| e.to_string())?
        }
        SmtpTls::Tls => Mailer::relay(&config.smtp_host).map_err(|e| e.to_string())?,
    };
    let builder = builder.port(config.smtp_port);
    let builder = match (&config.smtp_username, &config.smtp_password) {
        (Some(u), Some(p)) => builder.credentials(Credentials::new(u.clone(), p.clone())),
        _ => builder,
    };
    Ok(builder.build())
}

/// Écrit un e-mail dans la file, dans la transaction de l'action (AD-23).
pub async fn enqueue(
    conn: &mut PgConnection,
    user_id: Option<Uuid>,
    to_address: &str,
    template: &str,
    params: Value,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO outbound_emails (id, user_id, to_address, template, params) \
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(Uuid::now_v7())
    .bind(user_id)
    .bind(to_address)
    .bind(template)
    .bind(params)
    .execute(conn)
    .await?;
    Ok(())
}

/// Sujet et corps d'un gabarit. `None` : gabarit inconnu.
pub fn render(template: &str, params: &Value, public_base_url: &str) -> Option<(String, String)> {
    match template {
        "verify_email" => {
            let token = params.get("token")?.as_str()?;
            let username = params.get("username").and_then(Value::as_str).unwrap_or("");
            Some((
                "Confirmez votre adresse e-mail".into(),
                format!(
                    "Bonjour {username},\n\nPour activer votre compte, ouvrez ce lien (valable 24 heures) :\n\
                     {public_base_url}/verify-email?token={token}\n\n\
                     Si vous n'êtes pas à l'origine de cette inscription, ignorez ce message.\n"
                ),
            ))
        }
        "account_exists_notice" => Some((
            "Un compte existe déjà pour cette adresse".into(),
            format!(
                "Bonjour,\n\nQuelqu'un a tenté de créer un compte avec cette adresse, qui en a déjà un.\n\
                 Connectez-vous ici : {public_base_url}/login\n\n\
                 Si ce n'était pas vous, ignorez ce message.\n"
            ),
        )),
        "reset_password" => {
            let token = params.get("token")?.as_str()?;
            Some((
                "Réinitialisez votre mot de passe".into(),
                format!(
                    "Bonjour,\n\nPour choisir un nouveau mot de passe, ouvrez ce lien (valable 15 minutes) :\n\
                     {public_base_url}/reset-password?token={token}\n\n\
                     Si vous n'êtes pas à l'origine de cette demande, ignorez ce message.\n"
                ),
            ))
        }
        "change_password" => {
            let token = params.get("token")?.as_str()?;
            Some((
                "Changez votre mot de passe".into(),
                format!(
                    "Bonjour,\n\nPour changer votre mot de passe, ouvrez ce lien (valable 1 heure) :\n\
                     {public_base_url}/change-password?token={token}\n\n\
                     Si vous n'êtes pas à l'origine de cette demande, ignorez ce message.\n"
                ),
            ))
        }
        "change_email" => {
            let token = params.get("token")?.as_str()?;
            Some((
                "Confirmez votre nouvelle adresse e-mail".into(),
                format!(
                    "Bonjour,\n\nPour confirmer cette adresse comme nouvelle adresse de votre compte, ouvrez ce lien (valable 1 heure) :\n\
                     {public_base_url}/confirm-email?token={token}\n\n\
                     Si vous n'êtes pas à l'origine de cette demande, ignorez ce message.\n"
                ),
            ))
        }
        "email_changed_notice" => Some((
            "L'adresse e-mail de votre compte a changé".into(),
            "Bonjour,\n\nL'adresse e-mail de votre compte vient d'être remplacée par une autre.\n\
             Si ce n'était pas vous, réinitialisez votre mot de passe sans attendre.\n"
                .into(),
        )),
        "export_ready" => Some((
            "Votre export de données est prêt".into(),
            format!(
                "Bonjour,\n\nL'export de vos données est prêt. Téléchargez-le depuis cette page \
                 (valable 7 jours) :\n{public_base_url}/settings/exports\n"
            ),
        )),
        _ => None,
    }
}

/// Délai avant la reprise numéro `attempts` (croissant, exponentiel).
pub fn retry_delay(base: Duration, attempts: i32) -> Duration {
    base * 2u32.saturating_pow(attempts.clamp(1, 20) as u32 - 1)
}

async fn deliver(
    mailer: &Mailer,
    config: &Config,
    to: &str,
    template: &str,
    params: &Value,
) -> Result<(), String> {
    let (subject, body) =
        render(template, params, &config.public_base_url).ok_or("gabarit inconnu")?;
    let message = Message::builder()
        .from(
            config
                .smtp_from
                .parse()
                .map_err(|e| format!("SMTP_FROM : {e}"))?,
        )
        .to(to.parse().map_err(|e| format!("destinataire : {e}"))?)
        .subject(subject)
        .header(ContentType::TEXT_PLAIN)
        .body(body)
        .map_err(|e| e.to_string())?;
    mailer
        .send(message)
        .await
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Envoie les e-mails échus. Retourne le nombre d'envois réussis.
/// `FOR UPDATE SKIP LOCKED` : deux passes ne prennent jamais la même ligne.
pub async fn send_pending(
    pool: &PgPool,
    mailer: &Mailer,
    config: &Config,
) -> Result<usize, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let rows = sqlx::query(
        "SELECT id, to_address, template, params, attempts FROM outbound_emails \
         WHERE sent_at IS NULL AND attempts < $1 AND next_attempt_at <= now() \
         ORDER BY next_attempt_at LIMIT 10 FOR UPDATE SKIP LOCKED",
    )
    .bind(config.email_max_attempts)
    .fetch_all(&mut *tx)
    .await?;

    let mut sent = 0;
    for row in rows {
        let id: Uuid = row.get("id");
        let to: String = row.get("to_address");
        let template: String = row.get("template");
        let params: Value = row.get("params");
        let attempts: i32 = row.get("attempts");
        match deliver(mailer, config, &to, &template, &params).await {
            Ok(()) => {
                // Le jeton en clair quitte la base dès l'envoi.
                sqlx::query(
                    "UPDATE outbound_emails SET sent_at = now(), params = $2 WHERE id = $1",
                )
                .bind(id)
                .bind(json!({}))
                .execute(&mut *tx)
                .await?;
                sent += 1;
            }
            Err(error) => {
                let attempts = attempts + 1;
                let delay = retry_delay(config.email_retry_base, attempts);
                if attempts >= config.email_max_attempts {
                    tracing::error!(email_id = %id, %template, %error, "e-mail abandonné après {attempts} essais");
                } else {
                    tracing::warn!(email_id = %id, %template, %error, attempts, "envoi d'e-mail échoué");
                }
                sqlx::query(
                    "UPDATE outbound_emails SET attempts = $2, \
                     next_attempt_at = now() + make_interval(secs => $3), \
                     params = CASE WHEN $4 THEN '{}'::jsonb ELSE params END WHERE id = $1",
                )
                .bind(id)
                .bind(attempts)
                .bind(delay.as_secs_f64())
                // Abandon : le jeton en clair quitte la base (AD-22).
                .bind(attempts >= config.email_max_attempts)
                .execute(&mut *tx)
                .await?;
            }
        }
    }
    tx.commit().await?;
    Ok(sent)
}

/// Boucle du travailleur d'e-mails.
pub async fn run_worker(pool: PgPool, mailer: Mailer, config: std::sync::Arc<Config>) {
    loop {
        if let Err(error) = send_pending(&pool, &mailer, &config).await {
            tracing::error!(%error, "travailleur d'e-mails");
        }
        tokio::time::sleep(config.email_poll_interval).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retry_delay_grows() {
        let base = Duration::from_secs(30);
        assert_eq!(retry_delay(base, 1), Duration::from_secs(30));
        assert_eq!(retry_delay(base, 2), Duration::from_secs(60));
        assert_eq!(retry_delay(base, 4), Duration::from_secs(240));
    }

    fn body_has_path(template: &str, path: &str) -> bool {
        render(template, &json!({"token": "abc"}), "http://x")
            .is_some_and(|(_, body)| body.contains(&format!("http://x{path}")))
    }

    #[test]
    fn renders_the_two_templates() {
        let (_, body) = render(
            "verify_email",
            &json!({"token": "abc", "username": "bob"}),
            "http://x",
        )
        .unwrap();
        assert!(body.contains("http://x/verify-email?token=abc"));
        assert!(render("account_exists_notice", &json!({}), "http://x").is_some());
        for template in ["reset_password", "change_password", "change_email"] {
            let (_, body) = render(template, &json!({"token": "abc"}), "http://x").unwrap();
            assert!(body.contains("token=abc"), "{template}");
        }
        assert!(body_has_path("reset_password", "/reset-password?token=abc"));
        assert!(body_has_path(
            "change_password",
            "/change-password?token=abc"
        ));
        assert!(body_has_path("change_email", "/confirm-email?token=abc"));
        assert!(render("email_changed_notice", &json!({}), "http://x").is_some());
        let (_, body) = render("export_ready", &json!({}), "http://x").unwrap();
        assert!(body.contains("http://x/settings/exports"));
        assert!(render("inconnu", &json!({}), "http://x").is_none());
    }
}
