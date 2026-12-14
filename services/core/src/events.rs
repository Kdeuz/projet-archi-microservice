//! Effets de `core` sur les événements de `IDENTITY` (consommateur durable `core`).

use async_nats::jetstream::object_store::ObjectStore;
use common::{
    consumer::{Envelope, EventHandler},
    outbox::BoxError,
};
use sqlx::PgConnection;

use crate::{deletion, delivery::Deliveries, exports, profiles};

/// Gestionnaire du consommateur `core` sur `IDENTITY`. `store` : le seau `export-parts` ;
/// `nats` : la publication des trames après le commit.
pub struct Handler {
    pub store: ObjectStore,
    pub nats: async_nats::Client,
}

impl EventHandler for Handler {
    type Done = Deliveries;

    async fn handle(
        &self,
        tx: &mut PgConnection,
        envelope: &Envelope,
    ) -> Result<Deliveries, BoxError> {
        match envelope.kind.as_str() {
            "identity.profile.updated" => {
                profiles::apply_update(tx, envelope).await?;
                Ok(Deliveries::default())
            }
            "identity.user.deleted" => deletion::anonymize(tx, envelope).await,
            "identity.export.requested" => {
                exports::write_parts(tx, &self.store, envelope).await?;
                Ok(Deliveries::default())
            }
            _ => Ok(Deliveries::default()),
        }
    }

    async fn after_commit(&self, done: Deliveries) -> Result<(), BoxError> {
        done.publish(&self.nats).await;
        Ok(())
    }
}
