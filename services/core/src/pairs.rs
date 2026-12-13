//! Paire d'utilisateurs et verrou transactionnel (AD-31).

use common::Problem;
use sqlx::PgConnection;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pair {
    pub low: Uuid,
    pub high: Uuid,
}

impl Pair {
    pub fn new(a: Uuid, b: Uuid) -> Self {
        if a < b {
            Self { low: a, high: b }
        } else {
            Self { low: b, high: a }
        }
    }

    /// Prend `pg_advisory_xact_lock` sur la paire ; relâché au commit ou au rollback.
    pub async fn lock(&self, tx: &mut PgConnection) -> Result<(), Problem> {
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(format!("{}{}", self.low, self.high))
            .execute(tx)
            .await
            .map_err(Problem::internal)?;
        Ok(())
    }
}

/// `blocker` bloque-t-il `blocked` ?
pub async fn blocked(tx: &mut PgConnection, blocker: Uuid, blocked: Uuid) -> Result<bool, Problem> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM blocks WHERE blocker_id = $1 AND blocked_id = $2)",
    )
    .bind(blocker)
    .bind(blocked)
    .fetch_one(tx)
    .await
    .map_err(Problem::internal)
}
