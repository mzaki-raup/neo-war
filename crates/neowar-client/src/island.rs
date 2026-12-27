//! The island screen: the grid with its units, buildings and bandit camps,
//! camera pan and zoom, drag and drop to merge or move, and the panels for
//! attacking, building, training, the reserve and the wounded. The client only previews with the shared
//! rules; the server decides.

use std::sync::Mutex;
use std::sync::mpsc::Receiver;

use bevy::asset::RenderAssetUsages;
use bevy::input::mouse::AccumulatedMouseScroll;
use bevy::mesh::PrimitiveTopology;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use bevy_egui::egui;
use chrono::{DateTime, Utc};
use neowar_net::Error;
use neowar_shared::combat::Bonuses;
use neowar_shared::config::{Branch, BuildingKind, Cost, GameConfig, Stack, TechEffect, TechNode};
use neowar_shared::protocol::{ConfigResponse, StateResponse};
use neowar_shared::rules::{self, Battle, Command, RuleError};
use neowar_shared::state::{Building, BuildingId, PlayerState, UnitId};

use crate::art::{Art, ICON, Picture, label, named};
use crate::iso;
use crate::{Screen, Session};

pub struct IslandPlugin;

impl Plugin for IslandPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Island>()
            .init_resource::<ViewDrag>()
            .add_systems(
                Update,
                (
                    follow_session,
                    receive,
                    move_camera,
                    pointer,
                    redraw,
                    play_effects,
                    count_down,
                    walk,
                    glide,
                    draw_grid,
                )
                    .chain(),
            );
    }
}

/// What a finished background call hands back.
enum Loaded {
    Island(Result<Box<(ConfigResponse, StateResponse)>, Error>),
    State(Result<Box<StateResponse>, Error>),
}

/// How long to wait before asking the server again about a timer that
/// should have run out, in seconds.
const TIMER_RETRY_SECONDS: f64 = 2.0;

/// How long the units sent against a bandit camp take to walk there, and
/// back, in seconds. For the eye only: the server decides the fight at once.
const WALK_SECONDS: f64 = 0.8;

/// Units on their way to a bandit camp or back from it.
struct Walk {
    units: Vec<UnitId>,
    camp: (u8, u8),
    /// This program's clock when this leg began.
    started: f64,
    /// The server's answer, kept until the units arrive.
    held: Option<Box<StateResponse>>,
    /// The fight is over and the survivors are walking home.
    back: bool,
}

/// How long a dropped unit takes to settle on its tile, in seconds.
const GLIDE_SECONDS: f64 = 0.2;

/// A unit dropped on a tile, sliding from where it was let go.
struct Glide {
    unit: UnitId,
    from: Vec2,
    to: Vec2,
    started: f64,
    /// The server's answer, kept until the unit is there.
    held: Option<Box<StateResponse>>,
}

/// How long the flash of a merge and the smoke of a fallen camp last, in
/// seconds.
const FLASH_SECONDS: f64 = 0.5;
const SMOKE_SECONDS: f64 = 1.1;

/// Something waiting for the player to click the tile it goes on.
#[derive(Clone, Copy, PartialEq)]
enum Placing {
    Reserve(UnitId),
    Build(BuildingKind),
    Move(BuildingId),
}

impl Placing {
    fn command(self, x: u8, y: u8) -> Command {
        match self {
            Placing::Reserve(unit) => Command::PlaceFromReserve { unit, x, y },
            Placing::Build(kind) => Command::Build { kind, x, y },
            Placing::Move(building) => Command::MoveBuilding { building, x, y },
        }
    }

    /// Side of the square of tiles it will cover.
    fn size(self, state: &PlayerState, config: &GameConfig) -> u8 {
        match self {
            Placing::Reserve(_) => 1,
            Placing::Build(kind) => config.buildings.spec(kind).size,
            Placing::Move(id) => state.building(id).map_or(1, |building| building.size),
        }
    }
}

/// The left button went down on open ground, on the island or on the map:
/// until it is let go, moving the mouse moves the view.
#[derive(Resource, Default)]
pub(crate) struct ViewDrag(pub(crate) bool);

/// The strips of the rail down the left of the screen.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Rail {
    Status,
    Research,
    Stronghold,
    Reports,
}

#[derive(Resource, Default)]
pub struct Island {
    /// The Status panel was shut, by a click on its strip or on the ground.
    pub status_shut: bool,
    /// The strip the pointer is looking at, and the panel shown now: that
    /// one, or else the one a click keeps open.
    pub peek: Option<Rail>,
    pub shows: Option<Rail>,
    /// Where the rail's panel goes, and where it was drawn this frame.
    pub panel_at: egui::Vec2,
    pub panel_rect: Option<egui::Rect>,
    /// What the session could not do, for a toast.
    pub trouble: Option<String>,
    /// What happened lately, and what is wrong now.
    toasts: crate::toast::Toasts,
    /// How tall the level and resources along the top of the screen are.
    pub hud_height: f32,
    pub(crate) config: Option<GameConfig>,
    config_version: i32,
    pub(crate) state: Option<PlayerState>,
    /// The server's clock when the state arrived, and this program's clock
    /// (seconds since start) at that moment.
    server_time: DateTime<Utc>,
    synced_at: f64,
    /// This program's clock now, updated every frame.
    pub(crate) clock: f64,
    /// When the state was last fetched because a timer ran out.
    timer_fetch_at: f64,

    /// The call in flight, if any. No new action starts until it answers.
    pending: Option<Mutex<Receiver<Loaded>>>,
    /// A command the panels asked for, sent as soon as nothing is in flight.
    outbox: Option<Command>,
    /// Config or state must be fetched again.
    pub(crate) reload: bool,
    /// The state changed on the server (a march came home): fetch it again.
    pub(crate) refetch: bool,
    /// The world map is on the screen instead of the island.
    pub(crate) show_world: bool,
    /// The first load failed; wait for the player to ask again.
    pub load_failed: bool,
    /// The server could not be reached when last checked.
    was_offline: bool,

    /// The units walking to or from a bandit camp.
    walk: Option<Walk>,
    /// The unit sliding onto the tile it was dropped on.
    glide: Option<Glide>,
    /// The unit being dragged.
    drag: Option<UnitId>,
    /// The building being dragged, and which of its tiles is held.
    drag_building: Option<(BuildingId, u8, u8)>,
    placing: Option<Placing>,
    /// The building whose panel is open, and the level picked for training.
    selected: Option<BuildingId>,
    train_level: u8,
    /// The research window is open.
    pub show_tech: bool,
    /// The stronghold window is open.
    pub show_stronghold: bool,
    /// The camp whose attack panel is open, and the units picked for it.
    target: Option<usize>,
    picked: Vec<UnitId>,
    /// The last fight, shown until dismissed, and whether the player was
    /// the defender in it (a raid on their island).
    pub(crate) battle: Option<Battle>,
    pub(crate) battle_defended: bool,

    /// The sprites no longer match `state`.
    pub(crate) stale: bool,
    /// The last refusal or error, shown on the screen.
    pub message: Option<String>,
    /// What is under the cursor.
    hover: Option<String>,
    /// What just happened on which tile, to be shown there for a moment.
    effects: Vec<(Picture, (u8, u8))>,
    /// Where on the world map a pirate camp was just beaten.
    pub(crate) map_smoke: Vec<Vec2>,
    /// Set before each frame: the pointer is busy with a window, not the island.
    pub pointer_over_ui: bool,
}

impl Island {
    pub(crate) fn loaded(&self) -> Option<(&PlayerState, &GameConfig)> {
        Some((self.state.as_ref()?, self.config.as_ref()?))
    }

    /// The server's time now, as well as this program can tell.
    pub(crate) fn now(&self) -> DateTime<Utc> {
        let elapsed = ((self.clock - self.synced_at) * 1000.0) as i64;
        self.server_time + chrono::Duration::milliseconds(elapsed)
    }

    pub(crate) fn accept(&mut self, response: StateResponse) {
        if response.config_version != self.config_version {
            self.reload = true;
        }
        self.server_time = response.server_time;
        self.synced_at = self.clock;
        if let Some(battle) = response.battle {
            let won = battle.report.attacker_won;
            self.announce(if won { "Battle won" } else { "Battle lost" }.to_owned());
            self.battle = Some(battle);
            self.battle_defended = false;
            self.target = None;
            self.selected = None;
        }
        // Forget picks that no longer exist.
        let state = response.state;
        self.tell_what_finished(&state, response.server_time);
        if let Some(old) = &self.state {
            self.effects.extend(effects(old, &state));
        }
        self.picked.retain(|id| state.unit(*id).is_some());
        self.state = Some(state);
        self.stale = true;
    }

    /// Says on the status strip what the island finished since the last
    /// state: every answer is settled by the server, so whatever was due by
    /// its time and is gone now is done.
    fn tell_what_finished(&mut self, new: &PlayerState, at: DateTime<Utc>) {
        let Some((old, config)) = self.state.as_ref().zip(self.config.as_ref()) else {
            return;
        };
        let mut told = Vec::new();
        let trained: Vec<_> = old
            .training
            .iter()
            .filter(|job| job.done_at <= at)
            .collect();
        match trained.as_slice() {
            [] => {}
            [job] => {
                let name = describe(config, job.troop.branch, job.troop.level);
                told.push(format!("Training completed: {name}"));
            }
            jobs => told.push(format!("Training completed: {} units", jobs.len())),
        }
        if let Some(research) = old
            .research
            .as_ref()
            .filter(|research| research.done_at <= at)
        {
            let node = config.tech.node(&research.node);
            let name = node.map_or("?", |node| node.name.as_str());
            told.push(format!("Research completed: {name}"));
        }
        let home = old.marches.iter().filter(|id| !new.marches.contains(id));
        match home.count() {
            0 => {}
            1 => told.push("A march came home".to_owned()),
            marches => told.push(format!("{marches} marches came home")),
        }
        for text in told {
            self.announce(text);
        }
    }

    /// Shows a toast for a while.
    pub(crate) fn announce(&mut self, text: String) {
        self.toasts.push(text, self.clock);
    }

