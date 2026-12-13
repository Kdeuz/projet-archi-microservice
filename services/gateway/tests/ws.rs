//! Tests d'intégration de `gateway` : serveur réel sur `127.0.0.1:0`, NATS de `compose.test.yaml`.
//! Les tests tournent en parallèle sur un seul NATS : chaque test répond à `rpc.identity.session.check`
//! pour ses seuls `sid` et filtre `gateway.presence.changed` par son `user_id`.

mod support;

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use gateway::presence::Status;
use serde_json::json;
use support::*;
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use uuid::Uuid;
#[tokio::test]
async fn foreign_or_missing_origin_is_403() {
    let h = Harness::start(300).await;
    let (user, sid) = h.session(Status::Online);
    let cookie = Some(valid_token(user, sid));
    let e = h
        .connect_with(Some("http://evil.example"), cookie.clone())
        .await
        .unwrap_err();
    assert_eq!(status_of(e), 403);
    let e = h.connect_with(None, cookie).await.unwrap_err();
    assert_eq!(status_of(e), 403);
}

#[tokio::test]
async fn unknown_key_wrong_audience_or_missing_token_is_401() {
    let h = Harness::start(300).await;
    let (user, sid) = h.session(Status::Online);
    let unknown_kid = token(&SEED, "autre", "messagerie", user, sid, now() + 900);
    let wrong_aud = token(&SEED, KID, "media", user, sid, now() + 900);
    let other_key = token(&[9; 32], KID, "messagerie", user, sid, now() + 900);
    for cookie in [Some(unknown_kid), Some(wrong_aud), Some(other_key), None] {
        let e = h.connect_with(Some(ORIGIN), cookie).await.unwrap_err();
        assert_eq!(status_of(e), 401);
    }
}

#[tokio::test]
async fn expired_token_upgrades_then_closes_4001() {
    let h = Harness::start(300).await;
    let (user, sid) = h.session(Status::Online);
    let mut changes = h.watch(user).await;
    let expired = token(&SEED, KID, "messagerie", user, sid, now() - 10);
    let mut ws = h.connect_with(Some(ORIGIN), Some(expired)).await.unwrap();
    assert_eq!(close_code(&mut ws).await, 4001);
    changes.expect_none().await;
}

#[tokio::test]
async fn open_sends_presence_self_and_publishes_online_once() {
    let h = Harness::start(300).await;
    let (user, sid) = h.session(Status::Online);
    let mut changes = h.watch(user).await;
    let mut ws = h.connect(user, sid).await;
    expect_self(&mut ws, "online", "online").await;
    changes.expect("online").await;
    changes.expect_none().await;
}

#[tokio::test]
async fn inactive_session_at_open_closes_4003_without_presence() {
    let h = Harness::start(300).await;
    let (user, sid) = (Uuid::now_v7(), Uuid::now_v7());
    h.answer(sid, false, Status::Offline, Duration::ZERO);
    let mut changes = h.watch(user).await;
    let mut ws = h.connect(user, sid).await;
    assert_eq!(close_code(&mut ws).await, 4003);
    changes.expect_none().await;
}

#[tokio::test]
async fn unanswered_check_closes_1013_after_500ms_without_presence() {
    let h = Harness::start(300).await;
    let (user, sid) = (Uuid::now_v7(), Uuid::now_v7()); // aucun répondeur ne connaît ce sid
    let mut changes = h.watch(user).await;
    let started = std::time::Instant::now();
    let mut ws = h.connect(user, sid).await;
    assert_eq!(close_code(&mut ws).await, 1013);
    assert!(started.elapsed() >= Duration::from_millis(500));
    changes.expect_none().await;
}

#[tokio::test]
async fn chosen_event_updates_self_and_publishes() {
    let h = Harness::start(300).await;
    let (user, sid) = h.session(Status::Online);
    let mut changes = h.watch(user).await;
    let mut ws = h.connect(user, sid).await;
    expect_self(&mut ws, "online", "online").await;
    changes.expect("online").await;
    h.chosen(user, "dnd").await;
    expect_self(&mut ws, "dnd", "dnd").await;
    changes.expect("dnd").await;
}

