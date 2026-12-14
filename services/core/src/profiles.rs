//! Copie des profils, alimentée par `identity.profile.updated` (AD-34).

use common::{Problem, ProblemCode, consumer::Envelope, outbox::BoxError};
use serde::Deserialize;
use sqlx::PgConnection;
use uuid::Uuid;

#[derive(Deserialize)]
struct ProfileUpdated {
    user_id: Uuid,
    username: String,
    avatar_file_id: Option<Uuid>,
}

/// `identity.profile.updated` : appliqué seulement s'il dépasse la copie et jamais après
/// `deleted_at`.
pub async fn apply_update(tx: &mut PgConnection, envelope: &Envelope) -> Result<(), BoxError> {
    let profile: ProfileUpdated = serde_json::from_value(envelope.data.clone())?;
    sqlx::query(
        "INSERT INTO profile_copies (user_id, username, avatar_file_id, source_occurred_at) \
         VALUES ($1, $2, $3, $4::timestamptz) \
         ON CONFLICT (user_id) DO UPDATE SET \
             username = EXCLUDED.username, \
             avatar_file_id = EXCLUDED.avatar_file_id, \
             source_occurred_at = EXCLUDED.source_occurred_at \
         WHERE profile_copies.deleted_at IS NULL \
           AND (profile_copies.source_occurred_at IS NULL \
                OR EXCLUDED.source_occurred_at > profile_copies.source_occurred_at)",
    )
    .bind(profile.user_id)
    .bind(&profile.username)
    .bind(profile.avatar_file_id)
    .bind(&envelope.occurred_at)
    .execute(&mut *tx)
    .await?;
    Ok(())
}

/// Verrou partagé sur la copie de l'acteur ; ligne absente : créée vide. Acteur supprimé : `403
/// dm_refused`. À prendre après le verrou de paire.
pub async fn lock_actor(tx: &mut PgConnection, user_id: Uuid) -> Result<(), Problem> {
    sqlx::query("INSERT INTO profile_copies (user_id) VALUES ($1) ON CONFLICT DO NOTHING")
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .map_err(Problem::internal)?;
    let deleted: bool = sqlx::query_scalar(
        "SELECT deleted_at IS NOT NULL FROM profile_copies WHERE user_id = $1 FOR SHARE",
    )
    .bind(user_id)
    .fetch_one(&mut *tx)
    .await
    .map_err(Problem::internal)?;
    if deleted {
        return Err(Problem::new(ProblemCode::DmRefused));
    }
    Ok(())
}

/// Verrou partagé sur la copie de la cible, sans erreur propre : attend la fin d'une
/// anonymisation en cours, le contrôle suivant lit alors l'état validé. À prendre après le verrou
/// de paire et `lock_actor`, avant le contrôle de la cible.
pub async fn lock_target(tx: &mut PgConnection, user_id: Uuid) -> Result<(), Problem> {
    sqlx::query("INSERT INTO profile_copies (user_id) VALUES ($1) ON CONFLICT DO NOTHING")
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .map_err(Problem::internal)?;
    sqlx::query("SELECT 1 FROM profile_copies WHERE user_id = $1 FOR SHARE")
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .map_err(Problem::internal)?;
    Ok(())
}

/// Compte connu sous ce pseudo (minuscules ASCII : égalité exacte), non supprimé.
pub async fn find_by_username(
    tx: &mut PgConnection,
    username: &str,
) -> Result<Option<Uuid>, Problem> {
    sqlx::query_scalar(
        "SELECT user_id FROM profile_copies \
         WHERE username = $1 AND deleted_at IS NULL \
         ORDER BY source_occurred_at DESC NULLS LAST LIMIT 1",
    )
    .bind(username)
    .fetch_optional(tx)
    .await
    .map_err(Problem::internal)
}

/// Verrou exclusif sur la copie de `user_id` (créée vide si absente), pour compter ses serveurs
/// sans course (AD-51). Compte supprimé : `403 dm_refused`, comme `lock_actor`.
pub async fn lock_exclusive(tx: &mut PgConnection, user_id: Uuid) -> Result<(), Problem> {
    sqlx::query("INSERT INTO profile_copies (user_id) VALUES ($1) ON CONFLICT DO NOTHING")
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .map_err(Problem::internal)?;
    let deleted: bool = sqlx::query_scalar(
        "SELECT deleted_at IS NOT NULL FROM profile_copies WHERE user_id = $1 FOR UPDATE",
    )
    .bind(user_id)
    .fetch_one(&mut *tx)
    .await
    .map_err(Problem::internal)?;
    if deleted {
        return Err(Problem::new(ProblemCode::DmRefused));
    }
    Ok(())
}

/// Copie avec pseudo et sans `deleted_at`.
pub async fn is_known(tx: &mut PgConnection, user_id: Uuid) -> Result<bool, Problem> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM profile_copies \
         WHERE user_id = $1 AND username IS NOT NULL AND deleted_at IS NULL)",
    )
    .bind(user_id)
    .fetch_one(tx)
    .await
    .map_err(Problem::internal)
}
