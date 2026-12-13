//! Effets de `media` sur les événements du bus (consommateur durable `media`).

use std::{io::Write, path::PathBuf};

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

/// Part de `media` dans un export (`contract.yaml`, `export_parts`).
const PART_FILES: &str = "media.files";

/// Gestionnaire du consommateur `media`.
pub struct Handler {
    pub files_dir: PathBuf,
    pub store: ObjectStore,
}

#[derive(Deserialize)]
struct ExportRequested {
    export_id: Uuid,
    user_id: Uuid,
}

#[derive(Deserialize)]
struct PartRef {
    part: String,
    object_name: String,
}

#[derive(Deserialize)]
struct PartsReady {
    export_id: Uuid,
    user_id: Uuid,
    parts: Vec<PartRef>,
}

#[derive(Deserialize)]
struct UserDeleted {
    user_id: Uuid,
}

#[derive(Deserialize)]
struct FileReleased {
    file_id: Uuid,
}

#[derive(Deserialize)]
struct CoreFileReleased {
    file_id: Uuid,
    owner_id: Uuid,
}

impl EventHandler for Handler {
    /// Fichiers à effacer du volume après le commit.
    type Done = Vec<Uuid>;

    async fn handle(
        &self,
        tx: &mut PgConnection,
        envelope: &Envelope,
    ) -> Result<Vec<Uuid>, BoxError> {
        match envelope.kind.as_str() {
            "identity.file.released" => {
                let released: FileReleased = serde_json::from_value(envelope.data.clone())?;
                sqlx::query("DELETE FROM files WHERE id = $1 RETURNING id")
                    .bind(released.file_id)
                    .fetch_optional(&mut *tx)
                    .await?;
                Ok(vec![released.file_id])
            }
            "core.file.released" => {
                let released: CoreFileReleased = serde_json::from_value(envelope.data.clone())?;
                let ids = sqlx::query_scalar(
                    "DELETE FROM files WHERE id = $1 AND owner_id = $2 \
                     AND purpose IN ('space_icon', 'space_background') RETURNING id",
                )
                .bind(released.file_id)
                .bind(released.owner_id)
                .fetch_all(&mut *tx)
                .await?;
                Ok(ids)
            }
            "identity.user.deleted" => {
                let deleted: UserDeleted = serde_json::from_value(envelope.data.clone())?;
                let ids = sqlx::query_scalar("DELETE FROM files WHERE owner_id = $1 RETURNING id")
                    .bind(deleted.user_id)
                    .fetch_all(&mut *tx)
                    .await?;
                Ok(ids)
            }
            "identity.export.requested" => {
                self.export_requested(tx, envelope).await?;
                Ok(Vec::new())
            }
            "identity.export.parts_ready" => {
                self.parts_ready(tx, envelope).await?;
                Ok(Vec::new())
            }
            _ => Ok(Vec::new()),
        }
    }

    /// Efface les fichiers du volume après le commit ; fichier déjà absent : aucun échec.
    async fn after_commit(&self, file_ids: Vec<Uuid>) -> Result<(), BoxError> {
        let mut first: Option<BoxError> = None;
        for file_id in file_ids {
            if let Err(error) =
                tokio::fs::remove_file(self.files_dir.join(file_id.to_string())).await
                && error.kind() != std::io::ErrorKind::NotFound
            {
                first.get_or_insert(format!("effacement du fichier {file_id} : {error}").into());
            }
        }
        first.map_or(Ok(()), Err)
    }
}

