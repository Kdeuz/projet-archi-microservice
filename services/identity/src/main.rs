use std::sync::Arc;

use identity::{MIGRATOR, config::Config, mail, purge, router, state::AppState};
use sqlx::postgres::PgPoolOptions;

#[tokio::main]
async fn main() {
    if std::env::args().any(|a| a == "--healthcheck") {
        std::process::exit(if healthcheck().await { 0 } else { 1 });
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
    let jetstream = async_nats::jetstream::new(nats);
    common::outbox::ensure_stream(&jetstream, "IDENTITY", &["identity.>"])
        .await
        .map_err(|e| e.to_string())?;

    let state = AppState::new(pool.clone(), config.clone()).await?;
    let mailer = mail::build_mailer(&config)?;
    let config = Arc::new(config);
    tokio::spawn(mail::run_worker(pool.clone(), mailer, config.clone()));
    tokio::spawn(common::outbox::run_relay(
        pool.clone(),
        jetstream,
        "identity".to_owned(),
        config.outbox_poll_interval,
        config.outbox_published_retention,
    ));
    tokio::spawn(purge::run_worker(
        pool,
        config.clone(),
        state.limiters.clone(),
    ));

    let listener = tokio::net::TcpListener::bind(&config.bind_addr).await?;
    tracing::info!(addr = %config.bind_addr, "identity à l'écoute");
    axum::serve(listener, router(state))
        .with_graceful_shutdown(shutdown())
        .await?;
    Ok(())
}

async fn shutdown() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    let term = async {
        if let Ok(mut s) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            s.recv().await;
        }
    };
    tokio::select! { () = ctrl_c => {}, () = term => {} }
}

/// Sonde de santé du conteneur : `GET /health` sur le port d'écoute, sans `curl` dans l'image.
async fn healthcheck() -> bool {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let port = std::env::var("BIND_ADDR")
        .ok()
        .and_then(|a| a.rsplit(':').next().map(str::to_owned))
        .unwrap_or_else(|| "8080".into());
    let Ok(mut stream) = tokio::net::TcpStream::connect(format!("127.0.0.1:{port}")).await else {
        return false;
    };
    let request = "GET /health HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n";
    if stream.write_all(request.as_bytes()).await.is_err() {
        return false;
    }
    let mut buf = String::new();
    let _ = stream.read_to_string(&mut buf).await;
    buf.starts_with("HTTP/1.1 200")
}
