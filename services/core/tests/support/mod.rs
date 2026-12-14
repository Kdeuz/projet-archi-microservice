#![allow(dead_code)]
//! Harnais des tests d'intégration de `core`. Base : `DATABASE_URL` (`compose.test.yaml`), NATS de test
//! (`NATS_URL`, défaut `nats://127.0.0.1:4223`). Les tests tournent en parallèle sur un seul NATS :
//! les livraisons se filtrent par `user_id`, le répondeur de présence ne répond que si chaque
//! identifiant demandé est le sien, et chaque test a son groupe de file pour `gateway.presence.changed`.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode, header},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use common::consumer::{self, Envelope};
use core_service::{
    config::Config, events, moderation::ModerationGate, presence, router, signals, state::AppState,
};
use ed25519_dalek::SigningKey;
use futures_util::StreamExt;
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use serde_json::{Value, json};
use sqlx::PgPool;
use tokio::sync::mpsc;
use tower::ServiceExt;
use uuid::Uuid;

pub const KID: &str = "test-1";

pub fn encoding_key(seed: u8) -> EncodingKey {
    let mut der = vec![
        0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x04, 0x22, 0x04,
        0x20,
    ];
    der.extend_from_slice(&[seed; 32]);
    EncodingKey::from_ed_der(&der)
}

/// Graine de la clé de billet de `core` dans les tests, et son `kid`.
pub const TICKET_SEED: u8 = 9;
pub const TICKET_KID: &str = "core-test";

pub fn ticket_private_key() -> String {
    let mut der = vec![
        0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x04, 0x22, 0x04,
        0x20,
    ];
    der.extend_from_slice(&[TICKET_SEED; 32]);
    STANDARD.encode(der)
}

pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

pub fn token(seed: u8, kid: &str, aud: &str, user: Uuid, exp: u64) -> String {
    let mut header = Header::new(Algorithm::EdDSA);
    header.kid = Some(kid.into());
    let claims = json!({ "iss": "identity", "aud": aud, "sub": user, "sid": Uuid::now_v7(), "iat": now(), "exp": exp });
    encode(&header, &claims, &encoding_key(seed)).unwrap()
}

pub fn nats_url() -> String {
    std::env::var("NATS_URL").unwrap_or_else(|_| "nats://127.0.0.1:4223".into())
}

pub struct Reply {
    pub status: StatusCode,
    pub body: Value,
}

pub struct Frames(pub HashMap<Uuid, mpsc::UnboundedReceiver<Value>>);

impl Frames {
    /// Prochaine trame de l'utilisateur, ou panique après 5 s.
    pub async fn next(&mut self, user: Uuid) -> Value {
        tokio::time::timeout(
            Duration::from_secs(5),
            self.0.get_mut(&user).unwrap().recv(),
        )
        .await
        .expect("trame attendue")
        .unwrap()
    }

    /// Toutes les trames reçues pendant 400 ms.
    pub async fn drain(&mut self, user: Uuid) -> Vec<Value> {
        let rx = self.0.get_mut(&user).unwrap();
        let mut out = vec![];
        while let Ok(Some(v)) = tokio::time::timeout(Duration::from_millis(400), rx.recv()).await {
            out.push(v);
        }
        out
    }

    pub async fn none(&mut self, user: Uuid) {
        let got = self.drain(user).await;
        assert!(got.is_empty(), "aucune trame attendue, reçu {got:?}");
    }
}

/// `space` sans `my_permissions` ni `my_rank` : la vue d'un autre destinataire se compare ainsi.
pub fn without_rights(space: &Value) -> Value {
    let mut space = space.clone();
    let map = space.as_object_mut().unwrap();
    map.remove("my_permissions");
    map.remove("my_rank");
    space
}

/// Résumé `(type, statut, autre utilisateur)` d'une trame d'amitié.
pub fn friendship(frame: &Value) -> (String, String, Uuid) {
    (
        frame["type"].as_str().unwrap().to_owned(),
        frame["data"]["status"].as_str().unwrap().to_owned(),
        frame["data"]["user_id"].as_str().unwrap().parse().unwrap(),
    )
}

