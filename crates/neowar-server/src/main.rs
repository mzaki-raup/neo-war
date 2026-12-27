use std::env;
use std::sync::Arc;

use anyhow::Result;
use neowar_server::clock::{Clock, SystemClock};
use neowar_server::{AppState, MIGRATOR, auth, sandbox, serve, settings, world};
use sqlx::PgPool;

#[tokio::main]
async fn main() -> Result<()> {
    // Local development settings; real environment variables take precedence.
    dotenvy::from_path("infra/.env").ok();
    // The level is given here: `fmt::init()` takes it from `RUST_LOG`, and
    // shows errors only when that is unset, in a build where another crate
    // of the workspace has turned on the `env-filter` feature.
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .init();

    let db = PgPool::connect_with(settings::database()?).await?;
    MIGRATOR.run(&db).await?;

    let clock = Arc::new(SystemClock);
    // Only read when the database has no users yet.
    let username = env::var("NEOWAR_ADMIN_USERNAME").unwrap_or_default();
    let password = env::var("NEOWAR_ADMIN_PASSWORD").unwrap_or_default();
    auth::bootstrap_admin(&db, clock.now(), &username, &password).await?;

    let listener = tokio::net::TcpListener::bind(settings::listen_addr()?).await?;
    tracing::info!("listening on {}", listener.local_addr()?);
    let mut state = AppState::load(db, clock).await?;
    state.trusted_proxy = settings::trusted_proxy()?;
    state.open_sandbox().await?;
    // A restart is a fresh start for the map: full fields, bandits back.
    // The game is served either way.
    if let Err(error) = world::refresh_at_start(&state).await {
        tracing::error!("the map was not refreshed at the start: {error:?}");
    }
    world::spawn_loops(state.clone());
    if let Some(guests) = &state.sandbox {
        world::spawn_loops(AppState::clone(guests));
        sandbox::spawn_loop(AppState::clone(guests));
    }
    serve(listener, state, told_to_stop()).await?;
    tracing::info!("stopped");
    Ok(())
}

/// Done when Docker, or whoever runs the server, asks it to stop. In a
/// container the server is process 1, which the system does not end for a
/// signal it does not handle.
async fn told_to_stop() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        match signal(SignalKind::terminate()) {
            Ok(mut terminate) => {
                terminate.recv().await;
                tracing::info!("told to stop");
                return;
            }
            Err(error) => tracing::error!("cannot listen for the stop signal: {error}"),
        }
    }
    std::future::pending().await
}
