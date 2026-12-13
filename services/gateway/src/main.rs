use std::sync::Arc;

use gateway::{config::Config, events, presence::Registry, router, state::AppState};
use tokio::sync::mpsc::unbounded_channel;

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
    let nats = async_nats::connect(&config.nats_url).await?;
    let (changes_tx, changes_rx) = unbounded_channel();
    let registry = Arc::new(Registry::new(config.idle_after, changes_tx));
    let state = AppState::new(&config, registry.clone(), nats.clone())?;

    // Flux `IDENTITY` absent : `events::run` réessaie toutes les 5 s sans arrêter le service.
    tokio::spawn(events::run(
        async_nats::jetstream::new(nats.clone()),
        registry.clone(),
    ));
    tokio::spawn(gateway::run_delivery(nats.clone(), registry.clone()));
    tokio::spawn(gateway::run_presence_responder(
        nats.clone(),
        registry.clone(),
    ));
    tokio::spawn(gateway::run_publisher(nats, changes_rx));
    tokio::spawn(gateway::run_connection_log(registry.clone()));
    tokio::spawn(gateway::run_sweeper(registry));

    let listener = tokio::net::TcpListener::bind(&config.bind_addr).await?;
    tracing::info!(addr = %config.bind_addr, "gateway à l'écoute");
    axum::serve(listener, router(state))
        .with_graceful_shutdown(common::service::shutdown())
        .await?;
    Ok(())
}
