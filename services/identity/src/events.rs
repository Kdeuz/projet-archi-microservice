//! Effets de `identity` sur les événements du bus (consommateur durable `identity`).

use common::{
    consumer::{Envelope, EventHandler},
    outbox::{self, BoxError},
};
use serde::Deserialize;
use serde_json::json;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

/// Gestionnaire du consommateur `identity`.
pub struct Handler;

#[derive(Deserialize)]
struct FileStored {
    file_id: Uuid,
    owner_id: Uuid,
    purpose: String,
}

impl EventHandler for Handler {
    async fn handle(&self, tx: &mut PgConnection, envelope: &Envelope) -> Result<(), BoxError> {
        match envelope.kind.as_str() {
            "media.file.stored" => file_stored(tx, envelope).await,
            // Sujets d'export et de suppression : stories 1.9 et 1.10. Accusés sans effet.
            _ => Ok(()),
        }
    }
}

/// `media.file.stored` de but `avatar` : pose le nouvel avatar d'un compte actif. Sinon (compte
/// absent ou non actif), le fichier est libéré.
async fn file_stored(tx: &mut PgConnection, envelope: &Envelope) -> Result<(), BoxError> {
    let stored: FileStored = serde_json::from_value(envelope.data.clone())?;
    if stored.purpose != "avatar" {
        return Ok(());
    }
    let account = sqlx::query(
        "SELECT username, avatar_file_id FROM users WHERE id = $1 AND status = 'active' FOR UPDATE",
    )
    .bind(stored.owner_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(account) = account else {
        outbox::write(
            tx,
            "identity.file.released",
            json!({ "file_id": stored.file_id }),
        )
        .await?;
        return Ok(());
    };
    let previous: Option<Uuid> = account.get("avatar_file_id");
    sqlx::query("UPDATE users SET avatar_file_id = $2 WHERE id = $1")
        .bind(stored.owner_id)
        .bind(stored.file_id)
        .execute(&mut *tx)
        .await?;
    outbox::write(
        tx,
        "identity.profile.updated",
        json!({
            "user_id": stored.owner_id,
            "username": account.get::<String, _>("username"),
            "avatar_file_id": stored.file_id,
        }),
    )
    .await?;
    if let Some(old) = previous.filter(|old| *old != stored.file_id) {
        outbox::write(tx, "identity.file.released", json!({ "file_id": old })).await?;
    }
    Ok(())
}