impl Handler {
    /// Écrit la part `media.files` (seules les lignes du titulaire) puis `media.export.part_ready`.
    /// Rejoué : même objet, `part_ready` republié.
    async fn export_requested(
        &self,
        tx: &mut PgConnection,
        envelope: &Envelope,
    ) -> Result<(), BoxError> {
        let requested: ExportRequested = serde_json::from_value(envelope.data.clone())?;
        let rows = sqlx::query(
            "SELECT id, purpose, content_type, size_bytes, \
                    to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS created_at \
             FROM files WHERE owner_id = $1 ORDER BY created_at, id",
        )
        .bind(requested.user_id)
        .fetch_all(&mut *tx)
        .await?;
        let rows: Vec<Vec<String>> = rows
            .iter()
            .map(|r| {
                vec![
                    r.get::<Uuid, _>("id").to_string(),
                    r.get("purpose"),
                    r.get("content_type"),
                    r.get::<i64, _>("size_bytes").to_string(),
                    r.get("created_at"),
                ]
            })
            .collect();
        let bytes = export::csv(
            &["id", "purpose", "content_type", "size_bytes", "created_at"],
            &rows,
        )?;
        let name = export::object_name(requested.export_id, PART_FILES);
        export::put_part(&self.store, &name, &bytes).await?;
        outbox::write(
            tx,
            "media.export.part_ready",
            json!({
                "export_id": requested.export_id,
                "part": PART_FILES,
                "object_name": name,
            }),
        )
        .await?;
        Ok(())
    }

    /// Assemble le ZIP de l'export (AD-28). Un ZIP existe déjà pour cet `export_id` : rien.
    async fn parts_ready(
        &self,
        tx: &mut PgConnection,
        envelope: &Envelope,
    ) -> Result<(), BoxError> {
        let ready: PartsReady = serde_json::from_value(envelope.data.clone())?;
        let existing: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM files WHERE purpose = 'export' AND export_id = $1)",
        )
        .bind(ready.export_id)
        .fetch_one(&mut *tx)
        .await?;
        if existing {
            return Ok(());
        }

        let prefix = format!("{}/", ready.export_id);
        let mut entries = Vec::with_capacity(ready.parts.len());
        for part in &ready.parts {
            if part.part.contains('/')
                || part.part.contains("..")
                || !part.object_name.starts_with(&prefix)
            {
                return Err(format!("part invalide : {}", part.part).into());
            }
            let bytes = export::read_part(&self.store, &part.object_name).await?;
            entries.push((format!("{}.csv", part.part), bytes));
        }
        let zip = tokio::task::spawn_blocking(move || build_zip(entries)).await??;

        let file_id = Uuid::now_v7();
        tokio::fs::create_dir_all(&self.files_dir).await?;
        let path = self.files_dir.join(file_id.to_string());
        tokio::fs::write(&path, &zip).await?;
        let stored = store_zip(tx, &ready, file_id, zip.len() as i64).await;
        if let Err(error) = stored {
            let _ = tokio::fs::remove_file(&path).await;
            return Err(error);
        }
        Ok(())
    }
}

/// Ligne `files` de but `export`, puis `media.file.stored`, dans la transaction de l'événement.
/// Un second ZIP pour le même `export_id` échoue sur l'index unique : le message rejoué trouve la ligne.
async fn store_zip(
    tx: &mut PgConnection,
    ready: &PartsReady,
    file_id: Uuid,
    size: i64,
) -> Result<(), BoxError> {
    sqlx::query(
        "INSERT INTO files (id, owner_id, purpose, content_type, size_bytes, export_id) \
         VALUES ($1, $2, 'export', 'application/zip', $3, $4)",
    )
    .bind(file_id)
    .bind(ready.user_id)
    .bind(size)
    .bind(ready.export_id)
    .execute(&mut *tx)
    .await?;
    outbox::write(
        tx,
        "media.file.stored",
        json!({
            "file_id": file_id,
            "owner_id": ready.user_id,
            "purpose": "export",
            "ticket_id": null,
            "export_id": ready.export_id,
            "size_bytes": size,
        }),
    )
    .await?;
    Ok(())
}

/// ZIP en mémoire, une entrée par part, compressée en deflate.
fn build_zip(entries: Vec<(String, Vec<u8>)>) -> Result<Vec<u8>, BoxError> {
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (name, bytes) in entries {
        writer.start_file(name, options)?;
        writer.write_all(&bytes)?;
    }
    Ok(writer.finish()?.into_inner())
}
