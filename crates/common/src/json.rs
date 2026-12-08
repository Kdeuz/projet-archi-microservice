//! Extracteur JSON dont le rejet est un `422 validation_failed` en `problem+json`.

use axum::{
    extract::{FromRequest, Request},
    response::IntoResponse,
};
use serde::de::DeserializeOwned;

use crate::error::{Problem, ProblemCode};

pub struct ApiJson<T>(pub T);

impl<S, T> FromRequest<S> for ApiJson<T>
where
    S: Send + Sync,
    T: DeserializeOwned,
{
    type Rejection = axum::response::Response;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        match axum::Json::<T>::from_request(req, state).await {
            Ok(axum::Json(value)) => Ok(Self(value)),
            Err(_) => Err(Problem::new(ProblemCode::ValidationFailed)
                .with_field_error("body", "invalid")
                .into_response()),
        }
    }
}
