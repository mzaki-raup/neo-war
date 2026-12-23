//! The island screen: the grid with its units and bandit camps, camera pan
//! and zoom, drag and drop to merge or move, and the panels for attacking,
//! the reserve and the wounded. The client only previews with the shared
//! rules; the server decides.

use std::sync::Mutex;
use std::sync::mpsc::Receiver;

use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use bevy_egui::egui;
use chrono::{DateTime, Utc};
use neowar_net::Error;
use neowar_shared::config::{Branch, GameConfig, Stack};
use neowar_shared::protocol::{ConfigResponse, StateResponse};
use neowar_shared::rules::{self, Battle, Command};
use neowar_shared::state::{PlayerState, UnitId};

use crate::iso;
use crate::{Screen, Session};

pub struct IslandPlugin;

impl Plugin for IslandPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Island>().add_systems(
            Update,
            (
                follow_session,
                receive,
                move_camera,
                pointer,
                redraw,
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

#[derive(Resource, Default)]
pub struct Island {
    config: Option<GameConfig>,
    config_version: i32,
    state: Option<PlayerState>,
    /// The server's clock when the state arrived, and this program's clock
    /// (seconds since start) at that moment.
    server_time: DateTime<Utc>,
    synced_at: f64,
    /// This program's clock now, updated every frame.
    clock: f64,
    /// When the state was last fetched because a timer ran out.
    timer_fetch_at: f64,

    /// The call in flight, if any. No new action starts until it answers.
    pending: Option<Mutex<Receiver<Loaded>>>,
    /// A command the panels asked for, sent as soon as nothing is in flight.
    outbox: Option<Command>,
    /// Config or state must be fetched again.
    reload: bool,
    /// The first load failed; wait for the player to ask again.
    pub load_failed: bool,

    /// The unit being dragged.
    drag: Option<UnitId>,
    /// The reserve unit waiting for the player to click a free tile.
    placing: Option<UnitId>,
    /// The camp whose attack panel is open, and the units picked for it.
    target: Option<usize>,
    picked: Vec<UnitId>,
    /// The last fight, shown until dismissed.
    battle: Option<Battle>,

    /// The sprites no longer match `state`.
    stale: bool,
    /// The last refusal or error, shown on the screen.
    pub message: Option<String>,
    /// What is under the cursor.
    hover: Option<String>,
    /// Set by the egui pass: the pointer is busy with a window, not the island.
    pub pointer_over_ui: bool,
}

impl Island {
    fn loaded(&self) -> Option<(&PlayerState, &GameConfig)> {
        Some((self.state.as_ref()?, self.config.as_ref()?))
    }

    /// The server's time now, as well as this program can tell.
    fn now(&self) -> DateTime<Utc> {
        let elapsed = ((self.clock - self.synced_at) * 1000.0) as i64;
        self.server_time + chrono::Duration::milliseconds(elapsed)
    }

    fn accept(&mut self, response: StateResponse) {
        if response.config_version != self.config_version {
            self.reload = true;
        }
        self.server_time = response.server_time;
        self.synced_at = self.clock;
        if let Some(battle) = response.battle {
            self.battle = Some(battle);
            self.target = None;
        }
        // Forget picks that no longer exist.
        let state = response.state;
        self.picked.retain(|id| state.unit(*id).is_some());
        self.state = Some(state);
        self.stale = true;
    }

    /// Checks a command with the shared rules and queues it if it would be
    /// accepted. An invalid command sends nothing and shows why.
    fn request(&mut self, command: Command) {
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

/// Anything drawn for the island; rebuilt when the state changes.
#[derive(Component)]
struct IslandSprite;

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
    if island.pending.is_some() || island.load_failed {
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
        island.pending = Some(Mutex::new(neowar_net::spawn(async move {
            Loaded::State(client.send_command(&command).await.map(Box::new))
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
    island.pending = None;
    island.stale = true;
    match loaded {
        Loaded::Island(Ok(loaded)) => {
            let (config, response) = *loaded;
            island.config = Some(config.config);
            island.config_version = config.version;
            island.accept(response);
        }
        Loaded::State(Ok(response)) => island.accept(*response),
        Loaded::Island(Err(error)) => {
            island.load_failed = true;
            island.message = Some(error.to_string());
        }
        Loaded::State(Err(error)) => island.message = Some(error.to_string()),
    }
}

/// Right or middle button drags the view; the wheel zooms.
fn move_camera(
    island: Res<Island>,
    buttons: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    camera: Single<(&mut Transform, &mut Projection), With<Camera2d>>,
) {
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
    if island.pointer_over_ui {
        return;
    }
    if buttons.pressed(MouseButton::Right) || buttons.pressed(MouseButton::Middle) {
        transform.translation.x -= motion.delta.x * view.scale;
        transform.translation.y += motion.delta.y * view.scale;
    }
    if scroll.delta.y != 0.0 {
        let factor = if scroll.delta.y > 0.0 { 0.9 } else { 1.0 / 0.9 };
        view.scale = (view.scale * factor).clamp(0.4, 3.0);
    }
}

/// Where the cursor is in world coordinates, if it is over the window.
fn cursor_world(
    window: &Window,
    camera: &Camera,
    camera_transform: &GlobalTransform,
) -> Option<Vec2> {
    camera
        .viewport_to_world_2d(camera_transform, window.cursor_position()?)
        .ok()
}

fn describe(config: &GameConfig, branch: Branch, level: u8) -> String {
    format!("{} (Lv {level})", config.units.name(branch, level))
}

/// The strongest units on the grid, as many as one force may hold.
fn strongest(state: &PlayerState, config: &GameConfig) -> Vec<UnitId> {
    let mut units: Vec<_> = state.units.iter().collect();
    units.sort_by_key(|unit| std::cmp::Reverse(unit.level));
    units.truncate(state.force_size(config));
    units.iter().map(|unit| unit.id).collect()
}

/// Mouse input on the grid: hover text, picking a camp, placing a reserve
/// unit, and drag and drop.
fn pointer(
    mut island: ResMut<Island>,
    buttons: Res<ButtonInput<MouseButton>>,
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<(&Camera, &GlobalTransform), With<Camera2d>>,
    mut sprites: Query<(&UnitSprite, &mut Transform)>,
) {
    let island = &mut *island;
    let Some((state, config)) = island.state.as_ref().zip(island.config.as_ref()) else {
        return;
    };
    let cursor = cursor_world(&window, camera.0, camera.1);
    let tile = cursor.and_then(|cursor| iso::pick(cursor, state.grid_size));
    let unit_here = tile.and_then(|(x, y)| state.unit_at(x, y));
    let camp_here = tile.and_then(|(x, y)| state.camp_at(x, y));
    island.hover = match (unit_here, camp_here) {
        (Some(unit), _) => Some(describe(config, unit.branch, unit.level)),
        (_, Some((_, camp))) if camp.respawn_at.is_none() => {
            Some(format!("Bandit camp (Lv {}): click to attack", camp.level))
        }
        (_, Some(_)) => Some("Defeated camp: the bandits will be back".into()),
        _ => None,
    };

    let pressed = buttons.just_pressed(MouseButton::Left) && !island.pointer_over_ui;
    if pressed && let Some(unit) = island.placing {
        // A reserve unit is waiting for its tile.
        island.placing = None;
        if let Some((x, y)) = tile {
            island.request(Command::PlaceFromReserve { unit, x, y });
        }
        return;
    }
    if pressed && let Some((index, camp)) = camp_here {
        if camp.respawn_at.is_none() {
            island.picked = strongest(state, config);
            island.target = Some(index);
            island.message = None;
        }
        return;
    }
    if pressed && let (Some(unit), None) = (unit_here, &island.pending) {
        island.drag = Some(unit.id);
        island.message = None;
    }

    let Some(dragged) = island.drag else { return };
    if buttons.pressed(MouseButton::Left) {
        // The dragged unit follows the cursor, drawn above everything else.
        if let Some(cursor) = cursor {
            for (sprite, mut transform) in &mut sprites {
                if sprite.0 == dragged {
                    transform.translation = cursor.extend(100.0);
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
    island.request(command);
}

fn branch_color(branch: Branch) -> Color {
    match branch {
        Branch::Army => Color::srgb(0.25, 0.5, 0.25),
        Branch::Navy => Color::srgb(0.2, 0.35, 0.65),
        Branch::Air => Color::srgb(0.5, 0.5, 0.6),
    }
}

/// Rebuilds the sprites from the state whenever it changed.
fn redraw(
    mut commands: Commands,
    mut island: ResMut<Island>,
    sprites: Query<Entity, With<IslandSprite>>,
) {
    if !island.stale {
        return;
    }
    island.stale = false;
    for entity in &sprites {
        commands.entity(entity).despawn();
    }
    let Some(state) = &island.state else { return };
    let size = state.grid_size;
    // Things nearer the viewer (larger x + y) are drawn on top.
    let depth = |x: u8, y: u8| 1.0 + f32::from(x) + f32::from(y);
    for unit in &state.units {
        commands.spawn((
            IslandSprite,
            UnitSprite(unit.id),
            Sprite::from_color(branch_color(unit.branch), Vec2::new(30.0, 26.0)),
            Transform::from_translation(
                iso::tile_center(unit.x, unit.y, size).extend(depth(unit.x, unit.y)),
            ),
            children![(
                Text2d::new(unit.level.to_string()),
                Transform::from_xyz(0.0, 0.0, 0.5),
            )],
        ));
    }
    for camp in &state.camps {
        let (color, label) = match camp.respawn_at {
            None => (Color::srgb(0.7, 0.2, 0.15), camp.level.to_string()),
            Some(_) => (Color::srgb(0.25, 0.22, 0.22), String::new()),
        };
        commands.spawn((
            IslandSprite,
            Sprite::from_color(color, Vec2::new(40.0, 22.0)),
            Transform::from_translation(
                iso::tile_center(camp.x, camp.y, size).extend(depth(camp.x, camp.y)),
            ),
            children![(Text2d::new(label), Transform::from_xyz(0.0, 0.0, 0.5))],
        ));
    }
}

fn tile_outline(gizmos: &mut Gizmos, x: u8, y: u8, size: u8, color: Color) {
    let (x, y) = (f32::from(x), f32::from(y));
    // Slightly inside the tile so the outline does not hide the grid lines.
    let (near, far) = (0.08, 0.92);
    let corners = [(near, near), (far, near), (far, far), (near, far)]
        .map(|(dx, dy)| iso::to_world(Vec2::new(x + dx, y + dy), size));
    for index in 0..4 {
        gizmos.line_2d(corners[index], corners[(index + 1) % 4], color);
    }
}

/// Draws the grid lines and the outlines that guide the current action.
fn draw_grid(
    island: Res<Island>,
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<(&Camera, &GlobalTransform), With<Camera2d>>,
    mut gizmos: Gizmos,
) {
    let Some((state, config)) = island.loaded() else {
        return;
    };
    let size = state.grid_size;
    let edge = f32::from(size);
    let line = Color::srgb(0.35, 0.4, 0.38);
    for index in 0..=size {
        let at = f32::from(index);
        gizmos.line_2d(
            iso::to_world(Vec2::new(at, 0.0), size),
            iso::to_world(Vec2::new(at, edge), size),
            line,
        );
        gizmos.line_2d(
            iso::to_world(Vec2::new(0.0, at), size),
            iso::to_world(Vec2::new(edge, at), size),
            line,
        );
    }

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
    // A reserve unit is being placed: show whether the tile under the cursor will do.
    if island.placing.is_some()
        && let Some((x, y)) = tile
    {
        let color = if state.tile_free(x, y) {
            valid
        } else {
            invalid
        };
        tile_outline(&mut gizmos, x, y, size, color);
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

fn stack_line(config: &GameConfig, stack: &Stack, alive: u32) -> String {
    format!(
        "{} × {}{}",
        alive,
        if stack.special { "Elite " } else { "" },
        describe(config, stack.branch, stack.level)
    )
}

fn countdown(until: DateTime<Utc>, now: DateTime<Utc>) -> String {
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
        let r = &state.resources;
        ui.label(format!("Level {} · {} XP", state.level(&config), state.xp));
        ui.label(format!("Gold {} · Food {} · Oil {}", r.gold, r.food, r.oil));
        ui.label(format!(
            "Gems {} · Pearls {} · Build tools {} · Tech crates {}",
            r.gems, r.pearls, r.build_tools, r.tech_crates
        ));
        ui.separator();
        ui.label("Drag a unit onto an identical one to merge them.");
        ui.label("Click a bandit camp to attack it.");
        ui.label("Right-drag moves the view; the wheel zooms.");
        ui.label(self.hover.as_deref().unwrap_or(" "));
        if let Some(message) = &self.message {
            ui.colored_label(ui.visuals().warn_fg_color, message);
        }

        if !state.reserve.is_empty() {
            ui.separator();
            ui.strong("Reserve");
            for troop in &state.reserve {
                ui.horizontal(|ui| {
                    ui.label(describe(&config, troop.branch, troop.level));
                    let waiting = self.placing == Some(troop.id);
                    let label = if waiting {
                        "Click a free tile…"
                    } else {
                        "Place"
                    };
                    if ui.selectable_label(waiting, label).clicked() {
                        self.placing = (!waiting).then_some(troop.id);
                    }
                });
            }
        }
        if !state.wounded.is_empty() {
            ui.separator();
            ui.strong("Wounded");
            for wounded in &state.wounded {
                let troop = wounded.troop;
                ui.horizontal(|ui| {
                    ui.label(describe(&config, troop.branch, troop.level));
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
                    if ui
                        .add_enabled(affordable, egui::Button::new(price))
                        .clicked()
                    {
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

    /// The attack panel and the battle result, as their own windows.
    pub fn windows(&mut self, ctx: &egui::Context) {
        let Some((state, config)) = self.state.clone().zip(self.config.clone()) else {
            return;
        };
        if let Some(index) = self.target {
            self.attack_window(ctx, &state, &config, index);
        }
        if let Some(battle) = self.battle.clone() {
            let mut open = true;
            egui::Window::new(if battle.report.attacker_won {
                "Victory"
            } else {
                "Defeat"
            })
            .anchor(egui::Align2::RIGHT_TOP, egui::vec2(-8.0, 8.0))
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .show(ctx, |ui| battle_report(ui, &config, &battle));
            if !open {
                self.battle = None;
            }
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
                ui.strong("Bandits");
                for stack in &bandits.force {
                    ui.label(stack_line(config, stack, stack.count));
                }
                ui.separator();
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
                            let toggle =
                                ui.add_enabled(!full, egui::Checkbox::new(&mut picked, label));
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
                attack = ui.add_enabled(ready, egui::Button::new("Attack")).clicked();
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
}

/// The fight, round by round, and what it left behind.
fn battle_report(ui: &mut egui::Ui, config: &GameConfig, battle: &Battle) {
    let report = &battle.report;
    ui.label(format!(
        "Against a bandit camp of level {}.",
        battle.camp_level
    ));
    egui::ScrollArea::vertical()
        .max_height(260.0)
        .show(ui, |ui| {
            for (number, round) in report.rounds.iter().enumerate() {
                ui.strong(format!("Round {}", number + 1));
                ui.label(format!(
                    "You dealt {:.0} damage and took {:.0}.",
                    round.attacker_damage, round.defender_damage
                ));
                let standing = |stacks: &[Stack], alive: &[u32]| {
                    let lines: Vec<_> = stacks
                        .iter()
                        .zip(alive)
                        .map(|(stack, alive)| stack_line(config, stack, *alive))
                        .collect();
                    lines.join(", ")
                };
                ui.label(format!(
                    "Yours: {}",
                    standing(&report.attacker, &round.attacker_alive)
                ));
                ui.label(format!(
                    "Bandits: {}",
                    standing(&report.defender, &round.defender_alive)
                ));
            }
        });
    ui.separator();
    if battle.wounded + battle.dead == 0 {
        ui.label("You lost no units.");
    } else {
        ui.label(format!(
            "You lost {} units: {} wounded, {} dead.",
            battle.wounded + battle.dead,
            battle.wounded,
            battle.dead
        ));
    }
    if report.attacker_won {
        let loot = &battle.loot;
        let mut gains = vec![
            format!("{} XP", battle.xp),
            format!("{} gold", loot.gold),
            format!("{} food", loot.food),
            format!("{} oil", loot.oil),
        ];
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
    } else {
        ui.label("The camp still stands.");
    }
}
