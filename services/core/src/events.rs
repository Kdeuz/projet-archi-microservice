//! Effets de `core` sur les événements de `IDENTITY` (consommateur durable `core`).

use async_nats::jetstream::object_store::ObjectStore;
use common::{
    consumer::{Envelope, EventHandler},
    outbox::BoxError,
};
use sqlx::PgConnection;

use crate::{deletion, exports, profiles};

/// Gestionnaire du consommateur `core` sur `IDENTITY`. `store` : le seau `export-parts`.
pub struct Handler {
    pub store: ObjectStore,
}

impl EventHandler for Handler {
    type Done = ();

    async fn handle(&self, tx: &mut PgConnection, envelope: &Envelope) -> Result<(), BoxError> {
        match envelope.kind.as_str() {
            "identity.profile.updated" => profiles::apply_update(tx, envelope).await,
            "identity.user.deleted" => deletion::anonymize(tx, envelope).await,
            "identity.export.requested" => exports::write_parts(tx, &self.store, envelope).await,
            _ => Ok(()),
        }
    }
}
