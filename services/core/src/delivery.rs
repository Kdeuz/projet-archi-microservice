//! Trames à livrer sur `delivery.<user_id>` après le commit (AD-30). Pas d'outbox : NATS core.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Deliveries(Vec<(Uuid, Value)>);

impl Deliveries {
    pub fn push(&mut self, user: Uuid, kind: &str, data: Value) {
        self.0.push((user, json!({ "type": kind, "data": data })));
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Publie chaque trame ; un échec se journalise en `warn` et n'en arrête aucune autre.
    pub async fn publish(self, nats: &async_nats::Client) {
        for (user, frame) in self.0 {
            if let Err(error) = nats
                .publish(format!("delivery.{user}"), frame.to_string().into())
                .await
            {
                tracing::warn!(%error, %user, "delivery non publiée");
            }
        }
    }
}
