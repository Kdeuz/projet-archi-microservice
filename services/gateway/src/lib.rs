//! Service `gateway` : WebSocket `/ws`, présence effective (AD-26). Sans base de données.

use std::{
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use axum::{Router, routing::get};
use futures_util::StreamExt;
use serde::Deserialize;
use tokio::sync::mpsc::UnboundedReceiver;
use uuid::Uuid;

pub mod config;
pub mod events;
pub mod presence;
pub mod state;
pub mod ws;

use presence::{Change, Registry};
use state::AppState;

pub const PRESENCE_SUBJECT: &str = "gateway.presence.changed";
/// Livraisons de `core` : `delivery.<user_id>` (ADR-0006, AD-30).
pub const DELIVERY_SUBJECT: &str = "delivery.*";
/// Saisie en cours, publiée sans vérifier la conversation (AD-32).
pub const TYPING_SUBJECT: &str = "gateway.typing.started";
/// Requête de présence de `core` (ADR-0006).
pub const PRESENCE_QUERY_SUBJECT: &str = "rpc.gateway.presence.query";
const RESUBSCRIBE: Duration = Duration::from_secs(5);

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/health", get(|| async {}))
        .route("/ws", get(ws::upgrade))
        .with_state(state)
}

/// Balayage d'inactivité, une fois par seconde.
pub async fn run_sweeper(registry: Arc<Registry>) {
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    loop {
        tick.tick().await;
        registry.sweep(Instant::now());
    }
}

/// Compte des connexions WebSocket dans le journal, toutes les 10 s (`contract.yaml`
/// `limits.gateway_connection_log_interval_seconds`).
pub async fn run_connection_log(registry: Arc<Registry>) {
    let mut tick = tokio::time::interval(Duration::from_secs(10));
    loop {
        tick.tick().await;
        tracing::info!(
            connections = registry.connection_count(),
            "connexions WebSocket"
        );
    }
}

/// Publie chaque changement sur NATS core, dans l'ordre de leur calcul.
pub async fn run_publisher(client: async_nats::Client, mut changes: UnboundedReceiver<Change>) {
    while let Some(change) = changes.recv().await {
        let body = serde_json::json!({
            "user_id": change.user_id,
            "status": change.status,
            "occurred_at": rfc3339_now(),
        });
        if let Err(error) = client
            .publish(PRESENCE_SUBJECT, body.to_string().into())
            .await
        {
            tracing::warn!(%error, "gateway.presence.changed non publié");
        }
    }
}

/// Transmet chaque `delivery.<user_id>` aux WebSocket prêts de l'utilisateur. Identifiant invalide
/// ou trame non UTF-8 : écartés. Abonnement perdu : nouvel essai après 5 s.
pub async fn run_delivery(client: async_nats::Client, registry: Arc<Registry>) {
    loop {
        match client.subscribe(DELIVERY_SUBJECT).await {
            Ok(mut sub) => {
                while let Some(message) = sub.next().await {
                    let user = message
                        .subject
                        .as_str()
                        .rsplit('.')
                        .next()
                        .and_then(|t| Uuid::parse_str(t).ok());
                    let (Some(user), Ok(frame)) = (user, std::str::from_utf8(&message.payload))
                    else {
                        tracing::warn!("delivery écartée : sujet ou trame invalide");
                        continue;
                    };
                    registry.deliver(user, frame);
                }
                tracing::warn!("abonnement delivery.* perdu, nouvel essai");
            }
            Err(error) => tracing::warn!(%error, "abonnement delivery.* impossible"),
        }
        tokio::time::sleep(RESUBSCRIBE).await;
    }
}

#[derive(Deserialize)]
struct PresenceQuery {
    user_ids: Vec<Uuid>,
}

/// Répond à `rpc.gateway.presence.query` : l'état vu par les autres de chaque utilisateur.
pub async fn run_presence_responder(client: async_nats::Client, registry: Arc<Registry>) {
    loop {
        match client.subscribe(PRESENCE_QUERY_SUBJECT).await {
            Ok(mut sub) => {
                while let Some(message) = sub.next().await {
                    let Some(reply) = message.reply else { continue };
                    let Ok(query) = serde_json::from_slice::<PresenceQuery>(&message.payload)
                    else {
                        continue;
                    };
                    let statuses: Vec<_> = registry
                        .statuses(&query.user_ids)
                        .into_iter()
                        .map(|(user_id, status)| {
                            serde_json::json!({ "user_id": user_id, "status": status })
                        })
                        .collect();
                    let body = serde_json::json!({ "statuses": statuses });
                    if let Err(error) = client.publish(reply, body.to_string().into()).await {
                        tracing::warn!(%error, "réponse de présence non publiée");
                    }
                }
                tracing::warn!("abonnement de présence perdu, nouvel essai");
            }
            Err(error) => tracing::warn!(%error, "abonnement de présence impossible"),
        }
        tokio::time::sleep(RESUBSCRIBE).await;
    }
}

/// Heure courante en RFC 3339 UTC, à la milliseconde.
fn rfc3339_now() -> String {
    let d = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let (secs, ms) = (d.as_secs() as i64, d.subsec_millis());
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Jour civil depuis l'époque (algorithme de H. Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{ms:03}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}
