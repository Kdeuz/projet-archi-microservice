//! Service `media` : fichiers (avatars), billets d'envoi, flux `MEDIA`.

pub mod config;
pub mod events;
pub mod routes;
pub mod state;

pub use routes::router;

/// Migrations du service, embarquées dans le binaire.
pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");
