mod common;

use chrono::Duration;
use common::{TestApp, start_time};
use neowar_shared::protocol::HealthResponse;

async fn health(app: &TestApp) -> HealthResponse {
    let response = reqwest::get(app.url("/api/health")).await.unwrap();
    assert_eq!(response.status(), 200);
    response.json().await.unwrap()
}

#[tokio::test]
async fn health_reports_database_and_time() {
    let app = TestApp::spawn().await;
    assert_eq!(
        health(&app).await,
        HealthResponse {
            server_time: start_time(),
            database: true
        }
    );
}

#[tokio::test]
async fn health_follows_the_test_clock() {
    let app = TestApp::spawn().await;
    app.clock.advance(Duration::hours(3));
    assert_eq!(
        health(&app).await.server_time,
        start_time() + Duration::hours(3)
    );
}

#[tokio::test]
async fn migrations_table_exists_after_startup() {
    let app = TestApp::spawn().await;
    sqlx::query("SELECT 1 FROM _sqlx_migrations LIMIT 1")
        .execute(&app.db)
        .await
        .unwrap();
}

#[tokio::test]
async fn each_app_has_its_own_database() {
    let (a, b) = tokio::join!(TestApp::spawn(), TestApp::spawn());
    sqlx::query("CREATE TABLE only_in_a (id int)")
        .execute(&a.db)
        .await
        .unwrap();
    let in_b: Option<String> = sqlx::query_scalar("SELECT to_regclass('only_in_a')::text")
        .fetch_one(&b.db)
        .await
        .unwrap();
    assert_eq!(in_b, None);
}
