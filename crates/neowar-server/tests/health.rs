mod common;

use axum::body::Body;
use axum::http::Request;
use tower::ServiceExt;

use chrono::Duration;
use common::{PASSWORD, TestApp, start_time};
use neowar_net::Client;
use neowar_shared::protocol::{HealthResponse, Role};
use neowar_shared::rules::Command;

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

/// CR-0035: Docker kills a server that has not stopped after ten seconds. A
/// player who is connected must not keep it open, and a command it already
/// has is still answered.
#[tokio::test]
async fn a_server_told_to_stop_answers_what_it_has_and_ends() {
    const SHORT: std::time::Duration = std::time::Duration::from_millis(20);
    let app = TestApp::spawn().await;
    let admin = app.admin().await;
    app.user(&admin, "alice", Role::Player).await;

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let client = Client::new(format!("http://{}", listener.local_addr().unwrap()));
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let server = tokio::spawn(neowar_server::serve(listener, app.state.clone(), async {
        stopped.await.unwrap();
    }));
    let alice = client.login("alice", PASSWORD).await.unwrap();
    let alice = client.with_token(alice.token);
    alice.get_state().await.unwrap();
    let mut events = alice.events().unwrap();
    while app.state.hub.users().is_empty() {
        events.poll();
        tokio::time::sleep(SHORT).await;
    }

    // The command waits for the player's row, which this holds.
    let mut row = app.db.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM players FOR UPDATE")
        .execute(&mut *row)
        .await
        .unwrap();
    let command =
        tokio::spawn(async move { alice.send_command(&Command::Merge { from: 1, to: 2 }).await });
    let waiting = "SELECT EXISTS (SELECT 1 FROM pg_stat_activity
         WHERE datname = current_database() AND wait_event_type = 'Lock')";
    while !sqlx::query_scalar::<_, bool>(waiting)
        .fetch_one(&app.db)
        .await
        .unwrap()
    {
        tokio::time::sleep(SHORT).await;
    }

    stop.send(()).unwrap();
    // New callers are turned away while the command is still being answered.
    while client.health().await.is_ok() {
        tokio::time::sleep(SHORT).await;
    }
    assert!(!server.is_finished());
    row.commit().await.unwrap();
    assert_eq!(command.await.unwrap().unwrap().state.units.len(), 15);
    tokio::time::timeout(std::time::Duration::from_secs(5), server)
        .await
        .expect("the server is still running")
        .unwrap()
        .unwrap();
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
