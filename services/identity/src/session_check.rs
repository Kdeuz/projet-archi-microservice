//! Répondeur NATS core `rpc.identity.session.check` (`contract.yaml`, `nats_core`, AD-26).
//!
//! `gateway` l'interroge à chaque ouverture de WebSocket : la session existe-t-elle encore, et
//! quel est l'état choisi ? Erreur de base : aucune réponse, `gateway` ferme en `1013`.

use async_nats::Client;
use futures_util::StreamExt;
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{PgPool, Row};
use uuid::Uuid;

pub const SUBJECT: &str = "rpc.identity.session.check";

#[derive(Deserialize)]
struct Request {
    session_id: Uuid,
}

/// Réponse pour une session : `active` si elle existe, n'a pas expiré et son compte est `active`.
pub async fn check(pool: &PgPool, session_id: Uuid) -> Result<Value, sqlx::Error> {
    let row = sqlx::query(
        "SELECT u.chosen_presence FROM sessions s JOIN users u ON u.id = s.user_id \
         WHERE s.id = $1 AND s.expires_at > now() AND u.status = 'active'",
    )
    .bind(session_id)
    .fetch_optional(pool)
    .await?;
    Ok(match row {
        Some(row) => {
            json!({ "active": true, "chosen_presence": row.get::<String, _>("chosen_presence") })
        }
        None => json!({ "active": false, "chosen_presence": "offline" }),
    })
}

/// Répond aux requêtes jusqu'à la fin de l'abonnement ; une tâche par message.
pub async fn run_responder(client: Client, pool: PgPool) {
    let mut subscription = match client.queue_subscribe(SUBJECT, "identity".into()).await {
        Ok(s) => s,
        Err(error) => {
            tracing::error!(%error, "abonnement à rpc.identity.session.check impossible");
            return;
        }
    };
    while let Some(message) = subscription.next().await {
        let Some(reply) = message.reply.clone() else {
            continue;
        };
        let client = client.clone();
        let pool = pool.clone();
        tokio::spawn(async move {
            let body = match serde_json::from_slice::<Request>(&message.payload) {
                Ok(request) => match check(&pool, request.session_id).await {
                    Ok(body) => body,
                    Err(error) => {
                        tracing::warn!(%error, "rpc.identity.session.check : erreur de base");
                        return;
                    }
                },
                Err(_) => json!({ "active": false, "chosen_presence": "offline" }),
            };
            if let Err(error) = client.publish(reply, body.to_string().into()).await {
                tracing::warn!(%error, "rpc.identity.session.check : réponse non publiée");
            }
        });
    }
}
