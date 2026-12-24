mod common;

use chrono::Duration;
use common::*;
use neowar_net::Client;
use neowar_server::clock::Clock;
use neowar_server::world::run_due;
use neowar_shared::config::{Branch, BuildingKind, GameConfig};
use neowar_shared::protocol::{Role, SaveConfigRequest};
use neowar_shared::rules::Command;
use neowar_shared::state::{Building, PlayerState, Resources, Troop};
use neowar_shared::world::{Cell, Mission, ObjectKind, StartMarch};

/// A new player whose island has an HQ of level 1, as if they had built it
/// (marches need one), and whatever else `prepare` does to it.
async fn player(
    app: &TestApp,
    admin: &Client,
    name: &str,
    prepare: impl FnOnce(&mut PlayerState),
) -> (i64, Client) {
    let (info, client) = app.user(admin, name, Role::Player).await;
    let mut state = client.get_state().await.unwrap().state;
    state.buildings.push(Building {
        id: 0,
        kind: BuildingKind::Hq,
        level: 1,
        size: 2,
        x: 0,
        y: 3,
        busy_until: None,
        rising: 0,
    });
    state.next_building_id = 1;
    prepare(&mut state);
    let stored = serde_json::to_value(&state).unwrap();
    sqlx::query("UPDATE players SET state = $1 WHERE user_id = $2")
        .bind(stored)
        .bind(info.id)
        .execute(&app.db)
        .await
        .unwrap();
    (info.id, client)
}

/// Every unit on the island becomes one of `level`.
fn veterans(level: u8) -> impl FnOnce(&mut PlayerState) {
    move |state| {
        for unit in &mut state.units {
            unit.level = level;
        }
    }
}

/// A config in which new islands have no peace shield.
async fn no_peace_shield(admin: &Client) -> GameConfig {
    let mut config = walking_config();
    config.pvp.peace_shield_hours = 0;
    let request = SaveConfigRequest {
        base_version: 1,
        config: config.clone(),
    };
    admin.save_config(&request).await.unwrap();
    config
}

fn offset(from: Cell, x: i32, y: i32) -> Cell {
    Cell {
        x: from.x + x,
        y: from.y + y,
    }
}

/// Moves a player's island, replacing anything but an island on the cell.
async fn move_island(app: &TestApp, user: i64, cell: Cell) {
    sqlx::query("DELETE FROM world_objects WHERE x = $1 AND y = $2 AND kind <> 'island'")
        .bind(cell.x)
        .bind(cell.y)
        .execute(&app.db)
        .await
        .unwrap();
    for table in [
        "world_objects SET x = $1, y = $2 WHERE owner_id",
        "players SET world_x = $1, world_y = $2 WHERE user_id",
    ] {
        sqlx::query(sqlx::AssertSqlSafe(format!("UPDATE {table} = $3")))
            .bind(cell.x)
            .bind(cell.y)
            .bind(user)
            .execute(&app.db)
            .await
            .unwrap();
    }
}

async fn home(player: &Client) -> Cell {
    player.world_view().await.unwrap().home
}

/// An order to raid `target` with the first `count` idle units.
async fn raid(player: &Client, target: Cell, count: usize) -> StartMarch {
    let state = player.get_state().await.unwrap().state;
    let idle = state.units.iter().filter(|unit| unit.march.is_none());
    StartMarch {
        mission: Mission::Raid,
        target,
        units: idle.take(count).map(|unit| unit.id).collect(),
        hero: None,
    }
}

async fn state(player: &Client) -> PlayerState {
    player.get_state().await.unwrap().state
}

fn riches() -> Resources {
    Resources {
        gold: 10_000,
        food: 5_000,
        oil: 1_000,
        gems: 30,
        ..Resources::default()
    }
}

fn basics(gold: u64, food: u64, oil: u64) -> Resources {
    Resources {
        gold,
        food,
        oil,
        ..Resources::default()
    }
}

/// The shield another player's island shows on `viewer`'s map.
async fn shield_seen(viewer: &Client, owner: &str) -> Option<chrono::DateTime<chrono::Utc>> {
    let view = viewer.world_view().await.unwrap();
    let found = view.objects.iter().find_map(|object| match &object.kind {
        ObjectKind::Island {
            owner: name,
            shield_until,
            ..
        } if name == owner => Some(*shield_until),
        _ => None,
    });
    found.expect("the island is in sight")
}

// --- The exit check ----------------------------------------------------------

