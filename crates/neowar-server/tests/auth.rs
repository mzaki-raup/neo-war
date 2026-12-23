mod common;

use chrono::Duration;
use common::*;
use neowar_server::auth;
use neowar_server::clock::Clock;
use neowar_shared::protocol::Role;

// --- Bootstrap ---------------------------------------------------------------

#[tokio::test]
async fn empty_database_gets_one_admin_who_must_change_password() {
    let app = TestApp::spawn().await;
    let users: Vec<(String, String, bool)> =
        sqlx::query_as("SELECT username, role, must_change_password FROM users")
            .fetch_all(&app.db)
            .await
            .unwrap();
    assert_eq!(users, [(ADMIN.to_owned(), "admin".to_owned(), true)]);
}

#[tokio::test]
async fn bootstrap_adds_nothing_when_users_exist() {
    let app = TestApp::spawn().await;
    auth::bootstrap_admin(&app.db, app.clock.now(), "second_admin", "another-password")
        .await
        .unwrap();
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM users")
        .fetch_one(&app.db)
        .await
        .unwrap();
    assert_eq!(count, 1);
}

// --- Login, logout, sessions -------------------------------------------------

#[tokio::test]
async fn login_returns_a_working_token() {
    let app = TestApp::spawn().await;
    let admin = app.admin().await;
    let me = admin.me().await.unwrap();
    assert_eq!(
        (me.username.as_str(), me.role, me.must_change_password),
        (ADMIN, Role::Admin, false)
    );
}

#[tokio::test]
async fn username_is_case_insensitive_at_login() {
    let app = TestApp::spawn().await;
    app.client
        .login("  Admin ", ADMIN_PRESET_PASSWORD)
        .await
        .unwrap();
}

#[tokio::test]
async fn wrong_password_and_unknown_user_look_the_same() {
    let app = TestApp::spawn().await;
    assert_api_error(
        app.client.login(ADMIN, "not-the-password").await,
        401,
        "invalid_credentials",
    );
    assert_api_error(
        app.client.login("nobody", "not-the-password").await,
        401,
        "invalid_credentials",
    );
}

#[tokio::test]
async fn requests_without_a_valid_token_are_refused() {
    let app = TestApp::spawn().await;
    assert_api_error(app.client.me().await, 401, "unauthorized");
    assert_api_error(
        app.client.with_token("not-a-token").me().await,
        401,
        "unauthorized",
    );
}

#[tokio::test]
async fn logout_ends_the_session() {
    let app = TestApp::spawn().await;
    let admin = app.admin().await;
    admin.logout().await.unwrap();
    assert_api_error(admin.me().await, 401, "unauthorized");
}

#[tokio::test]
async fn sessions_expire_after_seven_days() {
    let app = TestApp::spawn().await;
    let admin = app.admin().await;
    app.clock.advance(Duration::days(7) - Duration::seconds(1));
    admin.me().await.unwrap();
    app.clock.advance(Duration::seconds(1));
    assert_api_error(admin.me().await, 401, "unauthorized");
}

#[tokio::test]
async fn only_a_hash_of_the_token_is_stored() {
    let app = TestApp::spawn().await;
    let token = app
        .client
        .login(ADMIN, ADMIN_PRESET_PASSWORD)
        .await
        .unwrap()
        .token;
    let stored: Vec<u8> = sqlx::query_scalar("SELECT token_hash FROM sessions")
        .fetch_one(&app.db)
        .await
        .unwrap();
    assert_eq!(stored.len(), 32);
    assert_ne!(stored, token.as_bytes());
    let hash: String = sqlx::query_scalar("SELECT password_hash FROM users")
        .fetch_one(&app.db)
        .await
        .unwrap();
    assert!(hash.starts_with("$argon2id$"));
}

// --- Forced password change --------------------------------------------------

#[tokio::test]
async fn flagged_user_can_only_change_password_or_log_out() {
    let app = TestApp::spawn().await;
    let flagged = app.login(ADMIN, ADMIN_PRESET_PASSWORD).await;
    assert_api_error(flagged.me().await, 403, "password_change_required");
    assert_api_error(flagged.list_users().await, 403, "password_change_required");
    flagged.logout().await.unwrap();

    let admin = app.login(ADMIN, ADMIN_PRESET_PASSWORD).await;
    admin
        .change_password(ADMIN_PRESET_PASSWORD, ADMIN_PASSWORD)
        .await
        .unwrap();
    admin.me().await.unwrap();
    admin.list_users().await.unwrap();
}

#[tokio::test]
async fn change_password_checks_the_current_and_the_new_password() {
    let app = TestApp::spawn().await;
    let admin = app.login(ADMIN, ADMIN_PRESET_PASSWORD).await;
    assert_api_error(
        admin.change_password("wrong", ADMIN_PASSWORD).await,
        401,
        "invalid_credentials",
    );
    assert_api_error(
        admin.change_password(ADMIN_PRESET_PASSWORD, "short").await,
        400,
        "weak_password",
    );
    assert_api_error(
        admin
            .change_password(ADMIN_PRESET_PASSWORD, ADMIN_PRESET_PASSWORD)
            .await,
        400,
        "password_unchanged",
    );
}