    /// Checks a command with the shared rules and queues it if it would be
    /// accepted. An invalid command sends nothing and shows why.
    pub(crate) fn request(&mut self, command: Command) {
        let Some((state, config)) = self.loaded() else {
            return;
        };
        match rules::check(state, config, &command, self.now()) {
            Ok(()) => {
                self.message = None;
                self.outbox = Some(command);
            }
            Err(refusal) => self.message = Some(refusal.to_string()),
        }
    }
}

#[derive(Component)]
struct UnitSprite(UnitId);

#[derive(Component)]
struct BuildingSprite(BuildingId);

/// Anything drawn for the island; rebuilt when the state changes.
#[derive(Component)]
struct IslandSprite;

/// A flash or smoke.
#[derive(Component)]
struct Effect {
    /// This program's clock when it began.
    started: f64,
    /// It is on the world map, not on the island.
    on_map: bool,
}

/// What is worth showing of the change from one state to the next: a flash
/// where a unit gained a level by a merge, smoke where a camp fell.
fn effects(old: &PlayerState, new: &PlayerState) -> Vec<(Picture, (u8, u8))> {
    let merged = new.units.iter().filter(|unit| {
        let before = old.unit(unit.id);
        before.is_some_and(|before| before.level < unit.level)
    });
    let fallen = new.camps.iter().filter(|camp| {
        let before = old.camp_at(camp.x, camp.y);
        camp.respawn_at.is_some() && before.is_some_and(|(_, camp)| camp.respawn_at.is_none())
    });
    merged
        .map(|unit| (Picture::Flash, (unit.x, unit.y)))
        .chain(fallen.map(|camp| (Picture::Smoke, (camp.x, camp.y))))
        .collect()
}

/// Loads the island when the player reaches the signed-in screen, keeps it
/// current, sends queued commands, and drops it all when they leave.
fn follow_session(session: Res<Session>, mut island: ResMut<Island>, time: Res<Time<Real>>) {
    // The real clock: game time falls behind when frames are throttled.
    island.clock = time.elapsed_secs_f64();
    if !matches!(session.screen, Screen::Home) {
        if island.state.is_some() || island.pending.is_some() || island.load_failed {
            *island = Island {
                stale: true,
                ..default()
            };
        }
        return;
    }
    if session.offline {
        island.was_offline = true;
    } else if island.was_offline {
        // Back: whatever happened meanwhile is fetched, and a first load
        // that failed is tried again.
        island.was_offline = false;
        island.load_failed = false;
        island.message = None;
        island.refetch = true;
    }
    // Nothing is sent while units are on their way to a fight, or a unit is
    // still sliding onto its tile: the last answer is not shown yet.
    let walking_out = island.walk.as_ref().is_some_and(|walk| !walk.back);
    let held = island
        .glide
        .as_ref()
        .is_some_and(|glide| glide.held.is_some());
    if island.pending.is_some() || island.load_failed || walking_out || held {
        return;
    }
    let client = session.client.clone();
    if island.state.is_none() || island.reload {
        island.reload = false;
        island.pending = Some(Mutex::new(neowar_net::spawn(async move {
            let config = match client.get_config().await {
                Ok(config) => config,
                Err(error) => return Loaded::Island(Err(error)),
            };
            Loaded::Island(
                client
                    .get_state()
                    .await
                    .map(|state| Box::new((config, state))),
            )
        })));
    } else if let Some(command) = island.outbox.take() {
        if let Command::AttackBandits { camp, units } = &command
            && let Some(camp) = island.state.as_ref().and_then(|s| s.camps.get(*camp))
        {
            island.walk = Some(Walk {
                units: units.clone(),
                camp: (camp.x, camp.y),
                started: island.clock,
                held: None,
                back: false,
            });
        }
        island.pending = Some(Mutex::new(neowar_net::spawn(async move {
            Loaded::State(client.send_command(&command).await.map(Box::new))
        })));
    } else if island.refetch {
        island.refetch = false;
        island.pending = Some(Mutex::new(neowar_net::spawn(async move {
            Loaded::State(client.get_state().await.map(Box::new))
        })));
    } else if island
        .state
        .as_ref()
        .and_then(PlayerState::next_timer)
        .is_some_and(|due| due <= island.now())
        && island.clock - island.timer_fetch_at > TIMER_RETRY_SECONDS
    {
        // A camp is back or a unit is healed: the server settles it on fetch.
        island.timer_fetch_at = island.clock;
        island.pending = Some(Mutex::new(neowar_net::spawn(async move {
            Loaded::State(client.get_state().await.map(Box::new))
        })));
    }
}

fn receive(mut island: ResMut<Island>) {
    let Some(loaded) = island
        .pending
        .as_ref()
        .and_then(|pending| pending.lock().unwrap().try_recv().ok())
    else {
        return;
    };
    let island = &mut *island;
    island.pending = None;
    island.stale = true;
    match loaded {
        Loaded::Island(Ok(loaded)) => {
            let (config, response) = *loaded;
            island.config = Some(config.config);
            island.config_version = config.version;
            island.accept(response);
        }
        Loaded::State(Ok(response)) => match (&mut island.walk, &mut island.glide) {
            // Shown when the units get there.
            (Some(walk), _) if !walk.back => walk.held = Some(response),
            (_, Some(glide)) => glide.held = Some(response),
            _ => island.accept(*response),
        },
        Loaded::Island(Err(error)) => {
            island.load_failed = true;
            island.message = Some(error.to_string());
        }
        Loaded::State(Err(error)) => {
            island.walk = None;
            island.glide = None;
            island.message = Some(error.to_string());
        }
    }
}

/// The countdown on a beaten camp, and when it runs out.
#[derive(Component)]
struct CampReturn(DateTime<Utc>);

/// Every frame: keeps the countdowns on beaten camps and on units in
/// training running.
fn count_down(island: Res<Island>, mut labels: Query<(&CampReturn, &mut Text2d)>) {
    let now = island.now();
    for (camp, mut label) in &mut labels {
        let left = countdown(camp.0, now);
        if label.0 != left {
            label.0 = left;
        }
    }
}

/// Every frame: slides a dropped unit onto its tile, then shows what the
/// server made of the move or the merge.
fn glide(mut island: ResMut<Island>, mut sprites: Query<(&UnitSprite, &mut Transform)>) {
    let island = &mut *island;
    let Some(glide) = &mut island.glide else {
        return;
    };
    let done = ((island.clock - glide.started) / GLIDE_SECONDS).min(1.0) as f32;
    for (sprite, mut transform) in &mut sprites {
        if sprite.0 == glide.unit {
            transform.translation = glide.from.lerp(glide.to, done).extend(100.0);
        }
    }
    // It stays there until the answer has come.
    if done < 1.0 || island.pending.is_some() {
        return;
    }
    let held = glide.held.take();
    island.glide = None;
    island.stale = true;
    if let Some(response) = held {
        island.accept(*response);
    }
}

/// Every frame: moves the units sent against a bandit camp towards it, shows
/// the fight when they arrive, and walks the survivors back to their tiles.
fn walk(
    mut island: ResMut<Island>,
    mut sprites: Query<(&UnitSprite, &mut Transform, &Picture, &mut Sprite)>,
) {
    let island = &mut *island;
    let Some(walk) = &mut island.walk else { return };
    let Some(state) = &island.state else { return };
    // With the world map up there is nothing to watch.
    let done = match island.show_world {
        true => 1.0,
        false => ((island.clock - walk.started) / WALK_SECONDS).min(1.0) as f32,
    };
    let size = state.grid_size;
    let camp = iso::tile_center(walk.camp.0, walk.camp.1, size);
    for (sprite, mut transform, picture, mut look) in &mut sprites {
        let Some(place) = walk.units.iter().position(|id| *id == sprite.0) else {
            continue;
        };
        let Some(unit) = state.unit(sprite.0) else {
            continue;
        };
        let home = iso::tile_center(unit.x, unit.y, size);
        // They gather around the camp, not on one spot.
        let spread = Vec2::new((place % 4) as f32 - 1.5, (place / 4) as f32 + 1.0);
        let there = camp + spread * Vec2::new(16.0, -12.0);
        let (from, to) = if walk.back {
            (there, home)
        } else {
            (home, there)
        };
        transform.translation = from.lerp(to, done).extend(90.0 + place as f32 * 0.01);
        picture.face(&mut look, to - from);
    }
    if done < 1.0 {
        return;
    }
    if walk.back {
        island.walk = None;
        island.stale = true;
    } else if let Some(response) = walk.held.take() {
        walk.back = true;
        walk.started = island.clock;
        island.accept(*response);
    }
}

/// Dragging open ground moves the view, with any button; the wheel zooms.
fn move_camera(
    island: Res<Island>,
    mut drag: ResMut<ViewDrag>,
    buttons: Res<ButtonInput<MouseButton>>,
    scroll: Res<AccumulatedMouseScroll>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut pointer_was: Local<Option<Vec2>>,
    camera: Single<(&mut Transform, &mut Projection), With<Camera2d>>,
) {
    // How far the pointer went since the last frame, in the window: the
    // ground under it goes exactly as far. The mouse's own movement is in
    // another unit, and is not what the pointer did.
    let pointer = window.cursor_position();
    let moved = match (pointer, *pointer_was) {
        (Some(now), Some(before)) => now - before,
        _ => Vec2::ZERO,
    };
    *pointer_was = pointer;
    let (mut transform, mut projection) = camera.into_inner();
    let Projection::Orthographic(view) = &mut *projection else {
        return;
    };
    if island.state.is_none() {
        // Signed out: back to the default view for the sign-in screen.
        if transform.translation != Vec3::ZERO || view.scale != 1.0 {
            transform.translation = Vec3::ZERO;
            view.scale = 1.0;
        }
        return;
    }
    if !buttons.pressed(MouseButton::Left) {
        drag.0 = false;
    }
    if drag.0 {
        // Started on open ground: it goes on over a window as well.
        transform.translation.x -= moved.x * view.scale;
        transform.translation.y += moved.y * view.scale;
    }
    if island.pointer_over_ui {
        return;
    }
    if buttons.pressed(MouseButton::Right) || buttons.pressed(MouseButton::Middle) {
        transform.translation.x -= moved.x * view.scale;
        transform.translation.y += moved.y * view.scale;
    }
    if scroll.delta.y != 0.0 {
        let factor = if scroll.delta.y > 0.0 { 0.9 } else { 1.0 / 0.9 };
        view.scale = (view.scale * factor).clamp(0.4, 3.0);
    }
}

