//! Service `core` : amis, blocage, MP, flux `CORE`. La bibliothèque s'appelle
//! `core_service` : une lib `core` masquerait le `core` de Rust.

use axum::{Router, routing::get};
use common::{Problem, ProblemCode};

pub mod alerts;
pub mod audit;
pub mod blocks;
pub mod config;
pub mod conversations;
pub mod deletion;
pub mod delivery;
pub mod events;
pub mod exports;
pub mod friends;
pub mod invites;
pub mod members;
pub mod mentions;
pub mod messages;
pub mod moderation;
pub mod pairs;
pub mod permissions;
pub mod presence;
pub mod probe;
pub mod profiles;
pub mod rich;
pub mod roles;
pub mod sanctions;
pub mod servers;
pub mod settings;
pub mod signals;
pub mod spaces;
pub mod state;
pub mod threads;

use state::AppState;

/// Migrations du service, embarquées dans le binaire.
pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

/// Date en RFC 3339 UTC, à la milliseconde, pour une colonne `timestamptz`.
pub(crate) fn ts(column: &str) -> String {
    format!("to_char({column} AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS.MS\"Z\"')")
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/health", get(|| async {}))
        .merge(alerts::routes())
        .merge(audit::routes())
        .merge(friends::routes())
        .merge(invites::routes())
        .merge(blocks::routes())
        .merge(conversations::routes())
        .merge(members::routes())
        .merge(messages::routes())
        .merge(probe::routes())
        .merge(rich::routes())
        .merge(roles::routes())
        .merge(sanctions::routes())
        .merge(servers::routes())
        .merge(signals::routes())
        .merge(spaces::routes())
        .merge(threads::routes())
        .fallback(|| async { Problem::new(ProblemCode::NotFound) })
        .with_state(state)
}