pub struct Core {
    pub subscriber: tokio::task::JoinHandle<()>,
    pub typing_subscriber: tokio::task::JoinHandle<()>,
    pub app: Router,
    pub pool: PgPool,
    pub nats: async_nats::Client,
    pub store: async_nats::jetstream::object_store::ObjectStore,
    /// Porte de modération de l'état, pour lire son compteur d'appels.
    pub moderation: Arc<ModerationGate>,
}

impl Drop for Core {
    /// La tâche garde un `PgPool` : sans arrêt, la base du test ne se supprime qu'après un délai.
    fn drop(&mut self) {
        self.subscriber.abort();
        self.typing_subscriber.abort();
    }
}

impl Core {
    pub async fn new(pool: PgPool) -> Self {
        let public = SigningKey::from_bytes(&[7; 32]).verifying_key().to_bytes();
        let keys = format!("{KID}={}", STANDARD.encode(public));
        let config = Config::from_lookup(|k| match k {
            "DATABASE_URL" => Some("postgres://unused".into()),
            "NATS_URL" => Some(nats_url()),
            "IDENTITY_JWT_PUBLIC_KEYS" => Some(keys.clone()),
            "PRESENCE_QUERY_TIMEOUT_MS" => Some("500".into()),
            "CORE_MEDIA_TICKET_PRIVATE_KEY" => Some(ticket_private_key()),
            "CORE_MEDIA_TICKET_KID" => Some(TICKET_KID.into()),
            _ => None,
        })
        .unwrap();
        let nats = async_nats::connect(&config.nats_url).await.unwrap();
        let state = AppState::new(pool.clone(), &config, nats.clone()).unwrap();
        let moderation = state.moderation.clone();
        // Chaque test a son groupe de file : les `gateway.presence.changed` des autres tests
        // ne doivent pas lui être volés, ni les siens.
        let subscriber = tokio::spawn(presence::run_subscriber(
            nats.clone(),
            pool.clone(),
            format!("test-{}", Uuid::now_v7()),
        ));
        let typing_subscriber = tokio::spawn(signals::run_typing_subscriber(
            nats.clone(),
            pool.clone(),
            format!("test-{}", Uuid::now_v7()),
        ));
        let store = common::export::ensure_bucket(&async_nats::jetstream::new(nats.clone()))
            .await
            .unwrap();
        Self {
            store,
            moderation,
            subscriber,
            typing_subscriber,
            app: router(state),
            pool,
            nats,
        }
    }

    pub async fn send(&self, req: Request<Body>) -> Reply {
        use http_body_util::BodyExt;
        let response = self.app.clone().oneshot(req).await.unwrap();
        let (parts, body) = response.into_parts();
        let bytes = body.collect().await.unwrap().to_bytes();
        Reply {
            status: parts.status,
            body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        }
    }

    pub async fn call(&self, method: &str, path: &str, user: Uuid, body: Option<Value>) -> Reply {
        let t = token(7, KID, "messagerie", user, now() + 900);
        let mut req = Request::builder()
            .method(method)
            .uri(path)
            .header(header::COOKIE, format!("access_token={t}"));
        let body = match body {
            Some(b) => {
                req = req.header(header::CONTENT_TYPE, "application/json");
                Body::from(b.to_string())
            }
            None => Body::empty(),
        };
        self.send(req.body(body).unwrap()).await
    }

    pub async fn get(&self, path: &str, user: Uuid) -> Reply {
        self.call("GET", path, user, None).await
    }

    pub async fn befriend_request(&self, from: Uuid, username: &str) -> Reply {
        self.call(
            "POST",
            "/friend-requests",
            from,
            Some(json!({ "username": username })),
        )
        .await
    }

    pub async fn feed(&self, user: Uuid, username: &str, avatar: Option<Uuid>, at: &str) -> bool {
        let envelope: Envelope = serde_json::from_value(json!({
            "id": Uuid::now_v7(), "type": "identity.profile.updated", "version": 1,
            "occurred_at": at, "producer": "identity",
            "data": { "user_id": user, "username": username, "avatar_file_id": avatar },
        }))
        .unwrap();
        self.process(&envelope).await
    }

