//! Tests d'intégration de `gateway` : serveur réel sur `127.0.0.1:0`, NATS de `compose.test.yaml`.
//! Les tests tournent en parallèle sur un seul NATS : chaque test répond à `identity.session.check`
//! pour ses seuls `sid` et filtre `gateway.presence.changed` par son `user_id`.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use async_nats::Client;
use base64::{Engine, engine::general_purpose::STANDARD};
use ed25519_dalek::SigningKey;
use futures_util::{SinkExt, StreamExt};
use gateway::{
    config::Config,
    events,
    presence::{Registry, Status},
    router,
    state::AppState,
};
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use serde_json::{Value, json};
use tokio::{net::TcpStream, sync::mpsc};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, connect_async,
    tungstenite::{Error as WsError, Message, client::IntoClientRequest},
};
use uuid::Uuid;

const ORIGIN: &str = "http://localhost:8080";
const KID: &str = "test-1";
const SEED: [u8; 32] = [7; 32];

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

fn encoding_key(seed: &[u8; 32]) -> EncodingKey {
    let mut der = vec![
        0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x04, 0x22, 0x04,
        0x20,
    ];
    der.extend_from_slice(seed);
    EncodingKey::from_ed_der(&der)
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

fn token(seed: &[u8; 32], kid: &str, aud: &str, user: Uuid, sid: Uuid, exp: u64) -> String {
    let mut header = Header::new(Algorithm::EdDSA);
    header.kid = Some(kid.into());
    let claims =
        json!({ "iss": "identity", "aud": aud, "sub": user, "sid": sid, "iat": now(), "exp": exp });
    encode(&header, &claims, &encoding_key(seed)).unwrap()
}

fn valid_token(user: Uuid, sid: Uuid) -> String {
    token(&SEED, KID, "messagerie", user, sid, now() + 900)
}

/// Réponses simulées d'`identity` : `sid -> (active, état choisi, délai)`.
type Sessions = Arc<Mutex<HashMap<Uuid, (bool, Status, Duration)>>>;

struct Harness {
    addr: std::net::SocketAddr,
    nats: Client,
    js: async_nats::jetstream::Context,
    sessions: Sessions,
}

impl Harness {
    async fn start(idle_after_seconds: u64) -> Self {
        let url = std::env::var("NATS_URL").unwrap_or_else(|_| "nats://127.0.0.1:4223".into());
        let public = STANDARD.encode(SigningKey::from_bytes(&SEED).verifying_key().to_bytes());
        let config = Config::from_lookup(|k| match k {
            "NATS_URL" => Some(url.clone()),
            "IDENTITY_JWT_PUBLIC_KEYS" => Some(format!("{KID}={public}")),
            "WEB_ORIGIN" => Some(ORIGIN.into()),
            "IDLE_AFTER_SECONDS" => Some(idle_after_seconds.to_string()),
            _ => None,
        })
        .unwrap();
        let nats = async_nats::connect(&config.nats_url).await.unwrap();
        let js = async_nats::jetstream::new(nats.clone());
        common::outbox::ensure_stream(&js, "IDENTITY", &["identity.>"])
            .await
            .unwrap();

        let (changes_tx, changes_rx) = mpsc::unbounded_channel();
        let registry = Arc::new(Registry::new(config.idle_after, changes_tx));
        let state = AppState::new(&config, registry.clone(), nats.clone()).unwrap();
        let messages = events::open(&js).await.unwrap();
        tokio::spawn(events::consume(messages, registry.clone()));
        tokio::spawn(gateway::run_publisher(nats.clone(), changes_rx));
        tokio::spawn(gateway::run_sweeper(registry));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, router(state)).await.unwrap() });

        let sessions: Sessions = Arc::default();
        let mut sub = nats.subscribe("identity.session.check").await.unwrap();
        let (responder_nats, known) = (nats.clone(), sessions.clone());
        tokio::spawn(async move {
            while let Some(message) = sub.next().await {
                let sid: Uuid =
                    serde_json::from_slice::<Value>(&message.payload).unwrap()["session_id"]
                        .as_str()
                        .unwrap()
                        .parse()
                        .unwrap();
                let Some((active, chosen, delay)) = known.lock().unwrap().get(&sid).copied() else {
                    continue; // sid d'un autre test : pas de réponse
                };
                let (nats, reply) = (responder_nats.clone(), message.reply.clone().unwrap());
                tokio::spawn(async move {
                    tokio::time::sleep(delay).await;
                    let body = json!({ "active": active, "chosen_presence": chosen });
                    nats.publish(reply, body.to_string().into()).await.unwrap();
                });
            }
        });
        Self {
            addr,
            nats,
            js,
            sessions,
        }
    }

    fn answer(&self, sid: Uuid, active: bool, chosen: Status, delay: Duration) {
        self.sessions
            .lock()
            .unwrap()
            .insert(sid, (active, chosen, delay));
    }

    /// Session connue d'`identity` : état choisi `chosen`, réponse immédiate.
    fn session(&self, chosen: Status) -> (Uuid, Uuid) {
        let (user, sid) = (Uuid::now_v7(), Uuid::now_v7());
        self.answer(sid, true, chosen, Duration::ZERO);
        (user, sid)
    }

    async fn connect_with(
        &self,
        origin: Option<&str>,
        cookie: Option<String>,
    ) -> Result<Ws, WsError> {
        let mut request = format!("ws://{}/ws", self.addr)
            .into_client_request()
            .unwrap();
        if let Some(origin) = origin {
            request
                .headers_mut()
                .insert("origin", origin.parse().unwrap());
        }
        if let Some(cookie) = cookie {
            request
                .headers_mut()
                .insert("cookie", format!("access_token={cookie}").parse().unwrap());
        }
        connect_async(request).await.map(|(ws, _)| ws)
    }

    async fn connect(&self, user: Uuid, sid: Uuid) -> Ws {
        self.connect_with(Some(ORIGIN), Some(valid_token(user, sid)))
            .await
            .unwrap()
    }

    /// Abonnement aux `gateway.presence.changed` d'un utilisateur.
    async fn watch(&self, user: Uuid) -> Watch {
        let mut sub = self
            .nats
            .subscribe("gateway.presence.changed")
            .await
            .unwrap();
        // Garantit que l'abonnement est actif côté serveur avant la suite du test.
        self.nats.flush().await.unwrap();
        let (tx, rx) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            while let Some(m) = sub.next().await {
                let v: Value = serde_json::from_slice(&m.payload).unwrap();
                if v["user_id"] == json!(user) {
                    let _ = tx.send(v);
                }
            }
        });
        Watch(rx)
    }

    async fn publish_event(&self, subject: &str, data: Value) {
        let envelope = json!({
            "id": Uuid::now_v7(), "type": subject, "version": 1,
            "occurred_at": "2026-12-09T00:00:00Z", "producer": "identity", "data": data,
        });
        self.js
            .publish(subject.to_owned(), envelope.to_string().into())
            .await
            .unwrap()
            .await
            .unwrap();
    }

    async fn chosen(&self, user: Uuid, status: &str) {
        self.publish_event(
            "identity.presence.chosen",
            json!({ "user_id": user, "status": status }),
        )
        .await;
    }
}

