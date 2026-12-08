//! Écriture des lignes d'outbox. Le relais qui les publie est la story 3.

use serde_json::Value;
use sqlx::PgConnection;
use uuid::Uuid;

/// `payload` est le champ `data` de l'enveloppe ; il s'écrit dans la transaction de l'action.
pub async fn write(
    conn: &mut PgConnection,
    subject: &str,
    payload: Value,
) -> Result<(), sqlx::Error> {
    sqlx::query("INSERT INTO outbox_events (id, subject, payload) VALUES ($1, $2, $3)")
        .bind(Uuid::now_v7())
        .bind(subject)
        .bind(payload)
        .execute(conn)
        .await?;
    Ok(())
}
