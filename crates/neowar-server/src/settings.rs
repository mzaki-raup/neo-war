//! Settings read from environment variables.

use std::env;
use std::net::SocketAddr;
use std::path::PathBuf;

use anyhow::{Context, Result, anyhow};
use sqlx::postgres::PgConnectOptions;

use crate::rate_limit::Network;

fn var(name: &str) -> Result<String> {
    env::var(name).with_context(|| format!("environment variable {name} is not set"))
}

/// Database connection options from `PG_HOST`, `PG_PORT`, `POSTGRES_USER`,
/// `POSTGRES_PASSWORD` and `POSTGRES_DB`.
pub fn database() -> Result<PgConnectOptions> {
    let port = var("PG_PORT")?;
    Ok(PgConnectOptions::new()
        .host(&var("PG_HOST")?)
        .port(
            port.parse()
                .with_context(|| format!("PG_PORT is not a port: {port}"))?,
        )
        .username(&var("POSTGRES_USER")?)
        .password(&var("POSTGRES_PASSWORD")?)
        .database(&var("POSTGRES_DB")?))
}

/// Listen address from `NEOWAR_LISTEN`, defaulting to `127.0.0.1:8080`.
pub fn listen_addr() -> Result<SocketAddr> {
    let addr = env::var("NEOWAR_LISTEN").unwrap_or_else(|_| "127.0.0.1:8080".into());
    addr.parse()
        .with_context(|| format!("NEOWAR_LISTEN is not an address: {addr}"))
}

/// Where the reverse proxy in front of the server connects from, from
/// `NEOWAR_TRUSTED_PROXY`: one address, or a network such as
/// `172.18.0.0/16`. Unset or empty when players connect directly.
pub fn trusted_proxy() -> Result<Option<Network>> {
    match env::var("NEOWAR_TRUSTED_PROXY") {
        Ok(text) if !text.trim().is_empty() => text.trim().parse().map(Some).map_err(|error| {
            anyhow!("NEOWAR_TRUSTED_PROXY is not an address or a network: {error}")
        }),
        _ => Ok(None),
    }
}

/// Folder holding the browser build of the game client, from `NEOWAR_WEB_DIR`,
/// defaulting to `web`. The server serves it at `/`.
pub fn web_dir() -> PathBuf {
    env::var("NEOWAR_WEB_DIR")
        .unwrap_or_else(|_| "web".into())
        .into()
}
