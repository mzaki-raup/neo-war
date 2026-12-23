//! Settings read from environment variables.

use std::env;
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;

use anyhow::{Context, Result};
use sqlx::postgres::PgConnectOptions;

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

/// The reverse proxy in front of the server, from `NEOWAR_TRUSTED_PROXY`:
/// the address its connections come from. Unset when players connect
/// directly.
pub fn trusted_proxy() -> Result<Option<IpAddr>> {
    match env::var("NEOWAR_TRUSTED_PROXY") {
        Ok(addr) if !addr.trim().is_empty() => addr
            .trim()
            .parse()
            .map(Some)
            .with_context(|| format!("NEOWAR_TRUSTED_PROXY is not an address: {addr}")),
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
