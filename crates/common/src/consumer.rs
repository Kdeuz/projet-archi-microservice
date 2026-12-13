//! Consommateur JetStream durable et idempotent (ADR-0002, AD-19, ADR-0005).
//!
//! Pull consumer nommé d'après le service, accusé explicite, `ack_wait` 30 s, livraisons sans
//! limite. Un échec de traitement n'est jamais accusé : `Nak` avec un délai qui double de
//! `Backoff::first` à `Backoff::max`. Seule une enveloppe illisible est accusée et écartée.
//! L'`event_id` s'écrit dans `processed_events` dans la transaction de l'effet : un événement
//! rejoué n'a qu'un effet. L'effet hors base (`after_commit`) est noté dans `pending_effects`
//! dans la même transaction, joué après le commit, puis rejoué chaque minute jusqu'à réussite.

use std::{future::Future, time::Duration};

use async_nats::jetstream::{
    self, AckKind,
    consumer::{AckPolicy, pull::Config as PullConfig},
};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::outbox::BoxError;

pub const ACK_WAIT: Duration = Duration::from_secs(30);
/// `max_deliver` à -1 : livraisons sans limite (docs/veille/max-deliver-sans-limite.md).
pub const MAX_DELIVER: i64 = -1;
const REPLAY_EVERY: Duration = Duration::from_secs(60);
/// Une ligne `pending_effects` plus jeune est laissée à `process`, qui joue son effet.
const REPLAY_AFTER_SECS: f64 = 60.0;
/// Seuil à partir duquel un échec de traitement est journalisé en `error`.
const ERROR_FROM_DELIVERY: i64 = 10;

/// Délais de `Nak` : `first` à la première livraison, doublé à chaque livraison, `max` au plus.
#[derive(Debug, Clone, Copy)]
pub struct Backoff {
    pub first: Duration,
    pub max: Duration,
}

/// Délais de production : 1 s, 60 s au plus.
pub const BACKOFF: Backoff = Backoff {
    first: Duration::from_secs(1),
    max: Duration::from_secs(60),
};

impl Backoff {
    /// Délai de `Nak` après la `delivered`-ième livraison.
    pub fn nak_delay(&self, delivered: i64) -> Duration {
        let exp = (delivered.max(1) - 1).min(31) as u32;
        self.first.saturating_mul(1u32 << exp).min(self.max)
    }
}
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
    type Done: Serialize + DeserializeOwned + Send;

    /// Joué dans la transaction qui porte `processed_events`.
    fn handle<'a>(
        &'a self,
        tx: &'a mut PgConnection,
        envelope: &'a Envelope,
    ) -> impl Future<Output = Result<Self::Done, BoxError>> + Send + 'a;

    /// Joué après le commit, puis rejoué chaque minute tant qu'il échoue. Idempotent : un fichier
    /// ou un objet déjà absent compte comme effacé.
    fn after_commit<'a>(
        &'a self,
        _done: Self::Done,
    ) -> impl Future<Output = Result<(), BoxError>> + Send + 'a {
        async { Ok(()) }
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
    sqlx::query("INSERT INTO pending_effects (event_id, done) VALUES ($1, $2)")
        .bind(envelope.id)
        .bind(serde_json::to_value(&done)?)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    match handler.after_commit(done).await {
        Ok(()) => {
            if let Err(error) = delete_pending(pool, envelope.id).await {
                tracing::warn!(%error, event_id = %envelope.id, "pending_effects : suppression impossible");
            }
        }
        Err(error) => {
            tracing::warn!(%error, event_id = %envelope.id, "effet hors base en échec, rejeu prévu");
        }
    }
    Ok(true)
}

async fn delete_pending(pool: &PgPool, event_id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM pending_effects WHERE event_id = $1")
        .bind(event_id)
        .execute(pool)
        .await?;
    Ok(())
}

/// Rejoue les `after_commit` des lignes `pending_effects` de plus d'une minute ; une ligne ne
/// disparaît qu'après un succès. Rend le nombre de lignes supprimées.
pub async fn replay_pending<H: EventHandler>(
    pool: &PgPool,
    handler: &H,
) -> Result<u64, sqlx::Error> {
    let rows: Vec<(Uuid, Value)> = sqlx::query_as(
        "SELECT event_id, done FROM pending_effects \
         WHERE created_at < now() - make_interval(secs => $1) ORDER BY created_at",
    )
    .bind(REPLAY_AFTER_SECS)
    .fetch_all(pool)
    .await?;
    let mut replayed = 0;
    for (event_id, done) in rows {
        let done: H::Done = match serde_json::from_value(done) {
            Ok(d) => d,
            Err(error) => {
                tracing::error!(%error, %event_id, "pending_effects : done illisible, ligne gardée");
                continue;
            }
        };
        match handler.after_commit(done).await {
            Ok(()) => match delete_pending(pool, event_id).await {
                Ok(()) => replayed += 1,
                Err(error) => {
                    tracing::warn!(%error, %event_id, "pending_effects : suppression impossible");
                }
            },
            Err(error) => {
                tracing::warn!(%error, %event_id, "rejeu d'un effet hors base en échec");
            }
        }
    }
    Ok(replayed)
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
/// filtré sur `filters`, traite chaque message. Échec : `Nak` après un délai de `backoff`.
/// Chaque minute : rejeu de `pending_effects`, purge de `processed_events` toutes les 10 min.
pub async fn run<H: EventHandler>(
    js: jetstream::Context,
    stream: String,
    durable: String,
    filters: Vec<String>,
    pool: PgPool,
    handler: H,
    backoff: Backoff,
) {
    let mut last_purge: Option<tokio::time::Instant> = None;
    let mut tick = tokio::time::interval(REPLAY_EVERY);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        let consumer = match open(&js, &stream, &durable, &filters).await {
            Ok(c) => c,
            Err(error) => {
                tracing::warn!(%error, %stream, "consommateur : flux ou durable indisponible, nouvel essai");
                pause(&mut tick, &pool, &handler, &mut last_purge).await;
                continue;
            }
        };
        let mut messages = match consumer.messages().await {
            Ok(m) => m,
            Err(error) => {
                tracing::warn!(%error, "consommateur : lecture impossible, nouvel essai");
                pause(&mut tick, &pool, &handler, &mut last_purge).await;
                continue;
            }
        };
        loop {
            tokio::select! {
                next = messages.next() => {
                    let Some(next) = next else { break };
                    match next {
                        Ok(message) => {
                            handle_message(&pool, &handler, &durable, &message, backoff).await;
                        }
                        Err(error) => tracing::warn!(%error, "consommateur : message illisible"),
                    }
                }
                _ = tick.tick() => housekeeping(&pool, &handler, &mut last_purge).await,
            }
        }
        pause(&mut tick, &pool, &handler, &mut last_purge).await;
    }
}

