//! Tests d'intégration de `core` : « vu » et « en train d'écrire » (E02-REQ-33 à 35).

mod support;

use axum::http::StatusCode;
use core_service::MIGRATOR;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use support::*;

/// A et B amis, leur MP ouvert et à `seq` 7 (sept messages de A).
async fn dm7(core: &Core) -> (Uuid, Uuid, Uuid) {
    let a = core.user("alice").await;
    let b = core.user("bob").await;
    core.make_friends(a, b, "bob").await;
    let r = core
        .call("POST", "/dms", a, Some(json!({ "user_id": b })))
        .await;
    assert_eq!(r.status, StatusCode::CREATED);
    let conv: Uuid = r.body["conversation_id"].as_str().unwrap().parse().unwrap();
    for _ in 0..7 {
        let t = token(7, KID, "messagerie", a, now() + 900);
        let req = axum::http::Request::builder()
            .method("POST")
            .uri(format!("/conversations/{conv}/messages"))
            .header(axum::http::header::COOKIE, format!("access_token={t}"))
            .header(axum::http::header::CONTENT_TYPE, "application/json")
            .header("idempotency-key", Uuid::now_v7().to_string())
            .body(axum::body::Body::from(
                json!({ "content": "x" }).to_string(),
            ))
            .unwrap();
        assert_eq!(core.send(req).await.status, StatusCode::CREATED);
    }
    (a, b, conv)
}

async fn put(core: &Core, user: Uuid, conv: Uuid, seq: i64) -> Reply {
    core.call(
        "PUT",
        &format!("/conversations/{conv}/read-marker"),
        user,
        Some(json!({ "seq": seq })),
    )
    .await
}

async fn position(core: &Core, conv: Uuid, user: Uuid) -> Option<i64> {
    sqlx::query_scalar(
        "SELECT last_read_seq FROM read_markers WHERE conversation_id = $1 AND user_id = $2",
    )
    .bind(conv)
    .bind(user)
    .fetch_optional(&core.pool)
    .await
    .unwrap()
}

async fn conv_seq(core: &Core, conv: Uuid) -> i64 {
    sqlx::query_scalar("SELECT seq FROM conversations WHERE id = $1")
        .bind(conv)
        .fetch_one(&core.pool)
        .await
        .unwrap()
}

fn marker_frame(conv: Uuid, user: Uuid, seq: i64) -> Value {
    json!({ "type": "read_marker.updated",
            "data": { "conversation_id": conv, "user_id": user, "last_read_seq": seq } })
}