#[tokio::test]
async fn signing_in_again_signs_out_the_previous_client() {
    let app = TestApp::spawn().await;
    let desktop = app.admin().await;
    let browser = app.login(ADMIN, ADMIN_PASSWORD).await;

    browser.me().await.unwrap();
    assert_api_error(desktop.me().await, 401, "unauthorized");

    // And the other way round.
    let desktop = app.login(ADMIN, ADMIN_PASSWORD).await;
    desktop.me().await.unwrap();
    assert_api_error(browser.me().await, 401, "unauthorized");

    let sessions: i64 = sqlx::query_scalar("SELECT count(*) FROM sessions")
        .fetch_one(&app.db)
        .await
        .unwrap();
    assert_eq!(sessions, 1);
}

#[tokio::test]
async fn different_users_keep_their_own_sessions() {
    let app = TestApp::spawn().await;
    let admin = app.admin().await;
    let (_, alice) = app.user(&admin, "alice", Role::Player).await;
    let (_, bob) = app.user(&admin, "bob", Role::Player).await;

    admin.me().await.unwrap();
    alice.me().await.unwrap();
    bob.me().await.unwrap();
}

#[tokio::test]
async fn changing_password_keeps_the_session_and_ends_the_old_password() {
    let app = TestApp::spawn().await;
    let admin = app.admin().await;

    admin
        .change_password(ADMIN_PASSWORD, "a-third-password")
        .await
        .unwrap();

    admin.me().await.unwrap();
    assert_api_error(
        app.client.login(ADMIN, ADMIN_PASSWORD).await,
        401,
        "invalid_credentials",
    );
}

// --- Rate limit --------------------------------------------------------------

#[tokio::test]
async fn repeated_failures_lock_the_username_until_the_window_passes() {
    let app = TestApp::spawn().await;
    for _ in 0..5 {
        assert_api_error(
            app.client.login(ADMIN, "not-the-password").await,
            401,
            "invalid_credentials",
        );
    }
    // Even the right password is refused now.
    assert_api_error(
        app.client.login(ADMIN, ADMIN_PRESET_PASSWORD).await,
        429,
        "rate_limited",
    );

    app.clock.advance(Duration::minutes(15));
    app.client
        .login(ADMIN, ADMIN_PRESET_PASSWORD)
        .await
        .unwrap();
}

#[tokio::test]
async fn a_successful_login_resets_the_username_count() {
    let app = TestApp::spawn().await;
    for _ in 0..4 {
        assert_api_error(
            app.client.login(ADMIN, "not-the-password").await,
            401,
            "invalid_credentials",
        );
    }
    app.client
        .login(ADMIN, ADMIN_PRESET_PASSWORD)
        .await
        .unwrap();
    for _ in 0..4 {
        assert_api_error(
            app.client.login(ADMIN, "not-the-password").await,
            401,
            "invalid_credentials",
        );
    }
    app.client
        .login(ADMIN, ADMIN_PRESET_PASSWORD)
        .await
        .unwrap();
}

#[tokio::test]
async fn many_failures_from_one_address_lock_that_address() {
    let app = TestApp::spawn().await;
    for i in 0..20 {
        let name = format!("guess_{i}");
        assert_api_error(
            app.client.login(&name, "not-the-password").await,
            401,
            "invalid_credentials",
        );
    }
    assert_api_error(
        app.client.login(ADMIN, ADMIN_PRESET_PASSWORD).await,
        429,
        "rate_limited",
    );
}

/// Tries to sign in over a bare connection, so the test can send an
/// `X-Forwarded-For` header of its own. Returns the HTTP status.
async fn login_claiming(app: &TestApp, forwarded_for: &str, name: &str, password: &str) -> u16 {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let host = app
        .client
        .base_url()
        .trim_start_matches("http://")
        .to_owned();
    let body = format!(r#"{{"username":"{name}","password":"{password}"}}"#);
    let request = format!(
        "POST /api/auth/login HTTP/1.1\r\nHost: {host}\r\nX-Forwarded-For: {forwarded_for}\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let mut stream = tokio::net::TcpStream::connect(&host).await.unwrap();
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).await.unwrap();
    response.split(' ').nth(1).unwrap().parse().unwrap()
}

#[tokio::test]
async fn a_forged_forwarding_header_does_not_get_around_the_address_limit() {
    let app = TestApp::spawn().await;
    // No proxy is trusted: each guess claims another address, in vain.
    for i in 0..20 {
        let claimed = format!("10.0.0.{i}");
        let name = format!("guess_{i}");
        let status = login_claiming(&app, &claimed, &name, "not-the-password").await;
        assert_eq!(status, 401);
    }
    let status = login_claiming(&app, "10.0.1.1", ADMIN, ADMIN_PRESET_PASSWORD).await;
    assert_eq!(status, 429);
}

#[tokio::test]
async fn behind_a_trusted_proxy_the_limit_is_per_forwarded_address() {
    let mut app = TestApp::spawn().await;
    // The test's own connections stand in for the proxy's.
    // The proxy is named by its network, as in the compose stack.
    app.restart_behind("127.0.0.0/8".parse().unwrap()).await;

    for i in 0..20 {
        // What the client itself put in the header comes first and is
        // ignored: the proxy's entry is the last one.
        let claimed = format!("10.9.9.{i}, 10.0.0.1");
        let name = format!("guess_{i}");
        let status = login_claiming(&app, &claimed, &name, "not-the-password").await;
        assert_eq!(status, 401);
    }
    // That player is locked out...
    let status = login_claiming(&app, "10.0.0.1", ADMIN, ADMIN_PRESET_PASSWORD).await;
    assert_eq!(status, 429);
    // ...and another one, through the same proxy, is not.
    let status = login_claiming(&app, "10.0.0.2", ADMIN, ADMIN_PRESET_PASSWORD).await;
    assert_eq!(status, 200);
}
