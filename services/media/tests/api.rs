//! Tests d'intégration de `media`. Base : `DATABASE_URL` (`compose.test.yaml`, voir
//! `services/identity/tests/api.rs`).

use std::path::PathBuf;

use async_nats::jetstream::object_store::ObjectStore;
use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode, header},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use common::{
    Claims,
    consumer::{self, Envelope},
    ticket::{TicketAct, TicketClaims, sign_read, sign_upload},
};
use ed25519_dalek::SigningKey;
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use media::{MIGRATOR, config::Config, events, router, state::AppState};
use serde_json::{Value, json};
use sqlx::PgPool;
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

fn public_keys(seed: u8) -> String {
    let public = SigningKey::from_bytes(&[seed; 32])
        .verifying_key()
        .to_bytes();
    format!("{KID}={}", STANDARD.encode(public))
}

/// Un PNG minimal de 1x1 pixel, complété jusqu'à `size` octets.
fn png(size: usize) -> Vec<u8> {
    let mut b = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    b.resize(size.max(8), 0);
    b
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

struct Media {
    app: Router,
    pool: PgPool,
    dir: PathBuf,
    store: ObjectStore,
}

/// Seau `export-parts` du NATS de test (`compose.test.yaml`, `NATS_URL` par défaut
/// `nats://127.0.0.1:4223`).
async fn bucket() -> ObjectStore {
    let url = std::env::var("NATS_URL").unwrap_or_else(|_| "nats://127.0.0.1:4223".into());
    let js = async_nats::jetstream::new(async_nats::connect(url).await.expect("NATS joignable"));
    common::export::ensure_bucket(&js).await.unwrap()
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
}

impl Media {
    async fn new(pool: PgPool) -> Self {
        let dir = std::env::temp_dir().join(format!("media-test-{}", Uuid::now_v7()));
        let keys = public_keys(7);
        let config = Config::from_lookup(|k| match k {
            "DATABASE_URL" => Some("postgres://unused".into()),
            "NATS_URL" => Some("nats://127.0.0.1:1".into()),
            "IDENTITY_JWT_PUBLIC_KEYS" => Some(keys.clone()),
            "MEDIA_TICKET_PUBLIC_KEYS" => Some(keys.clone()),
            "FILES_DIR" => Some(dir.to_string_lossy().into_owned()),
            _ => None,
        })
        .unwrap();
        let state = AppState::new(pool.clone(), &config).unwrap();
        Self {
            app: router(state),
            pool,
            dir,
            store: bucket().await,
        }
    }

    async fn send(&self, req: Request<Body>) -> Reply {
        use http_body_util::BodyExt;
        let response = self.app.clone().oneshot(req).await.unwrap();
        let (parts, body) = response.into_parts();
        Reply {
            status: parts.status,
            headers: parts.headers,
            body: body.collect().await.unwrap().to_bytes().to_vec(),
        }
    }

    fn ticket(&self, owner: Uuid, max_bytes: u64) -> String {
        sign_upload(
            KID,
            &encoding_key(7),
            "identity",
            "avatar",
            owner,
            max_bytes,
            vec!["image/jpeg".into(), "image/png".into()],
            300,
        )
        .unwrap()
        .0
    }

    async fn upload(&self, ticket: &str, body: Vec<u8>) -> Reply {
        self.send(
            Request::post(format!("/files?ticket={ticket}"))
                .body(Body::from(body))
                .unwrap(),
        )
        .await
    }

    fn access_token(&self, seed: u8, kid: &str, aud: &str, exp_offset: i64) -> String {
        let iat = now();
        let claims = Claims {
            iss: "identity".into(),
            aud: aud.into(),
            sub: Uuid::now_v7(),
            sid: Uuid::now_v7(),
            iat,
            exp: (iat as i64 + exp_offset) as u64,
        };
        let mut header = Header::new(Algorithm::EdDSA);
        header.kid = Some(kid.to_owned());
        encode(&header, &claims, &encoding_key(seed)).unwrap()
    }

    async fn get_avatar(&self, id: Uuid, token: Option<&str>) -> Reply {
        let mut req = Request::get(format!("/avatars/{id}"));
        if let Some(t) = token {
            req = req.header(header::COOKIE, format!("access_token={t}"));
        }
        self.send(req.body(Body::empty()).unwrap()).await
    }

    async fn count(&self, sql: &'static str) -> i64 {
        sqlx::query_scalar(sql).fetch_one(&self.pool).await.unwrap()
    }

    fn handler(&self) -> events::Handler {
        events::Handler {
            files_dir: self.dir.clone(),
            store: self.store.clone(),
        }
    }

    fn files_on_disk(&self) -> usize {
        std::fs::read_dir(&self.dir).map(|d| d.count()).unwrap_or(0)
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn accepted_upload_stores_file_row_and_event(pool: PgPool) {
    let m = Media::new(pool).await;
    let owner = Uuid::now_v7();
    let r = m.upload(&m.ticket(owner, 2_097_152), png(10_240)).await;
    assert_eq!(r.status, StatusCode::CREATED);
    let file_id: Uuid = r.json()["file_id"].as_str().unwrap().parse().unwrap();
    assert_eq!(m.files_on_disk(), 1);
    assert_eq!(m.count("SELECT count(*) FROM files").await, 1);
    let payload: Value =
        sqlx::query_scalar("SELECT payload FROM outbox_events WHERE subject = 'media.file.stored'")
            .fetch_one(&m.pool)
            .await
            .unwrap();
    assert_eq!(payload["file_id"], json!(file_id));
    assert_eq!(payload["owner_id"], json!(owner));
    assert_eq!(payload["purpose"], "avatar");
    assert_eq!(payload["size_bytes"], 10_240);
    assert!(payload["ticket_id"].is_string());
    assert!(payload["export_id"].is_null());
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn fake_type_is_415_and_nothing_is_written(pool: PgPool) {
    let m = Media::new(pool).await;
    // PDF renommé `.png` : le type vient des octets, jamais de l'extension.
    let r = m
        .upload(
            &m.ticket(Uuid::now_v7(), 2_097_152),
            b"%PDF-1.7 fake".to_vec(),
        )
        .await;
    assert_eq!(r.status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    assert_eq!(r.json()["code"], "unsupported_type");
    assert_eq!(m.files_on_disk(), 0);
    assert_eq!(m.count("SELECT count(*) FROM files").await, 0);
    assert_eq!(m.count("SELECT count(*) FROM outbox_events").await, 0);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn too_large_is_413_and_nothing_is_written(pool: PgPool) {
    let m = Media::new(pool).await;
    let r = m
        .upload(&m.ticket(Uuid::now_v7(), 2_097_152), png(3 * 1024 * 1024))
        .await;
    assert_eq!(r.status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(r.json()["code"], "file_too_large");
    assert_eq!(m.files_on_disk(), 0);
    assert_eq!(m.count("SELECT count(*) FROM files").await, 0);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn too_large_without_content_length_is_cut_while_reading(pool: PgPool) {
    let m = Media::new(pool).await;
    let ticket = m.ticket(Uuid::now_v7(), 1000);
    let chunks = (0..5).map(|_| Ok::<_, std::io::Error>(axum::body::Bytes::from(vec![0u8; 400])));
    let body = Body::from_stream(futures_util::stream::iter(chunks));
    let r = m
        .send(
            Request::post(format!("/files?ticket={ticket}"))
                .body(body)
                .unwrap(),
        )
        .await;
    assert_eq!(r.status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(m.files_on_disk(), 0);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn reused_ticket_is_403(pool: PgPool) {
    let m = Media::new(pool).await;
    let ticket = m.ticket(Uuid::now_v7(), 2_097_152);
    assert_eq!(
        m.upload(&ticket, png(100)).await.status,
        StatusCode::CREATED
    );
    let r = m.upload(&ticket, png(100)).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    assert_eq!(r.json()["code"], "ticket_invalid");
    assert_eq!(m.count("SELECT count(*) FROM files").await, 1);
}

fn custom_ticket(seed: u8, kid: &str, aud: &str, exp_offset: i64) -> String {
    let iat = now();
    let claims = TicketClaims {
        iss: "identity".into(),
        aud: aud.into(),
        jti: Uuid::now_v7(),
        iat,
        exp: (iat as i64 + exp_offset) as u64,
        act: TicketAct::Upload {
            purpose: "avatar".into(),
            owner_id: Uuid::now_v7(),
            max_bytes: 2_097_152,
            types: vec!["image/png".into()],
        },
    };
    let mut header = Header::new(Algorithm::EdDSA);
    header.kid = Some(kid.to_owned());
    encode(&header, &claims, &encoding_key(seed)).unwrap()
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn expired_ticket_is_403(pool: PgPool) {
    let m = Media::new(pool).await;
    let r = m
        .upload(&custom_ticket(7, KID, "media", -5), png(100))
        .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    assert_eq!(r.json()["code"], "ticket_invalid");
    assert_eq!(m.files_on_disk(), 0);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn unknown_kid_is_403(pool: PgPool) {
    let m = Media::new(pool).await;
    let r = m
        .upload(&custom_ticket(7, "inconnu", "media", 300), png(100))
        .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    assert_eq!(r.json()["code"], "ticket_invalid");
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn wrong_audience_is_403(pool: PgPool) {
    let m = Media::new(pool).await;
    let r = m
        .upload(&custom_ticket(7, KID, "messagerie", 300), png(100))
        .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    assert_eq!(r.json()["code"], "ticket_invalid");
    // Sans billet : même réponse.
    let r = m
        .send(Request::post("/files").body(Body::from(png(10))).unwrap())
        .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn avatar_is_served_with_a_valid_token(pool: PgPool) {
    let m = Media::new(pool).await;
    let bytes = png(500);
    let r = m
        .upload(&m.ticket(Uuid::now_v7(), 2_097_152), bytes.clone())
        .await;
    let id: Uuid = r.json()["file_id"].as_str().unwrap().parse().unwrap();
    let token = m.access_token(7, KID, "messagerie", 900);
    let r = m.get_avatar(id, Some(&token)).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body, bytes);
    assert_eq!(r.headers[header::CONTENT_TYPE], "image/png");
    assert_eq!(
        r.headers[header::CACHE_CONTROL],
        "private, max-age=86400, immutable"
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn avatar_without_or_with_a_bad_token_is_401(pool: PgPool) {
    let m = Media::new(pool).await;
    let r = m
        .upload(&m.ticket(Uuid::now_v7(), 2_097_152), png(50))
        .await;
    let id: Uuid = r.json()["file_id"].as_str().unwrap().parse().unwrap();
    assert_eq!(
        m.get_avatar(id, None).await.status,
        StatusCode::UNAUTHORIZED
    );
    for token in [
        m.access_token(7, KID, "messagerie", -5),
        m.access_token(7, "inconnu", "messagerie", 900),
        m.access_token(7, KID, "media", 900),
        m.access_token(8, KID, "messagerie", 900),
    ] {
        let r = m.get_avatar(id, Some(&token)).await;
        assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn unknown_id_and_export_purpose_are_404(pool: PgPool) {
    let m = Media::new(pool).await;
    let token = m.access_token(7, KID, "messagerie", 900);
    assert_eq!(
        m.get_avatar(Uuid::now_v7(), Some(&token)).await.status,
        StatusCode::NOT_FOUND
    );
    let id = Uuid::now_v7();
    std::fs::create_dir_all(&m.dir).unwrap();
    std::fs::write(m.dir.join(id.to_string()), png(20)).unwrap();
    sqlx::query(
        "INSERT INTO files (id, owner_id, purpose, content_type, size_bytes) \
         VALUES ($1, $2, 'export', 'application/zip', 20)",
    )
    .bind(id)
    .bind(Uuid::now_v7())
    .execute(&m.pool)
    .await
    .unwrap();
    assert_eq!(
        m.get_avatar(id, Some(&token)).await.status,
        StatusCode::NOT_FOUND
    );
}

fn released(file_id: Uuid) -> Envelope {
    Envelope {
        id: Uuid::now_v7(),
        kind: "identity.file.released".into(),
        version: 1,
        occurred_at: "2026-12-09T00:00:00.000000Z".into(),
        producer: "identity".into(),
        data: json!({ "file_id": file_id }),
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn file_released_deletes_row_and_file_once(pool: PgPool) {
    let m = Media::new(pool).await;
    let r = m
        .upload(&m.ticket(Uuid::now_v7(), 2_097_152), png(50))
        .await;
    let id: Uuid = r.json()["file_id"].as_str().unwrap().parse().unwrap();
    let handler = m.handler();
    let envelope = released(id);
    assert!(
        consumer::process(&m.pool, &handler, &envelope)
            .await
            .unwrap()
    );
    assert_eq!(m.count("SELECT count(*) FROM files").await, 0);
    assert_eq!(m.files_on_disk(), 0);
    // Rejoué, puis fichier déjà absent : aucun échec.
    assert!(
        !consumer::process(&m.pool, &handler, &envelope)
            .await
            .unwrap()
    );
    assert!(
        consumer::process(&m.pool, &handler, &released(id))
            .await
            .unwrap()
    );
    assert_eq!(m.count("SELECT count(*) FROM processed_events").await, 2);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn ticket_replayed_after_its_file_was_released_is_403(pool: PgPool) {
    let m = Media::new(pool).await;
    let ticket = m.ticket(Uuid::now_v7(), 2_097_152);
    let r = m.upload(&ticket, png(50)).await;
    assert_eq!(r.status, StatusCode::CREATED);
    let id: Uuid = r.json()["file_id"].as_str().unwrap().parse().unwrap();
    let handler = m.handler();
    consumer::process(&m.pool, &handler, &released(id))
        .await
        .unwrap();
    assert_eq!(m.count("SELECT count(*) FROM files").await, 0);
    let r = m.upload(&ticket, png(50)).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    assert_eq!(r.json()["code"], "ticket_invalid");
    assert_eq!(m.files_on_disk(), 0);
}

// ---------------------------------------------------------------- export

fn event(kind: &str, data: Value) -> Envelope {
    Envelope {
        id: Uuid::now_v7(),
        kind: kind.into(),
        version: 1,
        occurred_at: "2026-12-09T00:00:00.000000Z".into(),
        producer: "identity".into(),
        data,
    }
}

async fn insert_file(pool: &PgPool, owner: Uuid, purpose: &str, size: i64) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO files (id, owner_id, purpose, content_type, size_bytes) \
         VALUES ($1, $2, $3, 'image/png', $4)",
    )
    .bind(id)
    .bind(owner)
    .bind(purpose)
    .bind(size)
    .execute(pool)
    .await
    .unwrap();
    id
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn export_requested_writes_own_rows_only_and_republishes_part_ready(pool: PgPool) {
    let m = Media::new(pool).await;
    let (owner, other) = (Uuid::now_v7(), Uuid::now_v7());
    let mine = insert_file(&m.pool, owner, "avatar", 123).await;
    let theirs = insert_file(&m.pool, other, "avatar", 456).await;
    let export_id = Uuid::now_v7();
    let data =
        json!({ "export_id": export_id, "user_id": owner, "deadline_at": "2026-12-12T00:00:00Z" });
    let handler = m.handler();
    for _ in 0..2 {
        assert!(
            consumer::process(
                &m.pool,
                &handler,
                &event("identity.export.requested", data.clone())
            )
            .await
            .unwrap()
        );
    }
    let name = format!("{export_id}/media.files.csv");
    let csv = String::from_utf8(common::export::read_part(&m.store, &name).await.unwrap()).unwrap();
    assert!(csv.starts_with("id,purpose,content_type,size_bytes,created_at\n"));
    assert!(csv.contains(&mine.to_string()) && csv.contains(",123,"));
    assert!(!csv.contains(&theirs.to_string()));
    assert_eq!(
        m.count("SELECT count(*) FROM outbox_events WHERE subject = 'media.export.part_ready'")
            .await,
        2
    );
    let payload: Value = sqlx::query_scalar(
        "SELECT payload FROM outbox_events WHERE subject = 'media.export.part_ready' LIMIT 1",
    )
    .fetch_one(&m.pool)
    .await
    .unwrap();
    assert_eq!(payload["object_name"], name);
    assert_eq!(payload["part"], "media.files");
}

async fn put_parts(m: &Media, export_id: Uuid, user_id: Uuid) -> Value {
    let mut parts = Vec::new();
    for part in ["identity.account", "identity.sessions", "media.files"] {
        let name = format!("{export_id}/{part}.csv");
        common::export::put_part(&m.store, &name, format!("h\n{part}\n").as_bytes())
            .await
            .unwrap();
        parts.push(json!({ "part": part, "object_name": name }));
    }
    json!({ "export_id": export_id, "user_id": user_id, "parts": parts })
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn parts_ready_builds_one_zip_even_when_delivered_twice(pool: PgPool) {
    let m = Media::new(pool).await;
    let (export_id, owner) = (Uuid::now_v7(), Uuid::now_v7());
    let data = put_parts(&m, export_id, owner).await;
    let handler = m.handler();
    for _ in 0..2 {
        consumer::process(
            &m.pool,
            &handler,
            &event("identity.export.parts_ready", data.clone()),
        )
        .await
        .unwrap();
    }
    assert_eq!(
        m.count("SELECT count(*) FROM files WHERE purpose = 'export'")
            .await,
        1
    );
    assert_eq!(
        m.count("SELECT count(*) FROM outbox_events WHERE subject = 'media.file.stored'")
            .await,
        1
    );
    let stored: Value =
        sqlx::query_scalar("SELECT payload FROM outbox_events WHERE subject = 'media.file.stored'")
            .fetch_one(&m.pool)
            .await
            .unwrap();
    assert_eq!(stored["purpose"], "export");
    assert_eq!(stored["export_id"], export_id.to_string());
    assert_eq!(stored["owner_id"], owner.to_string());
    let file_id: Uuid = stored["file_id"].as_str().unwrap().parse().unwrap();
    assert_eq!(m.files_on_disk(), 1);

    let bytes = std::fs::read(m.dir.join(file_id.to_string())).unwrap();
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    assert_eq!(archive.len(), 3);
    let mut names: Vec<String> = archive
        .file_names()
        .map(|n| n.unwrap().into_owned())
        .collect();
    names.sort();
    assert_eq!(
        names,
        [
            "identity.account.csv",
            "identity.sessions.csv",
            "media.files.csv"
        ]
    );
    let mut content = String::new();
    std::io::Read::read_to_string(
        &mut archive.by_name("media.files.csv").unwrap(),
        &mut content,
    )
    .unwrap();
    assert_eq!(content, "h\nmedia.files\n");
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn export_zip_is_not_an_avatar(pool: PgPool) {
    let m = Media::new(pool).await;
    let (export_id, owner) = (Uuid::now_v7(), Uuid::now_v7());
    let data = put_parts(&m, export_id, owner).await;
    consumer::process(
        &m.pool,
        &m.handler(),
        &event("identity.export.parts_ready", data),
    )
    .await
    .unwrap();
    let id: Uuid = sqlx::query_scalar("SELECT id FROM files WHERE purpose = 'export'")
        .fetch_one(&m.pool)
        .await
        .unwrap();
    let token = m.access_token(7, KID, "messagerie", 900);
    assert_eq!(
        m.get_avatar(id, Some(&token)).await.status,
        StatusCode::NOT_FOUND
    );
}

impl Media {
    async fn get_file(&self, id: Uuid, ticket: Option<&str>) -> Reply {
        let uri = match ticket {
            Some(t) => format!("/files/{id}?ticket={t}"),
            None => format!("/files/{id}"),
        };
        self.send(Request::get(uri).body(Body::empty()).unwrap())
            .await
    }

    async fn zip_file(&self) -> Uuid {
        let (export_id, owner) = (Uuid::now_v7(), Uuid::now_v7());
        let data = put_parts(self, export_id, owner).await;
        consumer::process(
            &self.pool,
            &self.handler(),
            &event("identity.export.parts_ready", data),
        )
        .await
        .unwrap();
        sqlx::query_scalar("SELECT id FROM files WHERE purpose = 'export'")
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn read_ticket_serves_the_zip_as_attachment(pool: PgPool) {
    let m = Media::new(pool).await;
    let id = m.zip_file().await;
    let (ticket, _) = sign_read(KID, &encoding_key(7), "identity", id, 900).unwrap();
    let r = m.get_file(id, Some(&ticket)).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.headers[header::CONTENT_TYPE], "application/zip");
    assert_eq!(r.headers[header::CACHE_CONTROL], "no-store");
    assert!(
        r.headers[header::CONTENT_DISPOSITION]
            .to_str()
            .unwrap()
            .starts_with("attachment")
    );
    assert_eq!(&r.body[..2], b"PK");
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn bad_read_tickets_are_403_and_unknown_file_is_404(pool: PgPool) {
    let m = Media::new(pool).await;
    let id = m.zip_file().await;
    let key = encoding_key(7);
    let other = sign_read(KID, &key, "identity", Uuid::now_v7(), 900)
        .unwrap()
        .0;
    let mut expired = sign_read(KID, &key, "identity", id, 900).unwrap().1;
    expired.exp = expired.iat - 10;
    let mut header = Header::new(Algorithm::EdDSA);
    header.kid = Some(KID.to_owned());
    let expired = encode(&header, &expired, &key).unwrap();
    let foreign = sign_read(KID, &encoding_key(9), "identity", id, 900)
        .unwrap()
        .0;
    let upload = m.ticket(Uuid::now_v7(), 100);
    for ticket in [
        Some(other),
        Some(expired),
        Some(foreign),
        Some(upload),
        None,
    ] {
        let r = m.get_file(id, ticket.as_deref()).await;
        assert_eq!(r.status, StatusCode::FORBIDDEN);
        assert_eq!(r.json()["code"], "ticket_invalid");
    }
    let missing = Uuid::now_v7();
    let (ticket, _) = sign_read(KID, &key, "identity", missing, 900).unwrap();
    assert_eq!(
        m.get_file(missing, Some(&ticket)).await.status,
        StatusCode::NOT_FOUND
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn read_ticket_is_refused_on_upload(pool: PgPool) {
    let m = Media::new(pool).await;
    let (ticket, _) = sign_read(KID, &encoding_key(7), "identity", Uuid::now_v7(), 900).unwrap();
    let r = m.upload(&ticket, png(50)).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    assert_eq!(r.json()["code"], "ticket_invalid");
}

fn user_deleted(user_id: Uuid) -> Envelope {
    Envelope {
        id: Uuid::now_v7(),
        kind: "identity.user.deleted".into(),
        version: 1,
        occurred_at: "2026-12-09T00:00:00.000000Z".into(),
        producer: "identity".into(),
        data: json!({ "user_id": user_id }),
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn user_deleted_erases_the_owner_files_only_and_is_acked_once(pool: PgPool) {
    // E01-REQ-42, rejeu, fichiers d'autrui
    let m = Media::new(pool).await;
    let (owner, other) = (Uuid::now_v7(), Uuid::now_v7());
    let avatar = m.upload(&m.ticket(owner, 2_097_152), png(50)).await;
    assert_eq!(avatar.status, StatusCode::CREATED);
    let avatar_id: Uuid = avatar.json()["file_id"].as_str().unwrap().parse().unwrap();
    let kept = m.upload(&m.ticket(other, 2_097_152), png(60)).await;
    let kept_id: Uuid = kept.json()["file_id"].as_str().unwrap().parse().unwrap();
    // ZIP d'export du propriétaire.
    let zip_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO files (id, owner_id, purpose, content_type, size_bytes, export_id) \
         VALUES ($1, $2, 'export', 'application/zip', 3, $3)",
    )
    .bind(zip_id)
    .bind(owner)
    .bind(Uuid::now_v7())
    .execute(&m.pool)
    .await
    .unwrap();
    std::fs::write(m.dir.join(zip_id.to_string()), b"zip").unwrap();
    assert_eq!(m.files_on_disk(), 3);

    let handler = m.handler();
    let envelope = user_deleted(owner);
    assert!(
        consumer::process(&m.pool, &handler, &envelope)
            .await
            .unwrap()
    );
    assert_eq!(m.count("SELECT count(*) FROM files").await, 1);
    let left: Uuid = sqlx::query_scalar("SELECT id FROM files")
        .fetch_one(&m.pool)
        .await
        .unwrap();
    assert_eq!(left, kept_id);
    assert_eq!(m.files_on_disk(), 1);
    assert!(m.dir.join(kept_id.to_string()).exists());
    assert!(!m.dir.join(avatar_id.to_string()).exists());
    assert!(!m.dir.join(zip_id.to_string()).exists());

    // Rejeu du même événement, puis nouvel événement sans fichier : aucun échec.
    assert!(
        !consumer::process(&m.pool, &handler, &envelope)
            .await
            .unwrap()
    );
    assert!(
        consumer::process(&m.pool, &handler, &user_deleted(owner))
            .await
            .unwrap()
    );
    assert_eq!(m.files_on_disk(), 1);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn replay_erases_a_file_left_by_a_stop_between_commit_and_after_commit(pool: PgPool) {
    // E01-REQ-42 : arrêt simulé, ligne `pending_effects` et fichier posés à la main.
    let m = Media::new(pool).await;
    let (old, young) = (Uuid::now_v7(), Uuid::now_v7());
    std::fs::create_dir_all(&m.dir).unwrap();
    std::fs::write(m.dir.join(old.to_string()), b"x").unwrap();
    std::fs::write(m.dir.join(young.to_string()), b"x").unwrap();
    for (id, file) in [(Uuid::now_v7(), old), (Uuid::now_v7(), young)] {
        sqlx::query("INSERT INTO pending_effects (event_id, done) VALUES ($1, $2)")
            .bind(id)
            .bind(json!([file]))
            .execute(&m.pool)
            .await
            .unwrap();
    }
    sqlx::query(
        "UPDATE pending_effects SET created_at = now() - interval '2 minutes' WHERE done = $1",
    )
    .bind(json!([old]))
    .execute(&m.pool)
    .await
    .unwrap();
    let handler = m.handler();
    assert_eq!(
        consumer::replay_pending(&m.pool, &handler).await.unwrap(),
        1
    );
    assert!(!m.dir.join(old.to_string()).exists());
    assert!(m.dir.join(young.to_string()).exists());
    assert_eq!(m.count("SELECT count(*) FROM pending_effects").await, 1);
    // Fichier déjà absent au rejeu : compte comme effacé.
    sqlx::query("UPDATE pending_effects SET created_at = now() - interval '2 minutes'")
        .execute(&m.pool)
        .await
        .unwrap();
    std::fs::remove_file(m.dir.join(young.to_string())).unwrap();
    assert_eq!(
        consumer::replay_pending(&m.pool, &handler).await.unwrap(),
        1
    );
    assert_eq!(m.count("SELECT count(*) FROM pending_effects").await, 0);
}

// ---------------------------------------------------------------- images d'espace (E03)

impl Media {
    fn space_ticket(&self, iss: &str, purpose: &str, owner: Uuid, max_bytes: u64) -> String {
        sign_upload(
            KID,
            &encoding_key(7),
            iss,
            purpose,
            owner,
            max_bytes,
            vec!["image/jpeg".into(), "image/png".into()],
            300,
        )
        .unwrap()
        .0
    }

    async fn get_space_image(&self, id: Uuid, token: Option<&str>) -> Reply {
        let mut req = Request::get(format!("/space-images/{id}"));
        if let Some(t) = token {
            req = req.header(header::COOKIE, format!("access_token={t}"));
        }
        self.send(req.body(Body::empty()).unwrap()).await
    }

    async fn core_released(&self, file_id: Uuid, owner_id: Uuid) -> bool {
        let envelope = event(
            "core.file.released",
            json!({ "file_id": file_id, "owner_id": owner_id }),
        );
        consumer::process(&self.pool, &self.handler(), &envelope)
            .await
            .unwrap()
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn migration_allows_both_space_purposes_and_no_other(pool: PgPool) {
    let owner = Uuid::now_v7();
    insert_file(&pool, owner, "space_icon", 1).await;
    insert_file(&pool, owner, "space_background", 1).await;
    let refused = sqlx::query(
        "INSERT INTO files (id, owner_id, purpose, content_type, size_bytes) \
         VALUES ($1, $2, 'banner', 'image/png', 1)",
    )
    .bind(Uuid::now_v7())
    .bind(owner)
    .execute(&pool)
    .await;
    assert!(refused.is_err());
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn core_tickets_store_space_images_and_they_are_served(pool: PgPool) {
    let m = Media::new(pool).await;
    let space = Uuid::now_v7();
    let bytes = png(1_048_576);
    let t = m.space_ticket("core", "space_icon", space, 2_097_152);
    let r = m.upload(&t, bytes.clone()).await;
    assert_eq!(r.status, StatusCode::CREATED);
    let icon: Uuid = r.json()["file_id"].as_str().unwrap().parse().unwrap();
    let t = m.space_ticket("core", "space_background", space, 5_242_880);
    let r = m.upload(&t, png(100)).await;
    assert_eq!(r.status, StatusCode::CREATED);
    let background: Uuid = r.json()["file_id"].as_str().unwrap().parse().unwrap();

    let token = m.access_token(7, KID, "messagerie", 900);
    for id in [icon, background] {
        let r = m.get_space_image(id, Some(&token)).await;
        assert_eq!(r.status, StatusCode::OK);
        assert_eq!(r.headers[header::CONTENT_TYPE], "image/png");
        assert_eq!(
            r.headers[header::CACHE_CONTROL],
            "private, max-age=86400, immutable"
        );
    }
    assert_eq!(m.get_space_image(icon, Some(&token)).await.body, bytes);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn purposes_not_allowed_to_their_issuer_are_refused(pool: PgPool) {
    let m = Media::new(pool).await;
    let owner = Uuid::now_v7();
    for (iss, purpose) in [
        ("core", "avatar"),
        ("core", "export"),
        ("identity", "space_icon"),
        ("identity", "space_background"),
    ] {
        let r = m
            .upload(&m.space_ticket(iss, purpose, owner, 2_097_152), png(50))
            .await;
        assert_eq!(r.status, StatusCode::FORBIDDEN, "{iss} {purpose}");
        assert_eq!(r.json()["code"], "ticket_invalid");
    }
    assert_eq!(m.count("SELECT count(*) FROM files").await, 0);
    assert_eq!(m.files_on_disk(), 0);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn space_images_refuse_other_purposes_unknown_ids_and_missing_tokens(pool: PgPool) {
    let m = Media::new(pool).await;
    let token = m.access_token(7, KID, "messagerie", 900);
    let owner = Uuid::now_v7();
    let avatar = insert_file(&m.pool, owner, "avatar", 1).await;
    let export = insert_file(&m.pool, owner, "export", 1).await;
    let icon = insert_file(&m.pool, owner, "space_icon", 1).await;
    for id in [avatar, export, Uuid::now_v7()] {
        let r = m.get_space_image(id, Some(&token)).await;
        assert_eq!(r.status, StatusCode::NOT_FOUND);
        assert_eq!(r.json()["code"], "not_found");
    }
    // Ligne sans fichier sur le volume : 404 aussi.
    assert_eq!(
        m.get_space_image(icon, Some(&token)).await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        m.get_space_image(icon, None).await.status,
        StatusCode::UNAUTHORIZED
    );
    // Un avatar n'est pas servi par l'autre route non plus.
    let ticket = m.space_ticket("core", "space_icon", owner, 2_097_152);
    let id: Uuid = m.upload(&ticket, png(50)).await.json()["file_id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    assert_eq!(
        m.get_avatar(id, Some(&token)).await.status,
        StatusCode::NOT_FOUND
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn core_file_released_erases_a_stored_image_and_replays_quietly(pool: PgPool) {
    let m = Media::new(pool).await;
    let space = Uuid::now_v7();
    let t = m.space_ticket("core", "space_icon", space, 2_097_152);
    let id: Uuid = m.upload(&t, png(50)).await.json()["file_id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    assert_eq!(m.files_on_disk(), 1);
    assert!(m.core_released(id, space).await);
    assert_eq!(m.count("SELECT count(*) FROM files").await, 0);
    assert_eq!(m.files_on_disk(), 0);
    let token = m.access_token(7, KID, "messagerie", 900);
    assert_eq!(
        m.get_space_image(id, Some(&token)).await.status,
        StatusCode::NOT_FOUND
    );
    // Rejoué sous un autre identifiant d'événement : fichier déjà absent, aucun échec.
    assert!(m.core_released(id, space).await);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn core_file_released_keeps_foreign_owner_and_other_purposes(pool: PgPool) {
    let m = Media::new(pool).await;
    let space = Uuid::now_v7();
    let t = m.space_ticket("core", "space_icon", space, 2_097_152);
    let icon: Uuid = m.upload(&t, png(50)).await.json()["file_id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let avatar: Uuid = m.upload(&m.ticket(space, 2_097_152), png(50)).await.json()["file_id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    assert!(m.core_released(icon, Uuid::now_v7()).await);
    assert!(m.core_released(avatar, space).await);
    assert_eq!(m.count("SELECT count(*) FROM files").await, 2);
    assert_eq!(m.files_on_disk(), 2);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn media_erases_the_replaced_image_and_keeps_the_new_one(pool: PgPool) {
    let m = Media::new(pool).await;
    let space = Uuid::now_v7();
    let mut ids = vec![];
    for _ in 0..2 {
        let t = m.space_ticket("core", "space_icon", space, 2_097_152);
        let id: Uuid = m.upload(&t, png(50)).await.json()["file_id"]
            .as_str()
            .unwrap()
            .parse()
            .unwrap();
        ids.push(id);
    }
    // Simule l'événement que `core` écrit quand la photo ids[0] est remplacée par ids[1] (seul `media` tourne ici).
    assert!(m.core_released(ids[0], space).await);
    let token = m.access_token(7, KID, "messagerie", 900);
    assert_eq!(
        m.get_space_image(ids[0], Some(&token)).await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        m.get_space_image(ids[1], Some(&token)).await.status,
        StatusCode::OK
    );
    // Seul le fichier remplacé a quitté le volume.
    assert_eq!(m.files_on_disk(), 1);
}
