pub mod admin;
pub mod auth;
pub mod clock;
pub mod error;
pub mod game;
pub mod push;
pub mod rate_limit;
pub mod sandbox;
pub mod settings;
pub mod world;

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Instant;

use axum::extract::{Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, post, put};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use neowar_shared::protocol::HealthResponse;
use neowar_shared::version::{self, Version};
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use tokio::net::TcpListener;
use tower_http::services::ServeDir;
use tower_http::set_header::SetResponseHeader;
use tracing::Instrument;

use crate::clock::Clock;
use crate::game::LiveConfig;
use crate::rate_limit::{LoginLimiter, Network};

pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../../migrations");

#[derive(Clone)]
pub struct AppState {
    pub db: PgPool,
    pub clock: Arc<dyn Clock>,
    pub login_limiter: Arc<LoginLimiter>,
    /// Where the reverse proxy whose `X-Forwarded-For` is believed
    /// connects from, if there is one.
    pub trusted_proxy: Option<Network>,
    /// The players connected for push events.
    pub hub: Arc<push::Hub>,
    /// What the admin's server screen shows.
    pub metrics: Arc<Metrics>,
    /// When the map's resource nodes were last filled up, in seconds since
    /// 1970. Kept in memory: a restart counts the interval from its start.
    pub nodes_refreshed_at: Arc<AtomicI64>,
    /// When the pirate camps near the islands were last made up, in seconds
    /// since 1970. Kept in memory, and 0 at the start: the first pass of a
    /// new server makes them up at once.
    pub pirates_refreshed_at: Arc<AtomicI64>,
    /// The guest sandbox this server also runs, if it was opened: see
    /// [`AppState::open_sandbox`].
    pub sandbox: Option<Arc<AppState>>,
    /// Whether this is the state of the guest sandbox itself.
    pub is_sandbox: bool,
    /// When each address last started a guest game.
    pub guest_starts: Arc<Mutex<HashMap<IpAddr, DateTime<Utc>>>>,
    /// The config in force. Saving a new version swaps it; see [`AppState::config`].
    live_config: Arc<RwLock<Arc<LiveConfig>>>,
}

impl AppState {
    /// Loads the live game config, storing the default one in an empty database.
    pub async fn load(db: PgPool, clock: Arc<dyn Clock>) -> anyhow::Result<Self> {
        let config = LiveConfig::load(&db, clock.now()).await?;
        let metrics = Metrics {
            started_at: clock.now(),
            ..Metrics::default()
        };
        let started = metrics.started_at.timestamp();
        Ok(Self {
            db,
            clock,
            login_limiter: Arc::default(),
            trusted_proxy: None,
            hub: Arc::default(),
            metrics: Arc::new(metrics),
            nodes_refreshed_at: Arc::new(AtomicI64::new(started)),
            pirates_refreshed_at: Arc::default(),
            sandbox: None,
            is_sandbox: false,
            guest_starts: Arc::default(),
            live_config: Arc::new(RwLock::new(Arc::new(config))),
        })
    }

    /// Opens the guest sandbox: the same tables again in a schema of their
    /// own, reached through a pool that sees nothing else. It plays by
    /// this server's config, and is served under `/sandbox`. Call it after
    /// `trusted_proxy` is set.
    pub async fn open_sandbox(&mut self) -> anyhow::Result<()> {
        let schema = sandbox::SCHEMA;
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "CREATE SCHEMA IF NOT EXISTS {schema}"
        )))
        .execute(&self.db)
        .await?;
        let options = (*self.db.connect_options())
            .clone()
            .options([("search_path", schema)]);
        let db = PgPoolOptions::new()
            .max_connections(5)
            .connect_with(options)
            .await?;
        MIGRATOR.run(&db).await?;
        let now = self.clock.now();
        let metrics = Metrics {
            started_at: now,
            ..Metrics::default()
        };
        self.sandbox = Some(Arc::new(AppState {
            db,
            clock: self.clock.clone(),
            login_limiter: Arc::default(),
            trusted_proxy: self.trusted_proxy,
            hub: Arc::default(),
            metrics: Arc::new(metrics),
            nodes_refreshed_at: Arc::new(AtomicI64::new(now.timestamp())),
            pirates_refreshed_at: Arc::default(),
            sandbox: None,
            is_sandbox: true,
            guest_starts: Arc::default(),
            live_config: self.live_config.clone(),
        }));
        Ok(())
    }

    /// The config in force right now. A request keeps the one it started with.
    pub fn config(&self) -> Arc<LiveConfig> {
        self.live_config.read().unwrap().clone()
    }

    /// Puts a newly saved config in force for every request from now on.
    pub fn set_config(&self, config: LiveConfig) {
        *self.live_config.write().unwrap() = Arc::new(config);
    }
}

/// Counts kept in memory since the server started.
#[derive(Default)]
pub struct Metrics {
    pub started_at: DateTime<Utc>,
    pub requests: AtomicU64,
    pub client_errors: AtomicU64,
    pub server_errors: AtomicU64,
    pub request_ms: AtomicU64,
    pub march_steps: AtomicU64,
    pub march_failures: AtomicU64,
}