/// Where the cursor is in world coordinates, if it is over the window.
pub(crate) fn cursor_world(
    window: &Window,
    camera: &Camera,
    camera_transform: &GlobalTransform,
) -> Option<Vec2> {
    camera
        .viewport_to_world_2d(camera_transform, window.cursor_position()?)
        .ok()
}

pub(crate) fn describe(config: &GameConfig, branch: Branch, level: u8) -> String {
    format!("{} (Lv {level})", config.units.name(branch, level))
}

/// The strongest units on the grid that are not away on a march, as many
/// as one force may hold.
pub(crate) fn strongest(state: &PlayerState, config: &GameConfig) -> Vec<UnitId> {
    let idle = state.units.iter().filter(|unit| unit.march.is_none());
    let mut units: Vec<_> = idle.collect();
    units.sort_by_key(|unit| std::cmp::Reverse(unit.level));
    units.truncate(state.force_size(config));
    units.iter().map(|unit| unit.id).collect()
}

/// Mouse input on the grid: hover text, picking a camp, placing a reserve
/// unit, and drag and drop.
fn pointer(
    mut island: ResMut<Island>,
    mut view_drag: ResMut<ViewDrag>,
    buttons: Res<ButtonInput<MouseButton>>,
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<(&Camera, &GlobalTransform), With<Camera2d>>,
    mut sprites: Query<
        (&UnitSprite, &mut Transform, &Picture, &mut Sprite),
        Without<BuildingSprite>,
    >,
    mut building_sprites: Query<(&BuildingSprite, &mut Transform)>,
) {
    let island = &mut *island;
    if island.show_world {
        island.drag = None;
        island.drag_building = None;
        return;
    }
    let Some((state, config)) = island.state.as_ref().zip(island.config.as_ref()) else {
        return;
    };
    let cursor = cursor_world(&window, camera.0, camera.1);
    let tile = cursor.and_then(|cursor| iso::pick(cursor, state.grid_size));
    let unit_here = tile.and_then(|(x, y)| state.unit_at(x, y));
    let camp_here = tile.and_then(|(x, y)| state.camp_at(x, y));
    let building_here = tile.and_then(|(x, y)| state.building_at(x, y));
    island.hover = match (unit_here, camp_here) {
        _ if building_here.is_some() => building_here.map(|building| {
            let name = building.kind.name();
            let effect = building_effect(state, config, building);
            format!("{name} (Lv {}): click to open\n{effect}", building.level)
        }),
        (Some(unit), _) => {
            let elite = if unit.special { "Elite " } else { "" };
            let away = if unit.march.is_some() {
                ": away on a march"
            } else {
                ""
            };
            Some(elite.to_owned() + &describe(config, unit.branch, unit.level) + away)
        }
        (_, Some((_, camp))) if camp.respawn_at.is_none() => {
            Some(format!("Bandit camp (Lv {}): click to attack", camp.level))
        }
        (_, Some((_, camp))) => Some(format!(
            "Defeated camp: the bandits are back in {}",
            camp.respawn_at
                .map_or(String::new(), |back| countdown(back, island.now()))
        )),
        _ => tile.and_then(|(x, y)| state.training_at(x, y)).map(|job| {
            let name = describe(config, job.troop.branch, job.troop.level);
            let left = countdown(job.done_at, island.now());
            format!("{name} in training: ready in {left}")
        }),
    };

    let pressed = buttons.just_pressed(MouseButton::Left) && !island.pointer_over_ui;
    if pressed {
        // A click on the island closes whatever window is open; one on a
        // camp or a building opens that one below.
        island.selected = None;
        island.target = None;
        island.show_tech = false;
        island.show_stronghold = false;
        island.status_shut = true;
        island.battle = None;
    }
    if pressed && let Some(placing) = island.placing {
        // Something is waiting for its tile.
        island.placing = None;
        if let Some((x, y)) = tile {
            island.request(placing.command(x, y));
        }
        return;
    }
    if pressed && let Some((index, camp)) = camp_here {
        if camp.respawn_at.is_none() {
            island.picked = strongest(state, config);
            island.target = Some(index);
            island.selected = None;
            island.message = None;
        }
        return;
    }
    if pressed && let (Some(building), Some((x, y))) = (building_here, tile) {
        // Opened when released where it stands, moved when dropped elsewhere.
        island.drag_building = Some((building.id, x - building.x, y - building.y));
        island.message = None;
        return;
    }
    if let Some((id, dx, dy)) = island.drag_building {
        let Some(building) = state.building(id) else {
            island.drag_building = None;
            return;
        };
        // Where its corner would be, keeping the held tile under the cursor.
        let corner = tile.and_then(|(x, y)| x.checked_sub(dx).zip(y.checked_sub(dy)));
        let moved = corner.filter(|corner| *corner != (building.x, building.y));
        if buttons.pressed(MouseButton::Left) {
            let (x, y) = moved.unwrap_or((building.x, building.y));
            let middle = Vec2::new(f32::from(x), f32::from(y)) + f32::from(building.size) / 2.0;
            for (sprite, mut transform) in &mut building_sprites {
                if sprite.0 == id {
                    transform.translation = iso::to_world(middle, state.grid_size).extend(100.0);
                }
            }
            return;
        }
        island.drag_building = None;
        island.stale = true;
        match moved {
            Some((x, y)) if island.pending.is_none() => {
                island.request(Command::MoveBuilding { building: id, x, y });
            }
            Some(_) => {}
            None if corner.is_some() => {
                island.selected = Some(id);
                island.target = None;
                island.battle = None;
            }
            None => {}
        }
        return;
    }
    if pressed && let (Some(unit), None) = (unit_here, &island.pending) {
        island.drag = Some(unit.id);
        island.message = None;
    } else if pressed && unit_here.is_none() {
        // Nothing to pick up here: the view is what gets dragged.
        view_drag.0 = true;
    }

    let Some(dragged) = island.drag else { return };
    if buttons.pressed(MouseButton::Left) {
        // The dragged unit follows the cursor, drawn above everything else.
        // It looks away from the tile it was taken from.
        if let (Some(cursor), Some(unit)) = (cursor, state.unit(dragged)) {
            let away = cursor - iso::tile_center(unit.x, unit.y, state.grid_size);
            for (sprite, mut transform, picture, mut look) in &mut sprites {
                if sprite.0 == dragged {
                    transform.translation = cursor.extend(100.0);
                    if away.length() > iso::TILE_HEIGHT / 2.0 {
                        picture.face(&mut look, away);
                    }
                }
            }
        }
        return;
    }

    // Dropped.
    island.drag = None;
    island.stale = true;
    let Some((x, y)) = tile else { return };
    let command = match state.unit_at(x, y) {
        Some(target) if target.id == dragged => return,
        Some(target) => Command::MergeAll {
            from: dragged,
            to: target.id,
        },
        None => Command::Move {
            unit: dragged,
            x,
            y,
        },
    };
    let to = iso::tile_center(x, y, state.grid_size);
    island.request(command);
    // Accepted here: it slides from where it was let go onto the tile.
    if let (Some(from), Some(_)) = (cursor, &island.outbox) {
        island.glide = Some(Glide {
            unit: dragged,
            from,
            to,
            started: island.clock,
            held: None,
        });
    }
}

pub(crate) fn branch_color(branch: Branch) -> Color {
    match branch {
        Branch::Army => Color::srgb(0.25, 0.5, 0.25),
        Branch::Navy => Color::srgb(0.2, 0.35, 0.65),
        Branch::Air => Color::srgb(0.5, 0.5, 0.6),
    }
}

/// The colour of the plate under a unit's level.
pub(crate) fn plate_color(branch: Branch) -> Color {
    branch_color(branch).mix(&Color::BLACK, 0.45)
}

