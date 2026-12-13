//! Service `identity` : comptes, sessions, profil.

pub mod config;
pub mod events;
pub mod exports;
pub mod limits;
pub mod links;
pub mod mail;
pub mod purge;
pub mod routes;
pub mod security;
pub mod session_check;
pub mod state;
pub mod validation;

pub use routes::router;

/// Migrations du service, embarquées dans le binaire.
pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");
