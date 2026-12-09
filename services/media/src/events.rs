//! Effets de `media` sur les événements du bus (consommateur durable `media`).

use std::path::PathBuf;

use common::{
    consumer::{Envelope, EventHandler},
    outbox::BoxError,
};
use serde::Deserialize;
use sqlx::PgConnection;
use uuid::Uuid;

/// Gestionnaire du consommateur `media`.
pub struct Handler {
    pub files_dir: PathBuf,
}

#[derive(Deserialize)]
struct FileReleased {
    file_id: Uuid,
}

impl EventHandler for Handler {
    async fn handle(&self, tx: &mut PgConnection, envelope: &Envelope) -> Result<(), BoxError> {
        if envelope.kind == "identity.file.released" {
            let released: FileReleased = serde_json::from_value(envelope.data.clone())?;
            sqlx::query("DELETE FROM files WHERE id = $1 RETURNING id")
                .bind(released.file_id)
                .fetch_optional(&mut *tx)
                .await?;
        }
        // `identity.user.deleted` (story 1.10) et les sujets d'export (story 1.9) : sans effet ici.
        Ok(())
    }

    /// Efface le fichier du volume après le commit ; fichier déjà absent : aucun échec.
    async fn after_commit(&self, envelope: &Envelope) {
        if envelope.kind != "identity.file.released" {
            return;
        }
        let Ok(released) = serde_json::from_value::<FileReleased>(envelope.data.clone()) else {
            return;
        };
        if let Err(error) =
            tokio::fs::remove_file(self.files_dir.join(released.file_id.to_string())).await
            && error.kind() != std::io::ErrorKind::NotFound
        {
            tracing::error!(%error, file_id = %released.file_id, "effacement du fichier");
        }
    }
}
