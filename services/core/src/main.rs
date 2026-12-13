use core_service::{
    MIGRATOR, config::Config, events, presence, probe, router, signals, state::AppState,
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

    let nats = async_nats::connect(&config.nats_url).await?;
    let state = AppState::new(pool.clone(), &config, nats.clone())?;
    let jetstream = async_nats::jetstream::new(nats.clone());
    common::outbox::ensure_stream(&jetstream, "CORE", &["core.>"])
        .await
        .map_err(|e| e.to_string())?;

    tokio::spawn(common::outbox::run_relay(
        pool.clone(),
        jetstream.clone(),
        "core".to_owned(),
        config.outbox_poll_interval,
        config.outbox_published_retention,
    ));
    let store = common::export::ensure_bucket(&jetstream)
        .await
        .map_err(|e| e.to_string())?;
    tokio::spawn(common::consumer::run(
        jetstream,
        "IDENTITY".to_owned(),
        "core".to_owned(),
        vec![
            "identity.profile.updated".to_owned(),
            "identity.user.deleted".to_owned(),
            "identity.export.requested".to_owned(),
        ],
        pool.clone(),
        events::Handler { store },
        common::consumer::BACKOFF,
    ));
    tokio::spawn(presence::run_subscriber(
        nats.clone(),
        pool.clone(),
        "core".to_owned(),
    ));
    tokio::spawn(signals::run_typing_subscriber(
        nats,
        pool.clone(),
        "core".to_owned(),
    ));
    tokio::spawn(probe::run_purge_worker(
        pool,
        state.config.clone(),
        state.latency_limiter.clone(),
    ));

    let listener = tokio::net::TcpListener::bind(&config.bind_addr).await?;
    tracing::info!(addr = %config.bind_addr, "core à l'écoute");
    axum::serve(listener, router(state))
        .with_graceful_shutdown(common::service::shutdown())
        .await?;
    Ok(())
}
