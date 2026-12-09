//! Relais d'outbox et Object Store contre un vrai serveur NATS
//! (`docker compose -f compose.test.yaml up -d --wait`, `NATS_URL` par défaut `nats://127.0.0.1:4223`).

use std::time::Duration;

use async_nats::{
    HeaderMap,
    jetstream::{
        self,
        object_store::Config as BucketConfig,
        stream::{Config as StreamConfig, RetentionPolicy, StorageType},
    },
};
use identity::MIGRATOR;
use serde_json::json;
use sqlx::PgPool;
use tokio::io::AsyncReadExt;
use uuid::Uuid;

async fn jetstream() -> jetstream::Context {
    let url = std::env::var("NATS_URL").unwrap_or_else(|_| "nats://127.0.0.1:4223".into());
    jetstream::new(async_nats::connect(url).await.expect("NATS joignable"))
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn interrupted_relay_publishes_each_row_once_when_restarted(pool: PgPool) {
    let js = jetstream().await;
    // Flux et sujets propres au test.
    let prefix = format!("t{}", Uuid::now_v7().simple());
    let stream = prefix.to_uppercase();
    js.create_stream(StreamConfig {
        name: stream.clone(),
        subjects: vec![format!("{prefix}.>")],
        retention: RetentionPolicy::Limits,
        storage: StorageType::Memory,
        duplicate_window: Duration::from_secs(120),
        ..Default::default()
    })
    .await
    .unwrap();

    let mut conn = pool.acquire().await.unwrap();
    for i in 0..5 {
        common::outbox::write(&mut conn, &format!("{prefix}.event"), json!({ "n": i }))
            .await
            .unwrap();
    }
    drop(conn);

    // Arrêt en pleine publication : 3 lignes parties, aucune marquée `published_at`.
    let partial: Vec<Uuid> =
        sqlx::query_scalar("SELECT id FROM outbox_events ORDER BY created_at, id LIMIT 3")
            .fetch_all(&pool)
            .await
            .unwrap();
    for id in &partial {
        let mut headers = HeaderMap::new();
        headers.insert("Nats-Msg-Id", id.to_string());
        js.publish_with_headers(format!("{prefix}.event"), headers, "{}".into())
            .await
            .unwrap()
            .await
            .unwrap();
    }

    // Relais relancé.
    let published = common::outbox::publish_pending(&pool, &js, "identity")
        .await
        .unwrap();
    assert_eq!(published, 5);
    let mut stream = js.get_stream(stream).await.unwrap();
    assert_eq!(stream.info().await.unwrap().state.messages, 5);
    let pending: i64 =
        sqlx::query_scalar("SELECT count(*) FROM outbox_events WHERE published_at IS NULL")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(pending, 0);
    // Rien à republier au passage suivant.
    assert_eq!(
        common::outbox::publish_pending(&pool, &js, "identity")
            .await
            .unwrap(),
        0
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn envelope_carries_contract_fields(pool: PgPool) {
    let js = jetstream().await;
    let prefix = format!("t{}", Uuid::now_v7().simple());
    let name = prefix.to_uppercase();
    js.create_stream(StreamConfig {
        name: name.clone(),
        subjects: vec![format!("{prefix}.>")],
        storage: StorageType::Memory,
        ..Default::default()
    })
    .await
    .unwrap();
    let mut conn = pool.acquire().await.unwrap();
    common::outbox::write(&mut conn, &format!("{prefix}.created"), json!({ "k": "v" }))
        .await
        .unwrap();
    drop(conn);
    common::outbox::publish_pending(&pool, &js, "identity")
        .await
        .unwrap();

    let stream = js.get_stream(name).await.unwrap();
    let raw = stream.get_raw_message(1).await.unwrap();
    let envelope: serde_json::Value = serde_json::from_slice(&raw.payload).unwrap();
    assert_eq!(envelope["type"], format!("{prefix}.created"));
    assert_eq!(envelope["version"], 1);
    assert_eq!(envelope["producer"], "identity");
    assert_eq!(envelope["data"], json!({ "k": "v" }));
    assert!(envelope["occurred_at"].as_str().unwrap().ends_with('Z'));
    let id = envelope["id"].as_str().unwrap();
    let header = raw.headers.get("Nats-Msg-Id").unwrap().to_string();
    assert_eq!(header, id);
}

#[tokio::test]
async fn object_store_keeps_export_parts_for_72_hours() {
    let js = jetstream().await;
    let bucket = format!("export-parts-{}", Uuid::now_v7().simple());
    let store = js
        .create_object_store(BucketConfig {
            bucket: bucket.clone(),
            max_age: Duration::from_secs(72 * 3600),
            ..Default::default()
        })
        .await
        .unwrap();
    let name = format!("{}/identity.account.csv", Uuid::now_v7());
    let bytes = b"id,username\n1,bob\n".to_vec();
    store
        .put(name.as_str(), &mut bytes.as_slice())
        .await
        .unwrap();
    let mut object = store.get(name.as_str()).await.unwrap();
    let mut read = Vec::new();
    object.read_to_end(&mut read).await.unwrap();
    assert_eq!(read, bytes);
    js.delete_object_store(bucket).await.unwrap();
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn running_relay_wakes_on_notify_within_two_seconds(pool: PgPool) {
    let js = jetstream().await;
    let prefix = format!("t{}", Uuid::now_v7().simple());
    let name = prefix.to_uppercase();
    js.create_stream(StreamConfig {
        name: name.clone(),
        subjects: vec![format!("{prefix}.>")],
        storage: StorageType::Memory,
        ..Default::default()
    })
    .await
    .unwrap();
    // Relève à 60 s : seul le NOTIFY peut réveiller le relais à temps.
    let relay = tokio::spawn(common::outbox::run_relay(
        pool.clone(),
        js.clone(),
        "identity".to_owned(),
        Duration::from_secs(60),
        Duration::from_secs(3600),
    ));
    tokio::time::sleep(Duration::from_millis(500)).await;
    let mut conn = pool.acquire().await.unwrap();
    common::outbox::write(&mut conn, &format!("{prefix}.woken"), json!({}))
        .await
        .unwrap();
    drop(conn);

    let mut stream = js.get_stream(name).await.unwrap();
    let mut messages = 0;
    for _ in 0..20 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        messages = stream.info().await.unwrap().state.messages;
        if messages == 1 {
            break;
        }
    }
    relay.abort();
    assert_eq!(messages, 1);
}

struct Counting;

impl common::consumer::EventHandler for Counting {
    type Done = ();

    async fn handle(
        &self,
        tx: &mut sqlx::PgConnection,
        envelope: &common::consumer::Envelope,
    ) -> Result<(), common::outbox::BoxError> {
        sqlx::query("INSERT INTO outbox_events (id, subject, payload) VALUES ($1, 'effet', '{}')")
            .bind(envelope.id)
            .execute(tx)
            .await?;
        Ok(())
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn event_delivered_twice_has_one_effect_and_one_processed_row(pool: PgPool) {
    let js = jetstream().await;
    let prefix = format!("t{}", Uuid::now_v7().simple());
    let name = prefix.to_uppercase();
    js.create_stream(StreamConfig {
        name: name.clone(),
        subjects: vec![format!("{prefix}.>")],
        storage: StorageType::Memory,
        // Pas de dédoublonnage : le même événement part deux fois.
        duplicate_window: Duration::from_millis(100),
        ..Default::default()
    })
    .await
    .unwrap();
    let id = Uuid::now_v7();
    let envelope = json!({
        "id": id, "type": format!("{prefix}.thing"), "version": 1,
        "occurred_at": "2026-12-09T00:00:00.000000Z", "producer": "test", "data": {}
    });
    for _ in 0..2 {
        js.publish(format!("{prefix}.thing"), envelope.to_string().into())
            .await
            .unwrap()
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    let consumer = tokio::spawn(common::consumer::run(
        js.clone(),
        name.clone(),
        "identity".to_owned(),
        vec![format!("{prefix}.thing")],
        pool.clone(),
        Counting,
    ));
    let mut stream = js.get_stream(name).await.unwrap();
    assert_eq!(stream.info().await.unwrap().state.messages, 2);
    // Attend que les deux livraisons soient traitées et accusées.
    let mut done = false;
    for _ in 0..100 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        if let Ok(mut c) = stream
            .get_consumer::<async_nats::jetstream::consumer::pull::Config>("identity")
            .await
        {
            let i = c.info().await.unwrap();
            if i.num_pending == 0 && i.num_ack_pending == 0 && i.delivered.stream_sequence >= 2 {
                done = true;
                break;
            }
        }
    }
    assert!(done, "les deux livraisons n'ont pas été accusées à temps");
    let cfg = stream
        .get_consumer::<async_nats::jetstream::consumer::pull::Config>("identity")
        .await
        .unwrap()
        .cached_info()
        .config
        .clone();
    assert_eq!(
        cfg.ack_policy,
        async_nats::jetstream::consumer::AckPolicy::Explicit
    );
    assert_eq!(cfg.ack_wait, Duration::from_secs(30));
    assert_eq!(cfg.max_deliver, 10);
    assert_eq!(cfg.filter_subjects, vec![format!("{prefix}.thing")]);
    let processed: i64 = sqlx::query_scalar("SELECT count(*) FROM processed_events")
        .fetch_one(&pool)
        .await
        .unwrap();
    consumer.abort();
    assert_eq!(processed, 1);
    let effects: i64 =
        sqlx::query_scalar("SELECT count(*) FROM outbox_events WHERE subject = 'effet'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(effects, 1);
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM processed_events")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(rows, 1);
}
