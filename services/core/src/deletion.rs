//! Anonymisation d'un compte supprimé (AD-34, INV-7) : une transaction, aucune trame.

use common::{consumer::Envelope, outbox::BoxError};
use serde::Deserialize;
use sqlx::PgConnection;
use uuid::Uuid;

#[derive(Deserialize)]
struct UserDeleted {
    user_id: Uuid,
}

/// `identity.user.deleted`. La copie du profil est verrouillée `FOR UPDATE` avant toute autre
/// étape : une écriture du compte déjà commitée est couverte, une écriture concurrente attend
/// puis trouve `deleted_at`. Rejoué : mêmes lignes, même état final.
pub async fn anonymize(tx: &mut PgConnection, envelope: &Envelope) -> Result<(), BoxError> {
    let UserDeleted { user_id } = serde_json::from_value(envelope.data.clone())?;
    sqlx::query("INSERT INTO profile_copies (user_id) VALUES ($1) ON CONFLICT DO NOTHING")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("SELECT user_id FROM profile_copies WHERE user_id = $1 FOR UPDATE")
        .bind(user_id)
        .fetch_one(&mut *tx)
        .await?;
    for sql in [
        "DELETE FROM friendships WHERE user_low = $1 OR user_high = $1",
        "DELETE FROM blocks WHERE blocker_id = $1 OR blocked_id = $1",
        "DELETE FROM read_markers WHERE user_id = $1",
        "DELETE FROM latency_samples WHERE recipient_id = $1",
        "UPDATE messages SET author_id = NULL WHERE author_id = $1",
        "UPDATE dm_pairs SET user_low = NULL WHERE user_low = $1",
        "UPDATE dm_pairs SET user_high = NULL WHERE user_high = $1",
        "UPDATE profile_copies SET username = NULL, avatar_file_id = NULL, \
             deleted_at = COALESCE(deleted_at, now()) WHERE user_id = $1",
    ] {
        sqlx::query(sql).bind(user_id).execute(&mut *tx).await?;
    }
    Ok(())
}
