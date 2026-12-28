//! Test harness: each [`TestApp`] is a server on a random port with its own
//! freshly created database, a bootstrap admin, and a clock the test controls.

// Each test file uses a different part of this module.
#![allow(dead_code)]

use std::future::pending;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Utc};
use neowar_net::Client;
use neowar_server::clock::{Clock, TestClock};
use neowar_server::rate_limit::Network;
use neowar_server::{AppState, MIGRATOR, auth, serve, settings};
use neowar_shared::config::GameConfig;
use neowar_shared::protocol::{CreateUserRequest, Role, UserInfo};
use sqlx::postgres::PgConnectOptions;
use sqlx::{ConnectOptions, Connection, PgPool};

pub const ADMIN: &str = "admin";
pub const ADMIN_PRESET_PASSWORD: &str = "preset-admin-password";
pub const ADMIN_PASSWORD: &str = "changed-admin-password";
pub const TEMP_PASSWORD: &str = "temporary-password";
pub const PASSWORD: &str = "chosen-password";

pub struct TestApp {
    /// Not signed in.
    pub client: Client,
    pub clock: Arc<TestClock>,
    pub db: PgPool,
    /// The running server's state, for the passes a test runs by hand: the
    /// march loop and the populator are not started here.
    pub state: AppState,
    server: tokio::task::JoinHandle<()>,
    admin_options: PgConnectOptions,
    db_name: String,
}

pub fn start_time() -> DateTime<Utc> {
    "2026-01-01T00:00:00Z".parse().unwrap()
}

/// The default config with marches at one cell a minute for the army, and
/// with a unit carrying 200 a level from fields that give 3,600 an hour
/// (oil 2,400, gems and pearls 20): the numbers the timings in the world
/// and raid tests are written for. The defaults are numbers a designer
/// tunes; these tests are about what a march does, not how fast it is.
/// Islands lie anywhere, not near each other: these tests put them where
/// they need them and count on nobody else being around.
pub fn walking_config() -> GameConfig {
    use neowar_shared::config::NodeKind;
    let mut config = GameConfig::default();
    config.world.march_speed.army = 60.0;
    config.world.march_speed.navy = 90.0;
    config.world.march_speed.air = 180.0;
    config.world.carry_per_level = 200;
    config.world.neighbour_within = 0;
    for node in &mut config.world.nodes {
        node.per_hour = match node.kind {
            NodeKind::Gold | NodeKind::Food => 3_600,
            NodeKind::Oil => 2_400,
            NodeKind::Gems | NodeKind::Pearls => 20,
        };
    }
    config
}

impl TestApp {
    pub async fn spawn() -> Self {
        Self::spawn_with(None).await
    }

    /// A server whose marches move at the speed the world and raid tests
    /// were timed for (see `walking_config`).
    pub async fn spawn_walking() -> Self {
        Self::spawn_with(Some(walking_config())).await
    }

    async fn spawn_with(config: Option<GameConfig>) -> Self {
        dotenvy::from_path(concat!(env!("CARGO_MANIFEST_DIR"), "/../../infra/.env")).ok();
        let admin_options = settings::database().unwrap();
        let db_name = format!("neowar_test_{}", uuid::Uuid::new_v4().simple());

        let mut conn = admin_options.connect().await.unwrap();
        sqlx::query(sqlx::AssertSqlSafe(format!("CREATE DATABASE {db_name}")))
            .execute(&mut conn)
            .await
            .unwrap();
        conn.close().await.unwrap();

        let db = PgPool::connect_with(admin_options.clone().database(&db_name))
            .await
            .unwrap();
        MIGRATOR.run(&db).await.unwrap();

        let clock = Arc::new(TestClock::new(start_time()));
        auth::bootstrap_admin(&db, clock.now(), ADMIN, ADMIN_PRESET_PASSWORD)
            .await
            .unwrap();

        if let Some(config) = config {
            sqlx::query(
                "INSERT INTO game_configs (version, config, updated_at) VALUES (1, $1, $2)",
            )
            .bind(sqlx::types::Json(config))
            .bind(clock.now())
            .execute(&db)
            .await
            .unwrap();
        }

        let (client, state, server) = start(&db, &clock, None).await;
        Self {
            client,
            clock,
            db,
            state,
            server,
            admin_options,
            db_name,
        }
    }