/// Two bots, each with an HQ, otherwise using only what a player can do:
/// one raids the other, is raided back, and every shield rule is met on
/// the way.
#[tokio::test]
async fn two_bots_raid_each_other_through_a_full_cycle() {
    let app = TestApp::spawn_walking().await;
    let admin = app.admin().await;
    let config = walking_config();
    let start = app.clock.now();
    let hours = Duration::hours;
    let walk = Duration::seconds(300);

    // Bob is 47 hours older than Alice. He keeps six strong units in the
    // reserve, where they do not defend.
    let (bob_id, bob) = player(&app, &admin, "bob", |state| {
        for _ in 0..6 {
            state.reserve.push(Troop {
                id: state.next_unit_id,
                branch: Branch::Army,
                level: 8,
                special: false,
            });
            state.next_unit_id += 1;
        }
    })
    .await;
    admin.grant(bob_id, &riches()).await.unwrap();
    app.clock.advance(hours(47));
    let (alice_id, alice) = player(&app, &admin, "alice", veterans(5)).await;
    // Five cells apart: 300 seconds for an army, and in sight of each other.
    let bob_home = home(&bob).await;
    let alice_home = offset(bob_home, 3, 4);
    move_island(&app, alice_id, alice_home).await;
    let force = state(&alice).await.force_size(&config);

    // 1. The peace shield: a new island cannot be raided for 48 hours.
    assert_eq!(shield_seen(&alice, "bob").await, Some(start + hours(48)));
    let order = raid(&alice, bob_home, force).await;
    assert_api_error(alice.start_march(&order).await, 422, "target_shielded");
    // A refused raid costs the raider nothing, her own shield included.
    assert_eq!(state(&alice).await.shield_until, Some(start + hours(95)));

    // 2. It ends on time; and whoever raids gives up their own shield.
    app.clock.advance(hours(1));
    let sent = app.clock.now();
    let after = alice.start_march(&order).await.unwrap().state;
    assert_eq!(after.shield_until, None);
    assert_eq!(shield_seen(&bob, "alice").await, None);

    // 3. The raid lands while Bob is away. Everything idle defends and
    //    falls; a fifth of his gold, food and oil is taken; gems are not.
    app.clock.advance(walk - Duration::seconds(1));
    assert_eq!(run_due(&app.state).await.unwrap(), 0);
    app.clock.advance(Duration::seconds(1));
    assert_eq!(run_due(&app.state).await.unwrap(), 1);
    let report = alice.get_reports().await.unwrap().remove(0);
    let battle = report.battle;
    let sides = battle.raid.clone().expect("a raid");
    assert!(battle.report.attacker_won && !report.defended);
    assert_eq!(battle.report.replay(&config), battle.report);
    assert_eq!(
        (sides.attacker.as_str(), sides.defender.as_str()),
        ("alice", "bob")
    );
    assert_eq!(battle.loot, basics(2_000, 1_000, 200));
    assert_eq!(report.created_at, sent + walk);

    let raided = state(&bob).await;
    assert_eq!(raided.resources.gold, 8_000);
    assert_eq!(raided.resources.gems, 30);
    assert!(raided.units.is_empty());
    assert_eq!(raided.unread_raids, 1);
    let told = bob.get_reports().await.unwrap().remove(0);
    assert!(told.defended);
    assert_eq!(told.battle, battle);

    // 4. After a defeat the island is shielded for eight hours.
    assert_eq!(raided.shield_until, Some(sent + walk + hours(8)));
    let again = raid(&alice, bob_home, 1).await;
    assert_api_error(alice.start_march(&again).await, 422, "target_shielded");

    // The loot is Alice's when her march is home.
    assert_eq!(state(&alice).await.resources, Resources::default());
    app.clock.advance(walk);
    assert_eq!(run_due(&app.state).await.unwrap(), 1);
    assert_eq!(state(&alice).await.resources, battle.loot);

    // 5. Bob reads the report, fields his reserve and raids back. Alice
    //    gave up her shield, so he can; and his own shield ends with it.
    bob.send_command(&Command::ReadReports).await.unwrap();
    for (index, troop) in raided.reserve.iter().enumerate() {
        let place = Command::PlaceFromReserve {
            unit: troop.id,
            x: 4 + index as u8,
            y: 8,
        };
        bob.send_command(&place).await.unwrap();
    }
    assert!(state(&bob).await.shielded(app.clock.now()));
    let back = raid(&bob, alice_home, 6).await;
    let returned = app.clock.now();
    let after = bob.start_march(&back).await.unwrap().state;
    assert_eq!((after.shield_until, after.unread_raids), (None, 0));

    app.clock.advance(walk);
    assert_eq!(run_due(&app.state).await.unwrap(), 1);
    let revenge = bob.get_reports().await.unwrap().remove(0).battle;
    assert!(revenge.report.attacker_won);
    assert_eq!(revenge.loot, basics(400, 200, 40));
    let alice_now = state(&alice).await;
    assert_eq!(alice_now.unread_raids, 1);
    assert_eq!(alice_now.shield_until, Some(returned + walk + hours(8)));
    app.clock.advance(walk);
    assert_eq!(run_due(&app.state).await.unwrap(), 1);

    // Nothing was created or lost on the way.
    let (a, b) = (state(&alice).await.resources, state(&bob).await.resources);
    assert_eq!((a.gold, b.gold), (1_600, 8_400));
    assert_eq!(a.gold + b.gold, 10_000);
    assert_eq!(a.food + b.food, 5_000);
    assert_eq!(a.oil + b.oil, 1_000);

    // 6. The post-defeat shield ends too, and the cycle can start again.
    let third = raid(&bob, alice_home, 6).await;
    assert_api_error(bob.start_march(&third).await, 422, "target_shielded");
    app.clock.advance(hours(8));
    bob.start_march(&third).await.unwrap();

    let elapsed = app.clock.now() - start;
    println!(
        "M7 exit: two raids in {} simulated hours; alice took {} gold and lost {} back; \
         bob lost {} units defending, alice {}",
        elapsed.num_hours(),
        battle.loot.gold,
        revenge.loot.gold,
        sides.defender_wounded + sides.defender_dead,
        revenge
            .raid
            .map_or(0, |raid| raid.defender_wounded + raid.defender_dead),
    );
}

