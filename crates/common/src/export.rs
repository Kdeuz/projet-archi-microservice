//! Export de données (AD-28) : seau Object Store `export-parts`, nom des parts, écriture CSV.

use std::time::Duration;

use async_nats::jetstream::{
    self,
    object_store::{Config as BucketConfig, DeleteErrorKind, ObjectStore},
};

use crate::outbox::BoxError;

pub const BUCKET: &str = "export-parts";
const MAX_AGE: Duration = Duration::from_secs(72 * 3600);

/// `<export_id>/<part>.csv` (`contract.yaml`, `jetstream.object_store`).
pub fn object_name(export_id: impl std::fmt::Display, part: &str) -> String {
    format!("{export_id}/{part}.csv")
}

/// Ouvre le seau `export-parts`, le crée (âge maximal 72 h) s'il manque. Deux services qui
/// démarrent ensemble : le perdant de la course relit le seau créé par l'autre.
pub async fn ensure_bucket(js: &jetstream::Context) -> Result<ObjectStore, BoxError> {
    if let Ok(store) = js.get_object_store(BUCKET).await {
        return Ok(store);
    }
    match js
        .create_object_store(BucketConfig {
            bucket: BUCKET.to_owned(),
            max_age: MAX_AGE,
            ..Default::default()
        })
        .await
    {
        Ok(store) => Ok(store),
        Err(error) => match js.get_object_store(BUCKET).await {
            Ok(store) => Ok(store),
            Err(_) => Err(error.into()),
        },
    }
}

/// Écrit (ou réécrit) un objet : même nom, même contenu.
pub async fn put_part(store: &ObjectStore, name: &str, bytes: &[u8]) -> Result<(), BoxError> {
    let mut reader = bytes;
    store.put(name, &mut reader).await?;
    Ok(())
}

/// Efface des objets du seau ; objet absent = succès, tous les noms sont tentés, première autre erreur rendue (effet
/// rejouable, ADR-0005).
pub async fn delete_objects(store: &ObjectStore, names: &[String]) -> Result<(), BoxError> {
    let mut first: Option<BoxError> = None;
    for name in names {
        match store.delete(name.as_str()).await {
            Ok(()) => {}
            Err(error) if error.kind() == DeleteErrorKind::NotFound => {}
            Err(error) => {
                first.get_or_insert(format!("effacement de {name} : {error}").into());
            }
        }
    }
    first.map_or(Ok(()), Err)
}

/// Efface les objets d'un export du seau ; un échec est journalisé, pas propagé.
pub async fn delete_parts(
    store: &ObjectStore,
    export_id: impl std::fmt::Display,
    parts: &[String],
) {
    let names: Vec<String> = parts.iter().map(|p| object_name(&export_id, p)).collect();
    if let Err(error) = delete_objects(store, &names).await {
        tracing::warn!(%error, "effacement d'une part d'export");
    }
}

/// Lit un objet en entier.
pub async fn read_part(store: &ObjectStore, name: &str) -> Result<Vec<u8>, BoxError> {
    use tokio::io::AsyncReadExt;
    let mut object = store.get(name).await?;
    let mut bytes = Vec::new();
    object.read_to_end(&mut bytes).await?;
    Ok(bytes)
}

/// Un CSV : une ligne d'en-têtes puis les lignes.
pub fn csv(headers: &[&str], rows: &[Vec<String>]) -> Result<Vec<u8>, BoxError> {
    let mut writer = ::csv::Writer::from_writer(Vec::new());
    writer.write_record(headers)?;
    for row in rows {
        writer.write_record(row)?;
    }
    Ok(writer.into_inner().map_err(|e| e.to_string())?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_quotes() {
        assert_eq!(object_name("e1", "media.files"), "e1/media.files.csv");
        let bytes = csv(&["a", "b"], &[vec!["x,y".into(), "z".into()]]).unwrap();
        assert_eq!(String::from_utf8(bytes).unwrap(), "a,b\n\"x,y\",z\n");
    }
}
