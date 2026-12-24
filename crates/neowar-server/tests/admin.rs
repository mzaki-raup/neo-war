mod common;

use common::*;
use neowar_shared::protocol::{CreateUserRequest, Role, UpdateUserRequest};

fn create(username: &str, password: &str) -> CreateUserRequest {
    CreateUserRequest {
        username: username.into(),
        password: password.into(),
        role: Role::Player,
    }
}

#[tokio::test]
async fn admin_creates_a_player_who_must_change_password_then_plays() {
    let app = TestApp::spawn().await;
    let admin = app.admin().await;

    let created = app.create_user(&admin, "Alice", Role::Player).await;
    assert_eq!(
        (created.username.as_str(), created.role),
        ("alice", Role::Player)
    );
    assert!(created.must_change_password && !created.disabled);

    let alice = app.login("alice", TEMP_PASSWORD).await;
    assert_api_error(alice.me().await, 403, "password_change_required");
    alice
        .change_password(TEMP_PASSWORD, PASSWORD)
        .await
        .unwrap();
    assert_eq!(alice.me().await.unwrap().id, created.id);
}

#[tokio::test]
async fn list_shows_every_user_in_creation_order() {
    let app = TestApp::spawn().await;
    let admin = app.admin().await;
    app.create_user(&admin, "alice", Role::Player).await;
    app.create_user(&admin, "bob", Role::Admin).await;

    let users = admin.list_users().await.unwrap();
    let summary: Vec<_> = users
        .iter()
        .map(|user| (user.username.as_str(), user.role))
        .collect();
    assert_eq!(
        summary,
        [
            (ADMIN, Role::Admin),
            ("alice", Role::Player),
            ("bob", Role::Admin)
        ]
    );
}

#[tokio::test]
async fn create_rejects_bad_input() {
    let app = TestApp::spawn().await;
    let admin = app.admin().await;
    assert_api_error(
        admin.create_user(&create("al", TEMP_PASSWORD)).await,
        400,
        "invalid_username",
    );
    assert_api_error(
        admin.create_user(&create("has space", TEMP_PASSWORD)).await,
        400,
        "invalid_username",
    );
    assert_api_error(
        admin.create_user(&create("alice", "short")).await,
        400,
        "weak_password",
    );

    admin
        .create_user(&create("alice", TEMP_PASSWORD))
        .await
        .unwrap();
    assert_api_error(
        admin.create_user(&create("ALICE", TEMP_PASSWORD)).await,
        409,
        "username_taken",
    );
}

#[tokio::test]
async fn players_and_anonymous_callers_are_refused_on_every_admin_route() {
    let app = TestApp::spawn().await;
    let admin = app.admin().await;
    let (alice, alice_client) = app.user(&admin, "alice", Role::Player).await;
    let promote = UpdateUserRequest {
        role: Some(Role::Admin),
        ..Default::default()
    };

    assert_api_error(alice_client.list_users().await, 403, "forbidden");
    assert_api_error(
        alice_client
            .create_user(&create("mallory", TEMP_PASSWORD))
            .await,
        403,
        "forbidden",
    );
    assert_api_error(
        alice_client.update_user(alice.id, &promote).await,
        403,
        "forbidden",
    );

    assert_api_error(app.client.list_users().await, 401, "unauthorized");
    assert_api_error(
        app.client
            .create_user(&create("mallory", TEMP_PASSWORD))
            .await,
        401,
        "unauthorized",
    );
    assert_api_error(
        app.client.update_user(alice.id, &promote).await,
        401,
        "unauthorized",
    );
}

#[tokio::test]
async fn disabling_takes_effect_on_the_next_request_and_can_be_undone() {
    let app = TestApp::spawn().await;
    let admin = app.admin().await;
    let (alice, alice_client) = app.user(&admin, "alice", Role::Player).await;

    let disable = UpdateUserRequest {
        disabled: Some(true),
        ..Default::default()
    };
    assert!(
        admin
            .update_user(alice.id, &disable)
            .await
            .unwrap()
            .disabled
    );
    assert_api_error(alice_client.me().await, 401, "unauthorized");
    assert_api_error(
        app.client.login("alice", PASSWORD).await,
        403,
        "account_disabled",
    );

    let enable = UpdateUserRequest {
        disabled: Some(false),
        ..Default::default()
    };
    admin.update_user(alice.id, &enable).await.unwrap();
    alice_client.me().await.unwrap();
}

