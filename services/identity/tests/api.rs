//! Tests d'intégration de l'API `identity` (`#[sqlx::test]`, base neuve par test).

use async_nats::jetstream::object_store::ObjectStore;
use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode, header},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use common::consumer::{self, Envelope};
use ed25519_dalek::SigningKey;
use http_body_util::BodyExt;
use identity::{MIGRATOR, config::Config, events, exports, purge, router, state::AppState};
use serde_json::{Value, json};
use sqlx::{PgPool, Row};
use tower::ServiceExt;
use uuid::Uuid;

const SEED: [u8; 32] = [7; 32];

fn test_config() -> Config {
    let mut der = vec![
        0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x04, 0x22, 0x04,
        0x20,
    ];
    der.extend_from_slice(&SEED);
    let public = SigningKey::from_bytes(&SEED).verifying_key().to_bytes();
    let private = STANDARD.encode(der);
    let public_keys = format!("test-1={}", STANDARD.encode(public));
    Config::from_lookup(|k| match k {
        "DATABASE_URL" => Some("postgres://unused".into()),
        "IDENTITY_JWT_KID" => Some("test-1".into()),
        "IDENTITY_JWT_PRIVATE_KEY" => Some(private.clone()),
        "IDENTITY_JWT_PUBLIC_KEYS" => Some(public_keys.clone()),
        "NATS_URL" => Some("nats://127.0.0.1:1".into()),
        "SMTP_HOST" => Some("127.0.0.1".into()),
        "SMTP_PORT" => Some("1".into()),
        "OUTBOUND_EMAIL_RETRY_BASE_SECONDS" => Some("1".into()),
        _ => None,
    })
    .unwrap()
}

struct Reply {
    status: StatusCode,
    headers: axum::http::HeaderMap,
    body: Vec<u8>,
}

