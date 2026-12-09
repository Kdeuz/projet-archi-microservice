//! Socle partagé : erreurs `problem+json`, vérification du jeton d'accès, `tracing`, outbox et
//! relais vers JetStream.
//!
//! Le consommateur idempotent attend la story 1.5.

pub mod auth;
pub mod error;
pub mod json;
pub mod outbox;
pub mod telemetry;

pub use auth::{AuthUser, Claims, TokenVerifier};
pub use error::{Problem, ProblemCode};
pub use json::ApiJson;