    pub async fn process(&self, envelope: &Envelope) -> bool {
        let handler = events::Handler {
            store: self.store.clone(),
            nats: self.nats.clone(),
        };
        consumer::process(&self.pool, &handler, envelope)
            .await
            .unwrap()
    }

    /// Un événement d'`identity` rejoué par le consommateur.
    pub fn event(kind: &str, data: Value) -> Envelope {
        serde_json::from_value(json!({
            "id": Uuid::now_v7(), "type": kind, "version": 1,
            "occurred_at": "2026-12-11T10:00:00Z", "producer": "identity", "data": data,
        }))
        .unwrap()
    }

    pub async fn delete_account(&self, user: Uuid) -> bool {
        self.process(&Self::event(
            "identity.user.deleted",
            json!({ "user_id": user }),
        ))
        .await
    }

    /// Un utilisateur connu de `core`.
    pub async fn user(&self, username: &str) -> Uuid {
        let id = Uuid::now_v7();
        self.feed(id, username, None, "2026-12-09T10:00:00Z").await;
        id
    }

    pub async fn frames(&self, users: &[Uuid]) -> Frames {
        let mut map = HashMap::new();
        for &user in users {
            let mut sub = self
                .nats
                .subscribe(format!("delivery.{user}"))
                .await
                .unwrap();
            let (tx, rx) = mpsc::unbounded_channel();
            tokio::spawn(async move {
                while let Some(m) = sub.next().await {
                    let _ = tx.send(serde_json::from_slice::<Value>(&m.payload).unwrap());
                }
            });
            map.insert(user, rx);
        }
        self.nats.flush().await.unwrap();
        Frames(map)
    }

    /// Répondeur de présence de test : répond si chaque identifiant demandé est connu de lui.
    pub async fn responder(&self, known: &[(Uuid, &str)]) {
        let table: Arc<Mutex<HashMap<Uuid, String>>> = Arc::new(Mutex::new(
            known.iter().map(|(u, s)| (*u, (*s).to_owned())).collect(),
        ));
        let mut sub = self.nats.subscribe(presence::QUERY_SUBJECT).await.unwrap();
        self.nats.flush().await.unwrap();
        let nats = self.nats.clone();
        tokio::spawn(async move {
            while let Some(m) = sub.next().await {
                let q: Value = serde_json::from_slice(&m.payload).unwrap();
                let ids: Vec<Uuid> = q["user_ids"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| v.as_str().unwrap().parse().unwrap())
                    .collect();
                let statuses: Option<Vec<Value>> = {
                    let table = table.lock().unwrap();
                    if ids.is_empty() || !ids.iter().all(|i| table.contains_key(i)) {
                        None
                    } else {
                        Some(
                            ids.iter()
                                .map(|i| json!({ "user_id": i, "status": table[i] }))
                                .collect(),
                        )
                    }
                };
                let Some(statuses) = statuses else { continue };
                if let Some(reply) = m.reply {
                    nats.publish(reply, json!({ "statuses": statuses }).to_string().into())
                        .await
                        .unwrap();
                }
            }
        });
    }

    /// Publie `gateway.presence.changed` pour `user`.
    pub async fn presence_changed(&self, user: Uuid, status: &str) {
        self.nats
            .publish(
                presence::CHANGED_SUBJECT,
                json!({ "user_id": user, "status": status, "occurred_at": "2026-12-09T10:00:00.000Z" })
                    .to_string()
                    .into(),
            )
            .await
            .unwrap();
    }

    pub async fn status_of(&self, a: Uuid, b: Uuid) -> Option<String> {
        let (low, high) = if a < b { (a, b) } else { (b, a) };
        sqlx::query_scalar("SELECT status FROM friendships WHERE user_low = $1 AND user_high = $2")
            .bind(low)
            .bind(high)
            .fetch_optional(&self.pool)
            .await
            .unwrap()
    }

