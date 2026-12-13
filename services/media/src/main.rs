use media::{MIGRATOR, config::Config, events, router, state::AppState};
use sqlx::postgres::PgPoolOptions;

#[tokio::main]
async fn main() {
    if std::env::args().any(|a| a == "--healthcheck") {
        std::process::exit(if common::service::healthcheck().await {
            0
        } else {
            1
        });
    }
    common::telemetry::init();
    if let Err(error) = run().await {
        tracing::error!(%error, "arrêt sur erreur");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let config = Config::from_env()?;
    let pool = PgPoolOptions::new()
        .max_connections(10)
        .connect(&config.database_url)
        .await?;
    MIGRATOR.run(&pool).await?;
    let state = AppState::new(pool.clone(), &config)?;

    let nats = async_nats::connect(&config.nats_url).await?;
    let jetstream = async_nats::jetstream::new(nats);
    common::outbox::ensure_stream(&jetstream, "MEDIA", &["media.>"])
        .await
        .map_err(|e| e.to_string())?;
    let store = common::export::ensure_bucket(&jetstream)
        .await
        .map_err(|e| e.to_string())?;

    tokio::spawn(common::outbox::run_relay(
        pool.clone(),
        jetstream.clone(),
        "media".to_owned(),
        config.outbox_poll_interval,
        config.outbox_published_retention,
    ));
    tokio::spawn(common::consumer::run(
        jetstream.clone(),
        "CORE".to_owned(),
        "media".to_owned(),
        vec!["core.file.released".to_owned()],
        pool.clone(),
        events::Handler {
            files_dir: config.files_dir.clone(),
            store: store.clone(),
        },
        common::consumer::BACKOFF,
    ));
    tokio::spawn(common::consumer::run(
        jetstream,
        "IDENTITY".to_owned(),
        "media".to_owned(),
        vec![
            "identity.user.deleted".to_owned(),
            "identity.file.released".to_owned(),
            "identity.export.requested".to_owned(),
            "identity.export.parts_ready".to_owned(),
        ],
        pool,
        events::Handler {
            files_dir: config.files_dir.clone(),
            store,
        },
        common::consumer::BACKOFF,
    ));

    let listener = tokio::net::TcpListener::bind(&config.bind_addr).await?;
    tracing::info!(addr = %config.bind_addr, "media à l'écoute");
    axum::serve(listener, router(state))
        .with_graceful_shutdown(common::service::shutdown())
        .await?;
    Ok(())
}
