//! Export de données (AD-28) : parts de `identity`, complétude, travailleur d'échéances.

use async_nats::jetstream::object_store::ObjectStore;
use common::{export, outbox};
use serde_json::json;
use sqlx::{PgConnection, PgPool, Row};
use uuid::Uuid;

use crate::config::Config;

pub const PART_ACCOUNT: &str = "identity.account";
pub const PART_SESSIONS: &str = "identity.sessions";
/// Parts que `identity` écrit lui-même ; les autres viennent des services exportateurs.
pub const OWN_PARTS: [&str; 2] = [PART_ACCOUNT, PART_SESSIONS];

/// Toutes les colonnes d'une ligne, rendues en texte (`NULL` : chaîne vide).
fn text_rows(rows: &[sqlx::postgres::PgRow]) -> Result<Vec<Vec<String>>, sqlx::Error> {
    rows.iter()
        .map(|row| {
            (0..row.len())
                .map(|i| Ok(row.try_get::<Option<String>, _>(i)?.unwrap_or_default()))
                .collect()
        })
        .collect()
}

/// CSV d'une part de `identity`. Chaque requête filtre par l'`user_id` de l'export ; aucun
/// hachage (`password_hash`, `refresh_hash`, `previous_hash`) n'est sélectionné.
async fn own_part_csv(
    pool: &PgPool,
    part: &str,
    user_id: Uuid,
) -> Result<Vec<u8>, common::outbox::BoxError> {
    match part {
        PART_ACCOUNT => {
            let rows = sqlx::query(
                "SELECT id::text, email, username, status, chosen_presence, avatar_file_id::text, \
                        to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"'), \
                        to_char(verified_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') \
                 FROM users WHERE id = $1",
            )
            .bind(user_id)
            .fetch_all(pool)
            .await?;
            export::csv(
                &[
                    "id",
                    "email",
                    "username",
                    "status",
                    "chosen_presence",
                    "avatar_file_id",
                    "created_at",
                    "verified_at",
                ],
                &text_rows(&rows)?,
            )
        }
        PART_SESSIONS => {
            let rows = sqlx::query("SELECT id::text, to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"'), \
                        to_char(expires_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"'), \
                        to_char(rotated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') \
                 FROM sessions WHERE user_id = $1 ORDER BY created_at, id")
            .bind(user_id)
            .fetch_all(pool)
            .await?;
            export::csv(
                &["id", "created_at", "expires_at", "rotated_at"],
                &text_rows(&rows)?,
            )
        }
        other => Err(format!("part inconnue de identity : {other}").into()),
    }
}

/// Écrit les parts de `identity` pas encore notées dans le seau, puis les note (`record_part`).
/// `parts` : les parts attendues (`EXPORT_PARTS`). Idempotent : même objet, même ligne.
pub async fn write_own_parts(
    pool: &PgPool,
    store: &ObjectStore,
    export_id: Uuid,
    user_id: Uuid,
    parts: &[String],
) -> Result<(), common::outbox::BoxError> {
    let noted: Vec<String> =
        sqlx::query_scalar("SELECT part FROM export_parts WHERE export_id = $1")
            .bind(export_id)
            .fetch_all(pool)
            .await?;
    for part in OWN_PARTS {
        if !parts.iter().any(|p| p == part) || noted.iter().any(|p| p == part) {
            continue;
        }
        let bytes = own_part_csv(pool, part, user_id).await?;
        let name = export::object_name(export_id, part);
        export::put_part(store, &name, &bytes).await?;
        let mut tx = pool.begin().await?;
        let recorded = record_part(&mut tx, export_id, part, &name, parts).await?;
        tx.commit().await?;
        if recorded.is_none() {
            // Export effacé avec le compte : l'objet qu'on vient d'écrire est orphelin.
            export::delete_parts(store, export_id, std::slice::from_ref(&part.to_string())).await;
            return Ok(());
        }
    }
    Ok(())
}