/// The land: a green square of tiles on a beach, seen from above, with the
/// two edges that face the viewer. One mesh, so no gaps show between tiles.
fn land(size: u8) -> Mesh {
    let (mut points, mut colors) = (Vec::new(), Vec::new());
    let mut quad = |corners: [Vec2; 4], color: Color| {
        for index in [0, 1, 2, 0, 2, 3] {
            points.push(corners[index].extend(0.0).to_array());
            colors.push(color.to_linear().to_f32_array());
        }
    };
    let at = |x: f32, y: f32| iso::to_world(Vec2::new(x, y), size);
    let (near, far) = (-0.6, f32::from(size) + 0.6);
    let down = Vec2::new(0.0, -10.0);
    let (left, front, right) = (at(near, far), at(far, far), at(far, near));
    quad(
        [left, front, front + down, left + down],
        Color::srgb(0.6, 0.5, 0.34),
    );
    quad(
        [front, right, right + down, front + down],
        Color::srgb(0.46, 0.38, 0.26),
    );
    quad(
        [at(near, near), right, front, left],
        Color::srgb(0.84, 0.76, 0.55),
    );
    for x in 0..size {
        for y in 0..size {
            let (x0, y0) = (f32::from(x), f32::from(y));
            let color = match (x + y) % 2 {
                0 => Color::srgb(0.478, 0.627, 0.361),
                _ => Color::srgb(0.502, 0.655, 0.38),
            };
            let (x1, y1) = (x0 + 1.0, y0 + 1.0);
            quad([at(x0, y0), at(x1, y0), at(x1, y1), at(x0, y1)], color);
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, points)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
}

/// Rebuilds the sprites from the state whenever it changed.
fn redraw(
    mut commands: Commands,
    mut island: ResMut<Island>,
    art: Res<Art>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
    sprites: Query<Entity, With<IslandSprite>>,
) {
    if !island.stale {
        return;
    }
    island.stale = false;
    for entity in &sprites {
        commands.entity(entity).despawn();
    }
    if island.show_world {
        return;
    }
    let Some(state) = &island.state else { return };
    let size = state.grid_size;
    // The land and its grid lines lie under everything that stands on it.
    commands.spawn((
        IslandSprite,
        Mesh2d(meshes.add(land(size))),
        MeshMaterial2d(materials.add(ColorMaterial::default())),
        Transform::from_xyz(0.0, 0.0, 0.1),
    ));
    let edge = f32::from(size);
    for index in 0..=size {
        let at = f32::from(index);
        for (from, to) in [
            (Vec2::new(at, 0.0), Vec2::new(at, edge)),
            (Vec2::new(0.0, at), Vec2::new(edge, at)),
        ] {
            let (from, to) = (iso::to_world(from, size), iso::to_world(to, size));
            let along = to - from;
            commands.spawn((
                IslandSprite,
                Sprite::from_color(
                    Color::srgb(0.42, 0.56, 0.32),
                    Vec2::new(along.length(), 1.0),
                ),
                Transform::from_translation(from.midpoint(to).extend(0.5))
                    .with_rotation(Quat::from_rotation_z(along.to_angle())),
            ));
        }
    }
    // Things nearer the viewer (larger x + y) are drawn on top.
    let place = |x: u8, y: u8| {
        let depth = 1.0 + f32::from(x) + f32::from(y);
        Transform::from_translation(iso::tile_center(x, y, size).extend(depth))
    };
    // How far below the middle of a tile its number is.
    const DOWN: f32 = 9.0;
    for unit in &state.units {
        // A unit away on a march keeps its tile, greyed out.
        let (tint, plate) = match unit.march {
            Some(_) => (
                Color::srgba(0.3, 0.32, 0.3, 0.6),
                Color::srgb(0.2, 0.2, 0.2),
            ),
            None => (Color::WHITE, plate_color(unit.branch)),
        };
        let text = match unit.special {
            true => format!("{}*", unit.level),
            false => unit.level.to_string(),
        };
        let mut sprite = commands.spawn((
            IslandSprite,
            UnitSprite(unit.id),
            art.sprite(Picture::unit(unit.branch, unit.level), tint),
            place(unit.x, unit.y),
            children![art.plate(text.len(), DOWN, plate), label(text, DOWN)],
        ));
        // Without it nothing on the picture moves: so it is for whatever is
        // away, wounded, in training or beaten.
        if unit.march.is_some() {
            sprite.remove::<Picture>();
        }
    }
    // A wounded unit keeps its tile, dark red, and cannot be picked up.
    for wounded in &state.wounded {
        let Some((x, y)) = wounded.tile else {
            continue;
        };
        let troop = &wounded.troop;
        let text = format!("{}+", troop.level);
        commands
            .spawn((
                IslandSprite,
                art.sprite(
                    Picture::unit(troop.branch, troop.level),
                    Color::srgb(1.0, 0.5, 0.45),
                ),
                place(x, y),
                children![
                    art.plate(text.len(), DOWN, Color::srgb(0.45, 0.1, 0.1)),
                    label(text, DOWN)
                ],
            ))
            .remove::<Picture>();
    }
    // A unit in training keeps its tile, faded, with the time it still needs.
    for job in &state.training {
        let Some((x, y)) = job.tile else {
            continue;
        };
        let text = countdown(job.done_at, island.now());
        commands
            .spawn((
                IslandSprite,
                art.sprite(
                    Picture::unit(job.troop.branch, job.troop.level),
                    Color::srgba(1.0, 1.0, 1.0, 0.45),
                ),
                place(x, y),
                children![
                    art.plate(text.len(), DOWN, plate_color(job.troop.branch)),
                    (label(text, DOWN), CampReturn(job.done_at))
                ],
            ))
            .remove::<Picture>();
    }
    for camp in &state.camps {
        let plate = Color::srgb(0.4, 0.1, 0.08);
        match camp.respawn_at {
            None => {
                let text = camp.level.to_string();
                commands.spawn((
                    IslandSprite,
                    art.sprite(Picture::Bandits, Color::WHITE),
                    place(camp.x, camp.y),
                    children![art.plate(text.len(), DOWN, plate), label(text, DOWN)],
                ));
            }
            // A beaten camp is a faded one that counts down to its return.
            Some(back) => {
                let text = countdown(back, island.now());
                commands
                    .spawn((
                        IslandSprite,
                        art.sprite(Picture::Bandits, Color::srgba(1.0, 1.0, 1.0, 0.3)),
                        place(camp.x, camp.y),
                        children![
                            art.plate(text.len(), DOWN, plate.with_alpha(0.6)),
                            (label(text, DOWN), CampReturn(back))
                        ],
                    ))
                    .remove::<Picture>();
            }
        }
    }
    for building in &state.buildings {
        let span = f32::from(building.size);
        let middle = Vec2::new(f32::from(building.x), f32::from(building.y)) + span / 2.0;
        let far = building.size - 1;
        let depth = place(building.x + far, building.y + far).translation.z;
        // One that is still being built is dark.
        let tint = match building.level {
            0 => Color::srgb(0.5, 0.5, 0.5),
            _ => Color::WHITE,
        };
        // On its front corner.
        let down = 16.0 * span - 7.0;
        let text = building.level.to_string();
        commands.spawn((
            IslandSprite,
            BuildingSprite(building.id),
            art.sprite(Picture::building(building.kind), tint),
            Transform::from_translation(iso::to_world(middle, size).extend(depth)),
            children![
                art.plate(text.len(), down, Color::srgb(0.42, 0.29, 0.08)),
                label(text, down)
            ],
        ));
    }
}

/// Every frame: starts the effects that are due, moves the running ones on,
/// and removes those that are over.
fn play_effects(
    mut commands: Commands,
    mut island: ResMut<Island>,
    art: Res<Art>,
    mut running: Query<(Entity, &Effect, &Picture, &mut Sprite, &mut Transform)>,
) {
    let on_tiles = std::mem::take(&mut island.effects);
    let on_map = std::mem::take(&mut island.map_smoke);
    let clock = island.clock;
    let due: Vec<_> = match (&island.state, island.show_world) {
        (Some(_), true) => on_map.iter().map(|at| (Picture::Smoke, *at)).collect(),
        (Some(state), false) => on_tiles
            .iter()
            .map(|(picture, (x, y))| (*picture, iso::tile_center(*x, *y, state.grid_size)))
            .collect(),
        (None, _) => Vec::new(),
    };
    for (picture, at) in due {
        // A flash is above the units and below their numbers; smoke is also
        // above the units that walked to the camp.
        let height = if picture == Picture::Flash {
            55.0
        } else {
            95.0
        };
        commands.spawn((
            Effect {
                started: clock,
                on_map: island.show_world,
            },
            art.sprite(picture, Color::NONE),
            Transform::from_translation(at.extend(height)),
        ));
    }
    for (entity, effect, picture, mut sprite, mut transform) in &mut running {
        let (lasts, from, to) = match picture {
            Picture::Flash => (FLASH_SECONDS, 0.4, 1.2),
            _ => (SMOKE_SECONDS, 0.6, 1.5),
        };
        let done = ((clock - effect.started) / lasts) as f32;
        if done >= 1.0 || effect.on_map != island.show_world {
            commands.entity(entity).despawn();
            continue;
        }
        transform.scale = Vec3::splat(from + (to - from) * done);
        sprite.color = Color::WHITE.with_alpha(1.0 - done * done);
    }
}

fn tile_outline(gizmos: &mut Gizmos, x: u8, y: u8, size: u8, color: Color) {
    area_outline(gizmos, x, y, 1, size, color);
}

/// Outlines the square of `span` tiles whose corner is (`x`, `y`).
fn area_outline(gizmos: &mut Gizmos, x: u8, y: u8, span: u8, size: u8, color: Color) {
    let (x, y) = (f32::from(x), f32::from(y));
    // Slightly inside the tiles so the outline does not hide the grid lines.
    let (near, far) = (0.08, f32::from(span) - 0.08);
    let corners = [(near, near), (far, near), (far, far), (near, far)]
        .map(|(dx, dy)| iso::to_world(Vec2::new(x + dx, y + dy), size));
    for index in 0..4 {
        gizmos.line_2d(corners[index], corners[(index + 1) % 4], color);
    }
}

/// Draws the outlines that guide the current action.
fn draw_grid(
    island: Res<Island>,
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<(&Camera, &GlobalTransform), With<Camera2d>>,
    mut gizmos: Gizmos,
) {
    if island.show_world {
        return;
    }
    let Some((state, config)) = island.loaded() else {
        return;
    };
    let size = state.grid_size;

    let valid = Color::srgb(0.4, 0.9, 0.4);
    let invalid = Color::srgb(0.9, 0.3, 0.3);
    let chosen = Color::srgb(0.95, 0.85, 0.3);
    let now = island.now();
    let tile = cursor_world(&window, camera.0, camera.1).and_then(|cursor| iso::pick(cursor, size));

    // The attack panel is open: show the target and the units picked for it.
    if let Some(camp) = island.target.and_then(|index| state.camps.get(index)) {
        tile_outline(&mut gizmos, camp.x, camp.y, size, invalid);
        for unit in island.picked.iter().filter_map(|id| state.unit(*id)) {
            tile_outline(&mut gizmos, unit.x, unit.y, size, chosen);
        }
    }
    // The open building panel's building.
    if let Some(building) = island.selected.and_then(|id| state.building(id)) {
        area_outline(
            &mut gizmos,
            building.x,
            building.y,
            building.size,
            size,
            chosen,
        );
    }
    // Something is being placed: show whether the tiles under the cursor will do.
    if let Some(placing) = island.placing
        && let Some((x, y)) = tile
    {
        let color = match rules::check(state, config, &placing.command(x, y), now) {
            Ok(()) => valid,
            Err(_) => invalid,
        };
        let span = placing.size(state, config);
        area_outline(&mut gizmos, x, y, span, size, color);
    }

    // A building is being dragged: show whether it fits where it would land.
    if let Some((id, dx, dy)) = island.drag_building
        && let Some(building) = state.building(id)
        && let Some((x, y)) = tile.and_then(|(x, y)| x.checked_sub(dx).zip(y.checked_sub(dy)))
        && (x, y) != (building.x, building.y)
    {
        let command = Command::MoveBuilding { building: id, x, y };
        let color = match rules::check(state, config, &command, now) {
            Ok(()) => valid,
            Err(_) => invalid,
        };
        area_outline(&mut gizmos, x, y, building.size, size, color);
    }

    let Some(dragged) = island.drag else { return };
    // Every unit the dragged one can merge into.
    for target in &state.units {
        let merge = Command::Merge {
            from: dragged,
            to: target.id,
        };
        if rules::check(state, config, &merge, now).is_ok() {
            tile_outline(&mut gizmos, target.x, target.y, size, valid);
        }
    }
    // The tile under the cursor.
    if let Some((x, y)) = tile {
        let command = match state.unit_at(x, y) {
            Some(target) if target.id == dragged => return,
            Some(target) => Command::Merge {
                from: dragged,
                to: target.id,
            },
            None => Command::Move {
                unit: dragged,
                x,
                y,
            },
        };
        let color = if rules::check(state, config, &command, now).is_ok() {
            valid
        } else {
            invalid
        };
        tile_outline(&mut gizmos, x, y, size, color);
    }
}

// --- Panels (drawn by the egui pass in `main.rs`) ------------------------------

/// A line of a window for every stack of a force that is not there yet.
pub(crate) fn force_lines(ui: &mut egui::Ui, config: &GameConfig, force: &[Stack]) {
    for stack in force {
        let picture = Picture::unit(stack.branch, stack.level);
        named(ui, picture, stack_line(config, stack, stack.count));
    }
}

fn stack_line(config: &GameConfig, stack: &Stack, alive: u32) -> String {
    format!(
        "{} × {}{}",
        alive,
        if stack.special { "Elite " } else { "" },
        describe(config, stack.branch, stack.level)
    )
}

/// A price in words, for example "150 gold, 40 oil, 2 build tools".
fn price(cost: &Cost, build_tools: u64) -> String {
    let parts = [
        (cost.gold, "gold"),
        (cost.food, "food"),
        (cost.oil, "oil"),
        (build_tools, "build tool(s)"),
    ];
    let parts: Vec<_> = parts
        .iter()
        .filter(|(amount, _)| *amount > 0)
        .map(|(amount, name)| format!("{amount} {name}"))
        .collect();
    if parts.is_empty() {
        "free".into()
    } else {
        parts.join(", ")
    }
}

fn branch_name(branch: Branch) -> &'static str {
    match branch {
        Branch::Army => "army",
        Branch::Navy => "navy",
        Branch::Air => "air force",
    }
}

