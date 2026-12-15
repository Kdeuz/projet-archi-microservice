//! Anonymisation d'un compte supprimé (AD-34, AD-39, INV-7, INV-8) : une transaction ; les trames
//! partent après le commit.

use common::{consumer::Envelope, outbox::BoxError};

use crate::{audit, delivery::Deliveries, members::remove_member};
use serde::Deserialize;
use sqlx::PgConnection;
use uuid::Uuid;

#[derive(Deserialize)]
struct UserDeleted {
    user_id: Uuid,
}

/// `identity.user.deleted`. Les espaces du compte sont verrouillés `FOR UPDATE` par `id`
/// croissant, puis sa copie de profil (AD-39) : une écriture du compte déjà commitée est
/// couverte, une écriture concurrente attend puis trouve `deleted_at`. Le compte quitte chaque
/// groupe ou serveur (succession, espace vide), ses bannissements, signalements et décisions
/// d'alerte disparaissent (`decided_by` passe à `NULL`), ses liens perdent leur créateur, son id
/// disparaît de `audit_log` au profit d'un pseudonyme tiré ici et jamais gardé.
/// Rejoué : aucune ligne, aucune trame.
pub async fn anonymize(tx: &mut PgConnection, envelope: &Envelope) -> Result<Deliveries, BoxError> {
    let UserDeleted { user_id } = serde_json::from_value(envelope.data.clone())?;
    let spaces: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM spaces WHERE id IN (SELECT space_id FROM members WHERE user_id = $1) \
         ORDER BY id FOR UPDATE",
    )
    .bind(user_id)
    .fetch_all(&mut *tx)
    .await?;
    sqlx::query("INSERT INTO profile_copies (user_id) VALUES ($1) ON CONFLICT DO NOTHING")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("SELECT user_id FROM profile_copies WHERE user_id = $1 FOR UPDATE")
        .bind(user_id)
        .fetch_one(&mut *tx)
        .await?;
    // Un ajout du compte dans un autre espace, commité entre la lecture des espaces et ce verrou,
    // a échappé au verrouillage. Ne jamais verrouiller cet espace ici, après coup : interblocage
    // avec un envoi qui tient l'espace en `FOR SHARE`. On échoue : rollback, le consommateur
    // redélivre et la lecture suivante voit l'espace.
    let now: Vec<Uuid> = sqlx::query_scalar("SELECT space_id FROM members WHERE user_id = $1")
        .bind(user_id)
        .fetch_all(&mut *tx)
        .await?;
    if now.iter().any(|id| !spaces.contains(id)) {
        return Err("espace ajouté pendant la suppression du compte".into());
    }
    for sql in [
        "DELETE FROM friendships WHERE user_low = $1 OR user_high = $1",
        "DELETE FROM blocks WHERE blocker_id = $1 OR blocked_id = $1",
        "DELETE FROM read_markers WHERE user_id = $1",
        "DELETE FROM latency_samples WHERE recipient_id = $1",
        "DELETE FROM bans WHERE user_id = $1",
        "DELETE FROM alert_reports WHERE reporter_id = $1",
        "UPDATE moderation_alerts SET decided_by = NULL WHERE decided_by = $1",
        "UPDATE messages SET author_id = NULL WHERE author_id = $1",
        "UPDATE invites SET creator_id = NULL WHERE creator_id = $1",
        "UPDATE dm_pairs SET user_low = NULL WHERE user_low = $1",
        "UPDATE dm_pairs SET user_high = NULL WHERE user_high = $1",
        "UPDATE profile_copies SET username = NULL, avatar_file_id = NULL, \
             deleted_at = COALESCE(deleted_at, now()) WHERE user_id = $1",
    ] {
        sqlx::query(sql).bind(user_id).execute(&mut *tx).await?;
    }
    let mut deliveries = Deliveries::default();
    for space_id in spaces {
        remove_member(&mut *tx, space_id, user_id, None, &mut deliveries)
            .await
            .map_err(|p| format!("{p:?}"))?;
    }
    // UUID v4 tiré par PostgreSQL : local à ce traitement, jamais stocké ni journalisé.
    let pseudonym: Uuid = sqlx::query_scalar("SELECT gen_random_uuid()")
        .fetch_one(&mut *tx)
        .await?;
    audit::pseudonymize(&mut *tx, user_id, pseudonym)
        .await
        .map_err(|p| format!("{p:?}"))?;
    Ok(deliveries)
}