#[tokio::test]
async fn password_reset_ends_sessions_and_forces_a_change() {
    let app = TestApp::spawn().await;
    let admin = app.admin().await;
    let (alice, alice_client) = app.user(&admin, "alice", Role::Player).await;

    let reset = UpdateUserRequest {
        password: Some("reset-by-admin".into()),
        ..Default::default()
    };
    assert!(
        admin
            .update_user(alice.id, &reset)
            .await
            .unwrap()
            .must_change_password
    );

    assert_api_error(alice_client.me().await, 401, "unauthorized");
    assert_api_error(
        app.client.login("alice", PASSWORD).await,
        401,
        "invalid_credentials",
    );
    let alice_client = app.login("alice", "reset-by-admin").await;
    assert_api_error(alice_client.me().await, 403, "password_change_required");
}

#[tokio::test]
async fn role_change_applies_to_the_existing_session() {
    let app = TestApp::spawn().await;
    let admin = app.admin().await;
    let (alice, alice_client) = app.user(&admin, "alice", Role::Player).await;

    let promote = UpdateUserRequest {
        role: Some(Role::Admin),
        ..Default::default()
    };
    assert_eq!(
        admin.update_user(alice.id, &promote).await.unwrap().role,
        Role::Admin
    );
    alice_client.list_users().await.unwrap();
}

#[tokio::test]
async fn admins_cannot_disable_or_demote_themselves() {
    let app = TestApp::spawn().await;
    let admin = app.admin().await;
    let id = admin.me().await.unwrap().id;

    let disable = UpdateUserRequest {
        disabled: Some(true),
        ..Default::default()
    };
    let demote = UpdateUserRequest {
        role: Some(Role::Player),
        ..Default::default()
    };
    assert_api_error(
        admin.update_user(id, &disable).await,
        409,
        "cannot_modify_self",
    );
    assert_api_error(
        admin.update_user(id, &demote).await,
        409,
        "cannot_modify_self",
    );
}

#[tokio::test]
async fn updating_a_missing_user_is_not_found() {
    let app = TestApp::spawn().await;
    let admin = app.admin().await;
    assert_api_error(
        admin
            .update_user(999_999, &UpdateUserRequest::default())
            .await,
        404,
        "not_found",
    );
}

// --- Metrics -----------------------------------------------------------------

#[tokio::test]
async fn an_admin_reads_what_the_server_counts_and_a_player_may_not() {
    let app = TestApp::spawn().await;
    let admin = app.admin().await;
    let (alice_info, alice) = app.user(&admin, "alice", Role::Player).await;
    assert_api_error(alice.metrics().await, 403, "forbidden");

    let before = admin.metrics().await.unwrap();
    assert_eq!(before.started_at, start_time());
    assert_eq!((before.accounts, before.disabled_accounts), (2, 0));
    assert_eq!((before.connected, before.marches), (0, 0));
    assert_eq!((before.march_steps, before.march_failures), (0, 0));
    assert_eq!(before.server_errors, 0);

    // Three calls: the read above, one that works and one that is refused.
    admin.me().await.unwrap();
    app.client
        .login("alice", "a-wrong-password")
        .await
        .unwrap_err();
    let disable = UpdateUserRequest {
        disabled: Some(true),
        ..Default::default()
    };
    admin.update_user(alice_info.id, &disable).await.unwrap();
    let after = admin.metrics().await.unwrap();
    assert_eq!(after.requests, before.requests + 4);
    assert_eq!(after.client_errors, before.client_errors + 1);
    assert_eq!((after.accounts, after.disabled_accounts), (2, 1));
    // The health check is not counted.
    app.client.health().await.unwrap();
    assert_eq!(admin.metrics().await.unwrap().requests, after.requests + 1);
}