fn percent(share: f64) -> String {
    format!("{:.0}%", share * 100.0)
}

/// What a building does at its current level, in a sentence.
fn building_effect(state: &PlayerState, config: &GameConfig, building: &Building) -> String {
    let kind = building.kind;
    let level = building.level;
    if let Some(branch) = Branch::ALL
        .into_iter()
        .find(|branch| BuildingKind::cap_of(*branch) == kind)
    {
        return format!(
            "Units of the {} can merge up to level {} and be trained up to level {}.",
            branch_name(branch),
            state.level_cap(config, branch),
            state.trainable_level(config, branch)
        );
    }
    if kind.trains().is_some() {
        return format!("Training places: {level}");
    }
    match kind {
        BuildingKind::Hq => format!(
            "Island {0}×{0} · {1} units in a force · other buildings up to level {2}",
            state.grid_size,
            state.force_size(config),
            state.hq_level()
        ),
        BuildingKind::Hospital | BuildingKind::RepairCenter => format!(
            "Holds {} wounded units of the {}; healing is {} faster.",
            config.healing.capacity(level),
            if kind == BuildingKind::Hospital {
                "army"
            } else {
                "navy and air force"
            },
            percent(config.healing.speed_per_level * f64::from(level))
        ),
        BuildingKind::TechCenter => format!("Allows upgrade research up to level {level}."),
        BuildingKind::CommandCenter => {
            format!("Heroes: {} of {level}.", state.heroes.len())
        }
        BuildingKind::CommunicationCenter => "Will widen your view of the world map.".to_owned(),
        BuildingKind::SpecialForceCenter => format!(
            "Turns army units up to level {} into special forces.",
            level.saturating_mul(config.special.levels_per_center_level)
        ),
        BuildingKind::Mint => format!(
            "Makes {} gold a second.",
            config.buildings.mint_gold_per_second * f64::from(level)
        ),
        _ => String::new(),
    }
}

/// What a tech node gives, in a few words.
fn tech_effect(node: &TechNode) -> String {
    match &node.effect {
        TechEffect::Unlock { buildings } => {
            let names: Vec<_> = buildings.iter().map(|kind| kind.name()).collect();
            format!("Unlocks {}", names.join(" and "))
        }
        TechEffect::Upgrade {
            branch,
            stat,
            per_level,
            ..
        } => format!(
            "+{} {} {} per level",
            percent(*per_level),
            branch_name(*branch),
            stat.name()
        ),
    }
}

/// The first place where a building of `size` could stand.
fn free_area(state: &PlayerState, size: u8) -> Option<(u8, u8)> {
    (0..state.grid_size)
        .flat_map(|y| (0..state.grid_size).map(move |x| (x, y)))
        .find(|(x, y)| state.area_free(*x, *y, size, None))
}

/// A longer wait, in hours and minutes once it is over an hour.
pub(crate) fn span(until: DateTime<Utc>, now: DateTime<Utc>) -> String {
    let seconds = (until - now).num_seconds().max(0);
    match seconds >= 3600 {
        true => format!("{} h {:02} min", seconds / 3600, seconds % 3600 / 60),
        false => countdown(until, now),
    }
}

