use std::sync::Arc;

use identity::{
    MIGRATOR, config::Config, events, exports, mail, purge, router, session_check, state::AppState,
};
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

    // Échec de connexion : arrêt sur erreur (le flux et le relais sont requis).
    let nats = async_nats::connect(&config.nats_url).await?;
    let jetstream = async_nats::jetstream::new(nats.clone());
    common::outbox::ensure_stream(&jetstream, "IDENTITY", &["identity.>"])
        .await
        .map_err(|e| e.to_string())?;

    let store = common::export::ensure_bucket(&jetstream)
        .await
        .map_err(|e| e.to_string())?;

    let state = AppState::new(pool.clone(), config.clone(), store.clone()).await?;
    tokio::spawn(session_check::run_responder(nats, pool.clone()));
    let mailer = mail::build_mailer(&config)?;
    let config = Arc::new(config);
    tokio::spawn(mail::run_worker(pool.clone(), mailer, config.clone()));
    let jetstream_consumer = jetstream.clone();
    tokio::spawn(common::outbox::run_relay(
        pool.clone(),
        jetstream,
        "identity".to_owned(),
        config.outbox_poll_interval,
        config.outbox_published_retention,
    ));
    let handler = events::Handler {
        store: store.clone(),
        parts: config.export_parts.clone(),
    };
    tokio::spawn(common::consumer::run(
        jetstream_consumer.clone(),
        "MEDIA".to_owned(),
        "identity".to_owned(),
        vec![
            "media.file.stored".to_owned(),
            "media.export.part_ready".to_owned(),
        ],
        pool.clone(),
        handler.clone(),
        common::consumer::BACKOFF,
    ));
    tokio::spawn(common::consumer::run(
        jetstream_consumer,
        "CORE".to_owned(),
        "identity".to_owned(),
        vec!["core.export.part_ready".to_owned()],
        pool.clone(),
        handler,
        common::consumer::BACKOFF,
    ));
    tokio::spawn(exports::run_worker(pool.clone(), store, config.clone()));
    tokio::spawn(purge::run_worker(
        pool,
        config.clone(),
        state.limiters.clone(),
    ));

    let listener = tokio::net::TcpListener::bind(&config.bind_addr).await?;
    tracing::info!(addr = %config.bind_addr, "identity à l'écoute");
    axum::serve(listener, router(state))
        .with_graceful_shutdown(common::service::shutdown())
        .await?;
    Ok(())
}