struct Watch(mpsc::UnboundedReceiver<Value>);

impl Watch {
    async fn next(&mut self) -> Value {
        tokio::time::timeout(Duration::from_secs(5), self.0.recv())
            .await
            .expect("changement attendu")
            .unwrap()
    }

    async fn expect(&mut self, status: &str) {
        let v = self.next().await;
        assert_eq!(v["status"], status);
        assert!(v["occurred_at"].as_str().unwrap().ends_with('Z'));
    }

    async fn expect_none(&mut self) {
        let got = tokio::time::timeout(Duration::from_millis(600), self.0.recv()).await;
        assert!(
            got.is_err(),
            "aucun gateway.presence.changed attendu, reçu {got:?}"
        );
    }
}

async fn frame(ws: &mut Ws) -> Value {
    loop {
        let message = tokio::time::timeout(Duration::from_secs(5), ws.next())
            .await
            .expect("trame attendue")
            .expect("flux fermé")
            .unwrap();
        if let Message::Text(text) = message {
            return serde_json::from_str(&text).unwrap();
        }
    }
}

async fn expect_self(ws: &mut Ws, chosen: &str, effective: &str) {
    let f = frame(ws).await;
    assert_eq!(
        f,
        json!({ "type": "presence.self", "data": { "chosen": chosen, "effective": effective } })
    );
}

/// Rien à lire pendant 600 ms : ni trame, ni fermeture.
async fn expect_silence(ws: &mut Ws) {
    let got = tokio::time::timeout(Duration::from_millis(600), ws.next()).await;
    assert!(got.is_err(), "aucune trame attendue, reçu {got:?}");
}

async fn close_code(ws: &mut Ws) -> u16 {
    loop {
        match tokio::time::timeout(Duration::from_secs(5), ws.next())
            .await
            .expect("fermeture attendue")
        {
            Some(Ok(Message::Close(Some(frame)))) => return u16::from(frame.code),
            Some(Ok(_)) => {}
            other => panic!("fermeture attendue, reçu {other:?}"),
        }
    }
}

fn status_of(error: WsError) -> u16 {
    match error {
        WsError::Http(response) => response.status().as_u16(),
        other => panic!("réponse HTTP attendue, reçu {other:?}"),
    }
}

async fn activity(ws: &mut Ws) {
    ws.send(Message::text(
        json!({ "type": "activity", "data": {} }).to_string(),
    ))
    .await
    .unwrap();
}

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
