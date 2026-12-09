//! Service `gateway` : WebSocket `/ws`, présence effective (AD-26). Sans base de données.

use std::{
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use axum::{Router, routing::get};
use tokio::sync::mpsc::UnboundedReceiver;

pub mod config;
pub mod events;
pub mod presence;
pub mod state;
pub mod ws;

use presence::{Change, Registry};
use state::AppState;

pub const PRESENCE_SUBJECT: &str = "gateway.presence.changed";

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
