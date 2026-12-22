//! The island screen: the grid and its units, camera pan and zoom, and drag
//! and drop to merge or move. The client only previews with the shared rules;
//! the server decides.

use std::sync::Mutex;
use std::sync::mpsc::Receiver;

use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use neowar_net::Error;
use neowar_shared::config::{Branch, GameConfig};
use neowar_shared::protocol::StateResponse;
use neowar_shared::rules::{self, Command};
use neowar_shared::state::{PlayerState, Unit, UnitId};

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
                drag_and_drop,
                redraw_units,
                draw_grid,
            )
                .chain(),
        );
    }
}

/// What a finished background call hands back.
enum Loaded {
    Island(Result<(GameConfig, StateResponse), Error>),
    State(Result<StateResponse, Error>),
}

#[derive(Resource, Default)]
pub struct Island {
    config: Option<GameConfig>,
    state: Option<PlayerState>,
    /// The call in flight, if any. No new action starts until it answers.
    pending: Option<Mutex<Receiver<Loaded>>>,
    /// The first load failed; wait for the player to ask again.
    pub load_failed: bool,
    /// The unit being dragged.
    drag: Option<UnitId>,
    /// The unit sprites no longer match `state`.
    stale: bool,
    /// The last refusal or error, shown on the screen.
    pub message: Option<String>,
    /// Name and level of the unit under the cursor.
    pub hover: Option<String>,
    /// Set by the egui pass: the pointer is busy with a window, not the island.
    pub pointer_over_ui: bool,
}

impl Island {
    fn loaded(&self) -> Option<(&PlayerState, &GameConfig)> {
        Some((self.state.as_ref()?, self.config.as_ref()?))
    }
}

#[derive(Component)]
struct UnitSprite(UnitId);

/// Loads the island when the player reaches the signed-in screen and drops
/// it when they leave.
fn follow_session(session: Res<Session>, mut island: ResMut<Island>) {
    if !matches!(session.screen, Screen::Home) {
        if island.state.is_some() || island.pending.is_some() || island.load_failed {
            *island = Island {
                stale: true,
                ..default()
            };
        }
        return;
    }
    if island.state.is_none() && island.pending.is_none() && !island.load_failed {
        let client = session.client.clone();
        island.pending = Some(Mutex::new(neowar_net::spawn(async move {
            let config = match client.get_config().await {
                Ok(response) => response.config,
                Err(error) => return Loaded::Island(Err(error)),
            };
            Loaded::Island(client.get_state().await.map(|state| (config, state)))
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
        Loaded::Island(Ok((config, response))) => {
            island.config = Some(config);
            island.state = Some(response.state);
        }
        Loaded::State(Ok(response)) => island.state = Some(response.state),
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

fn describe(unit: &Unit, config: &GameConfig) -> String {
    format!(
        "{} (Lv {})",
        config.units.name(unit.branch, unit.level),
        unit.level
    )
}

fn drag_and_drop(
    session: Res<Session>,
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
    let unit_under_cursor = tile.and_then(|(x, y)| state.unit_at(x, y));
    island.hover = unit_under_cursor.map(|unit| describe(unit, config));

    if buttons.just_pressed(MouseButton::Left)
        && !island.pointer_over_ui
        && let (Some(unit), None) = (unit_under_cursor, &island.pending)
    {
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
    // Preview with the shared rules: an invalid drop sends nothing.
    if let Err(refusal) = rules::check(state, config, command) {
        island.message = Some(refusal.to_string());
        return;
    }
    let client = session.client.clone();
    island.pending = Some(Mutex::new(neowar_net::spawn(async move {
        Loaded::State(client.send_command(&command).await)
    })));
}

fn branch_color(branch: Branch) -> Color {
    match branch {
        Branch::Army => Color::srgb(0.25, 0.5, 0.25),
        Branch::Navy => Color::srgb(0.2, 0.35, 0.65),
        Branch::Air => Color::srgb(0.5, 0.5, 0.6),
    }
}

/// Rebuilds the unit sprites from the state whenever it changed.
fn redraw_units(
    mut commands: Commands,
    mut island: ResMut<Island>,
    sprites: Query<Entity, With<UnitSprite>>,
) {
    if !island.stale {
        return;
    }
    island.stale = false;
    for entity in &sprites {
        commands.entity(entity).despawn();
    }
    let Some(state) = &island.state else { return };
    for unit in &state.units {
        let position = iso::tile_center(unit.x, unit.y, state.grid_size);
        // Units nearer the viewer (larger x + y) are drawn on top.
        let depth = 1.0 + f32::from(unit.x) + f32::from(unit.y);
        commands.spawn((
            UnitSprite(unit.id),
            Sprite::from_color(branch_color(unit.branch), Vec2::new(30.0, 26.0)),
            Transform::from_translation(position.extend(depth)),
            children![(
                Text2d::new(unit.level.to_string()),
                Transform::from_xyz(0.0, 0.0, 0.5),
            )],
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

/// Draws the grid lines and, while dragging, where the unit may be dropped.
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

    let Some(dragged) = island.drag else { return };
    let valid = Color::srgb(0.4, 0.9, 0.4);
    let invalid = Color::srgb(0.9, 0.3, 0.3);
    // Every unit the dragged one can merge into.
    for target in &state.units {
        let merge = Command::Merge {
            from: dragged,
            to: target.id,
        };
        if rules::check(state, config, merge).is_ok() {
            tile_outline(&mut gizmos, target.x, target.y, size, valid);
        }
    }
    // The tile under the cursor.
    let tile = cursor_world(&window, camera.0, camera.1).and_then(|cursor| iso::pick(cursor, size));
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
        let color = if rules::check(state, config, command).is_ok() {
            valid
        } else {
            invalid
        };
        tile_outline(&mut gizmos, x, y, size, color);
    }
}
