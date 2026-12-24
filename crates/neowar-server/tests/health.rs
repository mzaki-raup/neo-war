mod common;

use axum::body::Body;
use axum::http::Request;
use tower::ServiceExt;

use chrono::Duration;
use common::{TestApp, start_time};
use neowar_shared::protocol::HealthResponse;

#[tokio::test]
async fn health_reports_database_and_time() {
    let app = TestApp::spawn().await;
    let health = app.client.health().await.unwrap();
    assert_eq!(
        health,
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
        app.client.health().await.unwrap().server_time,
        start_time() + Duration::hours(3)
    );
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

/// BUG-0006: a browser that kept the script of an older build next to the
/// new game file shows an empty page.
#[tokio::test]
async fn a_browser_is_told_to_ask_before_it_reuses_a_game_file() {
    let app = TestApp::spawn().await;
    for path in ["/", "/pkg/neowar-client.js"] {
        let request = Request::get(path).body(Body::empty()).unwrap();
        let router = neowar_server::router(app.state.clone());
        let response = router.oneshot(request).await.unwrap();
        assert_eq!(response.headers()["cache-control"], "no-cache", "{path}");
    }
}