/// Note une part ; si c'était la dernière, passe l'export à `assembling` et écrit un seul
/// `identity.export.parts_ready`. Retourne `Some(true)` pour la transaction qui l'a écrit ;
/// `None` : export absent, donc effacé avec le compte (la part est orpheline).
/// `FOR UPDATE` sur l'export : deux dernières parts concurrentes se sérialisent.
pub async fn record_part(
    tx: &mut PgConnection,
    export_id: Uuid,
    part: &str,
    object_name: &str,
    parts: &[String],
) -> Result<Option<bool>, common::outbox::BoxError> {
    let status: Option<String> =
        sqlx::query_scalar("SELECT status FROM exports WHERE id = $1 FOR UPDATE")
            .bind(export_id)
            .fetch_optional(&mut *tx)
            .await?;
    let Some(status) = status else {
        return Ok(None);
    };
    if !matches!(status.as_str(), "requested" | "assembling") {
        return Ok(Some(false));
    }
    if !parts.iter().any(|p| p == part) {
        return Ok(Some(false));
    }
    sqlx::query(
        "INSERT INTO export_parts (export_id, part, object_name) VALUES ($1, $2, $3) \
         ON CONFLICT (export_id, part) DO NOTHING",
    )
    .bind(export_id)
    .bind(part)
    .bind(object_name)
    .execute(&mut *tx)
    .await?;
    let noted: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM export_parts WHERE export_id = $1 AND part = ANY($2)",
    )
    .bind(export_id)
    .bind(parts)
    .fetch_one(&mut *tx)
    .await?;
    if (noted as usize) < parts.len() {
        return Ok(Some(false));
    }
    let user_id: Option<Uuid> = sqlx::query_scalar(
        "UPDATE exports SET status = 'assembling' WHERE id = $1 AND status = 'requested' \
         RETURNING user_id",
    )
    .bind(export_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(user_id) = user_id else {
        return Ok(Some(false));
    };
    let listed = sqlx::query(
        "SELECT part, object_name FROM export_parts WHERE export_id = $1 AND part = ANY($2) \
         ORDER BY part",
    )
    .bind(export_id)
    .bind(parts)
    .fetch_all(&mut *tx)
    .await?;
    let listed: Vec<_> = listed
        .iter()
        .map(|r| json!({ "part": r.get::<String, _>("part"), "object_name": r.get::<String, _>("object_name") }))
        .collect();
    outbox::write(
        tx,
        "identity.export.parts_ready",
        json!({ "export_id": export_id, "user_id": user_id, "parts": listed }),
    )
    .await?;
    Ok(Some(true))
}

/// Un passage du travailleur : mi-délai, échéance, rétention. Heure de la base.
pub async fn sweep_once(
    pool: &PgPool,
    store: &ObjectStore,
    config: &Config,
) -> Result<(), common::outbox::BoxError> {
    mid_delay(pool, store, config).await?;

    let failed = sqlx::query(
        "UPDATE exports SET status = 'failed' \
         WHERE status IN ('requested', 'assembling') AND deadline_at <= now() \
         RETURNING id, user_id",
    )
    .fetch_all(pool)
    .await?;
    for row in failed {
        tracing::error!(
            export_id = %row.get::<Uuid, _>("id"),
            user_id = %row.get::<Uuid, _>("user_id"),
            "export non terminé à l'échéance, passé à failed"
        );
    }

    let due: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM exports WHERE status = 'ready' \
         AND ready_at <= now() - make_interval(secs => $1)",
    )
    .bind(config.export_file_retention.as_secs_f64())
    .fetch_all(pool)
    .await?;
    for id in due {
        let mut tx = pool.begin().await?;
        let file_id: Option<Option<Uuid>> = sqlx::query_scalar(
            "UPDATE exports SET status = 'expired' WHERE id = $1 AND status = 'ready' \
             RETURNING file_id",
        )
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some(Some(file_id)) = file_id {
            outbox::write(
                &mut tx,
                "identity.file.released",
                json!({ "file_id": file_id }),
            )
            .await?;
        }
        tx.commit().await?;
    }
    Ok(())
}

/// Exports `requested` à mi-délai, une seule fois chacun : parts manquantes de `identity`
/// réécrites, `identity.export.requested` republié.
async fn mid_delay(
    pool: &PgPool,
    store: &ObjectStore,
    config: &Config,
) -> Result<(), common::outbox::BoxError> {
    let half = sqlx::query(
        "SELECT id, user_id FROM exports WHERE status = 'requested' AND retried_at IS NULL \
         AND now() >= requested_at + (deadline_at - requested_at) / 2",
    )
    .fetch_all(pool)
    .await?;
    for row in half {
        let export_id: Uuid = row.get("id");
        let user_id: Uuid = row.get("user_id");
        let mut tx = pool.begin().await?;
        let claimed = sqlx::query(
            "UPDATE exports SET retried_at = now() \
             WHERE id = $1 AND status = 'requested' AND retried_at IS NULL \
             RETURNING to_char(deadline_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS.US\"Z\"') AS deadline_at",
        )
        .bind(export_id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(claimed) = claimed else {
            continue;
        };
        outbox::write(
            &mut tx,
            "identity.export.requested",
            json!({
                "export_id": export_id,
                "user_id": user_id,
                "deadline_at": claimed.get::<String, _>("deadline_at"),
            }),
        )
        .await?;
        tx.commit().await?;

        if let Err(error) =
            write_own_parts(pool, store, export_id, user_id, &config.export_parts).await
        {
            tracing::error!(%error, %export_id, "réécriture des parts de identity");
        }
    }
    Ok(())
}

/// Boucle du travailleur d'échéances (toutes les `EXPORT_WORKER_INTERVAL_SECONDS`).
pub async fn run_worker(pool: PgPool, store: ObjectStore, config: std::sync::Arc<Config>) {
    loop {
        if let Err(error) = sweep_once(&pool, &store, &config).await {
            tracing::error!(%error, "travailleur d'exports");
        }
        tokio::time::sleep(config.export_worker_interval).await;
    }
}