    /// Stops the server and starts a new one on the same database and
    /// clock. Clients made before this no longer reach anything: sign in
    /// again.
    pub async fn restart(&mut self) {
        self.server.abort();
        (self.client, self.state, self.server) = start(&self.db, &self.clock, None).await;
    }

    /// Restarts the server as one that also runs the guest sandbox, and
    /// returns a client for the sandbox and its state.
    pub async fn open_sandbox(&mut self) -> (Client, AppState) {
        self.server.abort();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let mut state = AppState::load(self.db.clone(), self.clock.clone())
            .await
            .unwrap();
        state.open_sandbox().await.unwrap();
        let sandbox = AppState::clone(state.sandbox.as_ref().unwrap());
        let serving = state.clone();
        self.server =
            tokio::spawn(async move { serve(listener, serving, pending()).await.unwrap() });
        self.client = Client::new(&address);
        self.state = state;
        (Client::new(format!("{address}/sandbox")), sandbox)
    }

    /// Restarts the server as one that sits behind a reverse proxy at
    /// `proxy` and believes its `X-Forwarded-For`.
    pub async fn restart_behind(&mut self, proxy: Network) {
        self.server.abort();
        (self.client, self.state, self.server) = start(&self.db, &self.clock, Some(proxy)).await;
    }

    /// Backs this app's database up with `pg_dump`, restores the dump into a
    /// new, empty database with `psql` (the commands `infra/scripts` uses),
    /// and starts a clean server on the copy, at the same time on the clock.
    pub async fn restored_copy(&self) -> TestApp {
        let db_name = format!("neowar_test_{}", uuid::Uuid::new_v4().simple());
        let mut conn = self.admin_options.connect().await.unwrap();
        sqlx::query(sqlx::AssertSqlSafe(format!("CREATE DATABASE {db_name}")))
            .execute(&mut conn)
            .await
            .unwrap();
        conn.close().await.unwrap();

        let dump = std::env::temp_dir().join(format!("{db_name}.sql"));
        pg_tool("pg_dump", &self.db_name, &["-f", dump.to_str().unwrap()]);
        pg_tool(
            "psql",
            &db_name,
            &["-q", "-v", "ON_ERROR_STOP=1", "-f", dump.to_str().unwrap()],
        );
        std::fs::remove_file(&dump).unwrap();

        let db = PgPool::connect_with(self.admin_options.clone().database(&db_name))
            .await
            .unwrap();
        let clock = Arc::new(TestClock::new(self.clock.now()));
        let (client, state, server) = start(&db, &clock, None).await;
        TestApp {
            client,
            clock,
            db,
            state,
            server,
            admin_options: self.admin_options.clone(),
            db_name,
        }
    }

    /// Signs in and returns a client that sends the session token.
    pub async fn login(&self, username: &str, password: &str) -> Client {
        let response = self.client.login(username, password).await.unwrap();
        self.client.with_token(response.token)
    }

    /// The bootstrap admin, past its forced password change.
    pub async fn admin(&self) -> Client {
        let admin = self.login(ADMIN, ADMIN_PRESET_PASSWORD).await;
        admin
            .change_password(ADMIN_PRESET_PASSWORD, ADMIN_PASSWORD)
            .await
            .unwrap();
        admin
    }

    /// A new account, past its forced password change. Its password is [`PASSWORD`].
    pub async fn user(&self, admin: &Client, username: &str, role: Role) -> (UserInfo, Client) {
        let info = self.create_user(admin, username, role).await;
        let client = self.login(username, TEMP_PASSWORD).await;
        client
            .change_password(TEMP_PASSWORD, PASSWORD)
            .await
            .unwrap();
        (info, client)
    }

    /// A new account that has not signed in yet. Its password is [`TEMP_PASSWORD`].
    pub async fn create_user(&self, admin: &Client, username: &str, role: Role) -> UserInfo {
        let request = CreateUserRequest {
            username: username.into(),
            password: TEMP_PASSWORD.into(),
            role,
        };
        admin.create_user(&request).await.unwrap()
    }
}

