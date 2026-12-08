//! Tests d'intégration de l'API `identity` (`#[sqlx::test]`, base neuve par test).

use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode, header},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use ed25519_dalek::SigningKey;
use http_body_util::BodyExt;
use identity::{MIGRATOR, config::Config, purge, router, state::AppState};
use serde_json::{Value, json};
use sqlx::{PgPool, Row};
use tower::ServiceExt;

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
}

impl Api {
    async fn new(pool: PgPool) -> Self {
        Self::with_config(pool, test_config()).await
    }

    async fn with_config(pool: PgPool, config: Config) -> Self {
        let state = AppState::new(pool.clone(), config).await.unwrap();
        Self {
            app: router(state),
            pool,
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