// --- Concurrency -------------------------------------------------------------

#[tokio::test]
async fn two_raids_arriving_together_fight_once_and_lose_nothing() {
    let app = TestApp::spawn_walking().await;
    let admin = app.admin().await;
    no_peace_shield(&admin).await;
    // Bob's id lies between the raiders': both lock orders are used.
    let (alice_id, alice) = player(&app, &admin, "alice", veterans(5)).await;
    let (bob_id, bob) = player(&app, &admin, "bob", |_| {}).await;
    let (carol_id, carol) = player(&app, &admin, "carol", veterans(5)).await;
    admin.grant(bob_id, &riches()).await.unwrap();
    let bob_home = home(&bob).await;
    move_island(&app, alice_id, offset(bob_home, 3, 4)).await;
    move_island(&app, carol_id, offset(bob_home, -3, -4)).await;

    for raider in [&alice, &carol] {
        let order = raid(raider, bob_home, 8).await;
        raider.start_march(&order).await.unwrap();
    }
    app.clock.advance(Duration::seconds(300));
    let (first, second) = tokio::join!(run_due(&app.state), run_due(&app.state));
    assert_eq!(first.unwrap() + second.unwrap(), 2);

    // One of them fought; the other found a shield and turned home.
    let fights: i64 = sqlx::query_scalar("SELECT count(*) FROM battle_reports")
        .fetch_one(&app.db)
        .await
        .unwrap();
    assert_eq!(fights, 1);
    let raided = state(&bob).await;
    assert_eq!(raided.resources.gold, 8_000);
    assert_eq!(raided.unread_raids, 1);
    assert!(raided.shielded(app.clock.now()));
    assert_eq!(bob.get_reports().await.unwrap().len(), 1);

    app.clock.advance(Duration::seconds(300));
    assert_eq!(run_due(&app.state).await.unwrap(), 2);
    let (a, c) = (state(&alice).await, state(&carol).await);
    assert!(a.marches.is_empty() && c.marches.is_empty());
    let mut taken = [a.resources.gold, c.resources.gold];
    taken.sort();
    assert_eq!(taken, [0, 2_000]);
    let reports =
        alice.get_reports().await.unwrap().len() + carol.get_reports().await.unwrap().len();
    assert_eq!(reports, 1);
}

// --- Refusals and a lost raid ------------------------------------------------

