//! Aides partagées des tests d'intégration : serveur réel, faux répondeur `identity`, trames.
#![allow(dead_code)]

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

pub const ORIGIN: &str = "http://localhost:8080";
pub const KID: &str = "test-1";
pub const SEED: [u8; 32] = [7; 32];

pub type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

pub fn encoding_key(seed: &[u8; 32]) -> EncodingKey {
    let mut der = vec![
        0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x04, 0x22, 0x04,
        0x20,
    ];
    der.extend_from_slice(seed);
    EncodingKey::from_ed_der(&der)
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

pub fn token(seed: &[u8; 32], kid: &str, aud: &str, user: Uuid, sid: Uuid, exp: u64) -> String {
    let mut header = Header::new(Algorithm::EdDSA);
    header.kid = Some(kid.into());
    let claims =
        json!({ "iss": "identity", "aud": aud, "sub": user, "sid": sid, "iat": now(), "exp": exp });
    encode(&header, &claims, &encoding_key(seed)).unwrap()
}

pub fn valid_token(user: Uuid, sid: Uuid) -> String {
    token(&SEED, KID, "messagerie", user, sid, now() + 900)
}

/// Réponses simulées d'`identity` : `sid -> (active, état choisi, délai)`.
pub type Sessions = Arc<Mutex<HashMap<Uuid, (bool, Status, Duration)>>>;

/// Sujet de la vérification de session, tel que le contrat l'écrit (volontairement littéral).
pub const CHECK_SUBJECT: &str = "rpc.identity.session.check";

pub struct Harness {
    pub addr: std::net::SocketAddr,
    pub nats: Client,
    pub js: async_nats::jetstream::Context,
    pub sessions: Sessions,
}

impl Harness {
    /// Tout sauf le répondeur `identity` : personne n'est abonné au sujet de vérification.
    pub async fn without_identity(idle_after_seconds: u64) -> Self {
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
        tokio::spawn(gateway::run_delivery(nats.clone(), registry.clone()));
        tokio::spawn(gateway::run_presence_responder(
            nats.clone(),
            registry.clone(),
        ));
        tokio::spawn(gateway::run_sweeper(registry));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, router(state)).await.unwrap() });

        Self {
            addr,
            nats,
            js,
            sessions: Arc::default(),
        }
    }

    /// Serveur complet, avec un répondeur `identity` simulé sur `CHECK_SUBJECT`.
    pub async fn start(idle_after_seconds: u64) -> Self {
        let harness = Self::without_identity(idle_after_seconds).await;
        let nats = harness.nats.clone();
        let mut sub = nats.subscribe(CHECK_SUBJECT).await.unwrap();
        let (responder_nats, known) = (nats.clone(), harness.sessions.clone());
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
        harness
    }

    pub fn answer(&self, sid: Uuid, active: bool, chosen: Status, delay: Duration) {
        self.sessions
            .lock()
            .unwrap()
            .insert(sid, (active, chosen, delay));
    }

    /// Session connue d'`identity` : état choisi `chosen`, réponse immédiate.
    pub fn session(&self, chosen: Status) -> (Uuid, Uuid) {
        let (user, sid) = (Uuid::now_v7(), Uuid::now_v7());
        self.answer(sid, true, chosen, Duration::ZERO);
        (user, sid)
    }

    pub async fn connect_with(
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

    pub async fn connect(&self, user: Uuid, sid: Uuid) -> Ws {
        self.connect_with(Some(ORIGIN), Some(valid_token(user, sid)))
            .await
            .unwrap()
    }

    /// Abonnement aux `gateway.presence.changed` d'un utilisateur.
    pub async fn watch(&self, user: Uuid) -> Watch {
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

    pub async fn publish_event(&self, subject: &str, data: Value) {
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

    pub async fn chosen(&self, user: Uuid, status: &str) {
        self.publish_event(
            "identity.presence.chosen",
            json!({ "user_id": user, "status": status }),
        )
        .await;
    }
}

pub struct Watch(mpsc::UnboundedReceiver<Value>);

impl Watch {
    pub async fn next(&mut self) -> Value {
        tokio::time::timeout(Duration::from_secs(5), self.0.recv())
            .await
            .expect("changement attendu")
            .unwrap()
    }

    pub async fn expect(&mut self, status: &str) {
        let v = self.next().await;
        assert_eq!(v["status"], status);
        assert!(v["occurred_at"].as_str().unwrap().ends_with('Z'));
    }

    pub async fn expect_none(&mut self) {
        let got = tokio::time::timeout(Duration::from_millis(600), self.0.recv()).await;
        assert!(
            got.is_err(),
            "aucun gateway.presence.changed attendu, reçu {got:?}"
        );
    }
}

pub async fn frame(ws: &mut Ws) -> Value {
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

pub async fn expect_self(ws: &mut Ws, chosen: &str, effective: &str) {
    let f = frame(ws).await;
    assert_eq!(
        f,
        json!({ "type": "presence.self", "data": { "chosen": chosen, "effective": effective } })
    );
}

/// Rien à lire pendant 600 ms : ni trame, ni fermeture.
pub async fn expect_silence(ws: &mut Ws) {
    let got = tokio::time::timeout(Duration::from_millis(600), ws.next()).await;
    assert!(got.is_err(), "aucune trame attendue, reçu {got:?}");
}

pub async fn close_code(ws: &mut Ws) -> u16 {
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

pub fn status_of(error: WsError) -> u16 {
    match error {
        WsError::Http(response) => response.status().as_u16(),
        other => panic!("réponse HTTP attendue, reçu {other:?}"),
    }
}

pub async fn typing(ws: &mut Ws, conversation_id: impl serde::Serialize) {
    ws.send(Message::text(
        json!({ "type": "typing", "data": { "conversation_id": conversation_id } }).to_string(),
    ))
    .await
    .unwrap();
}

pub async fn activity(ws: &mut Ws) {
    ws.send(Message::text(
        json!({ "type": "activity", "data": {} }).to_string(),
    ))
    .await
    .unwrap();
}
