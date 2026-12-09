//! Tests d'intégration de `core`. Base : `DATABASE_URL` (`compose.test.yaml`), NATS de test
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
use core_service::{MIGRATOR, config::Config, presence, profiles, router, state::AppState};
use ed25519_dalek::SigningKey;
use futures_util::StreamExt;
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use serde_json::{Value, json};
use sqlx::PgPool;
use tokio::sync::mpsc;
use tower::ServiceExt;
use uuid::Uuid;

const KID: &str = "test-1";

fn encoding_key(seed: u8) -> EncodingKey {
    let mut der = vec![
        0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x04, 0x22, 0x04,
        0x20,
    ];
    der.extend_from_slice(&[seed; 32]);
    EncodingKey::from_ed_der(&der)
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

fn token(seed: u8, kid: &str, aud: &str, user: Uuid, exp: u64) -> String {
    let mut header = Header::new(Algorithm::EdDSA);
    header.kid = Some(kid.into());
    let claims = json!({ "iss": "identity", "aud": aud, "sub": user, "sid": Uuid::now_v7(), "iat": now(), "exp": exp });
    encode(&header, &claims, &encoding_key(seed)).unwrap()
}

fn nats_url() -> String {
    std::env::var("NATS_URL").unwrap_or_else(|_| "nats://127.0.0.1:4223".into())
}

struct Reply {
    status: StatusCode,
    body: Value,
}

struct Frames(HashMap<Uuid, mpsc::UnboundedReceiver<Value>>);

impl Frames {
    /// Prochaine trame de l'utilisateur, ou panique après 5 s.
    async fn next(&mut self, user: Uuid) -> Value {
        tokio::time::timeout(
            Duration::from_secs(5),
            self.0.get_mut(&user).unwrap().recv(),
        )
        .await
        .expect("trame attendue")
        .unwrap()
    }

    /// Toutes les trames reçues pendant 400 ms.
    async fn drain(&mut self, user: Uuid) -> Vec<Value> {
        let rx = self.0.get_mut(&user).unwrap();
        let mut out = vec![];
        while let Ok(Some(v)) = tokio::time::timeout(Duration::from_millis(400), rx.recv()).await {
            out.push(v);
        }
        out
    }

    async fn none(&mut self, user: Uuid) {
        let got = self.drain(user).await;
        assert!(got.is_empty(), "aucune trame attendue, reçu {got:?}");
    }
}

/// Résumé `(type, statut, autre utilisateur)` d'une trame d'amitié.
fn friendship(frame: &Value) -> (String, String, Uuid) {
    (
        frame["type"].as_str().unwrap().to_owned(),
        frame["data"]["status"].as_str().unwrap().to_owned(),
        frame["data"]["user_id"].as_str().unwrap().parse().unwrap(),
    )
}

struct Core {
    subscriber: tokio::task::JoinHandle<()>,
    app: Router,
    pool: PgPool,
    nats: async_nats::Client,
}

impl Drop for Core {
    /// La tâche garde un `PgPool` : sans arrêt, la base du test ne se supprime qu'après un délai.
    fn drop(&mut self) {
        self.subscriber.abort();
    }
}

impl Core {
    async fn new(pool: PgPool) -> Self {
        let public = SigningKey::from_bytes(&[7; 32]).verifying_key().to_bytes();
        let keys = format!("{KID}={}", STANDARD.encode(public));
        let config = Config::from_lookup(|k| match k {
            "DATABASE_URL" => Some("postgres://unused".into()),
            "NATS_URL" => Some(nats_url()),
            "IDENTITY_JWT_PUBLIC_KEYS" => Some(keys.clone()),
            "PRESENCE_QUERY_TIMEOUT_MS" => Some("500".into()),
            _ => None,
        })
        .unwrap();
        let nats = async_nats::connect(&config.nats_url).await.unwrap();
        let state = AppState::new(pool.clone(), &config, nats.clone()).unwrap();
        // Chaque test a son groupe de file : les `gateway.presence.changed` des autres tests
        // ne doivent pas lui être volés, ni les siens.
        let subscriber = tokio::spawn(presence::run_subscriber(
            nats.clone(),
            pool.clone(),
            format!("test-{}", Uuid::now_v7()),
        ));
        Self {
            subscriber,
            app: router(state),
            pool,
            nats,
        }
    }

    async fn send(&self, req: Request<Body>) -> Reply {
        use http_body_util::BodyExt;
        let response = self.app.clone().oneshot(req).await.unwrap();
        let (parts, body) = response.into_parts();
        let bytes = body.collect().await.unwrap().to_bytes();
        Reply {
            status: parts.status,
            body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        }
    }

    async fn call(&self, method: &str, path: &str, user: Uuid, body: Option<Value>) -> Reply {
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

    async fn get(&self, path: &str, user: Uuid) -> Reply {
        self.call("GET", path, user, None).await
    }

    async fn befriend_request(&self, from: Uuid, username: &str) -> Reply {
        self.call(
            "POST",
            "/friend-requests",
            from,
            Some(json!({ "username": username })),
        )
        .await
    }

    async fn feed(&self, user: Uuid, username: &str, avatar: Option<Uuid>, at: &str) -> bool {
        let envelope: Envelope = serde_json::from_value(json!({
            "id": Uuid::now_v7(), "type": "identity.profile.updated", "version": 1,
            "occurred_at": at, "producer": "identity",
            "data": { "user_id": user, "username": username, "avatar_file_id": avatar },
        }))
        .unwrap();
        consumer::process(&self.pool, &profiles::Handler, &envelope)
            .await
            .unwrap()
    }

    /// Un utilisateur connu de `core`.
    async fn user(&self, username: &str) -> Uuid {
        let id = Uuid::now_v7();
        self.feed(id, username, None, "2026-12-09T10:00:00Z").await;
        id
    }

    async fn frames(&self, users: &[Uuid]) -> Frames {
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
    async fn responder(&self, known: &[(Uuid, &str)]) {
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

    async fn status_of(&self, a: Uuid, b: Uuid) -> Option<String> {
        let (low, high) = if a < b { (a, b) } else { (b, a) };
        sqlx::query_scalar("SELECT status FROM friendships WHERE user_low = $1 AND user_high = $2")
            .bind(low)
            .bind(high)
            .fetch_optional(&self.pool)
            .await
            .unwrap()
    }

    async fn count(&self, sql: &'static str) -> i64 {
        sqlx::query_scalar(sql).fetch_one(&self.pool).await.unwrap()
    }

    /// A demande B, B accepte ; les trames sont ensuite vidées.
    async fn make_friends(&self, a: Uuid, b: Uuid, b_name: &str) -> Uuid {
        let r = self.befriend_request(a, b_name).await;
        let id: Uuid = r.body["friendship_id"].as_str().unwrap().parse().unwrap();
        let r = self
            .call("POST", &format!("/friend-requests/{id}/accept"), b, None)
            .await;
        assert_eq!(r.status, StatusCode::OK);
        id
    }
}

// --- Socle ---------------------------------------------------------------------------------

#[sqlx::test(migrator = "MIGRATOR")]
async fn health_is_open_and_other_routes_need_a_valid_token(pool: PgPool) {
    let core = Core::new(pool).await;
    let r = core
        .send(Request::get("/health").body(Body::empty()).unwrap())
        .await;
    assert_eq!(r.status, StatusCode::OK);
    let user = Uuid::now_v7();
    let cases = [
        None,
        Some(token(7, KID, "messagerie", user, now() - 10)),
        Some(token(9, KID, "messagerie", user, now() + 900)),
        Some(token(7, "inconnue", "messagerie", user, now() + 900)),
        Some(token(7, KID, "autre", user, now() + 900)),
    ];
    for t in cases {
        let mut req = Request::get("/friends");
        if let Some(t) = t {
            req = req.header(header::COOKIE, format!("access_token={t}"));
        }
        let r = core.send(req.body(Body::empty()).unwrap()).await;
        assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn profile_copy_keeps_the_newest_and_ignores_older_or_equal_replays(pool: PgPool) {
    let core = Core::new(pool).await;
    let user = Uuid::now_v7();
    let avatar = Uuid::now_v7();
    assert!(core.feed(user, "bob", None, "2026-12-09T10:00:00Z").await);
    assert!(
        core.feed(user, "bobby", Some(avatar), "2026-12-09T11:00:00Z")
            .await
    );
    core.feed(user, "old", None, "2026-12-09T09:00:00Z").await;
    core.feed(user, "same", None, "2026-12-09T11:00:00Z").await;
    let row: (Option<String>, Option<Uuid>) =
        sqlx::query_as("SELECT username, avatar_file_id FROM profile_copies WHERE user_id = $1")
            .bind(user)
            .fetch_one(&core.pool)
            .await
            .unwrap();
    assert_eq!(row, (Some("bobby".into()), Some(avatar)));

    sqlx::query("UPDATE profile_copies SET deleted_at = now() WHERE user_id = $1")
        .bind(user)
        .execute(&core.pool)
        .await
        .unwrap();
    core.feed(user, "after", None, "2026-12-09T12:00:00Z").await;
    let name: Option<String> =
        sqlx::query_scalar("SELECT username FROM profile_copies WHERE user_id = $1")
            .bind(user)
            .fetch_one(&core.pool)
            .await
            .unwrap();
    assert_eq!(name.as_deref(), Some("bobby"));
}

// --- Demandes ------------------------------------------------------------------------------

#[sqlx::test(migrator = "MIGRATOR")]
async fn request_then_accept_delivers_friendship_then_presence(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b) = (core.user("alice").await, core.user("bob").await);
    let mut frames = core.frames(&[a, b]).await;
    core.responder(&[(a, "online"), (b, "dnd")]).await;

    let r = core.befriend_request(a, "bob").await;
    assert_eq!(r.status, StatusCode::CREATED);
    assert_eq!(r.body["status"], "requested");
    assert_eq!(r.body["user_id"], json!(b));
    assert_eq!(r.body["username"], "bob");
    let id = r.body["friendship_id"].as_str().unwrap().to_owned();
    assert_eq!(
        friendship(&frames.next(a).await),
        ("friendship.updated".into(), "requested".into(), b)
    );
    assert_eq!(
        friendship(&frames.next(b).await),
        ("friendship.updated".into(), "requested".into(), a)
    );

    let r = core
        .call("POST", &format!("/friend-requests/{id}/accept"), b, None)
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["status"], "accepted");
    assert_eq!(r.body["user_id"], json!(a));
    for (user, other, status) in [(a, b, "dnd"), (b, a, "online")] {
        assert_eq!(
            friendship(&frames.next(user).await),
            ("friendship.updated".into(), "accepted".into(), other)
        );
        let p = frames.next(user).await;
        assert_eq!(p["type"], "presence.updated");
        assert_eq!(p["data"], json!({ "user_id": other, "status": status }));
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn unknown_username_is_404(pool: PgPool) {
    let core = Core::new(pool).await;
    let a = core.user("alice").await;
    let r = core.befriend_request(a, "nobody").await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    assert_eq!(r.body["code"], "not_found");
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn refuse_and_cancel(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b, c) = (
        core.user("alice").await,
        core.user("bob").await,
        core.user("carol").await,
    );
    let mut frames = core.frames(&[a, b, c]).await;

    let id = core.befriend_request(a, "bob").await.body["friendship_id"]
        .as_str()
        .unwrap()
        .to_owned();
    frames.drain(a).await;
    frames.drain(b).await;
    let r = core
        .call("POST", &format!("/friend-requests/{id}/refuse"), b, None)
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(core.status_of(a, b).await.as_deref(), Some("refused"));
    assert_eq!(friendship(&frames.next(a).await).1, "refused");
    assert_eq!(friendship(&frames.next(b).await).1, "refused");

    let id = core.befriend_request(a, "carol").await.body["friendship_id"]
        .as_str()
        .unwrap()
        .to_owned();
    frames.drain(a).await;
    frames.drain(c).await;
    // Une autre personne que l'auteur : 404 ; le destinataire non plus ne peut pas annuler.
    let r = core
        .call("DELETE", &format!("/friend-requests/{id}"), c, None)
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let r = core
        .call("DELETE", &format!("/friend-requests/{id}"), b, None)
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let r = core
        .call("DELETE", &format!("/friend-requests/{id}"), a, None)
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(core.status_of(a, c).await.as_deref(), Some("cancelled"));
    assert_eq!(friendship(&frames.next(a).await).1, "cancelled");
    assert_eq!(friendship(&frames.next(c).await).1, "cancelled");
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn cross_request_accepts_and_concurrent_cross_requests_leave_one_friendship(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b) = (core.user("alice").await, core.user("bob").await);
    core.befriend_request(a, "bob").await;
    let r = core.befriend_request(b, "alice").await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["status"], "accepted");
    assert_eq!(core.status_of(a, b).await.as_deref(), Some("accepted"));

    let (c, d) = (core.user("carol").await, core.user("dave").await);
    let (r1, r2) = tokio::join!(
        core.befriend_request(c, "dave"),
        core.befriend_request(d, "carol")
    );
    let mut statuses = [r1.status, r2.status];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::OK, StatusCode::CREATED]);
    assert_eq!(core.status_of(c, d).await.as_deref(), Some("accepted"));
    assert_eq!(core.count("SELECT count(*) FROM friendships").await, 2);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn self_friend_and_duplicate_are_refused(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b, c) = (
        core.user("alice").await,
        core.user("bob").await,
        core.user("carol").await,
    );
    let r = core.befriend_request(a, "alice").await;
    assert_eq!(
        (r.status, r.body["code"].as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("cannot_target_self"))
    );
    core.befriend_request(a, "bob").await;
    let r = core.befriend_request(a, "bob").await;
    assert_eq!(
        (r.status, r.body["code"].as_str()),
        (StatusCode::CONFLICT, Some("request_pending"))
    );
    core.make_friends(a, c, "carol").await;
    let r = core.befriend_request(a, "carol").await;
    assert_eq!(
        (r.status, r.body["code"].as_str()),
        (StatusCode::CONFLICT, Some("already_friends"))
    );
    let r = core.befriend_request(c, "alice").await;
    assert_eq!(
        (r.status, r.body["code"].as_str()),
        (StatusCode::CONFLICT, Some("already_friends"))
    );
    let _ = b;
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn new_request_rewrites_the_row_and_the_old_id_is_404(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b) = (core.user("alice").await, core.user("bob").await);
    let old = core.befriend_request(a, "bob").await.body["friendship_id"]
        .as_str()
        .unwrap()
        .to_owned();
    core.call("POST", &format!("/friend-requests/{old}/refuse"), b, None)
        .await;
    let r = core.befriend_request(b, "alice").await;
    assert_eq!(r.status, StatusCode::CREATED);
    let new = r.body["friendship_id"].as_str().unwrap().to_owned();
    assert_ne!(old, new);
    assert_eq!(core.count("SELECT count(*) FROM friendships").await, 1);
    let r = core
        .call("POST", &format!("/friend-requests/{old}/accept"), a, None)
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let r = core
        .call("POST", &format!("/friend-requests/{new}/accept"), a, None)
        .await;
    assert_eq!(r.status, StatusCode::OK);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn friend_and_request_lists(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b, c) = (
        core.user("alice").await,
        core.user("bob").await,
        core.user("carol").await,
    );
    let avatar = Uuid::now_v7();
    core.feed(b, "bob", Some(avatar), "2026-12-09T11:00:00Z")
        .await;
    core.responder(&[(b, "away")]).await;
    core.make_friends(a, b, "bob").await;
    core.befriend_request(a, "carol").await;
    core.befriend_request(c, "bob").await;

    let r = core.get("/friends", a).await;
    let friends = r.body["friends"].as_array().unwrap();
    assert_eq!(friends.len(), 1);
    assert_eq!(friends[0]["user_id"], json!(b));
    assert_eq!(friends[0]["username"], "bob");
    assert_eq!(friends[0]["avatar_file_id"], json!(avatar));
    assert_eq!(friends[0]["presence"], "away");
    assert!(friends[0]["since"].as_str().unwrap().ends_with('Z'));

    let r = core.get("/friend-requests", a).await;
    assert_eq!(r.body["incoming"].as_array().unwrap().len(), 0);
    let out = r.body["outgoing"].as_array().unwrap();
    assert_eq!(
        (
            out.len(),
            out[0]["user_id"].clone(),
            out[0]["status"].clone()
        ),
        (1, json!(c), json!("requested"))
    );
    let r = core.get("/friend-requests", b).await;
    let incoming = r.body["incoming"].as_array().unwrap();
    assert_eq!(incoming.len(), 1);
    assert_eq!(incoming[0]["username"], "carol");
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn unfriend_delivers_removed_to_both_and_non_friend_is_404(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b, c) = (
        core.user("alice").await,
        core.user("bob").await,
        core.user("carol").await,
    );
    core.make_friends(a, b, "bob").await;
    let mut frames = core.frames(&[a, b]).await;
    let r = core.call("DELETE", &format!("/friends/{b}"), a, None).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(core.status_of(a, b).await.as_deref(), Some("removed"));
    assert_eq!(
        friendship(&frames.next(a).await),
        ("friendship.updated".into(), "removed".into(), b)
    );
    assert_eq!(
        friendship(&frames.next(b).await),
        ("friendship.updated".into(), "removed".into(), a)
    );
    let r = core.call("DELETE", &format!("/friends/{b}"), a, None).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let r = core.call("DELETE", &format!("/friends/{c}"), a, None).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}

// --- Blocage -------------------------------------------------------------------------------

#[sqlx::test(migrator = "MIGRATOR")]
async fn blocking_a_friend_looks_like_an_unfriend_for_the_blocked_user(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b) = (core.user("alice").await, core.user("bob").await);
    core.make_friends(a, b, "bob").await;
    let mut frames = core.frames(&[a, b]).await;
    let r = core.call("PUT", &format!("/blocks/{b}"), a, None).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(core.status_of(a, b).await.as_deref(), Some("removed"));
    // B : la seule trame est celle d'un retrait d'ami.
    let for_b = frames.drain(b).await;
    assert_eq!(for_b.len(), 1, "{for_b:?}");
    assert_eq!(
        friendship(&for_b[0]),
        ("friendship.updated".into(), "removed".into(), a)
    );
    // A : le retrait, puis `block.updated`.
    let for_a = frames.drain(a).await;
    assert_eq!(for_a.len(), 2, "{for_a:?}");
    assert_eq!(
        friendship(&for_a[0]),
        ("friendship.updated".into(), "removed".into(), b)
    );
    assert_eq!(
        for_a[1],
        json!({ "type": "block.updated", "data": { "user_id": b, "blocked": true } })
    );

    // Répété : 204 et rien de plus.
    let r = core.call("PUT", &format!("/blocks/{b}"), a, None).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    frames.none(a).await;
    frames.none(b).await;
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn blocking_cancels_the_blockers_own_request_and_keeps_the_blocked_ones(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b, c) = (
        core.user("alice").await,
        core.user("bob").await,
        core.user("carol").await,
    );
    core.befriend_request(a, "bob").await;
    core.befriend_request(c, "alice").await;
    let mut frames = core.frames(&[a, b, c]).await;

    core.call("PUT", &format!("/blocks/{b}"), a, None).await;
    assert_eq!(core.status_of(a, b).await.as_deref(), Some("cancelled"));
    assert_eq!(
        friendship(&frames.next(b).await),
        ("friendship.updated".into(), "cancelled".into(), a)
    );

    // La demande de C vers A reste `requested` pour C, et C ne reçoit rien.
    core.call("PUT", &format!("/blocks/{c}"), a, None).await;
    assert_eq!(core.status_of(a, c).await.as_deref(), Some("requested"));
    frames.none(c).await;
    let r = core.get("/friend-requests", c).await;
    let out = r.body["outgoing"].as_array().unwrap();
    assert_eq!(
        (out.len(), out[0]["status"].clone()),
        (1, json!("requested"))
    );
    let r = core.get("/friend-requests", a).await;
    assert!(r.body["incoming"].as_array().unwrap().is_empty());
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn request_from_a_blocked_user_is_201_and_invisible_to_the_blocker(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b) = (core.user("alice").await, core.user("bob").await);
    core.call("PUT", &format!("/blocks/{b}"), a, None).await;
    let mut frames = core.frames(&[a, b]).await;
    let r = core.befriend_request(b, "alice").await;
    assert_eq!(
        (r.status, r.body["status"].clone()),
        (StatusCode::CREATED, json!("requested"))
    );
    let id = r.body["friendship_id"].as_str().unwrap().to_owned();
    assert_eq!(
        friendship(&frames.next(b).await),
        ("friendship.updated".into(), "requested".into(), a)
    );
    frames.none(a).await;
    assert!(
        core.get("/friend-requests", a).await.body["incoming"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    for action in ["accept", "refuse"] {
        let r = core
            .call("POST", &format!("/friend-requests/{id}/{action}"), a, None)
            .await;
        assert_eq!(r.status, StatusCode::NOT_FOUND);
    }
    assert_eq!(core.status_of(a, b).await.as_deref(), Some("requested"));
    // Le bloqué annule : la trame ne part que vers lui.
    let r = core
        .call("DELETE", &format!("/friend-requests/{id}"), b, None)
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(friendship(&frames.next(b).await).1, "cancelled");
    frames.none(a).await;
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn blocker_requesting_the_blocked_user_is_403(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b) = (core.user("alice").await, core.user("bob").await);
    core.call("PUT", &format!("/blocks/{b}"), a, None).await;
    let r = core.befriend_request(a, "bob").await;
    assert_eq!(
        (r.status, r.body["code"].as_str()),
        (StatusCode::FORBIDDEN, Some("friend_request_refused"))
    );
    assert_eq!(core.count("SELECT count(*) FROM friendships").await, 0);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn block_edge_cases_unblock_and_list(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b) = (core.user("alice").await, core.user("bob").await);
    let r = core
        .call("PUT", &format!("/blocks/{}", Uuid::now_v7()), a, None)
        .await;
    assert_eq!(
        (r.status, r.body["code"].as_str()),
        (StatusCode::NOT_FOUND, Some("not_found"))
    );
    let r = core.call("PUT", &format!("/blocks/{a}"), a, None).await;
    assert_eq!(
        (r.status, r.body["code"].as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("cannot_target_self"))
    );

    let mut frames = core.frames(&[a, b]).await;
    let r = core.call("DELETE", &format!("/blocks/{b}"), a, None).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    frames.none(a).await;

    core.make_friends(a, b, "bob").await;
    frames.drain(a).await;
    frames.drain(b).await;
    core.call("PUT", &format!("/blocks/{b}"), a, None).await;
    let r = core.get("/blocks", a).await;
    let blocks = r.body["blocks"].as_array().unwrap();
    assert_eq!(
        (
            blocks.len(),
            blocks[0]["user_id"].clone(),
            blocks[0]["username"].clone()
        ),
        (1, json!(b), json!("bob"))
    );
    assert!(blocks[0]["since"].as_str().unwrap().ends_with('Z'));
    assert!(
        core.get("/blocks", b).await.body["blocks"]
            .as_array()
            .unwrap()
            .is_empty()
    );

    frames.drain(a).await;
    frames.drain(b).await;
    let r = core.call("DELETE", &format!("/blocks/{b}"), a, None).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let for_a = frames.drain(a).await;
    assert_eq!(
        for_a,
        vec![json!({ "type": "block.updated", "data": { "user_id": b, "blocked": false } })]
    );
    frames.none(b).await;
    assert!(
        core.get("/blocks", a).await.body["blocks"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(core.status_of(a, b).await.as_deref(), Some("removed"));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn block_and_accept_race_never_ends_accepted(pool: PgPool) {
    let core = Core::new(pool).await;
    for i in 0..8 {
        let (a, b) = (
            core.user(&format!("alice{i}")).await,
            core.user(&format!("bob{i}")).await,
        );
        let id = core.befriend_request(a, &format!("bob{i}")).await.body["friendship_id"]
            .as_str()
            .unwrap()
            .to_owned();
        // A demande, B accepte pendant que A bloque B.
        let (accept_path, block_path) = (
            format!("/friend-requests/{id}/accept"),
            format!("/blocks/{b}"),
        );
        let (accept, block) = tokio::join!(
            core.call("POST", &accept_path, b, None),
            core.call("PUT", &block_path, a, None),
        );
        assert_eq!(block.status, StatusCode::NO_CONTENT);
        assert!(matches!(
            accept.status,
            StatusCode::OK | StatusCode::NOT_FOUND
        ));
        let status = core.status_of(a, b).await.unwrap();
        assert!(status == "removed" || status == "cancelled", "{status}");
        if accept.status == StatusCode::OK {
            assert_eq!(status, "removed");
        }
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn deleted_actor_cannot_write(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, _b) = (core.user("alice").await, core.user("bob").await);
    sqlx::query("UPDATE profile_copies SET deleted_at = now() WHERE user_id = $1")
        .bind(a)
        .execute(&core.pool)
        .await
        .unwrap();
    let r = core.befriend_request(a, "bob").await;
    assert_eq!(
        (r.status, r.body["code"].as_str()),
        (StatusCode::FORBIDDEN, Some("dm_refused"))
    );
    let r = core.befriend_request(a, "nobody").await;
    assert_eq!(
        (r.status, r.body["code"].as_str()),
        (StatusCode::FORBIDDEN, Some("dm_refused"))
    );
    assert_eq!(core.count("SELECT count(*) FROM friendships").await, 0);
    let r = core.call("PUT", &format!("/blocks/{_b}"), a, None).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    assert_eq!(core.count("SELECT count(*) FROM blocks").await, 0);
}

// --- Présence ------------------------------------------------------------------------------

async fn changed(core: &Core, user: Uuid, status: &str) {
    core.nats
        .publish(
            presence::CHANGED_SUBJECT,
            json!({ "user_id": user, "status": status, "occurred_at": "2026-12-09T10:00:00.000Z" })
                .to_string()
                .into(),
        )
        .await
        .unwrap();
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn presence_change_reaches_accepted_friends_only(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b, c) = (
        core.user("alice").await,
        core.user("bob").await,
        core.user("carol").await,
    );
    core.make_friends(a, b, "bob").await;
    core.befriend_request(c, "bob").await; // demande en attente : pas une amitié
    let mut frames = core.frames(&[a, b, c]).await;
    // Laisse le temps à l'abonnement de `run_subscriber`.
    tokio::time::sleep(Duration::from_millis(300)).await;
    changed(&core, b, "away").await;
    let p = frames.next(a).await;
    assert_eq!(
        p,
        json!({ "type": "presence.updated", "data": { "user_id": b, "status": "away" } })
    );
    frames.none(c).await;
    frames.none(b).await;
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn invisible_friend_shows_offline_in_list_and_frame(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b) = (core.user("alice").await, core.user("bob").await);
    core.responder(&[(b, "offline")]).await;
    core.make_friends(a, b, "bob").await;
    let r = core.get("/friends", a).await;
    assert_eq!(r.body["friends"][0]["presence"], "offline");
    let mut frames = core.frames(&[a]).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    changed(&core, b, "offline").await;
    assert_eq!(
        frames.next(a).await["data"],
        json!({ "user_id": b, "status": "offline" })
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn friends_list_has_null_presence_without_responder(pool: PgPool) {
    let core = Core::new(pool).await;
    let (a, b) = (core.user("alice").await, core.user("bob").await);
    core.make_friends(a, b, "bob").await;
    let started = std::time::Instant::now();
    let r = core.get("/friends", a).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["friends"][0]["presence"], Value::Null);
    assert!(started.elapsed() < Duration::from_secs(3));
}
