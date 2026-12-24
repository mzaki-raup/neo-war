mod common;

use common::*;
use neowar_shared::protocol::Role;
use neowar_shared::rules::Command;

/// The backup and restore drill: the key check of M8.
#[tokio::test]
async fn a_game_backed_up_and_restored_into_a_clean_server_is_played_on() {
    let app = TestApp::spawn().await;
    let admin = app.admin().await;
    let (_, alice) = app.user(&admin, "alice", Role::Player).await;
    let merge = |from, to| Command::Merge { from, to };
    let saved = alice.send_command(&merge(1, 2)).await.unwrap();

    let restored = app.restored_copy().await;

    // What happens to the first server afterwards is not in the backup.
    alice.send_command(&merge(3, 4)).await.unwrap();

    // The account, its password and its island came across.
    let alice = restored.login("alice", PASSWORD).await;
    let state = alice.get_state().await.unwrap();
    assert_eq!(state.state, saved.state);
    assert_eq!(state.config_version, saved.config_version);

    // And the game goes on from there.
    let played = alice.send_command(&merge(3, 4)).await.unwrap();
    assert_eq!(played.state.units.len(), 14);
    assert_eq!(played.state.unit(4).unwrap().level, 2);
    let admin = restored.login(ADMIN, ADMIN_PASSWORD).await;
    restored.user(&admin, "bob", Role::Player).await;
}
