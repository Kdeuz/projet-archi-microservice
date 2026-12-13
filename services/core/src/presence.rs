//! Présence : requête à `gateway` et diffusion aux amis et aux co-membres de groupe (AD-32, AD-44). `core` ne garde aucune présence.

use std::{collections::HashMap, time::Duration};

use futures_util::StreamExt;
use serde::Deserialize;
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use crate::delivery::Deliveries;

pub const QUERY_SUBJECT: &str = "rpc.gateway.presence.query";
pub const CHANGED_SUBJECT: &str = "gateway.presence.changed";
const RESUBSCRIBE: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Online,
    Away,
    Dnd,
    Offline,
}

#[derive(Deserialize)]
struct Reply {
    statuses: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    user_id: Uuid,
    status: Status,
}

/// État vu par les autres de chaque utilisateur. Sans réponse dans `timeout`, sans répondeur ou
/// avec une réponse illisible : `None`.
pub async fn query(
    nats: &async_nats::Client,
    ids: &[Uuid],
    timeout: Duration,
) -> Option<HashMap<Uuid, Status>> {
    let body = json!({ "user_ids": ids }).to_string();
    let message = tokio::time::timeout(timeout, nats.request(QUERY_SUBJECT, body.into()))
        .await
        .ok()?
        .ok()?;
    let reply: Reply = serde_json::from_slice(&message.payload).ok()?;
    Some(
        reply
            .statuses
            .into_iter()
            .map(|e| (e.user_id, e.status))
            .collect(),
    )
}

#[derive(Deserialize)]
struct Changed {
    user_id: Uuid,
    status: Status,
}

/// `gateway.presence.changed` : livre `presence.updated` une fois à chaque ami `accepted` et à chaque co-membre de groupe. `group` : le
/// groupe de file (`core` en production), pour qu'une instance seule traite chaque message.
pub async fn run_subscriber(nats: async_nats::Client, pool: PgPool, group: String) {
    loop {
        match nats.queue_subscribe(CHANGED_SUBJECT, group.clone()).await {
            Ok(mut sub) => {
                while let Some(message) = sub.next().await {
                    let Ok(changed) = serde_json::from_slice::<Changed>(&message.payload) else {
                        tracing::warn!("gateway.presence.changed illisible, écarté");
                        continue;
                    };
                    if let Err(error) = fan_out(&nats, &pool, &changed).await {
                        tracing::warn!(%error, "presence.updated non livré");
                    }
                }
                tracing::warn!("abonnement de présence perdu, nouvel essai");
            }
            Err(error) => tracing::warn!(%error, "abonnement de présence impossible"),
        }
        tokio::time::sleep(RESUBSCRIBE).await;
    }
}

async fn fan_out(
    nats: &async_nats::Client,
    pool: &PgPool,
    changed: &Changed,
) -> Result<(), sqlx::Error> {
    // UNION déduplique ; un ami co-membre n'est livré qu'une fois. L'émetteur est exclu.
    let friends: Vec<Uuid> = sqlx::query_scalar(
        "SELECT CASE WHEN user_low = $1 THEN user_high ELSE user_low END \
           FROM friendships WHERE status = 'accepted' AND (user_low = $1 OR user_high = $1) \
         UNION \
         SELECT o.user_id FROM members me \
           JOIN spaces s ON s.id = me.space_id AND s.kind = 'group' \
           JOIN members o ON o.space_id = me.space_id AND o.user_id <> $1 \
           WHERE me.user_id = $1",
    )
    .bind(changed.user_id)
    .fetch_all(pool)
    .await?;
    let mut deliveries = Deliveries::default();
    for friend in friends {
        deliveries.push(
            friend,
            "presence.updated",
            json!({ "user_id": changed.user_id, "status": changed.status }),
        );
    }
    deliveries.publish(nats).await;
    Ok(())
}
