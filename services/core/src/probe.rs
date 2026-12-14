//! Sonde OKR-1 (AD-35) : horloge, échantillons de latence, purge horaire.

use std::{num::NonZeroU32, sync::Arc, time::Duration};

use axum::{
    Json, Router,
    extract::State,
    http::StatusCode,
    routing::{get, post},
};
use common::{ApiJson, AuthUser, Problem, ProblemCode};
use governor::{
    Quota, RateLimiter,
    clock::{Clock, DefaultClock},
    state::keyed::DefaultKeyedStateStore,
};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{config::Config, conversations::internal, profiles, state::AppState, ts};

const MAX_LATENCY_MS: i64 = 60_000;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/clock", get(clock))
        .route("/latency-samples", post(latency_samples))
}

/// Un lot par fenêtre et par utilisateur, en mémoire (AD-25) : valable pour une seule instance
/// de `core`.
pub struct Limiter(RateLimiter<Uuid, DefaultKeyedStateStore<Uuid>, DefaultClock>);

impl Limiter {
    pub fn new(window: Duration) -> Self {
        let quota = Quota::with_period(window.max(Duration::from_millis(1)))
            .expect("période non nulle")
            .allow_burst(NonZeroU32::new(1).expect("1"));
        Self(RateLimiter::keyed(quota))
    }

    pub fn check(&self, user: Uuid) -> Result<(), Problem> {
        self.0.check_key(&user).map_err(|not_until| {
            let wait = not_until.wait_time_from(DefaultClock::default().now());
            Problem::new(ProblemCode::RateLimited).retry_after(wait.as_secs() + 1)
        })
    }

    /// Libère les clés revenues au repos.
    pub fn sweep(&self) {
        self.0.retain_recent();
        self.0.shrink_to_fit();
    }
}

/// `GET /clock`.
async fn clock(State(state): State<AppState>, _auth: AuthUser) -> Result<Json<Value>, Problem> {
    let now: String = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT {}",
        ts("clock_timestamp()")
    )))
    .fetch_one(&state.pool)
    .await
    .map_err(internal)?;
    Ok(Json(json!({ "now": now })))
}

#[derive(Deserialize)]
struct Sample {
    message_id: Uuid,
    latency_ms: i64,
}

#[derive(Deserialize)]
struct Batch {
    samples: Vec<Sample>,
}

/// `POST /latency-samples` : le lot est validé, puis limité, puis filtré par la requête.
async fn latency_samples(
    State(state): State<AppState>,
    auth: AuthUser,
    ApiJson(batch): ApiJson<Batch>,
) -> Result<StatusCode, Problem> {
    if batch.samples.len() > state.config.latency_batch_max {
        return Err(
            Problem::new(ProblemCode::ValidationFailed).with_field_error("samples", "too_many")
        );
    }
    state.latency_limiter.check(auth.user_id)?;
    let ids: Vec<Uuid> = batch.samples.iter().map(|s| s.message_id).collect();
    let ms: Vec<i64> = batch.samples.iter().map(|s| s.latency_ms).collect();
    let mut tx = state.pool.begin().await.map_err(internal)?;
    // Acteur supprimé : échantillons ignorés en silence ; sinon la suppression en cours attend.
    match profiles::lock_actor(&mut tx, auth.user_id).await {
        Ok(()) => {}
        Err(p) if p.code() == ProblemCode::DmRefused => return Ok(StatusCode::NO_CONTENT),
        Err(p) => return Err(p),
    }
    sqlx::query(
        "INSERT INTO latency_samples (message_id, recipient_id, latency_ms) \
         SELECT m.id, $3, s.ms::int \
         FROM unnest($1::uuid[], $2::bigint[]) AS s(id, ms) \
         JOIN messages m ON m.id = s.id \
         JOIN conversations cv ON cv.id = m.conversation_id \
         LEFT JOIN dm_pairs d ON d.conversation_id = cv.id \
         WHERE ($3 = d.user_low OR $3 = d.user_high \
                OR (cv.kind = 'channel' AND EXISTS (SELECT 1 FROM members mb \
                    WHERE mb.space_id = cv.space_id AND mb.user_id = $3))) \
           AND m.author_id IS DISTINCT FROM $3 \
           AND s.ms BETWEEN 0 AND $4",
    )
    .bind(&ids)
    .bind(&ms)
    .bind(auth.user_id)
    .bind(MAX_LATENCY_MS)
    .execute(&mut *tx)
    .await
    .map_err(internal)?;
    tx.commit().await.map_err(internal)?;
    Ok(StatusCode::NO_CONTENT)
}

/// Supprime les échantillons plus vieux que `retention`. Retourne leur nombre.
pub async fn purge_once(pool: &PgPool, retention: Duration) -> Result<u64, sqlx::Error> {
    sqlx::query("DELETE FROM latency_samples WHERE recorded_at < now() - make_interval(secs => $1)")
        .bind(retention.as_secs_f64())
        .execute(pool)
        .await
        .map(|r| r.rows_affected())
}

/// Purge à chaque intervalle, puis balaie le limiteur.
pub async fn run_purge_worker(pool: PgPool, config: Arc<Config>, limiter: Arc<Limiter>) {
    let mut tick = tokio::time::interval(config.purge_interval.max(Duration::from_secs(1)));
    loop {
        tick.tick().await;
        match purge_once(&pool, config.latency_sample_retention).await {
            Ok(n) if n > 0 => tracing::info!(deleted = n, "échantillons de latence purgés"),
            Ok(_) => {}
            Err(error) => tracing::warn!(%error, "purge des échantillons en échec"),
        }
        limiter.sweep();
    }
}
