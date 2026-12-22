//! Test harness: each [`TestApp`] is a server on a random port with its own
//! freshly created database and a clock the test controls.

use std::net::SocketAddr;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use neowar_server::clock::TestClock;
use neowar_server::{AppState, MIGRATOR, router, settings};
use sqlx::postgres::PgConnectOptions;
use sqlx::{ConnectOptions, Connection, PgPool};

pub struct TestApp {
    pub addr: SocketAddr,
    pub clock: Arc<TestClock>,
    pub db: PgPool,
    admin: PgConnectOptions,
    db_name: String,
}

pub fn start_time() -> DateTime<Utc> {
    "2026-01-01T00:00:00Z".parse().unwrap()
}

impl TestApp {
    pub async fn spawn() -> Self {
        dotenvy::from_path(concat!(env!("CARGO_MANIFEST_DIR"), "/../../db/.env")).ok();
        let admin = settings::database().unwrap();
        let db_name = format!("neowar_test_{}", uuid::Uuid::new_v4().simple());

        let mut conn = admin.connect().await.unwrap();
        sqlx::query(sqlx::AssertSqlSafe(format!("CREATE DATABASE {db_name}")))
            .execute(&mut conn)
            .await
            .unwrap();
        conn.close().await.unwrap();

        let db = PgPool::connect_with(admin.clone().database(&db_name))
            .await
            .unwrap();
        MIGRATOR.run(&db).await.unwrap();

        let clock = Arc::new(TestClock::new(start_time()));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let state = AppState {
            db: db.clone(),
            clock: clock.clone(),
        };
        tokio::spawn(async move { axum::serve(listener, router(state)).await.unwrap() });

        Self {
            addr,
            clock,
            db,
            admin,
            db_name,
        }
    }

    pub fn url(&self, path: &str) -> String {
        format!("http://{}{path}", self.addr)
    }
}

impl Drop for TestApp {
    /// Drops the test database, also when the test panicked.
    fn drop(&mut self) {
        let admin = self.admin.clone();
        let sql = format!("DROP DATABASE {} WITH (FORCE)", self.db_name);
        std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            runtime.block_on(async {
                let mut conn = admin.connect().await.unwrap();
                sqlx::query(sqlx::AssertSqlSafe(sql))
                    .execute(&mut conn)
                    .await
                    .unwrap();
            });
        })
        .join()
        .unwrap();
    }
}
