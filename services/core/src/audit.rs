//! Journal d'audit (AD-42). Une ligne par action d'administration, écrite dans la transaction
//! qui change l'état (INV-8). `details` ne porte jamais de texte, de nom ni d'identifiant
//! d'utilisateur.

use common::Problem;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::conversations::internal;

/// Ajoute une ligne `actor_kind = 'user'`, `details = {}`.
pub(crate) async fn record(
    conn: &mut PgConnection,
    space_id: Uuid,
    actor_id: Uuid,
    action: &str,
    target_user_id: Option<Uuid>,
    target_message_id: Option<Uuid>,
) -> Result<(), Problem> {
    sqlx::query(
        "INSERT INTO audit_log (id, space_id, actor_kind, actor_id, action, target_user_id, target_message_id) \
         VALUES ($1, $2, 'user', $3, $4, $5, $6)",
    )
    .bind(Uuid::now_v7())
    .bind(space_id)
    .bind(actor_id)
    .bind(action)
    .bind(target_user_id)
    .bind(target_message_id)
    .execute(conn)
    .await
    .map_err(internal)?;
    Ok(())
}

/// Remplace l'identifiant `user` par `pseudonym` dans `actor_id` et `target_user_id` (E03-REQ-42).
/// Le pseudonyme ne survit pas à l'appel de l'appelant : il n'est jamais stocké.
pub(crate) async fn pseudonymize(
    conn: &mut PgConnection,
    user: Uuid,
    pseudonym: Uuid,
) -> Result<(), Problem> {
    for sql in [
        "UPDATE audit_log SET actor_id = $2 WHERE actor_id = $1",
        "UPDATE audit_log SET target_user_id = $2 WHERE target_user_id = $1",
    ] {
        sqlx::query(sql)
            .bind(user)
            .bind(pseudonym)
            .execute(&mut *conn)
            .await
            .map_err(internal)?;
    }
    Ok(())
}
