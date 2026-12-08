//! Socle partagé : erreurs `problem+json`, vérification du jeton d'accès, `tracing`.
//!
//! Le relais d'outbox, l'enveloppe NATS et le consommateur idempotent attendent la story 3.

pub mod auth;
pub mod error;
pub mod json;
pub mod telemetry;

pub use auth::{AuthUser, Claims, TokenVerifier};
pub use error::{Problem, ProblemCode};
pub use json::ApiJson;
