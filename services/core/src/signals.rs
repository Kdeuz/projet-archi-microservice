//! Signaux éphémères d'un MP : position de lecture « vu » (AD-33) et « en train d'écrire »
//! (AD-32). Aucun ne touche `conversations.seq` (AD-29).

use std::time::Duration;

use axum::{
    Router,
    body::Bytes,
    extract::{Path, State},
    http::StatusCode,
    routing::put,
};
use common::{AuthUser, Problem, ProblemCode};
use futures_util::StreamExt;
use serde::Deserialize;
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    conversations::{Access, Scope, friends, internal, recipients},
    delivery::Deliveries,
    messages::{Write, begin},
    state::AppState,
};

pub const TYPING_SUBJECT: &str = "gateway.typing.started";
const RESUBSCRIBE: Duration = Duration::from_secs(5);

pub fn routes() -> Router<AppState> {
    Router::new().route(
        "/conversations/{conversation_id}/read-marker",
        put(set_read_marker),
    )
}

#[derive(Deserialize)]
struct MarkerBody {
    seq: i64,
}

fn validation(field: &str) -> Problem {
    Problem::new(ProblemCode::ValidationFailed).with_field_error(field, "invalid")
}

/// `PUT /conversations/{id}/read-marker`. Le `404` d'accès passe avant la validation du corps.
async fn set_read_marker(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(conversation_id): Path<String>,
    body: Bytes,
) -> Result<StatusCode, Problem> {
    let access = Access::load(&state.pool, &conversation_id, auth.user_id).await?;
    let MarkerBody { seq } = serde_json::from_slice(&body).map_err(|_| validation("seq"))?;
    if seq < 0 {
        return Err(validation("seq"));
    }
    let mut tx = begin(&state, &access, Write::Other).await?;
    let old: i64 = sqlx::query_scalar(
        "SELECT last_read_seq FROM read_markers \
         WHERE conversation_id = $1 AND user_id = $2 FOR UPDATE",
    )
    .bind(access.conversation_id)
    .bind(access.me)
    .fetch_optional(&mut *tx)
    .await
    .map_err(internal)?
    .unwrap_or(0);
    let new: i64 = sqlx::query_scalar(
        "INSERT INTO read_markers (conversation_id, user_id, last_read_seq) \
         VALUES ($1, $2, GREATEST($4::bigint, LEAST($3::bigint, \
                 (SELECT seq FROM conversations WHERE id = $1)))) \
         ON CONFLICT (conversation_id, user_id) DO UPDATE \
         SET last_read_seq = GREATEST(read_markers.last_read_seq, EXCLUDED.last_read_seq), \
             updated_at = now() \
         RETURNING last_read_seq",
    )
    .bind(access.conversation_id)
    .bind(access.me)
    .bind(seq)
    .bind(old)
    .fetch_one(&mut *tx)
    .await
    .map_err(internal)?;
    let users: Vec<Uuid> = match access.scope {
        Scope::Group { .. } => recipients(&mut tx, &access).await?,
        // Dans un salon, la lecture reste privée : seules les connexions de `me` la reçoivent.
        Scope::Channel { .. } => vec![access.me],
        Scope::Dm { other } => {
            let peer_sees = match access.pair() {
                Some(pair) => friends(&mut tx, pair).await?,
                None => false,
            };
            std::iter::once(access.me)
                .chain(other.filter(|_| peer_sees))
                .collect()
        }
    };
    tx.commit().await.map_err(internal)?;
    if new > old {
        let data = json!({
            "conversation_id": access.conversation_id,
            "user_id": access.me,
            "last_read_seq": new,
        });
        let mut deliveries = Deliveries::default();
        for user in users {
            deliveries.push(user, "read_marker.updated", data.clone());
        }
        deliveries.publish(&state.nats).await;
    }
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct Typing {
    user_id: Uuid,
    conversation_id: Uuid,
}

/// `gateway.typing.started` : livre `typing.started` à l'autre participant d'un MP entre amis.
/// Tout le reste est écarté en silence (AD-32). `group` : le groupe de file (`core` en production).
pub async fn run_typing_subscriber(nats: async_nats::Client, pool: PgPool, group: String) {
    loop {
        match nats.queue_subscribe(TYPING_SUBJECT, group.clone()).await {
            Ok(mut sub) => {
                while let Some(message) = sub.next().await {
                    let Ok(typing) = serde_json::from_slice::<Typing>(&message.payload) else {
                        tracing::warn!("gateway.typing.started illisible, écarté");
                        continue;
                    };
                    if let Err(error) = deliver_typing(&nats, &pool, &typing).await {
                        tracing::warn!(%error, "typing.started non livré");
                    }
                }
                tracing::warn!("abonnement de saisie perdu, nouvel essai");
            }
            Err(error) => tracing::warn!(%error, "abonnement de saisie impossible"),
        }
        tokio::time::sleep(RESUBSCRIBE).await;
    }
}

async fn deliver_typing(
    nats: &async_nats::Client,
    pool: &PgPool,
    typing: &Typing,
) -> Result<(), sqlx::Error> {
    let Ok(access) = Access::of(pool, typing.conversation_id, typing.user_id).await else {
        return Ok(());
    };
    let mut conn = pool.acquire().await?;
    if let Scope::Group { space_id } | Scope::Channel { space_id } = access.scope {
        // E05-REQ-38 : la saisie d'un muet est écartée sans erreur.
        let muted: bool = sqlx::query_scalar(
            "SELECT COALESCE((SELECT muted_until > now() FROM members \
             WHERE space_id = $1 AND user_id = $2), false)",
        )
        .bind(space_id)
        .bind(access.me)
        .fetch_one(&mut *conn)
        .await?;
        if muted {
            return Ok(());
        }
    }
    let targets: Vec<Uuid> = match access.scope {
        Scope::Group { .. } | Scope::Channel { .. } => match recipients(&mut conn, &access).await {
            Ok(users) => users.into_iter().filter(|u| *u != access.me).collect(),
            Err(_) => {
                tracing::warn!("membres illisibles, typing.started écarté");
                return Ok(());
            }
        },
        Scope::Dm { other } => {
            let (Some(other), Some(pair)) = (other, access.pair()) else {
                return Ok(());
            };
            match friends(&mut conn, pair).await {
                Ok(true) => vec![other],
                Ok(false) => return Ok(()),
                Err(_) => {
                    tracing::warn!("amitié illisible, typing.started écarté");
                    return Ok(());
                }
            }
        }
    };
    let mut deliveries = Deliveries::default();
    for user in targets {
        deliveries.push(
            user,
            "typing.started",
            json!({ "conversation_id": access.conversation_id, "user_id": access.me }),
        );
    }
    deliveries.publish(nats).await;
    Ok(())
}