#[tokio::test]
async fn idle_for_the_delay_turns_away_then_activity_restores() {
    let h = Harness::start(1).await;
    let (user, sid) = h.session(Status::Online);
    let mut changes = h.watch(user).await;
    let mut ws = h.connect(user, sid).await;
    expect_self(&mut ws, "online", "online").await;
    changes.expect("online").await;
    expect_self(&mut ws, "online", "away").await;
    changes.expect("away").await;
    activity(&mut ws).await;
    expect_self(&mut ws, "online", "online").await;
    changes.expect("online").await;
}

#[tokio::test]
async fn activity_that_changes_nothing_publishes_nothing() {
    let h = Harness::start(300).await;
    let (user, sid) = h.session(Status::Online);
    let mut changes = h.watch(user).await;
    let mut ws = h.connect(user, sid).await;
    expect_self(&mut ws, "online", "online").await;
    changes.expect("online").await;
    activity(&mut ws).await;
    activity(&mut ws).await;
    ws.send(Message::text("pas du json")).await.unwrap();
    changes.expect_none().await;
    expect_silence(&mut ws).await;
}

#[tokio::test]
async fn chosen_offline_is_seen_offline() {
    let h = Harness::start(300).await;
    let (user, sid) = h.session(Status::Online);
    let mut changes = h.watch(user).await;
    let mut ws = h.connect(user, sid).await;
    expect_self(&mut ws, "online", "online").await;
    changes.expect("online").await;
    h.chosen(user, "offline").await;
    expect_self(&mut ws, "offline", "offline").await;
    changes.expect("offline").await;
}

#[tokio::test]
async fn offline_is_published_once_after_the_last_connection_closes() {
    let h = Harness::start(300).await;
    let (user, sid) = h.session(Status::Online);
    let sid2 = Uuid::now_v7();
    h.answer(sid2, true, Status::Online, Duration::ZERO);
    let mut changes = h.watch(user).await;
    let mut first = h.connect(user, sid).await;
    expect_self(&mut first, "online", "online").await;
    changes.expect("online").await;
    let mut second = h.connect(user, sid2).await;
    expect_self(&mut second, "online", "online").await;
    changes.expect_none().await;

    first.close(None).await.unwrap();
    changes.expect_none().await;
    second.close(None).await.unwrap();
    changes.expect("offline").await;
    changes.expect_none().await;
}

#[tokio::test]
async fn presence_self_goes_only_to_the_users_own_connections() {
    let h = Harness::start(300).await;
    let (a, sid_a) = h.session(Status::Online);
    let (b, sid_b) = h.session(Status::Online);
    let mut ws_a = h.connect(a, sid_a).await;
    let mut ws_b = h.connect(b, sid_b).await;
    expect_self(&mut ws_a, "online", "online").await;
    expect_self(&mut ws_b, "online", "online").await;
    h.chosen(a, "dnd").await;
    expect_self(&mut ws_a, "dnd", "dnd").await;
    expect_silence(&mut ws_b).await;
}

#[tokio::test]
async fn revocation_closes_only_the_revoked_session() {
    let h = Harness::start(300).await;
    let (user, sid1) = h.session(Status::Online);
    let sid2 = Uuid::now_v7();
    h.answer(sid2, true, Status::Online, Duration::ZERO);
    let mut a1 = h.connect(user, sid1).await;
    let mut a2 = h.connect(user, sid2).await;
    expect_self(&mut a1, "online", "online").await;
    expect_self(&mut a2, "online", "online").await;
    h.publish_event(
        "identity.session.revoked",
        json!({ "user_id": user, "session_ids": [sid1] }),
    )
    .await;
    assert_eq!(close_code(&mut a1).await, 4003);
    expect_silence(&mut a2).await;
    h.chosen(user, "dnd").await;
    expect_self(&mut a2, "dnd", "dnd").await;
}