pub(crate) fn countdown(until: DateTime<Utc>, now: DateTime<Utc>) -> String {
    let seconds = (until - now).num_seconds().max(0);
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

impl Island {
    /// The part of the corner window that belongs to the island: resources,
    /// what is under the cursor, the reserve and the wounded.
    pub fn summary(&mut self, ui: &mut egui::Ui) {
        if self.load_failed && ui.button("Try again").clicked() {
            self.load_failed = false;
            self.message = None;
        }
        let Some((state, config)) = self.state.clone().zip(self.config.clone()) else {
            return;
        };
        let now = self.now();
        // The Mint pays every second; the server adds it up when it next
        // settles, so what is shown and offered counts it already.
        let mut state = state;
        rules::mint_pays(&mut state, &config, now);
        if let Some(until) = state.shield_until.filter(|until| *until > now) {
            ui.label(format!(
                "Shield: nobody can raid you for {}",
                span(until, now)
            ));
        }
        ui.separator();
        ui.label("Drag a unit onto an identical one to merge them.");
        ui.label("Click a bandit camp to attack it, or a building to open it.");
        ui.label("Drag a building to move it.");
        ui.label("Drag the ground to move the view; the wheel zooms.");
        ui.label(self.hover.as_deref().unwrap_or(" "));
        if let Some(message) = &self.message {
            ui.colored_label(ui.visuals().warn_fg_color, message);
        }

        // The two things that take time each have a section of their own.
        if state.hq_level() > 0 {
            ui.separator();
            ui.strong("Research");
            ui.label(match &state.research {
                Some(research) => {
                    let node = config.tech.node(&research.node);
                    format!(
                        "{}: {}",
                        node.map_or("?", |node| node.name.as_str()),
                        countdown(research.done_at, now)
                    )
                }
                None => "Nothing under way".to_owned(),
            });
        }
        if !state.training.is_empty() {
            ui.separator();
            ui.strong("Training");
            for job in &state.training {
                let name = describe(&config, job.troop.branch, job.troop.level);
                let text = match job.starts_at > now {
                    true => format!(
                        "{name}: waiting, starts in {}",
                        countdown(job.starts_at, now)
                    ),
                    false => format!("{name}: {}", countdown(job.done_at, now)),
                };
                named(ui, Picture::unit(job.troop.branch, job.troop.level), text);
            }
        }
        self.build_menu(ui, &state, &config, now);
        if !state.reserve.is_empty() {
            ui.separator();
            ui.strong("Reserve");
            for troop in &state.reserve {
                ui.horizontal(|ui| {
                    let picture = Picture::unit(troop.branch, troop.level);
                    named(ui, picture, describe(&config, troop.branch, troop.level));
                    let waiting = self.placing == Some(Placing::Reserve(troop.id));
                    let label = if waiting {
                        "Click a free tile…"
                    } else {
                        "Place"
                    };
                    if ui.selectable_label(waiting, label).clicked() {
                        self.placing = (!waiting).then_some(Placing::Reserve(troop.id));
                    }
                });
            }
        }
        if !state.wounded.is_empty() {
            ui.separator();
            ui.strong("Wounded");
            for wounded in &state.wounded {
                let troop = wounded.troop;
                // A price too long for the line goes under the name.
                ui.horizontal_wrapped(|ui| {
                    let picture = Picture::unit(troop.branch, troop.level);
                    named(ui, picture, describe(&config, troop.branch, troop.level));
                    if let Some(until) = wounded.healing_until {
                        ui.label(format!("healing, {}", countdown(until, now)));
                        return;
                    }
                    let cost = config
                        .healing
                        .cost(&config.training, troop.branch, troop.level);
                    let mut price = format!("Heal for {} gold", cost.gold);
                    for (amount, name) in [(cost.food, "food"), (cost.oil, "oil")] {
                        if amount > 0 {
                            price += &format!(", {amount} {name}");
                        }
                    }
                    let affordable = state.resources.can_pay(&cost);
                    let heal = egui::Button::new(price).wrap_mode(egui::TextWrapMode::Extend);
                    if ui.add_enabled(affordable, heal).clicked() {
                        self.request(Command::Heal { unit: troop.id });
                    }
                });
            }
        }
        let respawning = state.camps.iter().filter_map(|camp| camp.respawn_at).min();
        if let Some(next) = respawning {
            ui.separator();
            ui.label(format!("Next camp returns in {}", countdown(next, now)));
        }
    }

    /// What can be built now, and the building under construction.
    fn build_menu(
        &mut self,
        ui: &mut egui::Ui,
        state: &PlayerState,
        config: &GameConfig,
        now: DateTime<Utc>,
    ) {
        // A kind is offered once nothing but its place, its price or a busy
        // builder stands in the way.
        let mut offers = Vec::new();
        for kind in BuildingKind::ALL {
            let size = config.buildings.spec(kind).size;
            let (x, y) = free_area(state, size).unwrap_or((0, 0));
            let refusal = rules::check(state, config, &Command::Build { kind, x, y }, now).err();
            let hidden = [
                RuleError::BuildingLimit,
                RuleError::HqRequired,
                RuleError::PlayerLevelTooLow,
                RuleError::ResearchRequired,
            ];
            if !refusal.is_some_and(|refusal| hidden.contains(&refusal)) {
                offers.push((kind, refusal));
            }
        }
        let construction = state.construction();
        if offers.is_empty() && construction.is_none() {
            if state.buildings.is_empty() {
                let needed = config
                    .buildings
                    .hq_level(1)
                    .map_or(1, |hq| hq.min_player_level);
                ui.separator();
                ui.label(format!("Reach level {needed} to build the HQ."));
            }
            return;
        }
        ui.separator();
        ui.strong("Build");
        if let Some((building, done)) = construction.and_then(|b| Some((b, b.busy_until?))) {
            let text = format!(
                "{} to level {}: {}",
                building.kind.name(),
                building.level + building.rising.max(1),
                countdown(done, now)
            );
            named(ui, Picture::building(building.kind), text);
        }
        for (kind, refusal) in offers {
            let waiting = self.placing == Some(Placing::Build(kind));
            let label = if waiting {
                format!("{}: click where it goes…", kind.name())
            } else {
                let cost = config.buildings.cost(kind, 1);
                format!("{}: {}", kind.name(), price(&cost, 0))
            };
            let picture = Picture::building(kind).icon(ui, ICON);
            let button = egui::Button::selectable(waiting, (picture, label));
            let button = ui.add_enabled(refusal.is_none(), button);
            if button.clicked() {
                self.placing = (!waiting).then_some(Placing::Build(kind));
            }
            if let Some(refusal) = refusal {
                button.on_disabled_hover_text(refusal.to_string());
            }
        }
    }

    /// The attack panel, the building panel and the battle result, as
    /// their own windows.
    /// The level and what the player owns, along the top of the screen:
    /// one box each, the name in one column and the number in the other.
    fn hud(&mut self, ctx: &egui::Context, state: &PlayerState, config: &GameConfig) {
        // The Mint pays every second: see `summary`.
        let mut state = state.clone();
        rules::mint_pays(&mut state, config, self.now());
        let r = &state.resources;
        let boxes = [
            ("Level", u64::from(state.level(config))),
            ("XP", state.xp),
            ("Gold", r.gold),
            ("Food", r.food),
            ("Oil", r.oil),
            ("Build Tools", r.build_tools),
            ("Tech Crates", r.tech_crates),
            ("Gems", r.gems),
            ("Pearls", r.pearls),
        ];
        // Rows are filled by hand: a framed box does not know its width
        // until it is drawn, so a wrapping layout lets one run off the edge.
        const GAP: f32 = 6.0;
        const PAD: f32 = 8.0;
        let width = |ui: &egui::Ui, text: &str, size: f32| {
            let font = egui::FontId::proportional(size);
            let ink = egui::Color32::WHITE;
            ui.painter()
                .layout_no_wrap(text.to_owned(), font, ink)
                .size()
                .x
        };
        let shown = egui::Area::new(egui::Id::new("hud"))
            .anchor(egui::Align2::LEFT_TOP, egui::vec2(8.0, 8.0))
            .show(ctx, |ui| {
                let room = ctx.content_rect().width() - 16.0;
                ui.spacing_mut().item_spacing = egui::vec2(GAP, GAP);
                let mut rows: Vec<Vec<(usize, &str, String)>> = vec![Vec::new()];
                let mut used = 0.0;
                for (index, (name, amount)) in boxes.into_iter().enumerate() {
                    let amount = amount.to_string();
                    let wide =
                        width(ui, name, 14.0) + width(ui, &amount, 16.0) + 2.0 * PAD + 2.0 * GAP;
                    if used + wide > room && used > 0.0 {
                        rows.push(Vec::new());
                        used = 0.0;
                    }
                    used += wide;
                    rows.last_mut()
                        .expect("never empty")
                        .push((index, name, amount));
                }
                for row in rows {
                    ui.horizontal(|ui| {
                        for (index, name, amount) in row {
                            // Level and XP stand apart from what is spent.
                            let fill = if index < 2 {
                                egui::Color32::from_rgb(30, 44, 62)
                            } else {
                                ui.visuals().window_fill
                            };
                            let frame = egui::Frame::new()
                                .fill(fill)
                                .stroke(ui.visuals().window_stroke)
                                .corner_radius(6)
                                .inner_margin(egui::Margin::symmetric(PAD as i8, 5));
                            frame.show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new(name).size(14.0).weak());
                                    ui.label(egui::RichText::new(amount).size(16.0).strong());
                                });
                            });
                        }
                    });
                }
            });
        self.hud_height = shown.response.rect.height();
    }

    /// Toasts at the bottom right: what was refused or went wrong, for as
    /// long as it is so, and what just happened.
    fn toasts(&mut self, ctx: &egui::Context) {
        let warnings = [self.trouble.as_deref(), self.message.as_deref()];
        let warnings: Vec<&str> = warnings.into_iter().flatten().collect();
        let corner = ctx.content_rect().right_bottom() + egui::vec2(-8.0, -crate::ABOVE_BAR);
        self.toasts.show(ctx, corner, &warnings, self.clock);
    }

    pub fn windows(&mut self, ctx: &egui::Context) {
        let Some((state, config)) = self.state.clone().zip(self.config.clone()) else {
            self.hud_height = 0.0;
            return;
        };
        self.hud(ctx, &state, &config);
        self.toasts(ctx);
        if self.show_world {
            // The island's windows have nothing to point at on the world map.
            self.selected = None;
            self.target = None;
        }
        // What is under the pointer, said next to it.
        let dragging = self.drag.is_some() || self.drag_building.is_some();
        if let Some(text) = self.hover.as_deref()
            && !(self.show_world || self.pointer_over_ui || dragging)
        {
            crate::pointer_hint(ctx, text);
        }
        match self.selected.and_then(|id| state.building(id)) {
            Some(building) => self.building_window(ctx, &state, &config, *building),
            None => self.selected = None,
        }
        if let Some(index) = self.target {
            self.attack_window(ctx, &state, &config, index);
        }
        if self.shows == Some(Rail::Research) {
            self.tech_window(ctx, &state, &config);
        }
        if self.shows == Some(Rail::Stronghold) {
            self.stronghold_window(ctx, &state, &config);
        }
        if let Some(battle) = self.battle.clone() {
            let mut open = true;
            let defended = self.battle_defended;
            egui::Window::new(if battle.report.attacker_won != defended {
                "Victory"
            } else {
                "Defeat"
            })
            .anchor(egui::Align2::RIGHT_TOP, egui::vec2(-8.0, 8.0))
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .show(ctx, |ui| battle_report(ui, &config, &battle, defended));
            if !open {
                self.battle = None;
            }
        }
    }

    fn building_window(
        &mut self,
        ctx: &egui::Context,
        state: &PlayerState,
        config: &GameConfig,
        building: Building,
    ) {
        let now = self.now();
        let kind = building.kind;
        let mut open = true;
        let mut command = None;
        egui::Window::new(format!("{} (Lv {})", kind.name(), building.level))
            .anchor(egui::Align2::RIGHT_TOP, egui::vec2(-8.0, 8.0))
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .show(ctx, |ui| {
                let picture = Picture::building(kind).icon(ui, 56.0);
                let effect = building_effect(state, config, &building);
                ui.add(
                    egui::AtomLayout::new((picture, effect)).wrap_mode(egui::TextWrapMode::Wrap),
                );
                ui.separator();
                if let Some(done) = building.busy_until {
                    let work = if building.level == 0 {
                        "Under construction"
                    } else {
                        "Upgrading"
                    };
                    ui.label(format!("{work}: {}", countdown(done, now)));
                } else {
                    let level = building.level.saturating_add(1);
                    let upgrade = Command::Upgrade {
                        building: building.id,
                    };
                    let refusal = rules::check(state, config, &upgrade, now).err();
                    if refusal != Some(RuleError::MaxLevel) {
                        let cost = config.buildings.cost(kind, level);
                        let tools = config.buildings.build_tools(kind, level);
                        let label = format!("Upgrade to level {level}: {}", price(&cost, tools));
                        let button = ui.add_enabled(refusal.is_none(), egui::Button::new(label));
                        if button.clicked() {
                            command = Some(upgrade);
                        }
                    }
                    if let Some(refusal) = refusal {
                        ui.label(refusal.to_string());
                    }
                    // One order for every level the HQ allows and the
                    // player can pay, where that is more than one.
                    let all = Command::UpgradeMax {
                        building: building.id,
                    };
                    let mut after = state.clone();
                    let raised = rules::apply(&mut after, config, &all, now, 0)
                        .ok()
                        .and_then(|_| after.building(building.id).copied())
                        .filter(|raised| raised.level > level);
                    if let Some(raised) = raised {
                        let paid = |before: u64, after: u64| before.saturating_sub(after);
                        let cost = Cost {
                            gold: paid(state.resources.gold, after.resources.gold),
                            food: paid(state.resources.food, after.resources.food),
                            oil: paid(state.resources.oil, after.resources.oil),
                        };
                        let tools = paid(state.resources.build_tools, after.resources.build_tools);
                        let label =
                            format!("Upgrade to level {}: {}", raised.level, price(&cost, tools));
                        if ui.button(label).clicked() {
                            command = Some(all);
                        }
                    }
                }
                let moving = self.placing == Some(Placing::Move(building.id));
                let label = if moving {
                    "Click where it goes…"
                } else {
                    "Move"
                };
                if ui.selectable_label(moving, label).clicked() {
                    self.placing = (!moving).then_some(Placing::Move(building.id));
                }

                if building.level == 0 {
                    return;
                }
                if let Some(branch) = kind.trains() {
                    ui.separator();
                    let places = usize::from(building.level);
                    ui.strong(format!(
                        "Training ({} ordered of {}, {places} at a time)",
                        state.training_orders(building.id).count(),
                        places.max(usize::from(config.training.queue))
                    ));
                    let highest = state.trainable_level(config, branch).max(1);
                    self.train_level = self.train_level.clamp(1, highest);
                    ui.horizontal(|ui| {
                        ui.label("Level");
                        ui.add(egui::DragValue::new(&mut self.train_level).range(1..=highest));
                        ui.add(Picture::unit(branch, self.train_level).icon(ui, 40.0));
                        ui.label(config.units.name(branch, self.train_level));
                    });
                    let level = self.train_level;
                    let train = Command::Train {
                        branch,
                        level,
                        building: Some(building.id),
                    };
                    let refusal = rules::check(state, config, &train, now).err();
                    let cost = config.training.cost(branch, level);
                    let speed = 1.0 + state.training_bonus(config, branch);
                    let seconds = (config.training.seconds(branch, level) / speed).ceil() as i64;
                    let label = format!(
                        "Train: {}, {}",
                        price(&cost, 0),
                        countdown(now + chrono::Duration::seconds(seconds), now)
                    );
                    if ui
                        .add_enabled(refusal.is_none(), egui::Button::new(label))
                        .clicked()
                    {
                        command = Some(train);
                    }
                    if let Some(refusal) = refusal {
                        ui.label(refusal.to_string());
                    }
                }
                match kind {
                    BuildingKind::TechCenter => {
                        ui.separator();
                        ui.toggle_value(&mut self.show_tech, "Research");
                    }
                    BuildingKind::SpecialForceCenter => {
                        ui.separator();
                        command = command.take().or(convert_list(ui, state, config, now));
                    }
                    BuildingKind::CommandCenter => {
                        ui.separator();
                        command = command.take().or(hero_list(ui, state, config, now));
                    }
                    _ => {}
                }
            });
        if let Some(command) = command {
            self.request(command);
        }
        if !open {
            self.selected = None;
        }
    }

    /// Every tech node with its state, price and what stands in its way.
    fn tech_window(&mut self, ctx: &egui::Context, state: &PlayerState, config: &GameConfig) {
        let now = self.now();
        let mut open = true;
        let mut command = None;
        let window = egui::Window::new("Research")
            .anchor(egui::Align2::LEFT_TOP, self.panel_at)
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .show(ctx, |ui| {
                match &state.research {
                    Some(research) => {
                        let node = config.tech.node(&research.node);
                        ui.label(format!(
                            "Researching {}: {}",
                            node.map_or("?", |node| node.name.as_str()),
                            countdown(research.done_at, now)
                        ));
                    }
                    None => {
                        ui.label("Nothing is being researched.");
                    }
                }
                ui.separator();
                egui::ScrollArea::vertical()
                    .max_height(300.0)
                    .show(ui, |ui| {
                        egui::Grid::new("tech").striped(true).show(ui, |ui| {
                            for node in &config.tech.nodes {
                                let level = state.tech_level(&node.id);
                                let research = Command::Research {
                                    node: node.id.clone(),
                                };
                                let refusal = rules::check(state, config, &research, now).err();
                                ui.label(&node.name);
                                ui.label(tech_effect(node));
                                ui.label(match node.max_level() {
                                    1 if level == 1 => "Done".to_owned(),
                                    1 => String::new(),
                                    max => format!("Level {level} of {max}"),
                                });
                                if refusal == Some(RuleError::MaxLevel) {
                                    ui.label("");
                                    ui.end_row();
                                    continue;
                                }
                                let next = level + 1;
                                let mut label = price(&config.tech.cost(node, next), 0);
                                let crates = config.tech.tech_crates(node, next);
                                if crates > 0 {
                                    label += &format!(", {crates} tech crate(s)");
                                }
                                let gems = config.tech.gems(node, next);
                                let pearls = config.tech.pearls(node, next);
                                for (amount, name) in [(gems, "gems"), (pearls, "pearls")] {
                                    if amount > 0 {
                                        label += &format!(", {amount} {name}");
                                    }
                                }
                                let seconds = config.tech.seconds(node, next);
                                let time = now + chrono::Duration::seconds(seconds);
                                label += &format!(", {}", countdown(time, now));
                                let button =
                                    ui.add_enabled(refusal.is_none(), egui::Button::new(label));
                                if button.clicked() {
                                    command = Some(research);
                                }
                                if let Some(refusal) = refusal {
                                    button.on_disabled_hover_text(missing(
                                        state, config, node, refusal,
                                    ));
                                }
                                ui.end_row();
                            }
                        });
                    });
            });
        if let Some(command) = command {
            self.request(command);
        }
        self.panel_rect = window.map(|window| window.response.rect);
        if !open {
            self.show_tech = false;
            self.peek = None;
        }
    }

    fn attack_window(
        &mut self,
        ctx: &egui::Context,
        state: &PlayerState,
        config: &GameConfig,
        index: usize,
    ) {
        let Some(camp) = state
            .camps
            .get(index)
            .filter(|camp| camp.respawn_at.is_none())
        else {
            self.target = None;
            return;
        };
        let bandits = &config.bandits.levels[usize::from(camp.level) - 1];
        let mut open = true;
        let mut attack = false;
        egui::Window::new(format!("Bandit camp (Lv {})", camp.level))
            .anchor(egui::Align2::RIGHT_TOP, egui::vec2(-8.0, 8.0))
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .show(ctx, |ui| {
                let leader = state.leader.as_deref();
                if let Some(hero) = leader.and_then(|id| config.heroes.template(id)) {
                    ui.label(format!("Led by {}.", hero.name));
                    ui.separator();
                }
                ui.strong("Bandits");
                force_lines(ui, config, &bandits.force);
                ui.separator();
                attack = self.force_picker(ui, state, config);
            });
        if attack {
            self.request(Command::AttackBandits {
                camp: index,
                units: self.picked.clone(),
            });
        }
        if !open {
            self.target = None;
        }
    }

    /// The units to send, and the button that sends them. Returns whether
    /// it was pressed.
    fn force_picker(
        &mut self,
        ui: &mut egui::Ui,
        state: &PlayerState,
        config: &GameConfig,
    ) -> bool {
        let limit = state.force_size(config);
        ui.strong(format!("Your force ({} of {limit})", self.picked.len()));
        let mut units: Vec<_> = state.units.iter().collect();
        units.sort_by_key(|unit| (std::cmp::Reverse(unit.level), unit.id));
        egui::ScrollArea::vertical()
            .max_height(220.0)
            .show(ui, |ui| {
                for unit in units {
                    let mut picked = self.picked.contains(&unit.id);
                    let full = !picked && self.picked.len() >= limit;
                    let label = describe(config, unit.branch, unit.level);
                    let picture = Picture::unit(unit.branch, unit.level).icon(ui, ICON);
                    let toggle = egui::Checkbox::new(&mut picked, (picture, label));
                    let toggle = ui.add_enabled(!full, toggle);
                    if toggle.changed() {
                        if picked {
                            self.picked.push(unit.id);
                        } else {
                            self.picked.retain(|id| *id != unit.id);
                        }
                    }
                }
            });
        ui.separator();
        let ready = !self.picked.is_empty() && self.pending.is_none();
        ui.add_enabled(ready, egui::Button::new("Attack")).clicked()
    }

    /// The next stage of the stronghold: who holds it, what it pays, and
    /// the force to send.
    fn stronghold_window(&mut self, ctx: &egui::Context, state: &PlayerState, config: &GameConfig) {
        let stronghold = &config.bandits.stronghold;
        let mut open = true;
        let mut attack = false;
        let window = egui::Window::new("Stronghold")
            .anchor(egui::Align2::LEFT_TOP, self.panel_at)
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.label("A bandit stronghold that is stronger after every defeat.");
                ui.label(format!("Stages beaten: {}", state.stronghold));
                ui.separator();
                ui.strong(format!("Stage {}", state.stronghold.saturating_add(1)));
                force_lines(ui, config, &stronghold.force);
                if state.stronghold > 0 {
                    ui.label(format!(
                        "Their bonus: +{} attack and hit points",
                        percent(stronghold.bonus(state.stronghold))
                    ));
                }
                ui.label(format!(
                    "Pays once: {} gems, {} pearls",
                    stronghold.gems, stronghold.pearls
                ));
                ui.separator();
                if state.level(config) < stronghold.player_level {
                    ui.label(format!(
                        "Opens at player level {}.",
                        stronghold.player_level
                    ));
                } else {
                    if ui.button("Pick the strongest").clicked() {
                        self.picked = strongest(state, config);
                    }
                    attack = self.force_picker(ui, state, config);
                }
            });
        if attack {
            self.request(Command::AttackStronghold {
                units: self.picked.clone(),
            });
        }
        self.panel_rect = window.map(|window| window.response.rect);
        if !open {
            self.show_stronghold = false;
            self.peek = None;
        }
    }
}

