use std::sync::Arc;

use anyhow::Result;
use neowar_server::clock::SystemClock;
use neowar_server::{AppState, MIGRATOR, router, settings};
use sqlx::PgPool;

#[tokio::main]
async fn main() -> Result<()> {
    // Local development settings; real environment variables take precedence.
    dotenvy::from_path("db/.env").ok();
    tracing_subscriber::fmt::init();

    let db = PgPool::connect_with(settings::database()?).await?;
    MIGRATOR.run(&db).await?;

    let listener = tokio::net::TcpListener::bind(settings::listen_addr()?).await?;
    tracing::info!("listening on {}", listener.local_addr()?);
    axum::serve(
        listener,
        router(AppState {
            db,
            clock: Arc::new(SystemClock),
        }),
    )
    .await?;
    Ok(())
}