impl Reply {
    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }
    fn code(&self) -> String {
        self.json()["code"].as_str().unwrap_or("").to_owned()
    }
    /// Valeurs des cookies posés (`name=value`), un `Max-Age=0` donne une valeur vide.
    fn cookie(&self, name: &str) -> Option<String> {
        self.headers
            .get_all(header::SET_COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .find_map(|c| {
                let first = c.split(';').next()?;
                let (k, v) = first.split_once('=')?;
                (k == name).then(|| v.to_owned())
            })
    }
    fn set_cookie_line(&self, name: &str) -> String {
        self.headers
            .get_all(header::SET_COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .find(|c| c.starts_with(&format!("{name}=")))
            .unwrap_or_default()
            .to_owned()
    }
}

struct Api {
    app: Router,
    pool: PgPool,
    store: ObjectStore,
    config: Config,
}

impl Api {
    async fn new(pool: PgPool) -> Self {
        Self::with_config(pool, test_config()).await
    }

    async fn with_config(pool: PgPool, config: Config) -> Self {
        // Seau réel du NATS de test (`compose.test.yaml`, port 4223 par défaut).
        let url = std::env::var("NATS_URL").unwrap_or_else(|_| "nats://127.0.0.1:4223".into());
        let js =
            async_nats::jetstream::new(async_nats::connect(url).await.expect("NATS joignable"));
        let store = common::export::ensure_bucket(&js).await.unwrap();
        let state = AppState::new(pool.clone(), config.clone(), store.clone())
            .await
            .unwrap();
        Self {
            app: router(state),
            pool,
            store,
            config,
        }
    }

    async fn send(&self, req: Request<Body>) -> Reply {
        let response = self.app.clone().oneshot(req).await.unwrap();
        let (parts, body) = response.into_parts();
        Reply {
            status: parts.status,
            headers: parts.headers,
            body: body.collect().await.unwrap().to_bytes().to_vec(),
        }
    }

    async fn post(&self, path: &str, body: Value, ip: &str) -> Reply {
        self.send(
            Request::post(path)
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-forwarded-for", ip)
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
    }

    async fn post_cookie(&self, path: &str, cookie: &str) -> Reply {
        self.send(
            Request::post(path)
                .header(header::COOKIE, cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
    }

    async fn get(&self, path: &str, cookie: Option<&str>) -> Reply {
        let mut req = Request::get(path);
        if let Some(c) = cookie {
            req = req.header(header::COOKIE, c);
        }
        self.send(req.body(Body::empty()).unwrap()).await
    }

    async fn delete(&self, path: &str, cookie: &str) -> Reply {
        self.send(
            Request::delete(path)
                .header(header::COOKIE, cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
    }

    /// DELETE JSON avec les cookies d'une session et une adresse IP.
    async fn delete_json(&self, path: &str, body: Value, cookie: &str, ip: &str) -> Reply {
        self.send(
            Request::delete(path)
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, cookie)
                .header("x-forwarded-for", ip)
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
    }

    async fn register(&self, email: &str, username: &str, password: &str) -> Reply {
        self.post(
            "/accounts",
            json!({"email": email, "username": username, "password": password}),
            "10.0.0.1",
        )
        .await
    }

    /// Jeton de vérification en clair, lu dans la file d'e-mails (le temps de l'envoi).
    async fn verify_token(&self, email: &str) -> String {
        let row = sqlx::query(
            "SELECT params FROM outbound_emails WHERE to_address = $1 AND template = 'verify_email' \
             ORDER BY created_at DESC, id DESC LIMIT 1",
        )
        .bind(email)
        .fetch_one(&self.pool)
        .await
        .unwrap();
        row.get::<Value, _>("params")["token"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    async fn activate(&self, email: &str) {
        let token = self.verify_token(email).await;
        let r = self
            .post("/accounts/verify", json!({ "token": token }), "10.0.0.1")
            .await;
        assert_eq!(r.status, StatusCode::NO_CONTENT);
    }

    async fn login(&self, identifier: &str, password: &str, ip: &str) -> Reply {
        self.post(
            "/sessions",
            json!({"identifier": identifier, "password": password}),
            ip,
        )
        .await
    }

    /// Compte actif et session ouverte : retourne (cookies d'envoi, réponse de connexion).
    async fn active_session(&self, email: &str, username: &str) -> (String, Reply) {
        self.register(email, username, "secret").await;
        self.activate(email).await;
        let r = self.login(username, "secret", "10.0.0.1").await;
        assert_eq!(r.status, StatusCode::NO_CONTENT);
        (cookie_header(&r), r)
    }

    /// POST JSON avec les cookies d'une session.
    async fn post_json_cookie(&self, path: &str, body: Value, cookie: &str) -> Reply {
        self.send(
            Request::post(path)
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, cookie)
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
    }

    /// PATCH JSON avec les cookies d'une session.
    async fn patch_json_cookie(&self, path: &str, body: Value, cookie: &str) -> Reply {
        self.send(
            Request::patch(path)
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, cookie)
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
    }

    /// PUT JSON avec les cookies d'une session.
    async fn put_json_cookie(&self, path: &str, body: Value, cookie: &str) -> Reply {
        self.send(
            Request::put(path)
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, cookie)
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
    }

    /// Jeton en clair du dernier e-mail d'un gabarit vers une adresse.
    async fn link_token(&self, to: &str, template: &str) -> String {
        sqlx::query_scalar::<_, Value>(
            "SELECT params FROM outbound_emails WHERE to_address = $1 AND template = $2 \
             ORDER BY created_at DESC, id DESC LIMIT 1",
        )
        .bind(to)
        .bind(template)
        .fetch_one(&self.pool)
        .await
        .unwrap()["token"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    async fn mails(&self, to: &str, template: &str) -> i64 {
        sqlx::query_scalar(
            "SELECT count(*) FROM outbound_emails WHERE to_address = $1 AND template = $2",
        )
        .bind(to)
        .bind(template)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    async fn set_password(&self, token: &str, password: &str) -> Reply {
        self.post(
            "/passwords",
            json!({ "token": token, "new_password": password }),
            "10.0.0.1",
        )
        .await
    }

    /// Deuxième session du même compte.
    async fn second_session(&self, username: &str, password: &str) -> String {
        let r = self.login(username, password, "10.0.0.2").await;
        assert_eq!(r.status, StatusCode::NO_CONTENT);
        cookie_header(&r)
    }

    async fn count(&self, sql: &'static str) -> i64 {
        sqlx::query_scalar(sql).fetch_one(&self.pool).await.unwrap()
    }
}

fn cookie_header(r: &Reply) -> String {
    format!(
        "access_token={}; refresh_token={}",
        r.cookie("access_token").unwrap(),
        r.cookie("refresh_token").unwrap()
    )
}

// ---------------------------------------------------------------- socle

#[sqlx::test(migrator = "MIGRATOR")]
async fn health_is_200(pool: PgPool) {
    let api = Api::new(pool).await;
    assert_eq!(api.get("/health", None).await.status, StatusCode::OK);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn errors_are_problem_json(pool: PgPool) {
    let api = Api::new(pool).await;
    let r = api.register("a@b.fr", "Ab-c", "secret").await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(r.headers[header::CONTENT_TYPE], "application/problem+json");
    assert_eq!(r.code(), "invalid_username");
}

// ---------------------------------------------------------------- inscription

#[sqlx::test(migrator = "MIGRATOR")]
async fn register_creates_unverified_account_with_argon2id_and_verify_email(pool: PgPool) {
    let api = Api::new(pool).await;
    let r = api.register("bob@example.org", "bob", "secret").await;
    assert_eq!(r.status, StatusCode::ACCEPTED);
    assert!(r.body.is_empty());

    let row = sqlx::query("SELECT status, password_hash FROM users WHERE username = 'bob'")
        .fetch_one(&api.pool)
        .await
        .unwrap();
    assert_eq!(row.get::<String, _>("status"), "unverified");
    let hash: String = row.get("password_hash");
    assert!(hash.starts_with("$argon2id$"), "INV-12");
    assert!(hash.contains("m=19456,t=2,p=1"), "{hash}");
    assert!(!hash.contains("secret"));

    assert_eq!(
        api.count("SELECT count(*) FROM outbound_emails WHERE template = 'verify_email' AND to_address = 'bob@example.org'")
            .await,
        1
    );
    // Le jeton stocké est un SHA-256 : le texte du lien n'est pas dans `email_tokens`.
    let token = api.verify_token("bob@example.org").await;
    let stored: Vec<u8> = sqlx::query_scalar("SELECT token_hash FROM email_tokens")
        .fetch_one(&api.pool)
        .await
        .unwrap();
    assert_eq!(stored.len(), 32);
    assert_ne!(stored, token.as_bytes());
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn username_taken_is_409_and_known_email_is_202_with_notice(pool: PgPool) {
    let api = Api::new(pool).await;
    api.register("a@example.org", "alice", "secret").await;
    let r = api.register("other@example.org", "alice", "secret").await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::CONFLICT, "username_taken")
    );

    // E-mail connu et pseudo libre : 202 et avis, comme pour un e-mail inconnu.
    let r = api.register("a@example.org", "bob", "secret").await;
    assert_eq!(r.status, StatusCode::ACCEPTED);
    assert_eq!(
        api.count("SELECT count(*) FROM outbound_emails WHERE template = 'account_exists_notice' AND to_address = 'a@example.org'").await,
        1
    );
    assert_eq!(api.count("SELECT count(*) FROM users").await, 1);

    // Pseudo d'un autre compte + e-mail connu : 409, l'e-mail ne se devine pas.
    api.register("c@example.org", "carol", "secret").await;
    let mixed = api.register("a@example.org", "carol", "secret").await;
    assert_eq!(
        (mixed.status, mixed.code().as_str()),
        (StatusCode::CONFLICT, "username_taken")
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn username_and_email_of_the_same_account_give_409(pool: PgPool) {
    let api = Api::new(pool).await;
    api.register("a@example.org", "alice", "secret").await;
    // Le pseudo est public : répondre 202 révélerait que l'e-mail est celui de son titulaire.
    let r = api.register("a@example.org", "alice", "secret").await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::CONFLICT, "username_taken")
    );
    assert_eq!(
        api.count("SELECT count(*) FROM outbound_emails WHERE template = 'account_exists_notice'")
            .await,
        0
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn invalid_username_and_password_are_422(pool: PgPool) {
    let api = Api::new(pool).await;
    for bad in ["Ab-c", "ab", "abcdefghijklmnop", "é_é_é", "a b c"] {
        let r = api.register("x@example.org", bad, "secret").await;
        assert_eq!(
            (r.status, r.code().as_str()),
            (StatusCode::UNPROCESSABLE_ENTITY, "invalid_username"),
            "{bad}"
        );
    }
    for ok in ["abc", "a_b.c9", "abcdefghijklmno"] {
        let r = api
            .register(&format!("{ok}@example.org"), ok, "secret")
            .await;
        assert_eq!(r.status, StatusCode::ACCEPTED, "{ok}");
    }
    for bad in ["abc", "0123456789abcdef"] {
        let r = api.register("y@example.org", "zed", bad).await;
        assert_eq!(
            (r.status, r.code().as_str()),
            (StatusCode::UNPROCESSABLE_ENTITY, "invalid_password"),
            "{bad}"
        );
    }
    // 15 valeurs scalaires Unicode, plus de 15 octets : accepté. 16 : refusé.
    let fifteen = "é".repeat(15);
    assert_eq!(
        api.register("z@example.org", "zed", &fifteen).await.status,
        StatusCode::ACCEPTED
    );
    let sixteen = "é".repeat(16);
    assert_eq!(
        api.register("w@example.org", "wed", &sixteen).await.code(),
        "invalid_password"
    );
    // Forme d'e-mail invalide.
    let r = api.register("pas-un-mail", "valid", "secret").await;
    assert_eq!(r.code(), "validation_failed");
}

// ---------------------------------------------------------------- activation

#[sqlx::test(migrator = "MIGRATOR")]
async fn activation_activates_writes_outbox_and_link_is_single_use(pool: PgPool) {
    let api = Api::new(pool).await;
    api.register("bob@example.org", "bob", "secret").await;
    let token = api.verify_token("bob@example.org").await;

    let r = api
        .post("/accounts/verify", json!({ "token": token }), "10.0.0.1")
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(
        api.count("SELECT count(*) FROM users WHERE status = 'active' AND verified_at IS NOT NULL")
            .await,
        1
    );
    let payload: Value = sqlx::query_scalar(
        "SELECT payload FROM outbox_events WHERE subject = 'identity.profile.updated'",
    )
    .fetch_one(&api.pool)
    .await
    .unwrap();
    assert_eq!(payload["username"], "bob");
    assert!(payload["avatar_file_id"].is_null());

    let again = api
        .post("/accounts/verify", json!({ "token": token }), "10.0.0.1")
        .await;
    assert_eq!(
        (again.status, again.code().as_str()),
        (StatusCode::GONE, "link_invalid")
    );
    assert_eq!(api.count("SELECT count(*) FROM outbox_events").await, 1);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn expired_unknown_and_replaced_links_are_410(pool: PgPool) {
    let api = Api::new(pool).await;
    api.register("bob@example.org", "bob", "secret").await;
    let first = api.verify_token("bob@example.org").await;

    // Remplacé par un nouveau lien.
    let r = api
        .post(
            "/verification-emails",
            json!({"email": "bob@example.org"}),
            "10.0.0.1",
        )
        .await;
    assert_eq!(r.status, StatusCode::ACCEPTED);
    let r = api
        .post("/accounts/verify", json!({ "token": first }), "10.0.0.1")
        .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::GONE, "link_invalid")
    );

    // Expiré.
    let second = api.verify_token("bob@example.org").await;
    sqlx::query(
        "UPDATE email_tokens SET expires_at = now() - interval '1 second' WHERE used_at IS NULL",
    )
    .execute(&api.pool)
    .await
    .unwrap();
    let r = api
        .post("/accounts/verify", json!({ "token": second }), "10.0.0.1")
        .await;
    assert_eq!(r.status, StatusCode::GONE);

    // Inconnu, ou mal formé.
    for t in [
        "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
        "pas un jeton",
        "",
    ] {
        let r = api
            .post("/accounts/verify", json!({ "token": t }), "10.0.0.1")
            .await;
        assert_eq!(
            (r.status, r.code().as_str()),
            (StatusCode::GONE, "link_invalid"),
            "{t}"
        );
    }
    assert_eq!(
        api.count("SELECT count(*) FROM users WHERE status = 'active'")
            .await,
        0
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn verification_link_lasts_24_hours(pool: PgPool) {
    let api = Api::new(pool).await;
    api.register("bob@example.org", "bob", "secret").await;
    let hours: f64 = sqlx::query_scalar(
        "SELECT (extract(epoch FROM expires_at - now()) / 3600)::float8 FROM email_tokens",
    )
    .fetch_one(&api.pool)
    .await
    .unwrap();
    assert!((23.9..=24.0).contains(&hours), "{hours}");
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn resend_is_limited_to_three_per_hour_per_address(pool: PgPool) {
    let api = Api::new(pool).await;
    for _ in 0..3 {
        let r = api
            .post(
                "/verification-emails",
                json!({"email": "ghost@example.org"}),
                "10.0.0.1",
            )
            .await;
        assert_eq!(r.status, StatusCode::ACCEPTED);
    }
    let r = api
        .post(
            "/verification-emails",
            json!({"email": "Ghost@example.org"}),
            "10.0.0.1",
        )
        .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::TOO_MANY_REQUESTS, "rate_limited")
    );
    assert!(r.headers.contains_key(header::RETRY_AFTER));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn responses_do_not_reveal_whether_an_email_has_an_account(pool: PgPool) {
    let api = Api::new(pool).await;
    api.register("known@example.org", "known", "secret").await;
    let known = api.register("known@example.org", "newone", "secret").await;
    let unknown = api.register("unknown@example.org", "other", "secret").await;
    assert_eq!((known.status, &known.body), (unknown.status, &unknown.body));
    assert_eq!(
        known.headers.keys().map(|k| k.as_str()).collect::<Vec<_>>(),
        unknown
            .headers
            .keys()
            .map(|k| k.as_str())
            .collect::<Vec<_>>()
    );
    let known = api
        .post(
            "/verification-emails",
            json!({"email": "known@example.org"}),
            "10.0.0.1",
        )
        .await;
    let unknown = api
        .post(
            "/verification-emails",
            json!({"email": "nobody@example.org"}),
            "10.0.0.1",
        )
        .await;
    assert_eq!((known.status, &known.body), (unknown.status, &unknown.body));
}

// ---------------------------------------------------------------- connexion

#[sqlx::test(migrator = "MIGRATOR")]
async fn login_by_email_then_username_opens_a_session(pool: PgPool) {
    let api = Api::new(pool).await;
    api.register("bob@example.org", "bob", "secret").await;
    api.activate("bob@example.org").await;

    for identifier in ["Bob@Example.org", "bob", "BOB"] {
        let r = api.login(identifier, "secret", "10.0.0.1").await;
        assert_eq!(r.status, StatusCode::NO_CONTENT, "{identifier}");
        let access = r.set_cookie_line("access_token");
        let refresh = r.set_cookie_line("refresh_token");
        for line in [&access, &refresh] {
            assert!(
                line.contains("HttpOnly")
                    && line.contains("Secure")
                    && line.contains("SameSite=Strict"),
                "{line}"
            );
        }
        assert!(access.contains("Path=/;") && access.contains("Max-Age=900"));
        assert!(refresh.contains("Path=/api/identity/sessions"));

        let me = api.get("/me", Some(&cookie_header(&r))).await;
        assert_eq!(me.status, StatusCode::OK);
        let body = me.json();
        assert_eq!(body["username"], "bob");
        assert_eq!(body["email"], "bob@example.org");
        assert_eq!(body["chosen_presence"], "online");
        assert!(body["avatar_file_id"].is_null());
        assert!(body["id"].is_string());
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn wrong_and_unknown_credentials_give_identical_401(pool: PgPool) {
    let api = Api::new(pool).await;
    api.register("bob@example.org", "bob", "secret").await;
    api.activate("bob@example.org").await;
    let wrong = api.login("bob", "mauvais", "10.0.0.1").await;
    let unknown = api.login("nobody", "mauvais", "10.0.0.1").await;
    assert_eq!(wrong.status, StatusCode::UNAUTHORIZED);
    assert_eq!(wrong.code(), "invalid_credentials");
    assert_eq!(wrong.status, unknown.status);
    assert_eq!(
        wrong.body, unknown.body,
        "corps identiques octet pour octet"
    );
    assert_eq!(wrong.headers, unknown.headers);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn unverified_account_gets_403_only_after_the_right_password(pool: PgPool) {
    let api = Api::new(pool).await;
    api.register("bob@example.org", "bob", "secret").await;
    let r = api.login("bob", "secret", "10.0.0.1").await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::FORBIDDEN, "account_unverified")
    );
    assert_eq!(r.json()["can_resend"], true);
    let r = api.login("bob", "mauvais", "10.0.0.1").await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::UNAUTHORIZED, "invalid_credentials")
    );
    assert_eq!(api.count("SELECT count(*) FROM sessions").await, 0);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn sixth_wrong_login_for_one_identifier_is_429(pool: PgPool) {
    let api = Api::new(pool).await;
    for i in 0..5 {
        let r = api.login("bob", "mauvais", &format!("10.0.1.{i}")).await;
        assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{i}");
    }
    let r = api.login("BOB", "mauvais", "10.0.1.9").await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::TOO_MANY_REQUESTS, "rate_limited")
    );
    assert!(r.headers.contains_key(header::RETRY_AFTER));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn twenty_first_login_from_one_ip_is_429(pool: PgPool) {
    let api = Api::new(pool).await;
    for i in 0..20 {
        let r = api
            .login(&format!("user{i}"), "mauvais", "203.0.113.5")
            .await;
        assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{i}");
    }
    let r = api.login("user99", "mauvais", "203.0.113.5").await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::TOO_MANY_REQUESTS, "rate_limited")
    );
    // Une autre IP n'est pas touchée.
    assert_eq!(
        api.login("user99", "mauvais", "203.0.113.6").await.status,
        StatusCode::UNAUTHORIZED
    );
}

// ---------------------------------------------------------------- session

#[sqlx::test(migrator = "MIGRATOR")]
async fn logout_closes_only_this_session_and_clears_cookies(pool: PgPool) {
    let api = Api::new(pool).await;
    let (cookies, _) = api.active_session("bob@example.org", "bob").await;
    let other = api.login("bob", "secret", "10.0.0.1").await;
    assert_eq!(api.count("SELECT count(*) FROM sessions").await, 2);

    let r = api.delete("/sessions/current", &cookies).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(r.cookie("access_token").as_deref(), Some(""));
    assert_eq!(r.cookie("refresh_token").as_deref(), Some(""));
    assert!(r.set_cookie_line("refresh_token").contains("Max-Age=0"));
    assert_eq!(api.count("SELECT count(*) FROM sessions").await, 1);

    // Sans cookie (effacés par le navigateur) : 401.
    assert_eq!(api.get("/me", None).await.status, StatusCode::UNAUTHORIZED);
    // L'autre session reste ouverte.
    assert_eq!(
        api.get("/me", Some(&cookie_header(&other))).await.status,
        StatusCode::OK
    );
    // Sans jeton, la déconnexion est refusée.
    let r = api
        .send(
            Request::delete("/sessions/current")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::UNAUTHORIZED, "unauthenticated")
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn refresh_rotates_and_accepts_the_previous_token_within_grace(pool: PgPool) {
    let api = Api::new(pool).await;
    let (_, login) = api.active_session("bob@example.org", "bob").await;
    let r1 = login.cookie("refresh_token").unwrap();

    let a = api
        .post_cookie("/sessions/refresh", &format!("refresh_token={r1}"))
        .await;
    assert_eq!(a.status, StatusCode::NO_CONTENT);
    let r2 = a.cookie("refresh_token").unwrap();
    assert_ne!(r1, r2);
    assert!(a.cookie("access_token").is_some());
    assert_eq!(
        api.get("/me", Some(&cookie_header(&a))).await.status,
        StatusCode::OK
    );

    // Deuxième onglet, 10 s plus tard : l'ancien jeton passe (grâce), nouvelle rotation.
    sqlx::query("UPDATE sessions SET rotated_at = now() - interval '10 seconds'")
        .execute(&api.pool)
        .await
        .unwrap();
    let b = api
        .post_cookie("/sessions/refresh", &format!("refresh_token={r1}"))
        .await;
    assert_eq!(b.status, StatusCode::NO_CONTENT);
    let r3 = b.cookie("refresh_token").unwrap();
    assert!(r3 != r1 && r3 != r2);
    assert_eq!(api.count("SELECT count(*) FROM sessions").await, 1);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn previous_token_after_grace_is_theft_and_deletes_the_session(pool: PgPool) {
    let api = Api::new(pool).await;
    let (_, login) = api.active_session("bob@example.org", "bob").await;
    let r1 = login.cookie("refresh_token").unwrap();
    let a = api
        .post_cookie("/sessions/refresh", &format!("refresh_token={r1}"))
        .await;
    let r2 = a.cookie("refresh_token").unwrap();

    sqlx::query("UPDATE sessions SET rotated_at = now() - interval '31 seconds'")
        .execute(&api.pool)
        .await
        .unwrap();
    let theft = api
        .post_cookie("/sessions/refresh", &format!("refresh_token={r1}"))
        .await;
    assert_eq!(
        (theft.status, theft.code().as_str()),
        (StatusCode::UNAUTHORIZED, "unauthenticated")
    );
    assert_eq!(api.count("SELECT count(*) FROM sessions").await, 0);
    let revoked: Value = sqlx::query_scalar(
        "SELECT payload FROM outbox_events WHERE subject = 'identity.session.revoked'",
    )
    .fetch_one(&api.pool)
    .await
    .unwrap();
    assert_eq!(revoked["session_ids"].as_array().unwrap().len(), 1);

    // Le jeton courant est mort avec la session.
    let after = api
        .post_cookie("/sessions/refresh", &format!("refresh_token={r2}"))
        .await;
    assert_eq!(after.status, StatusCode::UNAUTHORIZED);
    // Sans cookie ou jeton mal formé.
    assert_eq!(
        api.post_cookie("/sessions/refresh", "x=y").await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        api.post_cookie("/sessions/refresh", "refresh_token=zzz")
            .await
            .status,
        StatusCode::UNAUTHORIZED
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn invalid_access_tokens_are_401(pool: PgPool) {
    let api = Api::new(pool).await;
    let (_, login) = api.active_session("bob@example.org", "bob").await;
    let good = login.cookie("access_token").unwrap();
    let mut forged = good.clone();
    forged.push('x');
    for cookie in [
        format!("access_token={forged}"),
        "access_token=abc.def.ghi".into(),
        "access_token=".into(),
    ] {
        let r = api.get("/me", Some(&cookie)).await;
        assert_eq!(
            (r.status, r.code().as_str()),
            (StatusCode::UNAUTHORIZED, "unauthenticated"),
            "{cookie}"
        );
    }
}

// ---------------------------------------------------------------- purge et e-mails

#[sqlx::test(migrator = "MIGRATOR")]
async fn purge_deletes_unverified_accounts_older_than_seven_days(pool: PgPool) {
    let api = Api::new(pool).await;
    api.register("old@example.org", "olduser", "secret").await;
    api.register("new@example.org", "newuser", "secret").await;
    api.register("act@example.org", "actuser", "secret").await;
    api.activate("act@example.org").await;
    sqlx::query("UPDATE users SET created_at = now() - interval '8 days' WHERE username IN ('olduser', 'actuser')")
        .execute(&api.pool)
        .await
        .unwrap();

    let purged = purge::purge_once(&api.pool, &test_config()).await.unwrap();
    assert_eq!(purged, 1);
    assert_eq!(
        api.count("SELECT count(*) FROM users WHERE username = 'olduser'")
            .await,
        0
    );
    assert_eq!(api.count("SELECT count(*) FROM users").await, 2);
    assert_eq!(
        api.count("SELECT count(*) FROM email_tokens WHERE used_at IS NULL")
            .await,
        1
    );
    // Le pseudo se réutilise.
    let r = api.register("fresh@example.org", "olduser", "secret").await;
    assert_eq!(r.status, StatusCode::ACCEPTED);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn mail_worker_retries_with_growing_delay_then_gives_up(pool: PgPool) {
    let api = Api::new(pool).await;
    let config = test_config();
    api.register("bob@example.org", "bob", "secret").await;
    let mailer = identity::mail::build_mailer(&config).unwrap();

    for attempt in 1..=5 {
        sqlx::query("UPDATE outbound_emails SET next_attempt_at = now()")
            .execute(&api.pool)
            .await
            .unwrap();
        let sent = identity::mail::send_pending(&api.pool, &mailer, &config)
            .await
            .unwrap();
        assert_eq!(sent, 0);
        let attempts: i32 = sqlx::query_scalar("SELECT attempts FROM outbound_emails")
            .fetch_one(&api.pool)
            .await
            .unwrap();
        assert_eq!(attempts, attempt);
    }
    // 5 essais faits : la ligne n'est plus reprise.
    sqlx::query("UPDATE outbound_emails SET next_attempt_at = now()")
        .execute(&api.pool)
        .await
        .unwrap();
    identity::mail::send_pending(&api.pool, &mailer, &config)
        .await
        .unwrap();
    let attempts: i32 = sqlx::query_scalar("SELECT attempts FROM outbound_emails")
        .fetch_one(&api.pool)
        .await
        .unwrap();
    assert_eq!(attempts, 5);
    assert_eq!(
        api.count("SELECT count(*) FROM outbound_emails WHERE sent_at IS NOT NULL")
            .await,
        0
    );
}

// ---------------------------------------------------------------- mot de passe

fn refresh_cookie(cookies: &str) -> String {
    cookies
        .split("; ")
        .find(|c| c.starts_with("refresh_token="))
        .unwrap()
        .to_owned()
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn reset_request_queues_a_15_minute_link_for_an_active_account(pool: PgPool) {
    // E01-REQ-14
    let api = Api::new(pool).await;
    api.active_session("bob@example.org", "bob").await;
    let r = api
        .post(
            "/password-resets",
            json!({ "email": "bob@example.org" }),
            "10.0.0.1",
        )
        .await;
    assert_eq!(r.status, StatusCode::ACCEPTED);
    assert_eq!(api.mails("bob@example.org", "reset_password").await, 1);
    let minutes: f64 = sqlx::query_scalar(
        "SELECT (extract(epoch FROM expires_at - now()) / 60)::float8 FROM email_tokens \
         WHERE purpose = 'reset_password'",
    )
    .fetch_one(&api.pool)
    .await
    .unwrap();
    assert!((14.0..=15.0).contains(&minutes), "{minutes}");
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn reset_answer_is_the_same_for_unknown_and_known_emails(pool: PgPool) {
    // E01-REQ-15
    let api = Api::new(pool).await;
    api.active_session("bob@example.org", "bob").await;
    api.register("eve@example.org", "eve", "secret").await; // non vérifié
    let known = api
        .post(
            "/password-resets",
            json!({ "email": "bob@example.org" }),
            "10.0.0.1",
        )
        .await;
    let unknown = api
        .post(
            "/password-resets",
            json!({ "email": "nobody@example.org" }),
            "10.0.0.1",
        )
        .await;
    let unverified = api
        .post(
            "/password-resets",
            json!({ "email": "eve@example.org" }),
            "10.0.0.1",
        )
        .await;
    for r in [&known, &unknown, &unverified] {
        assert_eq!(r.status, StatusCode::ACCEPTED);
    }
    assert_eq!(known.body, unknown.body);
    assert_eq!(known.headers, unknown.headers);
    assert_eq!(unknown.body, unverified.body);
    assert_eq!(api.mails("nobody@example.org", "reset_password").await, 0);
    assert_eq!(api.mails("eve@example.org", "reset_password").await, 0);
    assert_eq!(api.mails("bob@example.org", "reset_password").await, 1);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn link_requests_are_limited_to_three_per_hour_per_address(pool: PgPool) {
    // E01-REQ-12
    let api = Api::new(pool).await;
    for i in 0..3 {
        let r = api
            .post(
                "/password-resets",
                json!({ "email": "x@example.org" }),
                "10.0.0.1",
            )
            .await;
        assert_eq!(r.status, StatusCode::ACCEPTED, "{i}");
    }
    let r = api
        .post(
            "/password-resets",
            json!({ "email": "x@example.org" }),
            "10.0.0.1",
        )
        .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::TOO_MANY_REQUESTS, "rate_limited")
    );
    assert!(r.headers.contains_key(header::RETRY_AFTER));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn reset_sets_argon2id_hash_closes_all_sessions_and_writes_one_revocation(pool: PgPool) {
    // E01-REQ-17, 18, INV-12
    let api = Api::new(pool).await;
    let (first, _) = api.active_session("bob@example.org", "bob").await;
    let _second = api.second_session("bob", "secret").await;
    api.post(
        "/password-resets",
        json!({ "email": "bob@example.org" }),
        "10.0.0.1",
    )
    .await;
    let token = api.link_token("bob@example.org", "reset_password").await;
    let r = api.set_password(&token, "nouveau").await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);

    let hash: String = sqlx::query_scalar("SELECT password_hash FROM users WHERE username = 'bob'")
        .fetch_one(&api.pool)
        .await
        .unwrap();
    assert!(hash.starts_with("$argon2id$"));
    assert!(!hash.contains("nouveau"));
    assert_eq!(api.count("SELECT count(*) FROM sessions").await, 0);
    let payload: Value = sqlx::query_scalar(
        "SELECT payload FROM outbox_events WHERE subject = 'identity.session.revoked'",
    )
    .fetch_one(&api.pool)
    .await
    .unwrap();
    assert_eq!(payload["session_ids"].as_array().unwrap().len(), 2);
    assert_eq!(
        api.post_cookie("/sessions/refresh", &refresh_cookie(&first))
            .await
            .code(),
        "unauthenticated"
    );
    assert_eq!(
        api.login("bob", "secret", "10.0.0.1").await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        api.login("bob", "nouveau", "10.0.0.1").await.status,
        StatusCode::NO_CONTENT
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn reset_without_open_session_writes_no_revocation(pool: PgPool) {
    let api = Api::new(pool).await;
    api.register("bob@example.org", "bob", "secret").await;
    api.activate("bob@example.org").await;
    api.post(
        "/password-resets",
        json!({ "email": "bob@example.org" }),
        "10.0.0.1",
    )
    .await;
    let token = api.link_token("bob@example.org", "reset_password").await;
    assert_eq!(
        api.set_password(&token, "nouveau").await.status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        api.count("SELECT count(*) FROM outbox_events WHERE subject = 'identity.session.revoked'")
            .await,
        0
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn change_link_needs_a_session_and_remembers_it(pool: PgPool) {
    // E01-REQ-16
    let api = Api::new(pool).await;
    let (cookies, _) = api.active_session("bob@example.org", "bob").await;
    let r = api
        .post("/me/password-changes", json!({}), "10.0.0.1")
        .await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);

    let r = api.post_cookie("/me/password-changes", &cookies).await;
    assert_eq!(r.status, StatusCode::ACCEPTED);
    assert_eq!(api.mails("bob@example.org", "change_password").await, 1);
    let same: bool = sqlx::query_scalar(
        "SELECT t.session_id = (SELECT id FROM sessions LIMIT 1) FROM email_tokens t \
         WHERE t.purpose = 'change_password'",
    )
    .fetch_one(&api.pool)
    .await
    .unwrap();
    assert!(same);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn password_change_keeps_the_requesting_session_and_closes_the_others(pool: PgPool) {
    // E01-REQ-17, 18
    let api = Api::new(pool).await;
    let (mine, _) = api.active_session("bob@example.org", "bob").await;
    let other = api.second_session("bob", "secret").await;
    api.post_cookie("/me/password-changes", &mine).await;
    let token = api.link_token("bob@example.org", "change_password").await;
    assert_eq!(
        api.set_password(&token, "nouveau").await.status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        api.post_cookie("/sessions/refresh", &refresh_cookie(&mine))
            .await
            .status,
        StatusCode::NO_CONTENT
    );
    let r = api
        .post_cookie("/sessions/refresh", &refresh_cookie(&other))
        .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::UNAUTHORIZED, "unauthenticated")
    );
    let payload: Value = sqlx::query_scalar(
        "SELECT payload FROM outbox_events WHERE subject = 'identity.session.revoked'",
    )
    .fetch_one(&api.pool)
    .await
    .unwrap();
    assert_eq!(payload["session_ids"].as_array().unwrap().len(), 1);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn non_conforming_password_is_422_and_the_link_stays_usable(pool: PgPool) {
    // E01-REQ-17
    let api = Api::new(pool).await;
    api.active_session("bob@example.org", "bob").await;
    api.post(
        "/password-resets",
        json!({ "email": "bob@example.org" }),
        "10.0.0.1",
    )
    .await;
    let token = api.link_token("bob@example.org", "reset_password").await;
    let r = api.set_password(&token, "abc").await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, "invalid_password")
    );
    assert_eq!(
        api.set_password(&token, "nouveau").await.status,
        StatusCode::NO_CONTENT
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn email_change_confirmation_replaces_the_address_and_notifies_the_old_one(pool: PgPool) {
    // E01-REQ-19, 21, 22
    let api = Api::new(pool).await;
    let (cookies, _) = api.active_session("bob@example.org", "bob").await;
    let r = api
        .post_json_cookie(
            "/me/email-changes",
            json!({ "new_email": "new@example.org" }),
            &cookies,
        )
        .await;
    assert_eq!(r.status, StatusCode::ACCEPTED);
    assert_eq!(api.mails("new@example.org", "change_email").await, 1);
    assert_eq!(api.mails("bob@example.org", "change_email").await, 0);

    let token = api.link_token("new@example.org", "change_email").await;
    let r = api
        .post(
            "/email-changes/confirm",
            json!({ "token": token }),
            "10.0.0.1",
        )
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let me = api.get("/me", Some(&cookies)).await;
    assert_eq!(me.json()["email"], "new@example.org");
    assert_eq!(
        api.mails("bob@example.org", "email_changed_notice").await,
        1
    );
    let params: Value = sqlx::query_scalar(
        "SELECT params FROM outbound_emails WHERE template = 'email_changed_notice'",
    )
    .fetch_one(&api.pool)
    .await
    .unwrap();
    assert!(!params.to_string().contains("new@example.org"));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn taken_address_is_409_at_request_and_at_confirmation(pool: PgPool) {
    // E01-REQ-20
    let api = Api::new(pool).await;
    let (cookies, _) = api.active_session("bob@example.org", "bob").await;
    api.register("amy@example.org", "amy", "secret").await;
    let r = api
        .post_json_cookie(
            "/me/email-changes",
            json!({ "new_email": "AMY@example.org" }),
            &cookies,
        )
        .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::CONFLICT, "email_taken")
    );
    let r = api
        .post_json_cookie(
            "/me/email-changes",
            json!({ "new_email": "bob@example.org" }),
            &cookies,
        )
        .await;
    assert_eq!(r.code(), "email_taken");

    // Adresse libre à la demande, prise avant la confirmation.
    let r = api
        .post_json_cookie(
            "/me/email-changes",
            json!({ "new_email": "late@example.org" }),
            &cookies,
        )
        .await;
    assert_eq!(r.status, StatusCode::ACCEPTED);
    api.register("late@example.org", "late", "secret").await;
    let token = api.link_token("late@example.org", "change_email").await;
    let r = api
        .post(
            "/email-changes/confirm",
            json!({ "token": token }),
            "10.0.0.1",
        )
        .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::CONFLICT, "email_taken")
    );
    let me = api.get("/me", Some(&cookies)).await;
    assert_eq!(me.json()["email"], "bob@example.org");
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn spent_expired_unknown_replaced_and_foreign_links_are_410(pool: PgPool) {
    // E01-REQ-23
    let api = Api::new(pool).await;
    let (cookies, _) = api.active_session("bob@example.org", "bob").await;
    let gone = |r: Reply| {
        assert_eq!(
            (r.status, r.code()),
            (StatusCode::GONE, "link_invalid".to_owned())
        );
    };

    // Remplacé : un nouveau lien invalide le précédent.
    api.post(
        "/password-resets",
        json!({ "email": "bob@example.org" }),
        "10.0.0.1",
    )
    .await;
    let old = api.link_token("bob@example.org", "reset_password").await;
    api.post(
        "/password-resets",
        json!({ "email": "bob@example.org" }),
        "10.0.0.1",
    )
    .await;
    let new = api.link_token("bob@example.org", "reset_password").await;
    assert_ne!(old, new);
    gone(api.set_password(&old, "encore").await);

    // Rejoué.
    assert_eq!(
        api.set_password(&new, "nouveau").await.status,
        StatusCode::NO_CONTENT
    );
    gone(api.set_password(&new, "encore").await);

    // Expiré.
    api.post_json_cookie(
        "/me/email-changes",
        json!({ "new_email": "n@example.org" }),
        &cookies,
    )
    .await;
    let email_link = api.link_token("n@example.org", "change_email").await;
    sqlx::query("UPDATE email_tokens SET expires_at = now() - interval '1 second'")
        .execute(&api.pool)
        .await
        .unwrap();
    gone(
        api.post(
            "/email-changes/confirm",
            json!({ "token": email_link }),
            "10.0.0.1",
        )
        .await,
    );

    // Inconnu et mal formé.
    gone(
        api.set_password("AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA", "encore")
            .await,
    );
    gone(api.set_password("n'importe quoi", "encore").await);

    // D'un autre but : un lien d'e-mail ne passe pas par /passwords, ni un lien de
    // vérification par /email-changes/confirm.
    api.post_json_cookie(
        "/me/email-changes",
        json!({ "new_email": "m@example.org" }),
        &cookies,
    )
    .await;
    let email_link = api.link_token("m@example.org", "change_email").await;
    gone(api.set_password(&email_link, "encore").await);
    api.register("amy@example.org", "amy", "secret").await;
    let verify = api.verify_token("amy@example.org").await;
    gone(
        api.post(
            "/email-changes/confirm",
            json!({ "token": verify }),
            "10.0.0.1",
        )
        .await,
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn new_password_or_address_revokes_the_other_pending_links(pool: PgPool) {
    let api = Api::new(pool).await;
    let (cookies, _) = api.active_session("bob@example.org", "bob").await;

    // Mot de passe réinitialisé : le lien d'e-mail en attente meurt.
    api.post_json_cookie(
        "/me/email-changes",
        json!({ "new_email": "n@example.org" }),
        &cookies,
    )
    .await;
    let email_link = api.link_token("n@example.org", "change_email").await;
    api.post(
        "/password-resets",
        json!({ "email": "bob@example.org" }),
        "10.0.0.1",
    )
    .await;
    let reset = api.link_token("bob@example.org", "reset_password").await;
    assert_eq!(
        api.set_password(&reset, "nouveau").await.status,
        StatusCode::NO_CONTENT
    );
    let r = api
        .post(
            "/email-changes/confirm",
            json!({ "token": email_link }),
            "10.0.0.1",
        )
        .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::GONE, "link_invalid")
    );

    // Adresse changée : le lien de réinitialisation vers l'ancienne adresse meurt.
    let r = api.login("bob", "nouveau", "10.0.0.1").await;
    let cookies = cookie_header(&r);
    api.post(
        "/password-resets",
        json!({ "email": "bob@example.org" }),
        "10.0.0.1",
    )
    .await;
    let reset = api.link_token("bob@example.org", "reset_password").await;
    api.post_json_cookie(
        "/me/email-changes",
        json!({ "new_email": "m@example.org" }),
        &cookies,
    )
    .await;
    let email_link = api.link_token("m@example.org", "change_email").await;
    let r = api
        .post(
            "/email-changes/confirm",
            json!({ "token": email_link }),
            "10.0.0.1",
        )
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let r = api.set_password(&reset, "encore").await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::GONE, "link_invalid")
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn email_change_requests_are_limited_to_three_per_hour_per_address(pool: PgPool) {
    // E01-REQ-12
    let api = Api::new(pool).await;
    let (cookies, _) = api.active_session("bob@example.org", "bob").await;
    for i in 0..3 {
        let r = api
            .post_json_cookie(
                "/me/email-changes",
                json!({ "new_email": "n@example.org" }),
                &cookies,
            )
            .await;
        assert_eq!(r.status, StatusCode::ACCEPTED, "{i}");
    }
    let r = api
        .post_json_cookie(
            "/me/email-changes",
            json!({ "new_email": "n@example.org" }),
            &cookies,
        )
        .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::TOO_MANY_REQUESTS, "rate_limited")
    );
    assert!(r.headers.contains_key(header::RETRY_AFTER));
}

// ---------------------------------------------------------------- pseudo et avatar

fn stored_event(file_id: Uuid, owner: Uuid, purpose: &str) -> Envelope {
    Envelope {
        id: Uuid::now_v7(),
        kind: "media.file.stored".into(),
        version: 1,
        occurred_at: "2026-12-09T00:00:00.000000Z".into(),
        producer: "media".into(),
        data: json!({
            "file_id": file_id, "owner_id": owner, "purpose": purpose,
            "ticket_id": Uuid::now_v7(), "export_id": null, "size_bytes": 10
        }),
    }
}

async fn user_id(api: &Api, username: &str) -> Uuid {
    sqlx::query_scalar("SELECT id FROM users WHERE username = $1")
        .bind(username)
        .fetch_one(&api.pool)
        .await
        .unwrap()
}

async fn outbox_payloads(api: &Api, subject: &str) -> Vec<Value> {
    sqlx::query_scalar(
        "SELECT payload FROM outbox_events WHERE subject = $1 ORDER BY created_at, id",
    )
    .bind(subject)
    .fetch_all(&api.pool)
    .await
    .unwrap()
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn patch_me_changes_the_username_and_writes_profile_updated(pool: PgPool) {
    let api = Api::new(pool).await;
    let (cookie, _) = api.active_session("neo@example.com", "neo").await;
    let before = api
        .count("SELECT count(*) FROM outbox_events WHERE subject = 'identity.profile.updated'")
        .await;
    let r = api
        .patch_json_cookie("/me", json!({ "username": "neo.2" }), &cookie)
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json()["username"], "neo.2");
    assert_eq!(r.json()["email"], "neo@example.com");
    let me = api.get("/me", Some(&cookie)).await;
    assert_eq!(me.json(), r.json());
    let events = outbox_payloads(&api, "identity.profile.updated").await;
    assert_eq!(events.len() as i64, before + 1);
    let last = events.last().unwrap();
    assert_eq!(last["username"], "neo.2");
    assert!(last["avatar_file_id"].is_null());
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn patch_me_with_a_taken_username_is_409_and_changes_nothing(pool: PgPool) {
    let api = Api::new(pool).await;
    api.active_session("bob@example.com", "bob").await;
    let (cookie, _) = api.active_session("neo@example.com", "neo").await;
    let r = api
        .patch_json_cookie("/me", json!({ "username": "bob" }), &cookie)
        .await;
    assert_eq!(r.status, StatusCode::CONFLICT);
    assert_eq!(r.code(), "username_taken");
    assert_eq!(
        api.get("/me", Some(&cookie)).await.json()["username"],
        "neo"
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn patch_me_with_a_non_conforming_username_is_422(pool: PgPool) {
    let api = Api::new(pool).await;
    let (cookie, _) = api.active_session("neo@example.com", "neo").await;
    for bad in ["Neo", "ab", "abcdefghijklmnop"] {
        let r = api
            .patch_json_cookie("/me", json!({ "username": bad }), &cookie)
            .await;
        assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{bad}");
        assert_eq!(r.code(), "invalid_username");
    }
    assert_eq!(
        api.get("/me", Some(&cookie)).await.json()["username"],
        "neo"
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn patch_me_without_a_token_is_401(pool: PgPool) {
    let api = Api::new(pool).await;
    let r = api
        .send(
            Request::patch("/me")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json!({ "username": "neo" }).to_string()))
                .unwrap(),
        )
        .await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn upload_ticket_has_the_contract_fields_and_lasts_five_minutes(pool: PgPool) {
    let api = Api::new(pool).await;
    let (cookie, _) = api.active_session("neo@example.com", "neo").await;
    let r = api.post_cookie("/me/avatar-upload-tickets", &cookie).await;
    assert_eq!(r.status, StatusCode::CREATED);
    let body = r.json();
    let ticket = body["ticket"].as_str().unwrap();
    assert_eq!(
        body["upload_url"],
        format!("/api/media/files?ticket={ticket}")
    );
    assert!(body["expires_at"].as_str().unwrap().ends_with('Z'));

    // Le billet se vérifie comme `media` le fait, avec la clé publique d'`identity`.
    let public = SigningKey::from_bytes(&SEED).verifying_key().to_bytes();
    let verifier = common::ticket::TicketVerifier::from_env_value(&format!(
        "test-1={}",
        STANDARD.encode(public)
    ))
    .unwrap();
    let claims = verifier.verify(ticket).unwrap();
    assert_eq!(claims.aud, "media");
    let owner = user_id(&api, "neo").await;
    let common::ticket::TicketAct::Upload {
        purpose,
        owner_id,
        max_bytes,
        types,
    } = claims.act
    else {
        panic!("billet upload attendu");
    };
    assert_eq!(purpose, "avatar");
    assert_eq!(owner_id, owner);
    assert_eq!(max_bytes, 2_097_152);
    assert_eq!(types, vec!["image/jpeg", "image/png"]);
    assert_eq!(claims.exp - claims.iat, 300);
    // Un billet n'est pas un jeton d'accès.
    let as_access = api
        .get("/me", Some(&format!("access_token={ticket}")))
        .await;
    assert_eq!(as_access.status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn upload_ticket_without_a_token_is_401(pool: PgPool) {
    let api = Api::new(pool).await;
    let r = api
        .send(
            Request::post("/me/avatar-upload-tickets")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn file_stored_sets_the_avatar_and_releases_the_previous_one(pool: PgPool) {
    let api = Api::new(pool).await;
    let (cookie, _) = api.active_session("neo@example.com", "neo").await;
    let owner = user_id(&api, "neo").await;
    let handler = api.handler();
    let (first, second) = (Uuid::now_v7(), Uuid::now_v7());

    let applied = consumer::process(&api.pool, &handler, &stored_event(first, owner, "avatar"))
        .await
        .unwrap();
    assert!(applied);
    assert_eq!(
        api.get("/me", Some(&cookie)).await.json()["avatar_file_id"],
        json!(first)
    );
    assert!(
        outbox_payloads(&api, "identity.file.released")
            .await
            .is_empty()
    );

    consumer::process(&api.pool, &handler, &stored_event(second, owner, "avatar"))
        .await
        .unwrap();
    assert_eq!(
        api.get("/me", Some(&cookie)).await.json()["avatar_file_id"],
        json!(second)
    );
    let released = outbox_payloads(&api, "identity.file.released").await;
    assert_eq!(released, vec![json!({ "file_id": first })]);
    let updated = outbox_payloads(&api, "identity.profile.updated").await;
    let last = updated.last().unwrap();
    assert_eq!(last["avatar_file_id"], json!(second));
    assert_eq!(last["username"], "neo");
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn file_stored_for_an_inactive_or_unknown_account_releases_the_new_file(pool: PgPool) {
    let api = Api::new(pool).await;
    let handler = api.handler();
    // Compte non vérifié.
    api.register("late@example.com", "late", "secret").await;
    let unverified = user_id(&api, "late").await;
    let (a, b) = (Uuid::now_v7(), Uuid::now_v7());
    consumer::process(&api.pool, &handler, &stored_event(a, unverified, "avatar"))
        .await
        .unwrap();
    // Compte absent.
    consumer::process(
        &api.pool,
        &handler,
        &stored_event(b, Uuid::now_v7(), "avatar"),
    )
    .await
    .unwrap();
    assert_eq!(
        outbox_payloads(&api, "identity.file.released").await,
        vec![json!({ "file_id": a }), json!({ "file_id": b })]
    );
    let avatar: Option<Uuid> = sqlx::query_scalar("SELECT avatar_file_id FROM users WHERE id = $1")
        .bind(unverified)
        .fetch_one(&api.pool)
        .await
        .unwrap();
    assert!(avatar.is_none());
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn file_stored_with_the_export_purpose_for_an_unknown_export_is_released(pool: PgPool) {
    let api = Api::new(pool).await;
    let (cookie, _) = api.active_session("neo@example.com", "neo").await;
    let owner = user_id(&api, "neo").await;
    let file = Uuid::now_v7();
    consumer::process(
        &api.pool,
        &api.handler(),
        &stored_event(file, owner, "export"),
    )
    .await
    .unwrap();
    assert!(api.get("/me", Some(&cookie)).await.json()["avatar_file_id"].is_null());
    assert_eq!(
        outbox_payloads(&api, "identity.file.released").await,
        vec![json!({ "file_id": file })]
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn replayed_file_stored_has_one_effect_and_one_processed_row(pool: PgPool) {
    let api = Api::new(pool).await;
    api.active_session("neo@example.com", "neo").await;
    let owner = user_id(&api, "neo").await;
    let envelope = stored_event(Uuid::now_v7(), owner, "avatar");
    let handler = api.handler();
    assert!(
        consumer::process(&api.pool, &handler, &envelope)
            .await
            .unwrap()
    );
    assert!(
        !consumer::process(&api.pool, &handler, &envelope)
            .await
            .unwrap()
    );
    assert_eq!(api.count("SELECT count(*) FROM processed_events").await, 1);
    let updated = outbox_payloads(&api, "identity.profile.updated").await;
    assert_eq!(
        updated
            .iter()
            .filter(|p| !p["avatar_file_id"].is_null())
            .count(),
        1
    );
}

// ---------------------------------------------------------------- présence

#[sqlx::test(migrator = "MIGRATOR")]
async fn put_presence_stores_the_state_and_writes_the_event(pool: PgPool) {
    let api = Api::new(pool).await;
    let (cookies, _) = api.active_session("pat@example.org", "pat").await;
    let r = api
        .put_json_cookie("/me/presence", json!({ "status": "dnd" }), &cookies)
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(
        api.get("/me", Some(&cookies)).await.json()["chosen_presence"],
        "dnd"
    );
    let payload: Value = sqlx::query_scalar(
        "SELECT payload FROM outbox_events WHERE subject = 'identity.presence.chosen'",
    )
    .fetch_one(&api.pool)
    .await
    .unwrap();
    assert_eq!(payload["status"], "dnd");
    assert!(payload["user_id"].is_string());
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn put_presence_rejects_an_unknown_state_and_a_missing_token(pool: PgPool) {
    let api = Api::new(pool).await;
    let (cookies, _) = api.active_session("pat@example.org", "pat").await;
    let r = api
        .put_json_cookie("/me/presence", json!({ "status": "busy" }), &cookies)
        .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, "validation_failed")
    );
    assert_eq!(
        api.count("SELECT count(*) FROM outbox_events WHERE subject = 'identity.presence.chosen'")
            .await,
        0
    );
    let r = api
        .send(
            Request::put("/me/presence")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json!({ "status": "dnd" }).to_string()))
                .unwrap(),
        )
        .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::UNAUTHORIZED, "unauthenticated")
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn session_check_answers_for_live_deleted_expired_and_unverified_sessions(pool: PgPool) {
    let api = Api::new(pool).await;
    let (cookies, _) = api.active_session("pat@example.org", "pat").await;
    api.put_json_cookie("/me/presence", json!({ "status": "away" }), &cookies)
        .await;
    let sid: Uuid = sqlx::query_scalar("SELECT id FROM sessions")
        .fetch_one(&api.pool)
        .await
        .unwrap();
    let live = identity::session_check::check(&api.pool, sid)
        .await
        .unwrap();
    assert_eq!(live, json!({ "active": true, "chosen_presence": "away" }));

    // Session expirée.
    sqlx::query("UPDATE sessions SET expires_at = now() - interval '1 second'")
        .execute(&api.pool)
        .await
        .unwrap();
    assert_eq!(
        identity::session_check::check(&api.pool, sid)
            .await
            .unwrap()["active"],
        false
    );
    // Compte non actif.
    sqlx::query("UPDATE sessions SET expires_at = now() + interval '1 day'")
        .execute(&api.pool)
        .await
        .unwrap();
    sqlx::query("UPDATE users SET status = 'unverified'")
        .execute(&api.pool)
        .await
        .unwrap();
    assert_eq!(
        identity::session_check::check(&api.pool, sid)
            .await
            .unwrap()["active"],
        false
    );
    // Session supprimée.
    sqlx::query("DELETE FROM sessions")
        .execute(&api.pool)
        .await
        .unwrap();
    let gone = identity::session_check::check(&api.pool, sid)
        .await
        .unwrap();
    assert_eq!(gone["active"], false);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn logout_writes_one_revocation_with_the_session_and_none_when_already_gone(pool: PgPool) {
    let api = Api::new(pool).await;
    let (cookies, _) = api.active_session("pat@example.org", "pat").await;
    let sid: Uuid = sqlx::query_scalar("SELECT id FROM sessions")
        .fetch_one(&api.pool)
        .await
        .unwrap();
    assert_eq!(
        api.delete("/sessions/current", &cookies).await.status,
        StatusCode::NO_CONTENT
    );
    let payload: Value = sqlx::query_scalar(
        "SELECT payload FROM outbox_events WHERE subject = 'identity.session.revoked'",
    )
    .fetch_one(&api.pool)
    .await
    .unwrap();
    assert_eq!(payload["session_ids"], json!([sid]));

    // Session déjà supprimée : 204, aucune nouvelle ligne.
    assert_eq!(
        api.delete("/sessions/current", &cookies).await.status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        api.count("SELECT count(*) FROM outbox_events WHERE subject = 'identity.session.revoked'")
            .await,
        1
    );
}

// ---------------------------------------------------------------- export

impl Api {
    fn handler(&self) -> events::Handler {
        events::Handler {
            store: self.store.clone(),
            parts: self.config.export_parts.clone(),
        }
    }

    async fn export_for(&self, cookie: &str) -> (Uuid, Reply) {
        let r = self
            .post_json_cookie("/me/exports", json!({}), cookie)
            .await;
        assert_eq!(r.status, StatusCode::ACCEPTED, "{:?}", r.json());
        (r.json()["export_id"].as_str().unwrap().parse().unwrap(), r)
    }

    async fn feed(&self, kind: &str, data: Value) -> bool {
        consumer::process(&self.pool, &self.handler(), &envelope(kind, data))
            .await
            .unwrap()
    }

    async fn outbox(&self, subject: &str) -> Vec<Value> {
        sqlx::query_scalar(
            "SELECT payload FROM outbox_events WHERE subject = $1 ORDER BY created_at, id",
        )
        .bind(subject)
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    async fn status(&self, id: Uuid) -> String {
        sqlx::query_scalar("SELECT status FROM exports WHERE id = $1")
            .bind(id)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn part_object(&self, id: Uuid, part: &str) -> Option<String> {
        common::export::read_part(&self.store, &common::export::object_name(id, part))
            .await
            .ok()
            .map(|b| String::from_utf8(b).unwrap())
    }

    /// Export dans l'état voulu, avec une ligne par part de `identity`.
    async fn export_in_state(&self, cookie: &str, status: &str) -> Uuid {
        let (id, _) = self.export_for(cookie).await;
        let file_id = Uuid::now_v7();
        sqlx::query("UPDATE exports SET status = $2, file_id = $3, ready_at = now() WHERE id = $1")
            .bind(id)
            .bind(status)
            .bind(file_id)
            .execute(&self.pool)
            .await
            .unwrap();
        id
    }
}

fn envelope(kind: &str, data: Value) -> Envelope {
    Envelope {
        id: Uuid::now_v7(),
        kind: kind.into(),
        version: 1,
        occurred_at: "2026-12-09T00:00:00.000000Z".into(),
        producer: "media".into(),
        data,
    }
}

fn media_part(export_id: Uuid) -> Value {
    json!({
        "export_id": export_id,
        "part": "media.files",
        "object_name": format!("{export_id}/media.files.csv"),
    })
}

fn core_part(export_id: Uuid, part: &str) -> Value {
    json!({
        "export_id": export_id,
        "part": part,
        "object_name": format!("{export_id}/{part}.csv"),
    })
}

const CORE_PARTS: [&str; 3] = ["core.friendships", "core.blocks", "core.messages"];

impl Api {
    async fn feed_core_parts(&self, export_id: Uuid, parts: &[&str]) {
        for part in parts {
            self.feed("core.export.part_ready", core_part(export_id, part))
                .await;
        }
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn export_request_needs_a_session(pool: PgPool) {
    let api = Api::new(pool).await;
    let r = api.post_cookie("/me/exports", "").await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    assert_eq!(r.code(), "unauthenticated");
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn export_request_sets_72h_deadline_and_writes_the_event(pool: PgPool) {
    let api = Api::new(pool).await;
    let (cookie, _) = api.active_session("a@b.fr", "alice").await;
    let (id, r) = api.export_for(&cookie).await;
    assert!(r.json()["deadline_at"].as_str().unwrap().ends_with('Z'));
    let gap: bool = sqlx::query_scalar(
        "SELECT deadline_at - requested_at = interval '72 hours' AND status = 'requested' \
         FROM exports WHERE id = $1",
    )
    .bind(id)
    .fetch_one(&api.pool)
    .await
    .unwrap();
    assert!(gap);
    let events = api.outbox("identity.export.requested").await;
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["export_id"], id.to_string());
    assert_eq!(events[0]["deadline_at"], r.json()["deadline_at"]);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn second_request_while_in_progress_returns_the_same_export(pool: PgPool) {
    let api = Api::new(pool).await;
    let (cookie, _) = api.active_session("a@b.fr", "alice").await;
    let (id, first) = api.export_for(&cookie).await;
    let (again, second) = api.export_for(&cookie).await;
    assert_eq!(id, again);
    assert_eq!(first.json()["deadline_at"], second.json()["deadline_at"]);
    assert_eq!(api.count("SELECT count(*) FROM exports").await, 1);
    assert_eq!(api.outbox("identity.export.requested").await.len(), 1);

    // Une demande après un export `ready` crée un nouvel export.
    sqlx::query("UPDATE exports SET status = 'ready'")
        .execute(&api.pool)
        .await
        .unwrap();
    let (next, _) = api.export_for(&cookie).await;
    assert_ne!(id, next);
    assert_eq!(api.count("SELECT count(*) FROM exports").await, 2);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn export_list_shows_only_own_exports(pool: PgPool) {
    let api = Api::new(pool).await;
    let (a, _) = api.active_session("a@b.fr", "alice").await;
    let (b, _) = api.active_session("b@b.fr", "bobby").await;
    let (id_a, _) = api.export_for(&a).await;
    api.export_for(&b).await;
    let r = api.get("/me/exports", Some(&a)).await;
    assert_eq!(r.status, StatusCode::OK);
    let list = r.json()["exports"].as_array().unwrap().clone();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0]["export_id"], id_a.to_string());
    assert_eq!(list[0]["status"], "requested");
    assert!(list[0]["requested_at"].is_string() && list[0]["deadline_at"].is_string());
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn identity_parts_are_written_without_any_hash(pool: PgPool) {
    let api = Api::new(pool).await;
    let (cookie, _) = api.active_session("a@b.fr", "alice").await;
    api.active_session("b@b.fr", "bobby").await;
    let (id, _) = api.export_for(&cookie).await;
    let account = api.part_object(id, "identity.account").await.unwrap();
    assert!(account.starts_with(
        "id,email,username,status,chosen_presence,avatar_file_id,created_at,verified_at\n"
    ));
    assert!(account.contains("a@b.fr") && account.contains("alice"));
    assert!(!account.contains("b@b.fr"));
    let sessions = api.part_object(id, "identity.sessions").await.unwrap();
    assert!(sessions.starts_with("id,created_at,expires_at,rotated_at\n"));
    assert_eq!(sessions.lines().count(), 2);
    for csv in [&account, &sessions] {
        assert!(!csv.contains("argon2") && !csv.contains("hash"));
    }
    assert!(api.part_object(id, "media.files").await.is_none());
    assert_eq!(api.count("SELECT count(*) FROM export_parts").await, 2);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn completeness_writes_parts_ready_once_even_for_simultaneous_parts(pool: PgPool) {
    let api = Api::new(pool).await;
    let (cookie, _) = api.active_session("a@b.fr", "alice").await;
    let (id, _) = api.export_for(&cookie).await;
    let handler = api.handler();
    sqlx::query("DELETE FROM export_parts WHERE export_id = $1 AND part = 'identity.sessions'")
        .bind(id)
        .execute(&api.pool)
        .await
        .unwrap();
    api.feed_core_parts(id, &CORE_PARTS).await;
    assert_eq!(api.status(id).await, "requested");
    let mut sessions = media_part(id);
    sessions["part"] = json!("identity.sessions");
    sessions["object_name"] = json!(format!("{id}/identity.sessions.csv"));
    let (e1, e2) = (
        envelope("media.export.part_ready", media_part(id)),
        envelope("media.export.part_ready", sessions),
    );
    let (r1, r2) = tokio::join!(
        consumer::process(&api.pool, &handler, &e1),
        consumer::process(&api.pool, &handler, &e2)
    );
    assert!(r1.unwrap() && r2.unwrap());
    assert_eq!(api.status(id).await, "assembling");
    let ready = api.outbox("identity.export.parts_ready").await;
    assert_eq!(ready.len(), 1);
    assert_eq!(ready[0]["user_id"].as_str().unwrap().len(), 36);
    assert_eq!(ready[0]["parts"].as_array().unwrap().len(), 6);
    assert_eq!(api.count("SELECT count(*) FROM export_parts").await, 6);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn export_is_assembling_only_after_the_third_core_part(pool: PgPool) {
    let api = Api::new(pool).await;
    let (cookie, _) = api.active_session("a@b.fr", "alice").await;
    let (id, _) = api.export_for(&cookie).await;
    api.feed("media.export.part_ready", media_part(id)).await;
    api.feed_core_parts(id, &CORE_PARTS[..2]).await;
    assert_eq!(api.status(id).await, "requested");
    assert!(api.outbox("identity.export.parts_ready").await.is_empty());
    api.feed_core_parts(id, &CORE_PARTS[2..]).await;
    assert_eq!(api.status(id).await, "assembling");
    assert_eq!(api.outbox("identity.export.parts_ready").await.len(), 1);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn export_request_is_401_when_the_account_is_not_active(pool: PgPool) {
    let api = Api::new(pool).await;
    let (cookie, _) = api.active_session("a@b.fr", "alice").await;
    sqlx::query("UPDATE users SET status = 'deleted'")
        .execute(&api.pool)
        .await
        .unwrap();
    let r = api
        .post_json_cookie("/me/exports", json!({}), &cookie)
        .await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    assert_eq!(api.count("SELECT count(*) FROM exports").await, 0);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn unknown_part_or_export_is_noted_nowhere(pool: PgPool) {
    let api = Api::new(pool).await;
    let (cookie, _) = api.active_session("a@b.fr", "alice").await;
    let (id, _) = api.export_for(&cookie).await;
    api.feed(
        "media.export.part_ready",
        json!({ "export_id": id, "part": "core.unknown", "object_name": "x" }),
    )
    .await;
    api.feed("media.export.part_ready", media_part(Uuid::now_v7()))
        .await;
    assert_eq!(api.count("SELECT count(*) FROM export_parts").await, 2);
    assert_eq!(api.status(id).await, "requested");
    assert!(api.outbox("identity.export.parts_ready").await.is_empty());
}

fn stored(file_id: Uuid, owner: Uuid, export_id: Uuid) -> Value {
    json!({
        "file_id": file_id, "owner_id": owner, "purpose": "export",
        "ticket_id": null, "export_id": export_id, "size_bytes": 10,
    })
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn stored_zip_makes_the_export_ready_sends_the_mail_and_clears_parts(pool: PgPool) {
    let api = Api::new(pool).await;
    let (cookie, _) = api.active_session("a@b.fr", "alice").await;
    let (id, _) = api.export_for(&cookie).await;
    api.feed("media.export.part_ready", media_part(id)).await;
    api.feed_core_parts(id, &CORE_PARTS).await;
    common::export::put_part(&api.store, &format!("{id}/media.files.csv"), b"x")
        .await
        .unwrap();
    assert!(api.part_object(id, "identity.account").await.is_some());
    let owner: Uuid = sqlx::query_scalar("SELECT user_id FROM exports WHERE id = $1")
        .bind(id)
        .fetch_one(&api.pool)
        .await
        .unwrap();
    let file_id = Uuid::now_v7();
    api.feed("media.file.stored", stored(file_id, owner, id))
        .await;
    assert_eq!(api.status(id).await, "ready");
    let row =
        sqlx::query("SELECT file_id, ready_at IS NOT NULL AS stamped FROM exports WHERE id = $1")
            .bind(id)
            .fetch_one(&api.pool)
            .await
            .unwrap();
    assert_eq!(row.get::<Option<Uuid>, _>("file_id"), Some(file_id));
    assert!(row.get::<bool, _>("stamped"));
    assert_eq!(api.mails("a@b.fr", "export_ready").await, 1);
    for part in ["identity.account", "identity.sessions", "media.files"] {
        assert!(api.part_object(id, part).await.is_none(), "{part}");
    }
    assert!(api.outbox("identity.file.released").await.is_empty());
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn zip_of_a_failed_or_unknown_export_is_released(pool: PgPool) {
    let api = Api::new(pool).await;
    let (cookie, _) = api.active_session("a@b.fr", "alice").await;
    let id = api.export_in_state(&cookie, "failed").await;
    let owner = Uuid::now_v7();
    let (f1, f2) = (Uuid::now_v7(), Uuid::now_v7());
    api.feed("media.file.stored", stored(f1, owner, id)).await;
    api.feed("media.file.stored", stored(f2, owner, Uuid::now_v7()))
        .await;
    assert_eq!(api.status(id).await, "failed");
    let released = api.outbox("identity.file.released").await;
    assert_eq!(released.len(), 2);
    assert_eq!(api.mails("a@b.fr", "export_ready").await, 0);
}

fn read_ticket_claims(token: &str) -> common::ticket::TicketClaims {
    let public = SigningKey::from_bytes(&SEED).verifying_key().to_bytes();
    common::ticket::TicketVerifier::from_env_value(&format!("test-1={}", STANDARD.encode(public)))
        .unwrap()
        .verify(token)
        .unwrap()
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn download_redirects_the_owner_with_a_15_minute_read_ticket(pool: PgPool) {
    let api = Api::new(pool).await;
    let (cookie, _) = api.active_session("a@b.fr", "alice").await;
    let id = api.export_in_state(&cookie, "ready").await;
    let file_id: Uuid = sqlx::query_scalar("SELECT file_id FROM exports WHERE id = $1")
        .bind(id)
        .fetch_one(&api.pool)
        .await
        .unwrap();
    let r = api
        .get(&format!("/me/exports/{id}/download"), Some(&cookie))
        .await;
    assert_eq!(r.status, StatusCode::FOUND);
    assert_eq!(r.headers[header::CACHE_CONTROL], "no-store");
    let location = r.headers[header::LOCATION].to_str().unwrap().to_owned();
    let prefix = format!("/api/media/files/{file_id}?ticket=");
    assert!(location.starts_with(&prefix), "{location}");
    let claims = read_ticket_claims(&location[prefix.len()..]);
    assert_eq!(claims.exp - claims.iat, 900);
    assert!(matches!(
        claims.act,
        common::ticket::TicketAct::Read { file_id: f } if f == file_id
    ));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn download_refuses_other_users_and_states_that_are_not_ready(pool: PgPool) {
    let api = Api::new(pool).await;
    let (a, _) = api.active_session("a@b.fr", "alice").await;
    let (b, _) = api.active_session("b@b.fr", "bobby").await;
    let id = api.export_in_state(&a, "ready").await;
    let url = format!("/me/exports/{id}/download");
    let r = api.get(&url, Some(&b)).await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::FORBIDDEN, "forbidden")
    );
    let r = api
        .get(
            &format!("/me/exports/{}/download", Uuid::now_v7()),
            Some(&a),
        )
        .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::NOT_FOUND, "not_found")
    );
    assert_eq!(api.get(&url, None).await.status, StatusCode::UNAUTHORIZED);
    for (status, expected, code) in [
        ("requested", StatusCode::CONFLICT, "export_not_ready"),
        ("assembling", StatusCode::CONFLICT, "export_not_ready"),
        ("failed", StatusCode::GONE, "export_unavailable"),
        ("expired", StatusCode::GONE, "export_unavailable"),
    ] {
        sqlx::query("UPDATE exports SET status = $2 WHERE id = $1")
            .bind(id)
            .bind(status)
            .execute(&api.pool)
            .await
            .unwrap();
        let r = api.get(&url, Some(&a)).await;
        assert_eq!((r.status, r.code().as_str()), (expected, code), "{status}");
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn worker_at_half_delay_rewrites_own_parts_and_republishes_once(pool: PgPool) {
    let api = Api::new(pool).await;
    let (cookie, _) = api.active_session("a@b.fr", "alice").await;
    let (id, _) = api.export_for(&cookie).await;
    // Avant la mi-délai : rien.
    exports::sweep_once(&api.pool, &api.store, &api.config)
        .await
        .unwrap();
    assert_eq!(api.outbox("identity.export.requested").await.len(), 1);

    // Parts de `identity` perdues, 40 h écoulées sur 72.
    sqlx::query("DELETE FROM export_parts")
        .execute(&api.pool)
        .await
        .unwrap();
    api.store
        .delete(format!("{id}/identity.account.csv").as_str())
        .await
        .unwrap();
    sqlx::query(
        "UPDATE exports SET requested_at = now() - interval '40 hours', \
         deadline_at = now() + interval '32 hours'",
    )
    .execute(&api.pool)
    .await
    .unwrap();
    exports::sweep_once(&api.pool, &api.store, &api.config)
        .await
        .unwrap();
    assert_eq!(api.outbox("identity.export.requested").await.len(), 2);
    assert!(api.part_object(id, "identity.account").await.is_some());
    assert_eq!(api.count("SELECT count(*) FROM export_parts").await, 2);

    exports::sweep_once(&api.pool, &api.store, &api.config)
        .await
        .unwrap();
    assert_eq!(api.outbox("identity.export.requested").await.len(), 2);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn worker_fails_an_export_at_its_deadline_without_mail(pool: PgPool) {
    let api = Api::new(pool).await;
    let (cookie, _) = api.active_session("a@b.fr", "alice").await;
    let (id, _) = api.export_for(&cookie).await;
    sqlx::query("UPDATE exports SET requested_at = now() - interval '73 hours', deadline_at = now() - interval '1 hour'")
        .execute(&api.pool)
        .await
        .unwrap();
    exports::sweep_once(&api.pool, &api.store, &api.config)
        .await
        .unwrap();
    assert_eq!(api.status(id).await, "failed");
    assert_eq!(api.mails("a@b.fr", "export_ready").await, 0);
    // Un export `ready` n'est pas touché par l'échéance.
    let (cookie2, _) = api.active_session("b@b.fr", "bobby").await;
    let ready = api.export_in_state(&cookie2, "ready").await;
    sqlx::query("UPDATE exports SET deadline_at = now() - interval '1 hour' WHERE id = $1")
        .bind(ready)
        .execute(&api.pool)
        .await
        .unwrap();
    exports::sweep_once(&api.pool, &api.store, &api.config)
        .await
        .unwrap();
    assert_eq!(api.status(ready).await, "ready");
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn worker_expires_a_ready_export_after_seven_days(pool: PgPool) {
    let api = Api::new(pool).await;
    let (cookie, _) = api.active_session("a@b.fr", "alice").await;
    let id = api.export_in_state(&cookie, "ready").await;
    let file_id: Uuid = sqlx::query_scalar("SELECT file_id FROM exports WHERE id = $1")
        .bind(id)
        .fetch_one(&api.pool)
        .await
        .unwrap();
    exports::sweep_once(&api.pool, &api.store, &api.config)
        .await
        .unwrap();
    assert_eq!(api.status(id).await, "ready");
    sqlx::query("UPDATE exports SET ready_at = now() - interval '8 days'")
        .execute(&api.pool)
        .await
        .unwrap();
    exports::sweep_once(&api.pool, &api.store, &api.config)
        .await
        .unwrap();
    assert_eq!(api.status(id).await, "expired");
    let released = api.outbox("identity.file.released").await;
    assert_eq!(released.len(), 1);
    assert_eq!(released[0]["file_id"], file_id.to_string());
    let r = api
        .get(&format!("/me/exports/{id}/download"), Some(&cookie))
        .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::GONE, "export_unavailable")
    );
}

// ---------------------------------------------------------------- suppression du compte

#[sqlx::test(migrator = "MIGRATOR")]
async fn delete_me_with_a_wrong_password_changes_nothing_and_is_limited(pool: PgPool) {
    // E01-REQ-39, limite
    let api = Api::new(pool).await;
    let (cookie, _) = api.active_session("a@b.fr", "alice").await;
    for i in 0..5 {
        let r = api
            .delete_json("/me", json!({ "password": "faux" }), &cookie, "10.0.0.1")
            .await;
        assert_eq!(
            (r.status, r.code().as_str()),
            (StatusCode::FORBIDDEN, "password_incorrect"),
            "{i}"
        );
    }
    let r = api
        .delete_json("/me", json!({ "password": "faux" }), &cookie, "10.0.0.1")
        .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::TOO_MANY_REQUESTS, "rate_limited")
    );
    let row = sqlx::query("SELECT status, email, password_hash FROM users")
        .fetch_one(&api.pool)
        .await
        .unwrap();
    assert_eq!(row.get::<String, _>("status"), "active");
    assert!(row.get::<Option<String>, _>("email").is_some());
    assert!(row.get::<Option<String>, _>("password_hash").is_some());
    assert_eq!(api.count("SELECT count(*) FROM sessions").await, 1);
    assert!(api.outbox("identity.user.deleted").await.is_empty());
    assert_eq!(api.get("/me", Some(&cookie)).await.status, StatusCode::OK);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn delete_me_needs_a_token_and_a_valid_body(pool: PgPool) {
    let api = Api::new(pool).await;
    let (cookie, _) = api.active_session("a@b.fr", "alice").await;
    let r = api
        .send(
            Request::delete("/me")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json!({ "password": "secret" }).to_string()))
                .unwrap(),
        )
        .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::UNAUTHORIZED, "unauthenticated")
    );
    let r = api.delete_json("/me", json!({}), &cookie, "10.0.0.1").await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, "validation_failed")
    );
    assert_eq!(api.get("/me", Some(&cookie)).await.status, StatusCode::OK);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn delete_me_tombstones_the_account_and_erases_its_rows(pool: PgPool) {
    // E01-REQ-40, 41, 42, 43, cookies, jeton restant
    let api = Api::new(pool).await;
    let (cookie, _) = api.active_session("a@b.fr", "alice").await;
    let second = api.second_session("alice", "secret").await;
    let user = user_id(&api, "alice").await;
    let (export_id, _) = api.export_for(&cookie).await;
    let avatar = Uuid::now_v7();
    sqlx::query("UPDATE users SET avatar_file_id = $2 WHERE id = $1")
        .bind(user)
        .bind(avatar)
        .execute(&api.pool)
        .await
        .unwrap();
    api.post("/password-resets", json!({ "email": "a@b.fr" }), "10.0.0.1")
        .await;
    assert!(api.count("SELECT count(*) FROM email_tokens").await > 0);
    assert!(api.count("SELECT count(*) FROM export_parts").await > 0);
    sqlx::query("UPDATE outbound_emails SET sent_at = now() WHERE template = 'verify_email'")
        .execute(&api.pool)
        .await
        .unwrap();
    let sent_before = api
        .count("SELECT count(*) FROM outbound_emails WHERE sent_at IS NOT NULL")
        .await;
    let session_ids: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM sessions")
        .fetch_all(&api.pool)
        .await
        .unwrap();
    assert_eq!(session_ids.len(), 2);

    let r = api
        .delete_json("/me", json!({ "password": "secret" }), &cookie, "10.0.0.1")
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(r.cookie("access_token").as_deref(), Some(""));
    assert_eq!(r.cookie("refresh_token").as_deref(), Some(""));

    let row = sqlx::query(
        "SELECT status, email, username, password_hash, avatar_file_id, deleted_at IS NOT NULL AS tomb          FROM users WHERE id = $1",
    )
    .bind(user)
    .fetch_one(&api.pool)
    .await
    .unwrap();
    assert_eq!(row.get::<String, _>("status"), "deleted");
    assert!(row.get::<bool, _>("tomb"));
    assert!(row.get::<Option<String>, _>("email").is_none());
    assert!(row.get::<Option<String>, _>("username").is_none());
    assert!(row.get::<Option<String>, _>("password_hash").is_none());
    assert!(row.get::<Option<Uuid>, _>("avatar_file_id").is_none());
    for table in ["sessions", "email_tokens", "exports", "export_parts"] {
        let sql: &'static str = Box::leak(format!("SELECT count(*) FROM {table}").into_boxed_str());
        assert_eq!(api.count(sql).await, 0, "{table}");
    }
    assert_eq!(
        api.count("SELECT count(*) FROM outbound_emails WHERE sent_at IS NULL")
            .await,
        0
    );
    assert_eq!(
        api.count("SELECT count(*) FROM outbound_emails WHERE sent_at IS NOT NULL")
            .await,
        sent_before
    );

    let revoked = api.outbox("identity.session.revoked").await;
    assert_eq!(revoked.len(), 1);
    let mut got: Vec<String> = revoked[0]["session_ids"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_owned())
        .collect();
    let mut want: Vec<String> = session_ids.iter().map(Uuid::to_string).collect();
    got.sort();
    want.sort();
    assert_eq!(got, want);
    assert_eq!(
        api.outbox("identity.user.deleted").await,
        vec![json!({ "user_id": user })]
    );

    // Parts du seau effacées après le commit.
    for part in &api.config.export_parts {
        assert!(
            common::export::read_part(&api.store, &common::export::object_name(export_id, part))
                .await
                .is_err(),
            "{part}"
        );
    }

    // Jeton restant : 401, aussi pour une deuxième suppression, sans nouvel événement.
    for c in [&cookie, &second] {
        let r = api.get("/me", Some(c)).await;
        assert_eq!(
            (r.status, r.code().as_str()),
            (StatusCode::UNAUTHORIZED, "unauthenticated")
        );
    }
    let r = api
        .delete_json("/me", json!({ "password": "secret" }), &cookie, "10.0.0.1")
        .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::UNAUTHORIZED, "unauthenticated")
    );
    assert_eq!(api.outbox("identity.user.deleted").await.len(), 1);

    // Pseudo et e-mail libres.
    let r = api.register("a@b.fr", "alice", "secret").await;
    assert_eq!(r.status, StatusCode::ACCEPTED);
    assert_ne!(user_id(&api, "alice").await, user);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn delete_me_erases_the_bucket_objects_of_an_export_in_progress(pool: PgPool) {
    // Parts effacées
    let api = Api::new(pool).await;
    let (cookie, _) = api.active_session("a@b.fr", "alice").await;
    let (id, _) = api.export_for(&cookie).await;
    common::export::put_part(&api.store, &format!("{id}/media.files.csv"), b"x")
        .await
        .unwrap();
    assert!(api.part_object(id, "media.files").await.is_some());
    assert!(api.part_object(id, "identity.account").await.is_some());
    let r = api
        .delete_json("/me", json!({ "password": "secret" }), &cookie, "10.0.0.1")
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert!(api.part_object(id, "media.files").await.is_none());
    assert!(api.part_object(id, "identity.account").await.is_none());
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn late_events_after_deletion_release_files_and_erase_orphan_parts(pool: PgPool) {
    // Avatar tardif, ZIP tardif, part orpheline
    let api = Api::new(pool).await;
    let (cookie, _) = api.active_session("a@b.fr", "alice").await;
    let user = user_id(&api, "alice").await;
    let (id, _) = api.export_for(&cookie).await;
    let r = api
        .delete_json("/me", json!({ "password": "secret" }), &cookie, "10.0.0.1")
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);

    let avatar = Uuid::now_v7();
    let zip = Uuid::now_v7();
    assert!(
        consumer::process(
            &api.pool,
            &api.handler(),
            &stored_event(avatar, user, "avatar")
        )
        .await
        .unwrap()
    );
    api.feed("media.file.stored", stored(zip, user, id)).await;
    let released: Vec<Value> = api.outbox("identity.file.released").await;
    assert!(released.contains(&json!({ "file_id": avatar })));
    assert!(released.contains(&json!({ "file_id": zip })));

    common::export::put_part(&api.store, &format!("{id}/media.files.csv"), b"x")
        .await
        .unwrap();
    api.feed("media.export.part_ready", media_part(id)).await;
    assert!(api.part_object(id, "media.files").await.is_none());
    assert_eq!(api.count("SELECT count(*) FROM export_parts").await, 0);
}