/// Why a tech node cannot be researched now, naming what is missing.
fn missing(
    state: &PlayerState,
    config: &GameConfig,
    node: &TechNode,
    refusal: RuleError,
) -> String {
    match refusal {
        RuleError::ResearchRequired => {
            let needed = node.requires.iter();
            let needed = needed.filter(|id| state.tech_level(id) == 0);
            let names: Vec<_> = needed
                .filter_map(|id| config.tech.node(id))
                .map(|node| node.name.as_str())
                .collect();
            format!("Research first: {}.", names.join(", "))
        }
        RuleError::HqLevelTooLow => format!("Needs HQ level {}.", node.hq_level),
        RuleError::TechCenterTooLow => format!(
            "Needs a Tech Center of level {}.",
            state.tech_level(&node.id) + 1
        ),
        other => other.to_string(),
    }
}

/// The army units that could become special forces, one line per level.
/// Returns the conversion the player asked for.
fn convert_list(
    ui: &mut egui::Ui,
    state: &PlayerState,
    config: &GameConfig,
    now: DateTime<Utc>,
) -> Option<Command> {
    let mut candidates: Vec<_> = state
        .units
        .iter()
        .filter(|unit| unit.branch == Branch::Army && !unit.special)
        .collect();
    candidates.sort_by_key(|unit| std::cmp::Reverse(unit.level));
    candidates.dedup_by_key(|unit| unit.level);
    if candidates.is_empty() {
        ui.label("There are no ordinary army units on the island.");
    }
    let mut command = None;
    for unit in candidates {
        let special = &config.special;
        let level = u64::from(unit.level);
        let label = format!(
            "Convert a {}: {}, {} gems, {} pearls",
            describe(config, unit.branch, unit.level),
            price(&special.cost(unit.level), 0),
            special.gems * level,
            special.pearls * level
        );
        let convert = Command::ConvertSpecial { unit: unit.id };
        let refusal = rules::check(state, config, &convert, now).err();
        let picture = Picture::unit(unit.branch, unit.level).icon(ui, ICON);
        let button = ui.add_enabled(refusal.is_none(), egui::Button::new((picture, label)));
        if button.clicked() {
            command = Some(convert);
        }
        if let Some(refusal) = refusal {
            button.on_disabled_hover_text(refusal.to_string());
        }
    }
    command
}

