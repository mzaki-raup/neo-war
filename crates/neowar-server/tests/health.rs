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

/// The status and error code the server gives a caller naming `version`.
async fn asked_as(app: &TestApp, version: Option<&str>) -> (u16, String) {
    let mut request = Request::builder().uri("/api/me");
    if let Some(version) = version {
        request = request.header(neowar_shared::version::CLIENT_VERSION_HEADER, version);
    }
    let request = request.body(Body::empty()).unwrap();
    let router = neowar_server::router(app.state.clone());
    let response = router.oneshot(request).await.unwrap();
    let status = response.status().as_u16();
    let body = axum::body::to_bytes(response.into_body(), 4096)
        .await
        .unwrap();
    let error: neowar_shared::protocol::ErrorResponse = serde_json::from_slice(&body).unwrap();
    (status, error.code)
}

#[tokio::test]
async fn a_client_older_than_the_server_answers_is_told_to_update() {
    let app = TestApp::spawn().await;
    let too_old = (426, "client_too_old".to_owned());
    let not_signed_in = (401, "unauthorized".to_owned());
    assert_eq!(asked_as(&app, Some("0.0.9")).await, too_old);
    // This build, a newer one, and a caller naming no version get as far as
    // the sign-in check.
    let current = neowar_shared::version::CURRENT;
    assert_eq!(asked_as(&app, Some(current)).await, not_signed_in);
    assert_eq!(asked_as(&app, Some("99.0.0")).await, not_signed_in);
    assert_eq!(asked_as(&app, None).await, not_signed_in);
    assert_eq!(asked_as(&app, Some("nonsense")).await, not_signed_in);
    // And the client this workspace builds names its version.
    assert!(app.client.health().await.is_ok());
}
