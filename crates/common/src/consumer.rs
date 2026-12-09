//! Consommateur JetStream durable et idempotent (ADR-0002, AD-19).
//!
//! Pull consumer nommé d'après le service, accusé explicite, `ack_wait` 30 s, `max_deliver` 10.
//! L'`event_id` s'écrit dans `processed_events` dans la transaction de l'effet : un événement
//! rejoué n'a qu'un effet. Au dixième échec, l'erreur est journalisée puis le message accusé.

use std::{future::Future, time::Duration};

use async_nats::jetstream::{
    self, AckKind,
    consumer::{AckPolicy, pull::Config as PullConfig},
};
use futures_util::StreamExt;
use serde::Deserialize;
use serde_json::Value;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::outbox::BoxError;

pub const ACK_WAIT: Duration = Duration::from_secs(30);
pub const MAX_DELIVER: i64 = 10;
const RETRY_STREAM: Duration = Duration::from_secs(5);
const PURGE_EVERY: Duration = Duration::from_secs(600);
const PROCESSED_RETENTION_SECS: f64 = 7.0 * 24.0 * 3600.0;

/// Enveloppe du contrat (`event_envelope`).
#[derive(Debug, Clone, Deserialize)]
pub struct Envelope {
    pub id: Uuid,
    /// Égal au sujet.
    #[serde(rename = "type")]
    pub kind: String,
    pub version: i64,
    pub occurred_at: String,
    pub producer: String,
    pub data: Value,
}

/// Effet d'un service sur un événement. Un sujet que le service ne traite pas : `Ok(())`.
pub trait EventHandler: Send + Sync {
    /// Ce que `handle` transmet à `after_commit` (par exemple les fichiers à effacer).
    type Done: Send;

    /// Joué dans la transaction qui porte `processed_events`.
    fn handle<'a>(
        &'a self,
        tx: &'a mut PgConnection,
        envelope: &'a Envelope,
    ) -> impl Future<Output = Result<Self::Done, BoxError>> + Send + 'a;

    /// Joué après le commit, seulement quand l'événement vient d'être traité.
    fn after_commit<'a>(
        &'a self,
        _envelope: &'a Envelope,
        _done: Self::Done,
    ) -> impl Future<Output = ()> + Send + 'a {
        async {}
    }
}

/// Traite un événement une seule fois. `Ok(true)` : effet appliqué ; `Ok(false)` : déjà traité.
pub async fn process<H: EventHandler>(
    pool: &PgPool,
    handler: &H,
    envelope: &Envelope,
) -> Result<bool, BoxError> {
    let mut tx = pool.begin().await?;
    let inserted =
        sqlx::query("INSERT INTO processed_events (event_id) VALUES ($1) ON CONFLICT DO NOTHING")
            .bind(envelope.id)
            .execute(&mut *tx)
            .await?
            .rows_affected();
    if inserted == 0 {
        return Ok(false);
    }
    let done = handler.handle(&mut tx, envelope).await?;
    tx.commit().await?;
    handler.after_commit(envelope, done).await;
    Ok(true)
}

/// Supprime les lignes `processed_events` de plus de 7 jours.
pub async fn purge_processed(pool: &PgPool) -> Result<u64, sqlx::Error> {
    let done = sqlx::query(
        "DELETE FROM processed_events WHERE processed_at < now() - make_interval(secs => $1)",
    )
    .bind(PROCESSED_RETENTION_SECS)
    .execute(pool)
    .await?;
    Ok(done.rows_affected())
}

/// Boucle du consommateur : attend le flux (réessai toutes les 5 s), ouvre le durable `durable`
/// filtré sur `filters`, traite chaque message. Échec : `Nak` après `delivered × 1 s`.
pub async fn run<H: EventHandler>(
    js: jetstream::Context,
    stream: String,
    durable: String,
    filters: Vec<String>,
    pool: PgPool,
    handler: H,
) {
    let mut last_purge: Option<tokio::time::Instant> = None;
    loop {
        let consumer = match open(&js, &stream, &durable, &filters).await {
            Ok(c) => c,
            Err(error) => {
                tracing::warn!(%error, %stream, "consommateur : flux ou durable indisponible, nouvel essai");
                tokio::time::sleep(RETRY_STREAM).await;
                continue;
            }
        };
        let mut messages = match consumer.messages().await {
            Ok(m) => m,
            Err(error) => {
                tracing::warn!(%error, "consommateur : lecture impossible, nouvel essai");
                tokio::time::sleep(RETRY_STREAM).await;
                continue;
            }
        };
        while let Some(next) = messages.next().await {
            if last_purge.is_none_or(|t| t.elapsed() >= PURGE_EVERY) {
                last_purge = Some(tokio::time::Instant::now());
                if let Err(error) = purge_processed(&pool).await {
                    tracing::error!(%error, "purge de processed_events");
                }
            }
            let message = match next {
                Ok(m) => m,
                Err(error) => {
                    tracing::warn!(%error, "consommateur : message illisible");
                    continue;
                }
            };
            handle_message(&pool, &handler, &durable, &message).await;
        }
        tokio::time::sleep(RETRY_STREAM).await;
    }
}

async fn open(
    js: &jetstream::Context,
    stream: &str,
    durable: &str,
    filters: &[String],
) -> Result<jetstream::consumer::PullConsumer, BoxError> {
    let stream = js.get_stream(stream).await?;
    Ok(stream
        .get_or_create_consumer(
            durable,
            PullConfig {
                durable_name: Some(durable.to_owned()),
                ack_policy: AckPolicy::Explicit,
                ack_wait: ACK_WAIT,
                max_deliver: MAX_DELIVER,
                filter_subjects: filters.to_vec(),
                ..Default::default()
            },
        )
        .await?)
}

async fn handle_message<H: EventHandler>(
    pool: &PgPool,
    handler: &H,
    durable: &str,
    message: &jetstream::Message,
) {
    let envelope: Envelope = match serde_json::from_slice(&message.payload) {
        Ok(e) => e,
        Err(error) => {
            tracing::error!(%error, subject = %message.subject, "enveloppe illisible, message écarté");
            let _ = message.ack().await;
            return;
        }
    };
    match process(pool, handler, &envelope).await {
        Ok(_) => {
            if let Err(error) = message.ack().await {
                tracing::warn!(%error, "accusé non transmis");
            }
        }
        Err(error) => {
            let delivered = message.info().map(|i| i.delivered).unwrap_or(1);
            if delivered >= MAX_DELIVER {
                tracing::error!(%error, consumer = durable, event_id = %envelope.id, subject = %envelope.kind,
                    "dernier échec de traitement, événement abandonné");
                let _ = message.ack().await;
            } else {
                tracing::warn!(%error, consumer = durable, event_id = %envelope.id, delivered, "échec de traitement");
                let delay = Duration::from_secs(delivered.max(1) as u64);
                let _ = message.ack_with(AckKind::Nak(Some(delay))).await;
            }
        }
    }
}
