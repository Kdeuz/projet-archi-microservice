//! Effets de `identity` sur les événements du bus (consommateur durable `identity`).

use async_nats::jetstream::object_store::ObjectStore;
use common::{
    consumer::{Envelope, EventHandler},
    export,
    outbox::{self, BoxError},
};
use serde::Deserialize;
use serde_json::json;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::{exports, mail};

/// Gestionnaire du consommateur `identity`. `parts` : les parts attendues d'un export
/// (`EXPORT_PARTS`) ; `store` : le seau `export-parts`.
pub struct Handler {
    pub store: ObjectStore,
    pub parts: Vec<String>,
}

#[derive(Deserialize)]
struct PartReady {
    export_id: Uuid,
    part: String,
    object_name: String,
}

#[derive(Deserialize)]
struct FileStored {
    file_id: Uuid,
    owner_id: Uuid,
    purpose: String,
    export_id: Option<Uuid>,
}

impl EventHandler for Handler {
    async fn handle(&self, tx: &mut PgConnection, envelope: &Envelope) -> Result<(), BoxError> {
        match envelope.kind.as_str() {
            "media.file.stored" => file_stored(tx, envelope).await,
            "media.export.part_ready" => {
                let ready: PartReady = serde_json::from_value(envelope.data.clone())?;
                exports::record_part(
                    tx,
                    ready.export_id,
                    &ready.part,
                    &ready.object_name,
                    &self.parts,
                )
                .await?;
                Ok(())
            }
            // Suppression de compte : story 1.10. Accusé sans effet.
            _ => Ok(()),
        }
    }

    /// Un ZIP stocké : efface les objets de l'export du seau ; objet absent, aucun échec.
    async fn after_commit(&self, envelope: &Envelope) {
        if envelope.kind != "media.file.stored" {
            return;
        }
        let Ok(stored) = serde_json::from_value::<FileStored>(envelope.data.clone()) else {
            return;
        };
        if stored.purpose != "export" {
            return;
        }
        let Some(export_id) = stored.export_id else {
            return;
        };
        for part in &self.parts {
            let name = export::object_name(export_id, part);
            if let Err(error) = self.store.delete(name.as_str()).await {
                tracing::warn!(%error, %name, "effacement d'une part d'export");
            }
        }
    }
}

/// `media.file.stored` de but `avatar` : pose le nouvel avatar d'un compte actif. Sinon (compte
/// absent ou non actif), le fichier est libéré.
async fn file_stored(tx: &mut PgConnection, envelope: &Envelope) -> Result<(), BoxError> {
    let stored: FileStored = serde_json::from_value(envelope.data.clone())?;
    match stored.purpose.as_str() {
        "avatar" => {}
        "export" => return export_stored(tx, &stored).await,
        _ => return Ok(()),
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

/// `media.file.stored` de but `export` : l'export `assembling` passe `ready` avec son fichier et
/// l'e-mail `export_ready` part au compte actif. Export absent ou autre état : le ZIP est libéré.
async fn export_stored(tx: &mut PgConnection, stored: &FileStored) -> Result<(), BoxError> {
    let ready_user: Option<Uuid> = match stored.export_id {
        Some(export_id) => {
            sqlx::query_scalar(
                "UPDATE exports SET status = 'ready', file_id = $2, ready_at = now() \
                 WHERE id = $1 AND status = 'assembling' RETURNING user_id",
            )
            .bind(export_id)
            .bind(stored.file_id)
            .fetch_optional(&mut *tx)
            .await?
        }
        None => None,
    };
    let Some(user_id) = ready_user else {
        outbox::write(
            tx,
            "identity.file.released",
            json!({ "file_id": stored.file_id }),
        )
        .await?;
        return Ok(());
    };
    let email: Option<String> =
        sqlx::query_scalar("SELECT email FROM users WHERE id = $1 AND status = 'active'")
            .bind(user_id)
            .fetch_optional(&mut *tx)
            .await?
            .flatten();
    if let Some(email) = email {
        mail::enqueue(tx, Some(user_id), &email, "export_ready", json!({})).await?;
    }
    Ok(())
}