async fn signal(core: &Core, user: Uuid, conv: Uuid) {
    core.nats
        .publish(
            "gateway.typing.started",
            json!({ "user_id": user, "conversation_id": conv })
                .to_string()
                .into(),
        )
        .await
        .unwrap();
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn position_is_stored_delivered_to_both_and_seq_is_unchanged(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b, conv) = dm7(&core).await;
    let mut frames = core.frames(&[a, b]).await;
    let r = put(&core, b, conv, 5).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(frames.next(a).await, marker_frame(conv, b, 5));
    assert_eq!(frames.next(b).await, marker_frame(conv, b, 5));
    assert_eq!(position(&core, conv, b).await, Some(5));
    assert_eq!(conv_seq(&core, conv).await, 7);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn position_never_steps_back(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b, conv) = dm7(&core).await;
    assert_eq!(put(&core, b, conv, 5).await.status, StatusCode::NO_CONTENT);
    let mut frames = core.frames(&[a, b]).await;
    assert_eq!(put(&core, b, conv, 3).await.status, StatusCode::NO_CONTENT);
    assert_eq!(position(&core, conv, b).await, Some(5));
    frames.none(a).await;
    frames.none(b).await;
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn position_is_bounded_by_the_conversation_seq(pool: PgPool) {
    let core = Core::new(pool).await;
    let (_, b, conv) = dm7(&core).await;
    assert_eq!(
        put(&core, b, conv, 999).await.status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(position(&core, conv, b).await, Some(7));
    assert_eq!(conv_seq(&core, conv).await, 7);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn without_friendship_only_the_author_gets_the_frame_and_the_list_hides_his_marker(
    pool: PgPool,
) {
    let core = Core::new(pool).await;
    let (a, b, conv) = dm7(&core).await;
    assert_eq!(put(&core, a, conv, 2).await.status, StatusCode::NO_CONTENT);
    let r = core.call("DELETE", &format!("/friends/{a}"), b, None).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let mut frames = core.frames(&[a, b]).await;
    assert_eq!(put(&core, b, conv, 5).await.status, StatusCode::NO_CONTENT);
    assert_eq!(frames.next(b).await, marker_frame(conv, b, 5));
    frames.none(a).await;
    let list = core.get("/conversations", a).await;
    let markers = list.body["conversations"][0]["read_markers"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(markers, vec![json!({ "user_id": a, "last_read_seq": 2 })]);
    // Un blocage met fin à l'amitié de la même façon.
    let c = core.user("carol").await;
    core.make_friends(a, c, "carol").await;
    let r = core
        .call("POST", "/dms", a, Some(json!({ "user_id": c })))
        .await;
    let conv2: Uuid = r.body["conversation_id"].as_str().unwrap().parse().unwrap();
    let t = token(7, KID, "messagerie", a, now() + 900);
    let req = axum::http::Request::builder()
        .method("POST")
        .uri(format!("/conversations/{conv2}/messages"))
        .header(axum::http::header::COOKIE, format!("access_token={t}"))
        .header(axum::http::header::CONTENT_TYPE, "application/json")
        .header("idempotency-key", Uuid::now_v7().to_string())
        .body(axum::body::Body::from(
            json!({ "content": "x" }).to_string(),
        ))
        .unwrap();
    assert_eq!(core.send(req).await.status, StatusCode::CREATED);
    let r = core.call("PUT", &format!("/blocks/{c}"), a, None).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let mut frames = core.frames(&[a, c]).await;
    assert_eq!(put(&core, c, conv2, 1).await.status, StatusCode::NO_CONTENT);
    assert_eq!(frames.next(c).await, marker_frame(conv2, c, 1));
    frames.none(a).await;
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn list_shows_own_and_peer_marker_while_friends_and_none_without_row(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b, conv) = dm7(&core).await;
    let list = core.get("/conversations", a).await;
    assert_eq!(list.body["conversations"][0]["read_markers"], json!([]));
    put(&core, a, conv, 3).await;
    put(&core, b, conv, 6).await;
    let list = core.get("/conversations", a).await;
    let mut markers = list.body["conversations"][0]["read_markers"]
        .as_array()
        .unwrap()
        .clone();
    markers.sort_by_key(|m| m["last_read_seq"].as_i64());
    assert_eq!(
        markers,
        vec![
            json!({ "user_id": a, "last_read_seq": 3 }),
            json!({ "user_id": b, "last_read_seq": 6 })
        ]
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn third_party_unknown_or_malformed_id_is_404(pool: PgPool) {
    let core = Core::new(pool).await;
    let (_, _, conv) = dm7(&core).await;
    let c = core.user("carol").await;
    assert_eq!(put(&core, c, conv, 1).await.status, StatusCode::NOT_FOUND);
    assert_eq!(
        put(&core, c, Uuid::now_v7(), 1).await.status,
        StatusCode::NOT_FOUND
    );
    let r = core
        .call(
            "PUT",
            "/conversations/pas-un-uuid/read-marker",
            c,
            Some(json!({ "seq": 1 })),
        )
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    // Le 404 passe avant la validation du corps.
    let r = core
        .call(
            "PUT",
            &format!("/conversations/{conv}/read-marker"),
            c,
            Some(json!({})),
        )
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    assert_eq!(core.count("SELECT count(*) FROM read_markers").await, 0);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn bad_body_is_422(pool: PgPool) {
    let core = Core::new(pool).await;
    let (_, b, conv) = dm7(&core).await;
    for body in [
        json!({}),
        json!({ "seq": "5" }),
        json!({ "seq": 1.5 }),
        json!({ "seq": -1 }),
        json!({ "seq": null }),
    ] {
        let r = core
            .call(
                "PUT",
                &format!("/conversations/{conv}/read-marker"),
                b,
                Some(body.clone()),
            )
            .await;
        assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(r.body["code"], "validation_failed");
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn typing_from_a_friend_reaches_the_peer_only_and_seq_is_unchanged(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b, conv) = dm7(&core).await;
    let mut frames = core.frames(&[a, b]).await;
    signal(&core, b, conv).await;
    assert_eq!(
        frames.next(a).await,
        json!({ "type": "typing.started", "data": { "conversation_id": conv, "user_id": b } })
    );
    frames.none(b).await;
    assert_eq!(conv_seq(&core, conv).await, 7);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn typing_from_a_third_party_a_former_friend_or_unknown_conversation_is_dropped(
    pool: PgPool,
) {
    let core = Core::new(pool).await;
    let (a, b, conv) = dm7(&core).await;
    let c = core.user("carol").await;
    let mut frames = core.frames(&[a, b, c]).await;
    signal(&core, c, conv).await;
    signal(&core, b, Uuid::now_v7()).await;
    core.nats
        .publish("gateway.typing.started", "pas du json".into())
        .await
        .unwrap();
    let r = core.call("DELETE", &format!("/friends/{a}"), b, None).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    frames.drain(a).await;
    frames.drain(b).await;
    signal(&core, b, conv).await;
    frames.none(a).await;
    frames.none(b).await;
    frames.none(c).await;
    // Un blocage met fin à l'amitié : la saisie est écartée aussi (INV-5).
    core.make_friends(a, c, "carol").await;
    let r = core
        .call("POST", "/dms", a, Some(json!({ "user_id": c })))
        .await;
    let conv2: Uuid = r.body["conversation_id"].as_str().unwrap().parse().unwrap();
    let r = core.call("PUT", &format!("/blocks/{a}"), c, None).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    frames.drain(a).await;
    signal(&core, c, conv2).await;
    frames.none(a).await;
}