    pub async fn count(&self, sql: &'static str) -> i64 {
        sqlx::query_scalar(sql).fetch_one(&self.pool).await.unwrap()
    }

    /// A demande B, B accepte ; les trames sont ensuite vidées.
    pub async fn make_friends(&self, a: Uuid, b: Uuid, b_name: &str) -> Uuid {
        let r = self.befriend_request(a, b_name).await;
        let id: Uuid = r.body["friendship_id"].as_str().unwrap().parse().unwrap();
        let r = self
            .call("POST", &format!("/friend-requests/{id}/accept"), b, None)
            .await;
        assert_eq!(r.status, StatusCode::OK);
        id
    }

    /// A et B amis, leur MP ouvert : `(conversation, a, b)`.
    pub async fn open_dm(&self, a_name: &str, b_name: &str) -> (Uuid, Uuid, Uuid) {
        let a = self.user(a_name).await;
        let b = self.user(b_name).await;
        self.make_friends(a, b, b_name).await;
        let r = self
            .call("POST", "/dms", a, Some(json!({ "user_id": b })))
            .await;
        assert_eq!(r.status, StatusCode::CREATED);
        (
            r.body["conversation_id"].as_str().unwrap().parse().unwrap(),
            a,
            b,
        )
    }

    pub async fn say(&self, user: Uuid, conv: Uuid, content: &str) -> Reply {
        let t = token(7, KID, "messagerie", user, now() + 900);
        self.send(
            Request::builder()
                .method("POST")
                .uri(format!("/conversations/{conv}/messages"))
                .header(header::COOKIE, format!("access_token={t}"))
                .header("Idempotency-Key", Uuid::now_v7().to_string())
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json!({ "content": content }).to_string()))
                .unwrap(),
        )
        .await
    }
}

/// A crée le serveur « Club » ; A ami de B et de D, B ami de C, C non ami de A. B et C ajoutés.
/// Rend `(space, conv)` ; les trames de création et d'ajout ne sont pas écoutées.
pub struct Club {
    pub a: Uuid,
    pub b: Uuid,
    pub c: Uuid,
    pub t: Uuid,
    pub space: Uuid,
    pub conv: Uuid,
}

pub async fn club(core: &Core) -> Club {
    let a = core.user("alice").await;
    let b = core.user("bob").await;
    let c = core.user("carol").await;
    let t = core.user("tom").await;
    core.make_friends(a, b, "bob").await;
    core.make_friends(b, c, "carol").await;
    let r = core
        .call("POST", "/servers", a, Some(json!({ "name": "Club" })))
        .await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    let space: Uuid = r.body["space_id"].as_str().unwrap().parse().unwrap();
    let path = format!("/spaces/{space}/members");
    let r = core
        .call("POST", &path, a, Some(json!({ "user_id": b })))
        .await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    let r = core
        .call("POST", &path, b, Some(json!({ "user_id": c })))
        .await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    let r = core.get(&format!("/servers/{space}/channels"), a).await;
    let conv = r.body["channels"][0]["conversation_id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    Club {
        a,
        b,
        c,
        t,
        space,
        conv,
    }
}

pub struct Trio {
    pub a: Uuid,
    pub b: Uuid,
    pub c: Uuid,
    pub t: Uuid,
    pub space: Uuid,
    pub conv: Uuid,
}

/// A ami de B et de C ; B et C non amis ; T étranger. Groupe A (admin), B, C créé.
pub async fn trio(core: &Core) -> Trio {
    let a = core.user("alice").await;
    let b = core.user("bob").await;
    let c = core.user("carol").await;
    let t = core.user("tom").await;
    core.make_friends(a, b, "bob").await;
    core.make_friends(a, c, "carol").await;
    let r = core
        .call(
            "POST",
            "/groups",
            a,
            Some(json!({ "member_ids": [b, c], "name": null })),
        )
        .await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    Trio {
        a,
        b,
        c,
        t,
        space: r.body["space_id"].as_str().unwrap().parse().unwrap(),
        conv: r.body["conversation_id"].as_str().unwrap().parse().unwrap(),
    }
}