/// The heroes that can be hired and the ones already hired. Returns what
/// the player asked for.
fn hero_list(
    ui: &mut egui::Ui,
    state: &PlayerState,
    config: &GameConfig,
    now: DateTime<Utc>,
) -> Option<Command> {
    let mut command = None;
    for template in &config.heroes.templates {
        let bonuses = [
            (template.attack, "attack"),
            (template.hp, "hit points"),
            (template.training_speed, "training speed"),
        ];
        let growth = state
            .hero(&template.id)
            .map_or(1.0, |hero| config.heroes.growth(hero.xp));
        let bonuses: Vec<_> = bonuses
            .iter()
            .filter(|(share, _)| *share > 0.0)
            .map(|(share, name)| format!("+{} {name}", percent(share * growth)))
            .collect();
        ui.horizontal(|ui| {
            let Some(hero) = state.hero(&template.id) else {
                let label = format!(
                    "Hire {}: {} gold, {} gems",
                    template.name, template.gold, template.gems
                );
                let hire = Command::HireHero {
                    template: template.id.clone(),
                };
                let refusal = rules::check(state, config, &hire, now).err();
                let button = ui.add_enabled(refusal.is_none(), egui::Button::new(label));
                if button.clicked() {
                    command = Some(hire);
                }
                if let Some(refusal) = refusal {
                    button.on_disabled_hover_text(refusal.to_string());
                }
                return;
            };
            ui.label(format!(
                "{} (Lv {})",
                template.name,
                config.heroes.level(hero.xp)
            ));
            let leads = state.leader.as_deref() == Some(template.id.as_str());
            let label = if leads {
                "Leads attacks"
            } else {
                "Lead attacks"
            };
            if ui.selectable_label(leads, label).clicked() {
                command = Some(Command::AssignHero {
                    hero: (!leads).then(|| template.id.clone()),
                });
            }
        });
        ui.label(format!(
            "    {}: {}",
            branch_name(template.branch),
            bonuses.join(", ")
        ));
    }
    command
}

/// What research and a hero added to the branches of `stacks` in a fight, if
/// anything.
fn bonus_line(stacks: &[Stack], bonuses: &Bonuses) -> Option<String> {
    let fought = |branch: &Branch| stacks.iter().any(|stack| stack.branch == *branch);
    let branches: Vec<_> = Branch::ALL
        .into_iter()
        .filter(fought)
        .filter_map(|branch| {
            let shares = [
                (*bonuses.attack.get(branch), "attack"),
                (*bonuses.hp.get(branch), "hit points"),
            ];
            let shares: Vec<_> = shares
                .iter()
                .filter(|(share, _)| *share > 0.0)
                .map(|(share, name)| format!("+{} {name}", percent(*share)))
                .collect();
            (!shares.is_empty()).then(|| format!("{} {}", branch_name(branch), shares.join(", ")))
        })
        .collect();
    (!branches.is_empty()).then(|| format!("Your bonuses: {}.", branches.join("; ")))
}

/// The fight, round by round, and what it left behind.
/// A fight as the reader lived it. `defended`: it was a raid on the
/// reader's island, and the stored battle is told from the raider's side.
fn battle_report(ui: &mut egui::Ui, config: &GameConfig, battle: &Battle, defended: bool) {
    let report = &battle.report;
    let enemy = match &battle.raid {
        Some(raid) if defended => {
            ui.label(format!("{} raided your island.", raid.attacker));
            raid.attacker.clone()
        }
        Some(raid) => {
            ui.label(format!("Your raid on the island of {}.", raid.defender));
            raid.defender.clone()
        }
        None if battle.stronghold.is_some() => {
            let stage = battle.stronghold.unwrap_or_default();
            ui.label(format!("Against stage {stage} of the stronghold."));
            "Bandits".to_owned()
        }
        None => {
            let (camp, enemy) = if battle.pirates {
                ("a pirate camp on the world map", "Pirates")
            } else {
                ("a bandit camp", "Bandits")
            };
            ui.label(format!("Against {camp} of level {}.", battle.camp_level));
            enemy.to_owned()
        }
    };
    // Only the reader's own: an enemy's would give their research away.
    let own = match defended {
        true => bonus_line(&report.defender, &report.defender_bonus),
        false => bonus_line(&report.attacker, &report.attacker_bonus),
    };
    if let Some(own) = own {
        ui.label(own);
    }
    egui::ScrollArea::vertical()
        .max_height(260.0)
        .show(ui, |ui| {
            for (number, round) in report.rounds.iter().enumerate() {
                ui.strong(format!("Round {}", number + 1));
                let (dealt, taken) = match defended {
                    true => (round.defender_damage, round.attacker_damage),
                    false => (round.attacker_damage, round.defender_damage),
                };
                ui.label(format!("You dealt {dealt:.0} damage and took {taken:.0}."));
                let attackers = (&report.attacker, &round.attacker_alive);
                let defenders = (&report.defender, &round.defender_alive);
                let (yours, theirs) = match defended {
                    true => (defenders, attackers),
                    false => (attackers, defenders),
                };
                for (whose, (stacks, alive)) in [("Yours", yours), (&enemy, theirs)] {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(format!("{whose}:"));
                        for (stack, alive) in stacks.iter().zip(alive) {
                            let picture = Picture::unit(stack.branch, stack.level);
                            // The name would make a round of a large army
                            // longer than the window: it is in the hint.
                            let elite = if stack.special { "Elite " } else { "" };
                            let short = format!("{alive} × {elite}Lv {}", stack.level);
                            named(ui, picture, short)
                                .on_hover_text(stack_line(config, stack, *alive));
                        }
                    });
                }
            }
            if report.rounds.is_empty() {
                ui.label("Nobody was there to defend.");
            }
        });
    ui.separator();
    let (wounded, dead) = match (&battle.raid, defended) {
        (Some(raid), true) => (raid.defender_wounded, raid.defender_dead),
        _ => (battle.wounded, battle.dead),
    };
    if wounded + dead == 0 {
        ui.label("You lost no units.");
    } else {
        ui.label(format!(
            "You lost {} units: {wounded} wounded, {dead} dead.",
            wounded + dead
        ));
    }
    let loot = &battle.loot;
    if defended {
        if report.attacker_won {
            ui.label(format!(
                "Taken: {} gold, {} food, {} oil.",
                loot.gold, loot.food, loot.oil
            ));
            let hours = config.pvp.defeat_shield_hours;
            if hours > 0 {
                ui.label(format!("Your island was shielded for {hours} hours."));
            }
        } else {
            ui.label("Your island held. Nothing was taken.");
        }
    } else if report.attacker_won {
        let mut gains = vec![
            format!("{} gold", loot.gold),
            format!("{} food", loot.food),
            format!("{} oil", loot.oil),
        ];
        // The stronghold pays in gems and pearls alone.
        if battle.stronghold.is_some() {
            gains.clear();
        } else if battle.raid.is_none() {
            // A raid teaches nothing.
            gains.insert(0, format!("{} XP", battle.xp));
        }
        for (amount, name) in [
            (loot.build_tools, "build tools"),
            (loot.tech_crates, "tech crates"),
            (loot.gems, "gems"),
            (loot.pearls, "pearls"),
        ] {
            if amount > 0 {
                gains.push(format!("{amount} {name}"));
            }
        }
        ui.label(format!("Gained: {}.", gains.join(", ")));
    } else if battle.raid.is_some() {
        ui.label("The island held.");
    } else if battle.stronghold.is_some() {
        ui.label("The stronghold still stands.");
    } else {
        ui.label("The camp still stands.");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_names_the_bonuses_of_the_branches_that_fought() {
        let army = [Stack {
            branch: Branch::Army,
            level: 1,
            special: false,
            count: 3,
        }];
        let mut bonuses = Bonuses::default();
        assert_eq!(bonus_line(&army, &bonuses), None);
        // The navy was not there.
        bonuses.attack.navy = 0.5;
        assert_eq!(bonus_line(&army, &bonuses), None);
        bonuses.attack.army = 0.04;
        bonuses.hp.army = 0.1;
        assert_eq!(
            bonus_line(&army, &bonuses).unwrap(),
            "Your bonuses: army +4% attack, +10% hit points."
        );
    }

    #[test]
    fn a_merge_flashes_and_a_fallen_camp_smokes() {
        let config = GameConfig::default();
        let old = PlayerState::new(&config);
        assert_eq!(effects(&old, &old), []);
        let mut new = old.clone();
        // Two pairs merged at once: the first of each is gone.
        let (a, b) = (new.units[1], new.units[3]);
        new.units[1].level += 1;
        new.units[3].level += 1;
        new.units.remove(2);
        new.units.remove(0);
        let camp = new.camps[0];
        new.camps[0].respawn_at = Some(DateTime::UNIX_EPOCH);
        assert_eq!(
            effects(&old, &new),
            [
                (Picture::Flash, (a.x, a.y)),
                (Picture::Flash, (b.x, b.y)),
                (Picture::Smoke, (camp.x, camp.y)),
            ]
        );
        // A camp that is still down does not smoke again.
        assert_eq!(effects(&new, &new), []);
    }
}