/// The API of one world.
fn api(state: AppState) -> Router {
    let routes = match state.is_sandbox {
        true => Router::new().route("/api/auth/guest", post(sandbox::start_guest)),
        false => Router::new(),
    };
    routes
        .route("/api/health", get(health))
        .route("/api/auth/login", post(auth::login))
        .route("/api/auth/logout", post(auth::logout))
        .route("/api/auth/password", post(auth::change_password))
        .route("/api/me", get(auth::me))
        .route("/api/config", get(game::config))
        .route("/api/me/state", get(game::state))
        .route("/api/me/commands", post(game::command))
        .route("/api/reports", get(game::reports))
        .route("/api/ws", get(push::connect))
        .route("/api/world/view", get(world::view))
        .route("/api/world/marches", post(world::start_march))
        .route("/api/world/marches/{id}/recall", post(world::recall))
        .route(
            "/api/admin/users",
            get(admin::list_users).post(admin::create_user),
        )
        .route("/api/admin/users/{id}", patch(admin::update_user))
        .route("/api/admin/config", put(admin::save_config))
        .route("/api/admin/config/history", get(admin::config_history))
        .route("/api/admin/config/{version}", get(admin::config_version))
        .route("/api/admin/players/{id}/state", get(admin::player_state))
        .route("/api/admin/players/{id}/grant", post(admin::grant))
        .route(
            "/api/admin/players/{id}/resources",
            put(admin::set_resources),
        )
        .route("/api/admin/players/{id}/xp", put(admin::set_xp))
        .route("/api/admin/players/{id}/tech", put(admin::set_tech))
        .route("/api/admin/metrics", get(admin::metrics))
        .with_state(state)
}

pub fn router(state: AppState) -> Router {
    let real = api(state.clone());
    // The guest sandbox is the same API again, on its own state.
    let worlds = match &state.sandbox {
        Some(sandbox) => real.nest("/sandbox", api(AppState::clone(sandbox))),
        None => real,
    };
    worlds
        // Everything else is the browser build of the game client, so the
        // page and the API share one origin.
        // The build script leaves a `.gz` next to the large game file; it is
        // sent instead when the browser accepts gzip.
        // `no-cache`: a browser asks whether its copy is still the newest
        // before using it. The page, its script and the game file only work
        // together, and a proxy in front may otherwise let the script be
        // kept for hours after a new build.
        .fallback_service(SetResponseHeader::overriding(
            ServeDir::new(settings::web_dir()).precompressed_gzip(),
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-cache"),
        ))
        .layer(middleware::from_fn(refuse_old_clients))
        .layer(middleware::from_fn(read_body_first))
        .layer(middleware::from_fn_with_state(state, log_request))
}

/// Refuses a client that names a version older than the server still
/// answers, so it shows its update screen instead of misreading newer
/// answers. A caller that names no version is let through: the health
/// check, scripts, and whoever lies about it gain nothing, since every
/// command is checked here whatever the client believes.
async fn refuse_old_clients(request: Request, next: Next) -> Response {
    let named = request.headers().get(version::CLIENT_VERSION_HEADER);
    let named = named.and_then(|value| Version::parse(value.to_str().ok()?));
    if named.is_some_and(|named| named < version::MIN_CLIENT) {
        return error::ApiError::new(
            StatusCode::UPGRADE_REQUIRED,
            "client_too_old",
            "This version of the game is too old for the server. Update it to play.",
        )
        .into_response();
    }
    next.run(request).await
}

/// The most a request body may hold; a larger one is refused.
const BODY_LIMIT: usize = 2 * 1024 * 1024;

/// Takes in the whole body before anything answers. A handler refuses a
/// caller (not signed in, not an admin) without looking at the body, and
/// an answer sent while the body is still on its way makes the server
/// close the connection: the caller's next request on it then fails.
async fn read_body_first(request: Request, next: Next) -> Response {
    let (parts, body) = request.into_parts();
    match axum::body::to_bytes(body, BODY_LIMIT).await {
        Ok(bytes) => next.run(Request::from_parts(parts, bytes.into())).await,
        Err(_) => StatusCode::PAYLOAD_TOO_LARGE.into_response(),
    }
}

/// Logs one line for each HTTP call: what was asked, the status and how long
/// it took. Everything logged while the call is handled carries its request
/// id. Only the method and the path are logged: a query string, a header or
/// a body may hold a password or a token.
async fn log_request(State(state): State<AppState>, request: Request, next: Next) -> Response {
    static NEXT_ID: AtomicU64 = AtomicU64::new(1);
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let (method, path) = (request.method().clone(), request.uri().path().to_owned());
    let span = tracing::info_span!("request", id, %method, %path);
    let started = Instant::now();
    let response = next.run(request).instrument(span.clone()).await;
    let (status, ms) = (response.status().as_u16(), started.elapsed().as_millis());
    if path.starts_with("/api/") && path != "/api/health" {
        let metrics = &state.metrics;
        metrics.requests.fetch_add(1, Ordering::Relaxed);
        metrics.request_ms.fetch_add(ms as u64, Ordering::Relaxed);
        match status {
            400..=499 => metrics.client_errors.fetch_add(1, Ordering::Relaxed),
            500..=599 => metrics.server_errors.fetch_add(1, Ordering::Relaxed),
            _ => 0,
        };
    }
    // The container's health check asks twice a minute.
    if path == "/api/health" {
        tracing::debug!(parent: &span, status, ms, "handled");
    } else {
        tracing::info!(parent: &span, status, ms, "handled");
    }
    response
}

/// Serves the API until `stop` is done, then answers the requests it already
/// has and returns. Handlers need the client address (for the login rate
/// limit), which is why this is not a bare `axum::serve`.
pub async fn serve(
    listener: TcpListener,
    state: AppState,
    stop: impl Future<Output = ()> + Send + 'static,
) -> std::io::Result<()> {
    axum::serve(
        listener,
        router(state).into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(stop)
    .await
}

async fn health(State(state): State<AppState>) -> Json<HealthResponse> {
    let database = sqlx::query("SELECT 1").execute(&state.db).await.is_ok();
    Json(HealthResponse {
        server_time: state.clock.now(),
        database,
    })
}
