//! Socle partagé : erreurs `problem+json`, vérification du jeton d'accès et des billets, `tracing`,
//! outbox, relais vers JetStream, consommateur durable et idempotent.

pub mod auth;
pub mod consumer;
pub mod error;
pub mod export;
pub mod json;
pub mod outbox;
pub mod service;
pub mod telemetry;
pub mod ticket;

pub use auth::{AuthUser, Claims, TokenVerifier};
pub use error::{Problem, ProblemCode};
pub use json::{ApiJson, ApiQuery};
