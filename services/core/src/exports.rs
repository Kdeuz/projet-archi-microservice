//! Parts d'export de `core` (AD-28) : `core.friendships`, `core.blocks`, `core.messages`, `core.memberships`, `core.invites`, `core.reports`.

use async_nats::jetstream::object_store::ObjectStore;
use common::{
    consumer::Envelope,
    export,
    outbox::{self, BoxError},
};
use serde::Deserialize;
use serde_json::json;
use sqlx::{PgConnection, Row, postgres::PgRow};
use uuid::Uuid;

#[derive(Deserialize)]
struct ExportRequested {
    export_id: Uuid,
    user_id: Uuid,
}

/// Lignes en texte ; `NULL` devient une cellule vide.
fn text_rows(rows: &[PgRow], columns: usize) -> Vec<Vec<String>> {
    rows.iter()
        .map(|r| {
            (0..columns)
                .map(|i| r.get::<Option<String>, _>(i).unwrap_or_default())
                .collect()
        })
        .collect()
}

/// `identity.export.requested` : écrit les six parts de l'utilisateur, puis publie six
/// `core.export.part_ready` par l'outbox. Rejoué : mêmes noms d'objets, mêmes événements.
pub async fn write_parts(
    tx: &mut PgConnection,
    store: &ObjectStore,
    envelope: &Envelope,
) -> Result<(), BoxError> {
    let ExportRequested { export_id, user_id } = serde_json::from_value(envelope.data.clone())?;

    let friendships = sqlx::query(
        "SELECT CASE WHEN user_low = $1 THEN user_high ELSE user_low END::text, status, \
                to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"'), \
                to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') \
         FROM friendships WHERE user_low = $1 OR user_high = $1 ORDER BY created_at, id",
    )
    .bind(user_id)
    .fetch_all(&mut *tx)
    .await?;
    let blocks = sqlx::query(
        "SELECT blocked_id::text, \
                to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') \
         FROM blocks WHERE blocker_id = $1 ORDER BY created_at, blocked_id",
    )
    .bind(user_id)
    .fetch_all(&mut *tx)
    .await?;
    let messages = sqlx::query(
        "SELECT conversation_id::text, seq::text, state, COALESCE(content, ''), \
                to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"'), \
                to_char(edited_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"'), \
                to_char(deleted_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') \
         FROM messages WHERE author_id = $1 ORDER BY conversation_id, seq",
    )
    .bind(user_id)
    .fetch_all(&mut *tx)
    .await?;
    let memberships = sqlx::query(
        "SELECT s.id::text, s.kind, s.name, m.nickname, \
                COALESCE(g.admin_id = m.user_id, false)::text, \
                to_char(m.joined_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"'), \
                COALESCE(sv.owner_id = m.user_id, false)::text, \
                COALESCE((SELECT json_agg(r.name ORDER BY r.position DESC) \
                          FROM member_roles mr JOIN roles r ON r.id = mr.role_id \
                          WHERE mr.space_id = m.space_id AND mr.user_id = m.user_id), '[]')::text, \
                to_char(m.muted_until AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') \
         FROM members m JOIN spaces s ON s.id = m.space_id \
         LEFT JOIN groups g ON g.space_id = s.id \
         LEFT JOIN servers sv ON sv.space_id = s.id \
         WHERE m.user_id = $1 ORDER BY m.joined_at, s.id",
    )
    .bind(user_id)
    .fetch_all(&mut *tx)
    .await?;
    let reports = sqlx::query(
        "SELECT a.message_id::text, a.conversation_id::text, \
                to_char(r.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"'), \
                a.status \
         FROM alert_reports r JOIN moderation_alerts a ON a.id = r.alert_id \
         WHERE r.reporter_id = $1 ORDER BY r.created_at, r.alert_id",
    )
    .bind(user_id)
    .fetch_all(&mut *tx)
    .await?;
    let invites = sqlx::query(
        "SELECT code, space_id::text, \
                to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"'), \
                to_char(expires_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"'), \
                max_uses::text, uses::text \
         FROM invites WHERE creator_id = $1 ORDER BY created_at, code",
    )
    .bind(user_id)
    .fetch_all(&mut *tx)
    .await?;

    let parts = [
        (
            "core.friendships",
            export::csv(
                &["user_id", "status", "created_at", "updated_at"],
                &text_rows(&friendships, 4),
            )?,
        ),
        (
            "core.blocks",
            export::csv(&["user_id", "created_at"], &text_rows(&blocks, 2))?,
        ),
        (
            "core.messages",
            export::csv(
                &[
                    "conversation_id",
                    "seq",
                    "state",
                    "content",
                    "created_at",
                    "edited_at",
                    "deleted_at",
                ],
                &text_rows(&messages, 7),
            )?,
        ),
        (
            "core.memberships",
            export::csv(
                &[
                    "space_id",
                    "kind",
                    "name",
                    "nickname",
                    "is_admin",
                    "joined_at",
                    "is_owner",
                    "role_names",
                    "muted_until",
                ],
                &text_rows(&memberships, 9),
            )?,
        ),
        (
            "core.invites",
            export::csv(
                &[
                    "code",
                    "space_id",
                    "created_at",
                    "expires_at",
                    "max_uses",
                    "uses",
                ],
                &text_rows(&invites, 6),
            )?,
        ),
        (
            "core.reports",
            export::csv(
                &[
                    "message_id",
                    "conversation_id",
                    "created_at",
                    "alert_status",
                ],
                &text_rows(&reports, 4),
            )?,
        ),
    ];
    for (part, bytes) in parts {
        let name = export::object_name(export_id, part);
        export::put_part(store, &name, &bytes).await?;
        outbox::write(
            tx,
            "core.export.part_ready",
            json!({ "export_id": export_id, "part": part, "object_name": name }),
        )
        .await?;
    }
    Ok(())
}
