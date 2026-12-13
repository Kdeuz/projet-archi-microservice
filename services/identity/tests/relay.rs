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
        common::consumer::BACKOFF,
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
    assert_eq!(cfg.max_deliver, -1);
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

/// Flux de test avec un seul événement publié ; rend (nom du flux, sujet).
async fn stream_with_one_event(js: &jetstream::Context) -> (String, String) {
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
    let subject = format!("{prefix}.thing");
    let envelope = json!({
        "id": Uuid::now_v7(), "type": subject, "version": 1,
        "occurred_at": "2026-12-09T00:00:00.000000Z", "producer": "test", "data": {}
    });
    js.publish(subject.clone(), envelope.to_string().into())
        .await
        .unwrap()
        .await
        .unwrap();
    (name, subject)
}

type PullConfig = async_nats::jetstream::consumer::pull::Config;

#[sqlx::test(migrator = "MIGRATOR")]
async fn existing_durable_with_max_deliver_10_becomes_unlimited(pool: PgPool) {
    // E01-REQ-42
    let js = jetstream().await;
    let (name, subject) = stream_with_one_event(&js).await;
    let stream = js.get_stream(name.clone()).await.unwrap();
    stream
        .create_consumer(PullConfig {
            durable_name: Some("identity".into()),
            ack_policy: async_nats::jetstream::consumer::AckPolicy::Explicit,
            max_deliver: 10,
            filter_subjects: vec![subject.clone()],
            ..Default::default()
        })
        .await
        .unwrap();
    let consumer = tokio::spawn(common::consumer::run(
        js.clone(),
        name,
        "identity".to_owned(),
        vec![subject],
        pool,
        Counting,
        common::consumer::BACKOFF,
    ));
    let mut max_deliver = 10;
    for _ in 0..50 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let mut c = stream.get_consumer::<PullConfig>("identity").await.unwrap();
        max_deliver = c.info().await.unwrap().config.max_deliver;
        if max_deliver == -1 {
            break;
        }
    }
    consumer.abort();
    assert_eq!(max_deliver, -1);
}

struct Failing;

impl common::consumer::EventHandler for Failing {
    type Done = ();

    async fn handle(
        &self,
        _tx: &mut sqlx::PgConnection,
        _envelope: &common::consumer::Envelope,
    ) -> Result<(), common::outbox::BoxError> {
        Err("échec voulu".into())
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn failing_handle_is_never_acked_beyond_ten_deliveries(pool: PgPool) {
    // E01-REQ-42
    let js = jetstream().await;
    let (name, subject) = stream_with_one_event(&js).await;
    let consumer = tokio::spawn(common::consumer::run(
        js.clone(),
        name.clone(),
        "identity".to_owned(),
        vec![subject],
        pool.clone(),
        Failing,
        common::consumer::Backoff {
            first: Duration::from_millis(20),
            max: Duration::from_millis(100),
        },
    ));
    let stream = js.get_stream(name).await.unwrap();
    let mut deliveries = 0;
    for _ in 0..300 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        if let Ok(mut c) = stream.get_consumer::<PullConfig>("identity").await {
            deliveries = c.info().await.unwrap().delivered.consumer_sequence;
            if deliveries >= 12 {
                break;
            }
        }
    }
    let info = stream
        .get_consumer::<PullConfig>("identity")
        .await
        .unwrap()
        .info()
        .await
        .unwrap()
        .clone();
    consumer.abort();
    assert!(deliveries >= 12, "seulement {deliveries} livraisons");
    assert!(info.num_ack_pending as u64 + info.num_pending >= 1);
    let processed: i64 = sqlx::query_scalar("SELECT count(*) FROM processed_events")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(processed, 0);
}

/// Relais TCP vers PostgreSQL : `set(false)` coupe les connexions et refuse les nouvelles.
struct PgRelay {
    port: u16,
    up: tokio::sync::watch::Sender<bool>,
}

impl PgRelay {
    async fn start(target: (String, u16)) -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let (up, rx) = tokio::sync::watch::channel(true);
        tokio::spawn(async move {
            loop {
                let Ok((mut client, _)) = listener.accept().await else {
                    return;
                };
                if !*rx.borrow() {
                    continue; // refusé : connexion fermée aussitôt
                }
                let target = target.clone();
                let mut rx = rx.clone();
                tokio::spawn(async move {
                    let Ok(mut server) = tokio::net::TcpStream::connect(target).await else {
                        return;
                    };
                    tokio::select! {
                        _ = tokio::io::copy_bidirectional(&mut client, &mut server) => {}
                        _ = rx.wait_for(|up| !*up) => {}
                    }
                });
            }
        });
        Self { port, up }
    }

    fn set(&self, up: bool) {
        self.up.send_replace(up);
    }
}

/// Premier `handle` : écrit son effet, signale le test, attend son feu vert. Ensuite : sans pause.
struct Gated {
    first: std::sync::atomic::AtomicBool,
    started: std::sync::Arc<tokio::sync::Notify>,
    release: std::sync::Arc<tokio::sync::Notify>,
}