#[tokio::test]
async fn a_raid_needs_another_players_unshielded_island_in_sight() {
    let app = TestApp::spawn_walking().await;
    let admin = app.admin().await;
    let (_, alice) = player(&app, &admin, "alice", |_| {}).await;
    let (bob_id, bob) = player(&app, &admin, "bob", |_| {}).await;
    let (carol_id, _) = player(&app, &admin, "carol", |_| {}).await;
    admin.grant(bob_id, &riches()).await.unwrap();
    let alice_home = home(&alice).await;
    let bob_home = offset(alice_home, 0, 2);
    move_island(&app, bob_id, bob_home).await;
    // Carol lives in Alice's fog.
    let far = Cell {
        x: (alice_home.x + 128) % 256,
        y: alice_home.y,
    };
    move_island(&app, carol_id, far).await;
    let camp = offset(alice_home, 1, 0);
    move_island(&app, -1, camp).await;
    sqlx::query("INSERT INTO world_objects (kind, x, y, level) VALUES ('pirates', $1, $2, 1)")
        .bind(camp.x)
        .bind(camp.y)
        .execute(&app.db)
        .await
        .unwrap();

    let order = |mission, target| StartMarch {
        mission,
        target,
        units: vec![1, 2],
        hero: None,
    };
    for (mission, target) in [
        (Mission::Raid, alice_home),
        (Mission::Raid, far),
        (Mission::Raid, camp),
        (Mission::AttackPirates, bob_home),
        (Mission::Gather, bob_home),
    ] {
        assert_api_error(
            alice.start_march(&order(mission, target)).await,
            422,
            "no_target",
        );
    }
    let shielded = order(Mission::Raid, bob_home);
    assert_api_error(alice.start_march(&shielded).await, 422, "target_shielded");
    assert!(state(&alice).await.marches.is_empty());

    // Two fresh units against sixteen: the raid is lost to the last unit,
    // nothing is taken, and the defender gets no shield from winning.
    app.clock.advance(Duration::hours(48));
    alice.start_march(&shielded).await.unwrap();
    app.clock.advance(Duration::seconds(120));
    assert_eq!(run_due(&app.state).await.unwrap(), 1);
    let lost = alice.get_reports().await.unwrap().remove(0).battle;
    assert!(!lost.report.attacker_won);
    assert_eq!(
        (lost.wounded + lost.dead, lost.loot),
        (2, Resources::default())
    );
    let raider = state(&alice).await;
    assert!(raider.marches.is_empty());
    assert_eq!(raider.units.len(), 14);
    assert!(alice.world_view().await.unwrap().marches.is_empty());
    let defender = state(&bob).await;
    assert_eq!(defender.resources, riches());
    assert_eq!(defender.unread_raids, 1);
    assert!(!defender.shielded(app.clock.now()));
    assert_eq!(run_due(&app.state).await.unwrap(), 0);
}

// --- Offline defence ---------------------------------------------------------

#[tokio::test]
async fn a_player_raided_while_logged_out_finds_the_report_at_the_next_login() {
    let app = TestApp::spawn_walking().await;
    let admin = app.admin().await;
    no_peace_shield(&admin).await;
    let (alice_id, alice) = player(&app, &admin, "alice", veterans(5)).await;
    let (bob_id, bob) = player(&app, &admin, "bob", |_| {}).await;
    let (_, carol) = player(&app, &admin, "carol", |_| {}).await;
    admin.grant(bob_id, &riches()).await.unwrap();
    let bob_home = home(&bob).await;
    move_island(&app, alice_id, offset(bob_home, 0, 1)).await;

    bob.logout().await.unwrap();
    let order = raid(&alice, bob_home, 8).await;
    alice.start_march(&order).await.unwrap();
    app.clock.advance(Duration::seconds(60));
    assert_eq!(run_due(&app.state).await.unwrap(), 1);
    assert_api_error(bob.get_state().await, 401, "unauthorized");

    // Days later he is back: the island was defended without him.
    app.clock.advance(Duration::days(3));
    let bob = app.login("bob", PASSWORD).await;
    let found = state(&bob).await;
    assert_eq!(found.unread_raids, 1);
    assert_eq!(found.resources.gold, 8_000);
    assert!(found.units.is_empty());
    let reports = bob.get_reports().await.unwrap();
    assert_eq!(reports.len(), 1);
    let sides = reports[0].battle.raid.clone().unwrap();
    assert!(reports[0].defended);
    assert_eq!(sides.attacker, "alice");
    assert_eq!(sides.defender_wounded + sides.defender_dead, 16);
    assert_eq!(found.wounded.len() as u32, sides.defender_wounded);

    let read = bob.send_command(&Command::ReadReports).await.unwrap();
    assert_eq!(read.state.unread_raids, 0);
    // A report is for the two who fought, nobody else.
    assert!(carol.get_reports().await.unwrap().is_empty());
}
