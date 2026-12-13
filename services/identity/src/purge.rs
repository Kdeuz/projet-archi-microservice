//! Purge horaire : comptes jamais vérifiés, e-mails envoyés anciens.

use std::sync::Arc;

use sqlx::PgPool;

use crate::{config::Config, limits::Limiters};

/// Supprime les comptes `unverified` trop vieux (leurs jetons et e-mails partent en cascade)
/// et les lignes `outbound_emails` envoyées depuis plus que la rétention.
/// Retourne le nombre de comptes supprimés.
pub async fn purge_once(pool: &PgPool, config: &Config) -> Result<u64, sqlx::Error> {
    let users = sqlx::query(
        "DELETE FROM users WHERE status = 'unverified' \
         AND created_at < now() - make_interval(secs => $1)",
    )
    .bind(config.unverified_purge_after.as_secs_f64())
    .execute(pool)
    .await?
    .rows_affected();
    sqlx::query(
        "DELETE FROM outbound_emails WHERE sent_at IS NOT NULL \
         AND sent_at < now() - make_interval(secs => $1)",
    )
    .bind(config.email_sent_retention.as_secs_f64())
    .execute(pool)
    .await?;
    Ok(users)
}

pub async fn run_worker(pool: PgPool, config: Arc<Config>, limiters: Arc<Limiters>) {
    loop {
        match purge_once(&pool, &config).await {
            Ok(0) => {}
            Ok(n) => tracing::info!(accounts = n, "comptes non vérifiés purgés"),
            Err(error) => tracing::error!(%error, "purge"),
        }
        limiters.sweep();
        tokio::time::sleep(config.purge_interval).await;
    }
}