/// Travail de chaque tic : rejeu de `pending_effects`, puis purge quand elle est due.
async fn housekeeping<H: EventHandler>(
    pool: &PgPool,
    handler: &H,
    last_purge: &mut Option<tokio::time::Instant>,
) {
    if let Err(error) = replay_pending(pool, handler).await {
        tracing::warn!(%error, "rejeu de pending_effects");
    }
    if last_purge.is_none_or(|t| t.elapsed() >= PURGE_EVERY) {
        *last_purge = Some(tokio::time::Instant::now());
        if let Err(error) = purge_processed(pool).await {
            tracing::error!(%error, "purge de processed_events");
        }
    }
}

/// Attente avant un nouvel essai de flux ; un tic y joue quand même `housekeeping`.
async fn pause<H: EventHandler>(
    tick: &mut tokio::time::Interval,
    pool: &PgPool,
    handler: &H,
    last_purge: &mut Option<tokio::time::Instant>,
) {
    let sleep = tokio::time::sleep(RETRY_STREAM);
    tokio::pin!(sleep);
    loop {
        tokio::select! {
            _ = &mut sleep => return,
            _ = tick.tick() => housekeeping(pool, handler, last_purge).await,
        }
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
        .create_consumer(PullConfig {
            durable_name: Some(durable.to_owned()),
            ack_policy: AckPolicy::Explicit,
            ack_wait: ACK_WAIT,
            max_deliver: MAX_DELIVER,
            filter_subjects: filters.to_vec(),
            ..Default::default()
        })
        .await?)
}

async fn handle_message<H: EventHandler>(
    pool: &PgPool,
    handler: &H,
    durable: &str,
    message: &jetstream::Message,
    backoff: Backoff,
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
            if delivered >= ERROR_FROM_DELIVERY {
                tracing::error!(%error, consumer = durable, event_id = %envelope.id, subject = %envelope.kind, delivered,
                    "échec de traitement");
            } else {
                tracing::warn!(%error, consumer = durable, event_id = %envelope.id, delivered, "échec de traitement");
            }
            let delay = backoff.nak_delay(delivered);
            let _ = message.ack_with(AckKind::Nak(Some(delay))).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nak_delay_doubles_then_caps() {
        let secs = |n| BACKOFF.nak_delay(n).as_secs();
        let first: Vec<u64> = (1..=6).map(secs).collect();
        assert_eq!(first, [1, 2, 4, 8, 16, 32]);
        for n in 7..=1000 {
            assert_eq!(secs(n), 60);
        }
        assert_eq!(secs(0), 1);
        assert_eq!(secs(i64::MAX), 60);
    }

    /// Un durable créé avec un filtre prend les deux filtres à la réouverture (`create_consumer`
    /// est un create-or-update) : `core` peut ajouter des sujets à son durable existant.
    #[tokio::test]
    async fn open_updates_the_filters_of_an_existing_durable() {
        let url = std::env::var("NATS_URL").unwrap_or_else(|_| "nats://127.0.0.1:4223".into());
        let js = jetstream::new(async_nats::connect(&url).await.unwrap());
        let id = Uuid::now_v7().simple().to_string();
        let (stream, durable) = (format!("TEST_{id}"), format!("d{id}"));
        let subjects = [format!("t{id}.a"), format!("t{id}.b")];
        js.create_stream(jetstream::stream::Config {
            name: stream.clone(),
            subjects: vec![format!("t{id}.>")],
            ..Default::default()
        })
        .await
        .unwrap();
        open(&js, &stream, &durable, &subjects[..1]).await.unwrap();
        let mut reopened = open(&js, &stream, &durable, &subjects).await.unwrap();
        let info = reopened.info().await.unwrap();
        let mut got = info.config.filter_subjects.clone();
        got.sort();
        assert_eq!(got, subjects.to_vec());
        js.delete_stream(&stream).await.unwrap();
    }
}