impl common::consumer::EventHandler for Gated {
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
        if self.first.swap(false, std::sync::atomic::Ordering::SeqCst) {
            self.started.notify_one();
            self.release.notified().await;
        }
        Ok(())
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn event_is_applied_once_after_a_database_outage_over_a_minute(pool: PgPool) {
    // E01-REQ-42 : coupure de plus de 60 s en plein traitement, délais de production.
    let js = jetstream().await;
    let (name, subject) = stream_with_one_event(&js).await;
    let base = pool.connect_options();
    let relay = PgRelay::start((base.get_host().to_owned(), base.get_port())).await;
    let options = (*base).clone().host("127.0.0.1").port(relay.port);
    let relayed = sqlx::postgres::PgPoolOptions::new()
        .acquire_timeout(Duration::from_secs(5))
        .connect_lazy_with(options);
    let started = std::sync::Arc::new(tokio::sync::Notify::new());
    let release = std::sync::Arc::new(tokio::sync::Notify::new());
    let consumer = tokio::spawn(common::consumer::run(
        js.clone(),
        name,
        "identity".to_owned(),
        vec![subject],
        relayed,
        Gated {
            first: true.into(),
            started: started.clone(),
            release: release.clone(),
        },
        common::consumer::BACKOFF,
    ));
    tokio::time::timeout(Duration::from_secs(20), started.notified())
        .await
        .expect("handle jamais appelé");
    relay.set(false);
    release.notify_one();
    tokio::time::sleep(Duration::from_secs(65)).await;
    let count = |sql: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, i64>(sql)
                .fetch_one(&pool)
                .await
                .unwrap()
        }
    };
    assert_eq!(count("SELECT count(*) FROM processed_events").await, 0);
    assert_eq!(
        count("SELECT count(*) FROM outbox_events WHERE subject = 'effet'").await,
        0
    );
    relay.set(true);
    let mut applied = 0;
    for _ in 0..800 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        applied = count("SELECT count(*) FROM outbox_events WHERE subject = 'effet'").await;
        if applied > 0 {
            break;
        }
    }
    tokio::time::sleep(Duration::from_secs(1)).await;
    consumer.abort();
    assert_eq!(applied, 1);
    assert_eq!(
        count("SELECT count(*) FROM outbox_events WHERE subject = 'effet'").await,
        1
    );
    assert_eq!(count("SELECT count(*) FROM processed_events").await, 1);
}

/// `after_commit` qui échoue ses deux premiers appels.
struct Flaky(std::sync::atomic::AtomicUsize);

impl common::consumer::EventHandler for Flaky {
    type Done = Vec<String>;

    async fn handle(
        &self,
        _tx: &mut sqlx::PgConnection,
        _envelope: &common::consumer::Envelope,
    ) -> Result<Vec<String>, common::outbox::BoxError> {
        Ok(vec!["objet".into()])
    }

    async fn after_commit(&self, done: Vec<String>) -> Result<(), common::outbox::BoxError> {
        assert_eq!(done, ["objet"]);
        if self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst) < 2 {
            return Err("effacement en échec".into());
        }
        Ok(())
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn failing_after_commit_keeps_its_row_until_a_replay_succeeds(pool: PgPool) {
    // E01-REQ-42
    let handler = Flaky(Default::default());
    let envelope = common::consumer::Envelope {
        id: Uuid::now_v7(),
        kind: "x.y".into(),
        version: 1,
        occurred_at: "2026-12-09T00:00:00.000000Z".into(),
        producer: "test".into(),
        data: json!({}),
    };
    let rows = |pool: PgPool| async move {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM pending_effects")
            .fetch_one(&pool)
            .await
            .unwrap()
    };
    // Échec 1 : l'événement est quand même traité, la ligne reste.
    assert!(
        common::consumer::process(&pool, &handler, &envelope)
            .await
            .unwrap()
    );
    assert_eq!(rows(pool.clone()).await, 1);
    // Ligne de moins d'une minute : pas rejouée.
    assert_eq!(
        common::consumer::replay_pending(&pool, &handler)
            .await
            .unwrap(),
        0
    );
    sqlx::query("UPDATE pending_effects SET created_at = now() - interval '2 minutes'")
        .execute(&pool)
        .await
        .unwrap();
    // Échec 2, puis succès.
    assert_eq!(
        common::consumer::replay_pending(&pool, &handler)
            .await
            .unwrap(),
        0
    );
    assert_eq!(rows(pool.clone()).await, 1);
    assert_eq!(
        common::consumer::replay_pending(&pool, &handler)
            .await
            .unwrap(),
        1
    );
    assert_eq!(rows(pool.clone()).await, 0);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn unreadable_envelope_is_acked_and_discarded(pool: PgPool) {
    // E01-REQ-42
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
    let subject = format!("{prefix}.thing");
    js.publish(subject.clone(), "pas du json {".into())
        .await
        .unwrap()
        .await
        .unwrap();
    let consumer = tokio::spawn(common::consumer::run(
        js.clone(),
        name.clone(),
        "identity".to_owned(),
        vec![subject],
        pool.clone(),
        Counting,
        common::consumer::BACKOFF,
    ));
    let stream = js.get_stream(name).await.unwrap();
    let mut acked = false;
    for _ in 0..100 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        if let Ok(mut c) = stream.get_consumer::<PullConfig>("identity").await {
            let i = c.info().await.unwrap();
            if i.delivered.consumer_sequence >= 1 && i.num_pending == 0 && i.num_ack_pending == 0 {
                acked = true;
                break;
            }
        }
    }
    consumer.abort();
    assert!(acked, "message illisible non accusé à temps");
    let processed: i64 = sqlx::query_scalar("SELECT count(*) FROM processed_events")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(processed, 0);
}