#[tokio::test]
async fn user_deleted_closes_every_socket_of_the_account_only() {
    let h = Harness::start(300).await;
    let (user, sid1) = h.session(Status::Online);
    let sid2 = Uuid::now_v7();
    h.answer(sid2, true, Status::Online, Duration::ZERO);
    let (other, sid3) = h.session(Status::Online);
    let mut a1 = h.connect(user, sid1).await;
    let mut a2 = h.connect(user, sid2).await;
    let mut b = h.connect(other, sid3).await;
    expect_self(&mut a1, "online", "online").await;
    expect_self(&mut a2, "online", "online").await;
    expect_self(&mut b, "online", "online").await;
    h.publish_event("identity.user.deleted", json!({ "user_id": user }))
        .await;
    assert_eq!(close_code(&mut a1).await, 4003);
    assert_eq!(close_code(&mut a2).await, 4003);
    expect_silence(&mut b).await;
}

#[tokio::test]
async fn revocation_during_the_check_closes_4003_without_presence() {
    let h = Harness::start(300).await;
    let (user, sid) = (Uuid::now_v7(), Uuid::now_v7());
    h.answer(sid, true, Status::Online, Duration::from_millis(350));
    let mut changes = h.watch(user).await;
    let mut ws = h.connect(user, sid).await;
    h.publish_event(
        "identity.session.revoked",
        json!({ "user_id": user, "session_ids": [sid] }),
    )
    .await;
    assert_eq!(close_code(&mut ws).await, 4003);
    changes.expect_none().await;
}

#[tokio::test]
async fn an_open_socket_outlives_its_access_token() {
    let h = Harness::start(300).await;
    let (user, sid) = h.session(Status::Online);
    let short = token(&SEED, KID, "messagerie", user, sid, now() + 2);
    let mut ws = h.connect_with(Some(ORIGIN), Some(short)).await.unwrap();
    expect_self(&mut ws, "online", "online").await;
    tokio::time::sleep(Duration::from_millis(3200)).await;
    h.chosen(user, "dnd").await;
    expect_self(&mut ws, "dnd", "dnd").await;
}

#[tokio::test]
async fn health_is_200() {
    let h = Harness::start(300).await;
    let body = reqwest_free_get(h.addr).await;
    assert!(body.starts_with("HTTP/1.1 200"));
}

async fn reqwest_free_get(addr: std::net::SocketAddr) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut s = TcpStream::connect(addr).await.unwrap();
    s.write_all(b"GET /health HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n")
        .await
        .unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).await.unwrap();
    out
}

#[tokio::test]
async fn open_adds_no_message_to_the_identity_stream() {
    let h = Harness::start(300).await;
    let (user, sid) = h.session(Status::Online);
    let mut ws = h.connect(user, sid).await;
    expect_self(&mut ws, "online", "online").await;
    let stream = h.js.get_stream("IDENTITY").await.unwrap();
    let error = stream
        .get_last_raw_message_by_subject(CHECK_SUBJECT)
        .await
        .unwrap_err();
    assert_eq!(
        error.kind(),
        async_nats::jetstream::stream::LastRawMessageErrorKind::NoMessageFound
    );
}

/// Les gateways des autres tests répondent aussi : on lit toutes les réponses reçues en 400 ms.
async fn presence_replies(h: &Harness, ids: &[Uuid]) -> Vec<serde_json::Value> {
    use futures_util::StreamExt;
    let inbox = h.nats.new_inbox();
    let mut sub = h.nats.subscribe(inbox.clone()).await.unwrap();
    h.nats.flush().await.unwrap();
    h.nats
        .publish_with_reply(
            "rpc.gateway.presence.query",
            inbox,
            json!({ "user_ids": ids }).to_string().into(),
        )
        .await
        .unwrap();
    let mut out = vec![];
    while let Ok(Some(m)) = tokio::time::timeout(Duration::from_millis(400), sub.next()).await {
        out.push(serde_json::from_slice(&m.payload).unwrap());
    }
    out
}

#[tokio::test]
async fn delivery_reaches_every_ready_socket_of_the_user_and_nobody_else() {
    let h = Harness::start(300).await;
    let (user, sid) = h.session(Status::Online);
    let (other, other_sid) = h.session(Status::Online);
    let mut a = h.connect(user, sid).await;
    let mut b = h.connect(user, sid).await;
    let mut o = h.connect(other, other_sid).await;
    expect_self(&mut a, "online", "online").await;
    expect_self(&mut b, "online", "online").await;
    expect_self(&mut o, "online", "online").await;

    let body = json!({ "type": "friendship.updated", "data": { "status": "accepted" } });
    h.nats
        .publish(format!("delivery.{user}"), body.to_string().into())
        .await
        .unwrap();
    h.nats
        .publish("delivery.not-a-uuid", body.to_string().into())
        .await
        .unwrap();
    assert_eq!(frame(&mut a).await, body);
    assert_eq!(frame(&mut b).await, body);
    expect_silence(&mut o).await;
}

