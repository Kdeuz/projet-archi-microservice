//! Consommateur JetStream éphémère sur `IDENTITY` (AD-19) : livraison `new`, sans accusé, effets
//! idempotents. `rpc.identity.session.check` couvre les redémarrages.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use async_nats::jetstream::{
    self,
    consumer::{
        AckPolicy, DeliverPolicy,
        pull::{Config as PullConfig, Stream as Messages},
    },
};
use common::outbox::BoxError;
use futures_util::StreamExt;
use serde::Deserialize;
use serde_json::Value;
use uuid::Uuid;

use crate::presence::{Registry, Status};

pub const STREAM: &str = "IDENTITY";
pub const FILTERS: [&str; 3] = [
    "identity.presence.chosen",
    "identity.session.revoked",
    "identity.user.deleted",
];
const RETRY: Duration = Duration::from_secs(5);

#[derive(Deserialize)]
struct Envelope {
    #[serde(rename = "type")]
    kind: String,
    data: Value,
}

#[derive(Deserialize)]
struct UserDeleted {
    user_id: Uuid,
}

#[derive(Deserialize)]
struct Chosen {
    user_id: Uuid,
    status: Status,
}

#[derive(Deserialize)]
struct Revoked {
    session_ids: Vec<Uuid>,
}

/// Crée le consommateur éphémère et rend son flux de messages. Les tests l'attendent avant de
/// publier.
pub async fn open(js: &jetstream::Context) -> Result<Messages, BoxError> {
    let stream = js.get_stream(STREAM).await?;
    let consumer = stream
        .create_consumer(PullConfig {
            deliver_policy: DeliverPolicy::New,
            ack_policy: AckPolicy::None,
            filter_subjects: FILTERS.iter().map(|s| (*s).to_owned()).collect(),
            ..Default::default()
        })
        .await?;
    Ok(consumer.messages().await?)
}

/// Applique les messages jusqu'à la fin du flux ou à la première erreur (battement manquant,
/// requête de tirage échouée) : `run` recrée alors le consommateur.
pub async fn consume(mut messages: Messages, registry: Arc<Registry>) {
    while let Some(next) = messages.next().await {
        match next {
            Ok(message) => apply(&registry, &message.payload),
            Err(error) => {
                tracing::warn!(%error, "consommateur : flux coupé, recréation");
                return;
            }
        }
    }
}

fn apply(registry: &Registry, payload: &[u8]) {
    let Ok(envelope) = serde_json::from_slice::<Envelope>(payload) else {
        tracing::warn!("enveloppe illisible, message écarté");
        return;
    };
    match envelope.kind.as_str() {
        "identity.presence.chosen" => {
            if let Ok(c) = serde_json::from_value::<Chosen>(envelope.data) {
                registry.set_chosen(c.user_id, c.status, Instant::now());
            }
        }
        "identity.session.revoked" => {
            if let Ok(r) = serde_json::from_value::<Revoked>(envelope.data) {
                registry.revoke(&r.session_ids);
            }
        }
        "identity.user.deleted" => {
            if let Ok(d) = serde_json::from_value::<UserDeleted>(envelope.data) {
                registry.revoke_user(d.user_id);
            }
        }
        _ => {}
    }
}

/// Boucle de reprise : flux absent ou flux de messages coupé, nouvel essai après 5 s.
pub async fn run(js: jetstream::Context, registry: Arc<Registry>) {
    loop {
        match open(&js).await {
            Ok(messages) => consume(messages, registry.clone()).await,
            Err(error) => {
                tracing::warn!(%error, "consommateur : flux {STREAM} indisponible, nouvel essai");
            }
        }
        tokio::time::sleep(RETRY).await;
    }
}