/// A server on a random port, with what it loads from the database now.
async fn start(
    db: &PgPool,
    clock: &Arc<TestClock>,
    trusted_proxy: Option<Network>,
) -> (Client, AppState, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let client = Client::new(format!("http://{}", listener.local_addr().unwrap()));
    let mut state = AppState::load(db.clone(), clock.clone()).await.unwrap();
    state.trusted_proxy = trusted_proxy;
    let serving = state.clone();
    let server = tokio::spawn(async move { serve(listener, serving, pending()).await.unwrap() });
    (client, state, server)
}

/// Runs one of PostgreSQL's command-line tools on a database of the test
/// server and panics with what it printed if it fails. The tool must be of
/// the server's major version or newer. It is looked for in the folder
/// `NEOWAR_PG_BIN` names, then where the Windows installer puts it (which is
/// not on the path), then on the path.
fn pg_tool(name: &str, database: &str, args: &[&str]) {
    let var = |name: &str| std::env::var(name).unwrap();
    let folder = std::env::var("NEOWAR_PG_BIN").map(PathBuf::from).ok();
    let folder = folder.or_else(|| {
        let installed = std::fs::read_dir(r"C:\Program Files\PostgreSQL").ok()?;
        let mut folders: Vec<PathBuf> = installed
            .filter_map(|entry| Some(entry.ok()?.path().join("bin")))
            .collect();
        folders.sort();
        folders.pop()
    });
    let tool = folder.map_or_else(|| PathBuf::from(name), |folder| folder.join(name));
    let output = Command::new(&tool)
        .args(["-h", &var("PG_HOST"), "-p", &var("PG_PORT")])
        .args(["-U", &var("POSTGRES_USER"), "-d", database])
        .args(args)
        .env("PGPASSWORD", var("POSTGRES_PASSWORD"))
        .output()
        .unwrap_or_else(|error| panic!("could not run {}: {error}", tool.display()));
    assert!(
        output.status.success(),
        "{name} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// What the server has logged since [`capture_log`].
#[derive(Clone, Default)]
pub struct Log(Arc<Mutex<Vec<u8>>>);

impl Log {
    pub fn text(&self) -> String {
        String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
    }
}

impl std::io::Write for Log {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Collects what is logged on this thread until the guard is dropped. A
/// test's server runs on the test's own thread, so that is its log.
pub fn capture_log() -> (Log, tracing::subscriber::DefaultGuard) {
    // While exactly one subscriber exists, `tracing` lets the thread that
    // reaches a log line first decide for every thread whether it is on, and
    // a test running beside this one has none. A second one, kept for the
    // whole run, makes it ask each subscriber instead.
    static SECOND: std::sync::OnceLock<tracing::Dispatch> = std::sync::OnceLock::new();
    SECOND.get_or_init(|| tracing::Dispatch::new(tracing_subscriber::registry()));
    let log = Log::default();
    let writer = log.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    (log, tracing::subscriber::set_default(subscriber))
}

/// Asserts that an API call failed with the given HTTP status and error code.
#[track_caller]
pub fn assert_api_error<T: std::fmt::Debug>(
    result: neowar_net::Result<T>,
    status: u16,
    code: &str,
) {
    match result {
        Err(neowar_net::Error::Api {
            status: s, code: c, ..
        }) if s == status && c == code => {}
        other => panic!("expected HTTP {status} {code}, got {other:?}"),
    }
}

impl Drop for TestApp {
    /// Drops the test database, also when the test panicked.
    fn drop(&mut self) {
        let options = self.admin_options.clone();
        let sql = format!("DROP DATABASE {} WITH (FORCE)", self.db_name);
        std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            runtime.block_on(async {
                let mut conn = options.connect().await.unwrap();
                // FORCE ends the other sessions in the database first. A
                // role that is not a superuser may not end one it does not
                // own (seen on the CI runner: "permission denied to
                // terminate process", most likely an autovacuum worker), so
                // give such a session a few seconds to leave by itself.
                let mut tries = 0;
                loop {
                    let drop = sqlx::query(sqlx::AssertSqlSafe(sql.clone()));
                    match drop.execute(&mut conn).await {
                        Ok(_) => break,
                        Err(error) if tries == 20 => panic!("{error}"),
                        Err(_) => tries += 1,
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(250)).await;
                }
            });
        })
        .join()
        .unwrap();
    }
}
