//! Outbox transactionnelle et relais vers JetStream (ADR-0002, AD-19).
//!
//! `write` pose une ligne dans la transaction de l'action ; `run_relay` la publie dans le flux
//! avec l'enveloppe du contrat, puis pose `published_at` après l'accusé de JetStream.

use std::time::Duration;

use async_nats::{
    HeaderMap,
    jetstream::{
        self,
        stream::{Config as StreamConfig, RetentionPolicy, StorageType},
    },
};
use serde_json::{Value, json};
use sqlx::{PgConnection, PgPool, Row, postgres::PgListener};
use uuid::Uuid;

/// Canal `LISTEN/NOTIFY` qui réveille le relais.
pub const NOTIFY_CHANNEL: &str = "outbox_events";

const BATCH: i64 = 100;
const PURGE_EVERY: Duration = Duration::from_secs(600);

pub type BoxError = Box<dyn std::error::Error + Send + Sync>;

/// `payload` est le champ `data` de l'enveloppe ; il s'écrit dans la transaction de l'action.
/// Le `NOTIFY` part au commit, avec la ligne.
pub async fn write(
    conn: &mut PgConnection,
    subject: &str,
    payload: Value,
) -> Result<(), sqlx::Error> {
    sqlx::query("INSERT INTO outbox_events (id, subject, payload) VALUES ($1, $2, $3)")
        .bind(Uuid::now_v7())
        .bind(subject)
        .bind(payload)
        .execute(&mut *conn)
        .await?;
    sqlx::query("SELECT pg_notify($1, '')")
        .bind(NOTIFY_CHANNEL)
        .execute(conn)
        .await?;
    Ok(())
}

/// Crée le flux s'il manque : stockage fichier, rétention par limites, 7 jours, dédoublonnage 2 min.
pub async fn ensure_stream(
    js: &jetstream::Context,
    name: &str,
    subjects: &[&str],
) -> Result<(), BoxError> {
    js.get_or_create_stream(StreamConfig {
        name: name.to_owned(),
        subjects: subjects.iter().map(|s| (*s).to_owned()).collect(),
        retention: RetentionPolicy::Limits,
        storage: StorageType::File,
        max_age: Duration::from_secs(7 * 24 * 3600),
        duplicate_window: Duration::from_secs(120),
        ..Default::default()
    })
    .await?;
    Ok(())
}

/// Publie les lignes sans `published_at`, par lots. Retourne le nombre de lignes publiées.
/// `FOR UPDATE SKIP LOCKED` : deux relais ne prennent jamais la même ligne. Un arrêt en plein
/// lot annule la transaction ; la republication garde le même `Nats-Msg-Id`.
pub async fn publish_pending(
    pool: &PgPool,
    js: &jetstream::Context,
    producer: &str,
) -> Result<usize, BoxError> {
    let mut total = 0;
    loop {
        let mut tx = pool.begin().await?;
        let rows = sqlx::query(
            "SELECT id, subject, payload, \
                    to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS.US\"Z\"') \
                        AS occurred_at \
             FROM outbox_events WHERE published_at IS NULL \
             ORDER BY created_at, id LIMIT $1 FOR UPDATE SKIP LOCKED",
        )
        .bind(BATCH)
        .fetch_all(&mut *tx)
        .await?;
        if rows.is_empty() {
            return Ok(total);
        }

        let mut ids = Vec::with_capacity(rows.len());
        let mut acks = Vec::with_capacity(rows.len());
        for row in &rows {
            let id: Uuid = row.get("id");
            let subject: String = row.get("subject");
            let envelope = json!({
                "id": id,
                "type": subject,
                "version": 1,
                "occurred_at": row.get::<String, _>("occurred_at"),
                "producer": producer,
                "data": row.get::<Value, _>("payload"),
            });
            let mut headers = HeaderMap::new();
            headers.insert("Nats-Msg-Id", id.to_string());
            let ack = js
                .publish_with_headers(subject, headers, envelope.to_string().into())
                .await?;
            acks.push(ack);
            ids.push(id);
        }
        for ack in acks {
            ack.await?;
        }
        sqlx::query("UPDATE outbox_events SET published_at = now() WHERE id = ANY($1)")
            .bind(&ids)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        total += ids.len();
        if (ids.len() as i64) < BATCH {
            return Ok(total);
        }
    }
}

/// Supprime les lignes publiées depuis plus de `retention`.
pub async fn purge_published(pool: &PgPool, retention: Duration) -> Result<u64, sqlx::Error> {
    let done = sqlx::query(
        "DELETE FROM outbox_events \
         WHERE published_at IS NOT NULL AND published_at < now() - make_interval(secs => $1)",
    )
    .bind(retention.as_secs_f64())
    .execute(pool)
    .await?;
    Ok(done.rows_affected())
}

/// Boucle du relais : réveil par `NOTIFY`, relève toutes les `poll`, purge périodique.
pub async fn run_relay(
    pool: PgPool,
    js: jetstream::Context,
    producer: String,
    poll: Duration,
    retention: Duration,
) {
    let mut listener = match PgListener::connect_with(&pool).await {
        Ok(mut l) => match l.listen(NOTIFY_CHANNEL).await {
            Ok(()) => Some(l),
            Err(error) => {
                tracing::error!(%error, "relais d'outbox : LISTEN impossible, relève seule");
                None
            }
        },
        Err(error) => {
            tracing::error!(%error, "relais d'outbox : connexion LISTEN impossible, relève seule");
            None
        }
    };
    let mut last_purge: Option<tokio::time::Instant> = None;
    loop {
        if let Err(error) = publish_pending(&pool, &js, &producer).await {
            tracing::error!(%error, "relais d'outbox");
        }
        if last_purge.is_none_or(|t| t.elapsed() >= PURGE_EVERY) {
            last_purge = Some(tokio::time::Instant::now());
            if let Err(error) = purge_published(&pool, retention).await {
                tracing::error!(%error, "purge de l'outbox");
            }
        }
        match listener.as_mut() {
            Some(l) => {
                // Réveil sur notification, ou à l'échéance de la relève.
                if let Ok(Err(error)) = tokio::time::timeout(poll, l.recv()).await {
                    tracing::error!(%error, "relais d'outbox : LISTEN interrompu");
                    tokio::time::sleep(poll).await;
                }
            }
            None => tokio::time::sleep(poll).await,
        }
    }
}