#[tokio::test]
async fn presence_responder_answers_published_status_and_offline_for_unknown() {
    let h = Harness::start(300).await;
    let (user, sid) = h.session(Status::Dnd);
    let mut ws = h.connect(user, sid).await;
    expect_self(&mut ws, "dnd", "dnd").await;
    let unknown = Uuid::now_v7();

    let replies = presence_replies(&h, &[user, unknown]).await;
    let statuses: Vec<_> = replies
        .iter()
        .flat_map(|r| r["statuses"].as_array().unwrap().clone())
        .collect();
    assert!(statuses.contains(&json!({ "user_id": user, "status": "dnd" })));
    assert!(statuses.contains(&json!({ "user_id": unknown, "status": "offline" })));
}

/// Abonnement aux `gateway.typing.started` d'un utilisateur.
async fn watch_typing(
    h: &Harness,
    user: Uuid,
) -> tokio::sync::mpsc::UnboundedReceiver<serde_json::Value> {
    let mut sub = h.nats.subscribe("gateway.typing.started").await.unwrap();
    h.nats.flush().await.unwrap();
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    tokio::spawn(async move {
        while let Some(m) = sub.next().await {
            let v: serde_json::Value = serde_json::from_slice(&m.payload).unwrap();
            if v["user_id"] == json!(user) {
                let _ = tx.send(v);
            }
        }
    });
    rx
}

#[tokio::test]
async fn two_typing_frames_within_a_second_publish_once() {
    let h = Harness::start(300).await;
    let (user, sid) = h.session(Status::Online);
    let mut seen = watch_typing(&h, user).await;
    let mut ws = h.connect(user, sid).await;
    expect_self(&mut ws, "online", "online").await;
    let conversation = Uuid::now_v7();
    typing(&mut ws, conversation).await;
    typing(&mut ws, conversation).await;
    let first = tokio::time::timeout(Duration::from_secs(5), seen.recv())
        .await
        .expect("publication attendue")
        .unwrap();
    assert_eq!(
        first,
        json!({ "user_id": user, "conversation_id": conversation })
    );
    let second = tokio::time::timeout(Duration::from_millis(600), seen.recv()).await;
    assert!(
        second.is_err(),
        "une seule publication attendue, reçu {second:?}"
    );
    // 3 s après la publication, la trame suivante passe de nouveau.
    tokio::time::sleep(Duration::from_millis(2500)).await;
    typing(&mut ws, conversation).await;
    let third = tokio::time::timeout(Duration::from_secs(5), seen.recv())
        .await
        .expect("publication attendue après 3 s")
        .unwrap();
    assert_eq!(third["conversation_id"], json!(conversation));
}

#[tokio::test]
async fn typing_with_a_missing_or_invalid_conversation_is_ignored_and_keeps_the_throttle_free() {
    let h = Harness::start(300).await;
    let (user, sid) = h.session(Status::Online);
    let mut seen = watch_typing(&h, user).await;
    let mut ws = h.connect(user, sid).await;
    expect_self(&mut ws, "online", "online").await;
    for data in [
        json!({}),
        json!({ "conversation_id": "pas-un-uuid" }),
        json!({ "conversation_id": 7 }),
    ] {
        ws.send(Message::text(
            json!({ "type": "typing", "data": data }).to_string(),
        ))
        .await
        .unwrap();
    }
    ws.send(Message::text(json!({ "type": "typing" }).to_string()))
        .await
        .unwrap();
    let none = tokio::time::timeout(Duration::from_millis(600), seen.recv()).await;
    assert!(none.is_err(), "aucune publication attendue, reçu {none:?}");
    let conversation = Uuid::now_v7();
    typing(&mut ws, conversation).await;
    let got = tokio::time::timeout(Duration::from_secs(5), seen.recv())
        .await
        .expect("publication attendue")
        .unwrap();
    assert_eq!(got["conversation_id"], json!(conversation));
}
