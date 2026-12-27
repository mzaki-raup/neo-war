//! The world screen: what the server lets this player see of the shared
//! map, their marches moving across it, and the panels to send and recall
//! them. Everything outside the outlined sight is fog: the server never
//! sent it.

use std::sync::Mutex;
use std::sync::mpsc::Receiver;

use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use bevy_egui::egui;
use chrono::{DateTime, Utc};
use neowar_net::{Error, Events, Push};
use neowar_shared::config::GameConfig;
use neowar_shared::protocol::{Event, ReportEntry, StateResponse};
use neowar_shared::rules::{self, Command};
use neowar_shared::state::{MarchId, PlayerState, Unit, UnitId};
use neowar_shared::world::{
    Cell, MarchState, MarchView, Mission, ObjectKind, Point, StartMarch, WorldObject, WorldView,
    distance, travel_seconds,
};

use crate::art::{Art, Picture, label, named};
use crate::island::{
    self, Island, branch_color, countdown, cursor_world, describe, force_lines, plate_color, span,
};
use crate::iso;
use crate::{Screen, Session};

pub struct WorldPlugin;

impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WorldMap>()
            .init_non_send::<Link>()
            .add_systems(
                Update,
                (sync, receive, switch_view, pointer, redraw, animate).chain(),
            );
    }
}

/// Without a push from the server, the view is fetched again this often
/// while the map is open.
const POLL_SECONDS: f64 = 5.0;
/// How long to wait before opening the push connection again.
const RECONNECT_SECONDS: f64 = 5.0;

/// The server's push connection. Not `Send` in a browser, so it lives
/// outside [`WorldMap`].
#[derive(Default)]
struct Link {
    events: Option<Events>,
    retry_at: f64,
    /// A connection was lost: events may have been missed.
    dropped: bool,
}

/// What a finished background call hands back.
enum Got {
    View(Result<Box<WorldView>, Error>),
    Sent(Result<Box<StateResponse>, Error>),
    Recalled(Result<Box<MarchView>, Error>),
    Reports(Result<Vec<ReportEntry>, Error>),
}

enum Order {
    Start(StartMarch),
    Recall(MarchId),
}

#[derive(Resource, Default)]
pub struct WorldMap {
    /// The world map is on the screen instead of the island.
    open: bool,
    /// What `open` was when the camera was last set for it.
    shown: bool,
    view: Option<WorldView>,
    /// This program's clock when the view was last asked for.
    fetched_at: f64,
    /// The server said the view changed.
    refresh: bool,
    /// The reports must be fetched: the server said there is a new one, or
    /// the list was opened.
    pub(crate) want_report: bool,
    /// Show the newest report as soon as the list arrives.
    open_newest: bool,
    reports: Vec<ReportEntry>,
    pub(crate) show_reports: bool,
    pending: Option<Mutex<Receiver<Got>>>,
    outbox: Option<Order>,

    /// What the march panel is aimed at, the units picked for it and the
    /// hero who leads them.
    target: Option<WorldObject>,
    picked: Vec<UnitId>,
    hero: Option<String>,

    stale: bool,
    message: Option<String>,
    hover: Option<String>,
    /// The server could not be reached when last checked.
    was_offline: bool,
}

#[derive(Component)]
struct WorldSprite;

#[derive(Component)]
struct MarchSprite(MarchId);

/// Where a place on the map is drawn: the player's island is the middle.
fn project(point: Point, home: Cell) -> Vec2 {
    let offset = Vec2::new(
        (point.0 - f64::from(home.x)) as f32,
        (point.1 - f64::from(home.y)) as f32,
    );
    iso::map_to_world(offset)
}

fn object_name(object: &WorldObject) -> String {
    match &object.kind {
        ObjectKind::Island { own: true, .. } => "Your island".into(),
        ObjectKind::Island { owner, .. } => format!("The island of {owner}"),
        ObjectKind::Pirates { level } => format!("Pirate camp (Lv {level})"),
        ObjectKind::Node {
            kind, amount: 0, ..
        } => format!("{} field", kind.name()),
        ObjectKind::Node { kind, amount, .. } => format!("{} field ({amount} left)", kind.name()),
    }
}

/// Until when another player's island is under a shield, if it is at `now`.
fn shield_of(object: &WorldObject, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
    match object.kind {
        ObjectKind::Island { shield_until, .. } => shield_until.filter(|until| *until > now),
        _ => None,
    }
}

/// What a march could be sent to do there at `now`, if anything.
fn mission_for(object: &WorldObject, now: DateTime<Utc>) -> Option<Mission> {
    match object.kind {
        ObjectKind::Pirates { .. } => Some(Mission::AttackPirates),
        ObjectKind::Node {
            occupied: false,
            amount: 1..,
            ..
        } => Some(Mission::Gather),
        ObjectKind::Island { own: false, .. } if shield_of(object, now).is_none() => {
            Some(Mission::Raid)
        }
        _ => None,
    }
}

fn mission_name(mission: Mission) -> &'static str {
    match mission {
        Mission::AttackPirates => "Attack on pirates",
        Mission::Gather => "Gathering",
        Mission::Raid => "Raid",
    }
}

/// The pirate camps beaten between two views: gone from a place that is
/// still in sight. One that went back into the fog may well be there. Nothing
/// when the first view is old, from before the map was last closed.
fn beaten(old: &WorldView, new: &WorldView) -> Vec<Cell> {
    let apart = (new.server_time - old.server_time).as_seconds_f64();
    if apart > 3.0 * POLL_SECONDS {
        return Vec::new();
    }
    let sight = new.sight(new.server_time);
    let camp = |object: &&WorldObject| matches!(object.kind, ObjectKind::Pirates { .. });
    let there = |cell: Cell| new.objects.iter().any(|object| object.cell == cell);
    let camps = old.objects.iter().filter(camp).map(|object| object.cell);
    camps
        .filter(|cell| !there(*cell) && sight.sees(cell.point()))
        .collect()
}

/// Keeps the push connection and the view current, and sends what the
/// panels asked for.
fn sync(
    session: Res<Session>,
    mut island: ResMut<Island>,
    mut map: ResMut<WorldMap>,
    mut link: NonSendMut<Link>,
) {
    if !matches!(session.screen, Screen::Home) || island.state.is_none() {
        if map.view.is_some() || map.open || link.events.is_some() {
            *map = WorldMap {
                stale: true,
                ..default()
            };
            *link = Link::default();
        }
        return;
    }
    let clock = island.clock;
    if link.events.is_none() && clock >= link.retry_at {
        link.events = session.client.events().ok();
        link.retry_at = clock + RECONNECT_SECONDS;
    }
    while let Some(push) = link.events.as_mut().and_then(Events::poll) {
        match push {
            Push::Closed => {
                link.events = None;
                link.retry_at = clock + RECONNECT_SECONDS;
                link.dropped = true;
                break;
            }
            Push::Event(Event::StateChanged) => island.refetch = true,
            Push::Event(Event::WorldChanged) => map.refresh = true,
            Push::Event(Event::BattleReport) => {
                map.want_report = true;
                map.open_newest = true;
            }
            Push::Event(Event::ConfigChanged) => island.reload = true,
        }
    }

    // Connected again: what was pushed meanwhile never arrived.
    let opened = link.events.as_mut().is_some_and(Events::take_opened);
    if (opened && link.dropped) || (map.was_offline && !session.offline) {
        link.dropped = false;
        island.refetch = true;
        map.refresh = true;
        map.message = None;
    }
    map.was_offline = session.offline;

    if map.pending.is_some() {
        return;
    }
    let client = session.client.clone();
    let due = map.view.is_none() || map.refresh || clock - map.fetched_at > POLL_SECONDS;
    let call = if let Some(order) = map.outbox.take() {
        neowar_net::spawn(async move {
            match order {
                Order::Start(order) => Got::Sent(client.start_march(&order).await.map(Box::new)),
                Order::Recall(id) => Got::Recalled(client.recall_march(id).await.map(Box::new)),
            }
        })
    } else if map.want_report {
        map.want_report = false;
        neowar_net::spawn(async move { Got::Reports(client.get_reports().await) })
    } else if map.open && due {
        map.refresh = false;
        map.fetched_at = clock;
        neowar_net::spawn(async move { Got::View(client.world_view().await.map(Box::new)) })
    } else {
        return;
    };
    map.pending = Some(Mutex::new(call));
}

fn receive(mut island: ResMut<Island>, mut map: ResMut<WorldMap>) {
    let Some(got) = map
        .pending
        .as_ref()
        .and_then(|pending| pending.lock().unwrap().try_recv().ok())
    else {
        return;
    };
    map.pending = None;
    match got {
        Got::View(Ok(view)) => {
            // A target that is gone, or changed, closes its panel.
            let still = |target: &WorldObject| view.objects.iter().any(|object| object == target);
            if !map.target.as_ref().is_some_and(still) {
                map.target = None;
            }
            if let Some(old) = &map.view {
                let camps = beaten(old, &view);
                let places = camps.iter().map(|cell| project(cell.point(), view.home));
                island.map_smoke.extend(places);
            }
            map.view = Some(*view);
            map.stale = true;
        }
        Got::Sent(Ok(response)) => {
            island.accept(*response);
            map.target = None;
            map.message = None;
            map.refresh = true;
        }
        Got::Recalled(Ok(_)) => map.refresh = true,
        Got::Reports(Ok(reports)) => {
            if let (Some(newest), true) = (reports.first(), map.open_newest) {
                island.battle = Some(newest.battle.clone());
                island.battle_defended = newest.defended;
                let won = newest.battle.report.attacker_won != newest.defended;
                island.announce(if won { "Battle won" } else { "Battle lost" }.to_owned());
            }
            map.open_newest = false;
            map.reports = reports;
        }
        Got::View(Err(error))
        | Got::Sent(Err(error))
        | Got::Recalled(Err(error))
        | Got::Reports(Err(error)) => map.message = Some(error.to_string()),
    }
}

/// Puts the camera back in the middle when the player goes from the island
/// to the map or back.
fn switch_view(
    mut island: ResMut<Island>,
    mut map: ResMut<WorldMap>,
    camera: Single<(&mut Transform, &mut Projection), With<Camera2d>>,
) {
    if map.open == map.shown {
        return;
    }
    map.shown = map.open;
    map.stale = true;
    map.refresh = true;
    island.show_world = map.open;
    island.stale = true;
    let (mut transform, mut projection) = camera.into_inner();
    transform.translation = Vec3::ZERO;
    if let Projection::Orthographic(view) = &mut *projection {
        view.scale = 1.0;
    }
}

/// Hover text, and a click on something a march can be sent to.
fn pointer(
    mut island: ResMut<Island>,
    mut map: ResMut<WorldMap>,
    mut view_drag: ResMut<island::ViewDrag>,
    buttons: Res<ButtonInput<MouseButton>>,
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<(&Camera, &GlobalTransform), With<Camera2d>>,
) {
    let map = &mut *map;
    map.hover = None;
    // A click on the map closes whatever window is open; one on something
    // a march can go to opens that again below.
    let clicked = buttons.just_pressed(MouseButton::Left) && !island.pointer_over_ui;
    if clicked {
        map.show_reports = false;
        island.show_tech = false;
        island.show_stronghold = false;
        island.status_shut = true;
        island.battle = None;
        map.target = None;
    }
    let (Some(view), true) = (&map.view, map.open) else {
        return;
    };
    // The view is what gets dragged, unless the click opens a march below.
    view_drag.0 |= clicked;
    let Some(cursor) = cursor_world(&window, camera.0, camera.1) else {
        return;
    };
    let (x, y) = iso::map_cell(cursor);
    let cell = Cell {
        x: view.home.x + x,
        y: view.home.y + y,
    };
    let Some(object) = view.objects.iter().find(|object| object.cell == cell) else {
        return;
    };
    let now = island.now();
    let mission = mission_for(object, now);
    let hint = match (&object.kind, mission) {
        (_, Some(Mission::AttackPirates)) => ": click to attack".to_owned(),
        (_, Some(Mission::Gather)) => ": click to gather".to_owned(),
        (_, Some(Mission::Raid)) => ": click to raid".to_owned(),
        (ObjectKind::Node { amount: 0, .. }, None) => {
            let config = island.config.as_ref();
            let minutes = config.map_or(0, |config| config.world.node_refresh_minutes);
            format!(": emptied. Fields fill up again every {minutes} minutes")
        }
        (ObjectKind::Node { .. }, None) => ": a march is gathering here".to_owned(),
        (ObjectKind::Island { own: false, .. }, None) => match shield_of(object, now) {
            Some(until) => format!(": shielded for {}", span(until, now)),
            None => String::new(),
        },
        _ => String::new(),
    };
    map.hover = Some(object_name(object) + &hint);

    if clicked && mission.is_some() {
        view_drag.0 = false;
        map.target = Some(object.clone());
        map.hero = None;
        map.message = None;
        map.picked = match island.loaded() {
            Some((state, config)) => island::strongest(state, config),
            None => Vec::new(),
        };
    }
}

/// Rebuilds the map's sprites whenever the view changed.
fn redraw(
    mut commands: Commands,
    island: Res<Island>,
    mut map: ResMut<WorldMap>,
    art: Res<Art>,
    sprites: Query<Entity, With<WorldSprite>>,
) {
    if !map.stale {
        return;
    }
    map.stale = false;
    for entity in &sprites {
        commands.entity(entity).despawn();
    }
    let (Some(view), true) = (&map.view, map.open) else {
        return;
    };
    let home = view.home;
    for object in &view.objects {
        let faded = |fade: bool| Color::WHITE.with_alpha(if fade { 0.35 } else { 1.0 });
        let (picture, tint, text, plate) = match &object.kind {
            ObjectKind::Island { own: true, .. } => (
                Picture::OwnIsland,
                Color::WHITE,
                "You".to_owned(),
                Color::srgb(0.42, 0.29, 0.08),
            ),
            // A shielded island is drawn in a cold colour.
            ObjectKind::Island { owner, .. } => (
                Picture::OtherIsland,
                match shield_of(object, island.now()) {
                    Some(_) => Color::srgb(0.55, 0.75, 1.0),
                    None => Color::WHITE,
                },
                owner.clone(),
                Color::srgb(0.25, 0.22, 0.2),
            ),
            ObjectKind::Pirates { level } => (
                Picture::Pirates,
                Color::WHITE,
                level.to_string(),
                Color::srgb(0.4, 0.1, 0.08),
            ),
            ObjectKind::Node {
                kind,
                occupied,
                amount,
            } => (
                Picture::node(*kind),
                // An emptied field is faded until it fills up again.
                faded(*amount == 0),
                // Dots while a march is gathering there.
                if *occupied { "…" } else { "" }.to_owned(),
                Color::srgb(0.2, 0.2, 0.2),
            ),
        };
        let at = project(object.cell.point(), home);
        // Things nearer the viewer (lower on the screen) are drawn on top.
        let mut sprite = commands.spawn((
            WorldSprite,
            art.sprite(picture, tint),
            Transform::from_translation(at.extend(1.0 - at.y / 1000.0)),
        ));
        if !text.is_empty() {
            sprite.with_children(|sprite| {
                sprite.spawn(art.plate(text.chars().count(), 13.0, plate));
                sprite.spawn(label(text, 13.0));
            });
        }
    }
    for march in &view.marches {
        // The player's own march shows its strongest unit's branch and how
        // many units it has; nothing is known of anyone else's.
        let own = island.state.as_ref().filter(|_| march.own.is_some());
        let units = own.map(|state| state.march_units(march.id).collect::<Vec<_>>());
        let strongest = units.iter().flatten().max_by_key(|unit| unit.level);
        let (color, text) = match strongest {
            Some(unit) => (
                plate_color(unit.branch),
                units.iter().flatten().count().to_string(),
            ),
            None => (Color::srgb(0.8, 0.3, 0.25), "?".to_owned()),
        };
        // A smaller square ahead of it shows which way it is going.
        let ahead = match march.state {
            MarchState::Gathering => Vec2::ZERO,
            _ => (project(march.to, home) - project(march.from, home)).normalize_or_zero(),
        };
        let mut sprite = commands.spawn((
            WorldSprite,
            MarchSprite(march.id),
            Transform::from_xyz(0.0, 0.0, 50.0),
            Visibility::default(),
            children![
                art.plate(text.len(), 9.0, color),
                label(text, 9.0),
                (
                    Sprite::from_color(color, Vec2::new(8.0, 8.0)),
                    Transform::from_translation((ahead * 26.0).extend(-0.1)),
                ),
            ],
        ));
        if let Some(unit) = strongest {
            let mut look = art.sprite(Picture::unit(unit.branch, unit.level), Color::WHITE);
            look.2.face(&mut look.0, ahead);
            sprite.insert(look);
        }
    }
}

/// A circle on the map, drawn as the ellipse it is on the screen.
fn circle(gizmos: &mut Gizmos, centre: Point, radius: f64, home: Cell, color: Color) {
    let point = |step: u32| {
        let angle = f64::from(step) / 48.0 * std::f64::consts::TAU;
        let on_map = (
            centre.0 + radius * angle.cos(),
            centre.1 + radius * angle.sin(),
        );
        project(on_map, home)
    };
    for step in 0..48 {
        gizmos.line_2d(point(step), point(step + 1), color);
    }
}

/// Every frame: moves the marches along, and draws the edge of the fog,
/// the paths of the player's own marches and the target of the panel.
fn animate(
    island: Res<Island>,
    map: Res<WorldMap>,
    mut sprites: Query<(&MarchSprite, &mut Transform)>,
    mut gizmos: Gizmos,
) {
    let (Some(view), true) = (&map.view, map.open) else {
        return;
    };
    let (home, now) = (view.home, island.now());
    for (sprite, mut transform) in &mut sprites {
        if let Some(march) = view.marches.iter().find(|march| march.id == sprite.0) {
            transform.translation = project(march.position(now), home).extend(50.0);
        }
    }

    let fog = Color::srgb(0.35, 0.5, 0.6);
    let sight = view.sight(now);
    circle(&mut gizmos, home.point(), sight.radius, home, fog);
    for march in &sight.marches {
        circle(&mut gizmos, *march, sight.march_radius, home, fog);
    }
    let path = Color::srgb(0.6, 0.6, 0.4);
    for march in view.marches.iter().filter(|march| march.own.is_some()) {
        gizmos.line_2d(project(march.from, home), project(march.to, home), path);
    }
    if let Some(target) = &map.target {
        let chosen = Color::srgb(0.95, 0.85, 0.3);
        circle(&mut gizmos, target.cell.point(), 0.6, home, chosen);
    }
}

/// The idle units of a state, grouped by kind: one row of the march panel.
struct Group {
    sample: Unit,
    units: Vec<UnitId>,
}

fn groups(state: &PlayerState) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for unit in state.units.iter().filter(|unit| unit.march.is_none()) {
        let same = |group: &&mut Group| {
            let sample = group.sample;
            (sample.branch, sample.level, sample.special) == (unit.branch, unit.level, unit.special)
        };
        match groups.iter_mut().find(same) {
            Some(group) => group.units.push(unit.id),
            None => groups.push(Group {
                sample: *unit,
                units: vec![unit.id],
            }),
        }
    }
    groups.sort_by_key(|group| std::cmp::Reverse(group.sample.level));
    groups
}

impl WorldMap {
    /// The button in the corner window that goes to the map and back.
    pub fn switch(&mut self, ui: &mut egui::Ui, island: &mut Island) {
        if island.state.is_none() {
            return;
        }
        let unread = island.state.as_ref().map_or(0, |state| state.unread_raids);
        if unread > 0 {
            let text = format!("Your island was raided: {unread} unread in Reports.");
            ui.colored_label(ui.visuals().warn_fg_color, text);
        }
    }

    /// Opening the list of reports fetches it and marks the raids as read.
    pub(crate) fn open_reports(&mut self, island: &mut Island) {
        self.want_report = true;
        if island
            .state
            .as_ref()
            .is_some_and(|state| state.unread_raids > 0)
        {
            island.request(Command::ReadReports);
        }
    }

    /// The bar at the bottom of the screen, with the button that goes to the
    /// world map and back to the island.
    fn dock(&mut self, ctx: &egui::Context) {
        egui::Area::new(egui::Id::new("dock"))
            .anchor(
                egui::Align2::CENTER_BOTTOM,
                egui::vec2(0.0, -crate::ABOVE_BAR),
            )
            .show(ctx, |ui| {
                egui::Frame::window(ui.style()).show(ui, |ui| {
                    let label = if self.open { "Island" } else { "World" };
                    let text = egui::RichText::new(label).size(20.0).strong();
                    if ui
                        .add_sized([120.0, 44.0], egui::Button::new(text))
                        .clicked()
                    {
                        self.open = !self.open;
                        self.target = None;
                    }
                });
            });
    }

    /// The panels of the world screen.
    pub fn windows(&mut self, ctx: &egui::Context, island: &mut Island) {
        let Some((state, config)) = island.state.clone().zip(island.config.clone()) else {
            return;
        };
        if let Some(text) = self.hover.as_deref().filter(|_| !island.pointer_over_ui) {
            crate::pointer_hint(ctx, text);
        }
        let now = island.now();
        self.dock(ctx);
        if island.shows == Some(island::Rail::Reports) {
            self.reports_window(ctx, island);
        }
        if !self.open {
            return;
        }
        self.marches_window(ctx, &state, &config, now);
        if let Some(target) = self.target.clone() {
            self.target_window(ctx, &state, &config, &target, now);
        }
    }

    /// The player's fights, newest first: the ones they started and the
    /// raids on their island.
    fn reports_window(&mut self, ctx: &egui::Context, island: &mut Island) {
        let mut open = true;
        let window = egui::Window::new("Reports")
            .anchor(egui::Align2::LEFT_TOP, island.panel_at)
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .show(ctx, |ui| {
                if self.reports.is_empty() {
                    ui.label("No fights yet.");
                }
                egui::ScrollArea::vertical()
                    .max_height(220.0)
                    .show(ui, |ui| {
                        for entry in &self.reports {
                            let battle = &entry.battle;
                            let what = match (&battle.raid, entry.defended) {
                                (Some(raid), true) => format!("{} raided you", raid.attacker),
                                (Some(raid), false) => format!("Your raid on {}", raid.defender),
                                (None, _) if battle.pirates => {
                                    format!("Pirate camp (Lv {})", battle.camp_level)
                                }
                                (None, _) => match battle.stronghold {
                                    Some(stage) => format!("Stronghold stage {stage}"),
                                    None => format!("Bandit camp (Lv {})", battle.camp_level),
                                },
                            };
                            let won = battle.report.attacker_won != entry.defended;
                            let outcome = if won { "won" } else { "lost" };
                            let when = entry.created_at.format("%d %b %H:%M");
                            ui.horizontal(|ui| {
                                if ui.button("Open").clicked() {
                                    island.battle = Some(battle.clone());
                                    island.battle_defended = entry.defended;
                                }
                                let picture = match (&battle.raid, battle.pirates) {
                                    (Some(_), _) => Picture::OtherIsland,
                                    (None, true) => Picture::Pirates,
                                    (None, false) => Picture::Bandits,
                                };
                                named(ui, picture, format!("{when} UTC · {what}: {outcome}"));
                            });
                        }
                    });
            });
        island.panel_rect = window.map(|window| window.response.rect);
        if !open {
            self.show_reports = false;
            island.peek = None;
        }
    }

    fn marches_window(
        &mut self,
        ctx: &egui::Context,
        state: &PlayerState,
        config: &GameConfig,
        now: DateTime<Utc>,
    ) {
        egui::Window::new("World map")
            .anchor(
                egui::Align2::LEFT_BOTTOM,
                egui::vec2(8.0, -crate::ABOVE_BAR),
            )
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                let slots = config.world.march_slots(state.hq_level());
                if slots == 0 {
                    ui.label("Build the HQ to send marches.");
                } else {
                    ui.label(format!("Marches out: {} of {slots}", state.marches.len()));
                }
                let Some(view) = &self.view else {
                    ui.spinner();
                    return;
                };
                ui.label(format!(
                    "You see {:.0} cells around your island. The rest is fog.",
                    view.radius
                ));
                let mut recall = None;
                for march in &view.marches {
                    let Some(own) = march.own else { continue };
                    ui.separator();
                    let what = match march.state {
                        MarchState::Outbound => "on its way",
                        MarchState::Gathering => "gathering",
                        MarchState::Returning => "coming home",
                    };
                    ui.label(format!(
                        "{}: {what}, {}",
                        mission_name(own.mission),
                        countdown(march.arrives_at, now)
                    ));
                    let cargo = own.cargo;
                    let carried: Vec<String> = [
                        (cargo.gold, "gold"),
                        (cargo.food, "food"),
                        (cargo.oil, "oil"),
                        (cargo.gems, "gems"),
                        (cargo.pearls, "pearls"),
                        (cargo.build_tools, "build tools"),
                        (cargo.tech_crates, "tech crates"),
                    ]
                    .iter()
                    .filter(|(amount, _)| *amount > 0)
                    .map(|(amount, name)| format!("{amount} {name}"))
                    .collect();
                    if !carried.is_empty() {
                        ui.label(format!("Carrying {}", carried.join(", ")));
                    }
                    if march.state != MarchState::Returning && ui.button("Recall").clicked() {
                        recall = Some(march.id);
                    }
                }
                if let Some(id) = recall {
                    self.outbox = Some(Order::Recall(id));
                }
                ui.label(self.hover.as_deref().unwrap_or(" "));
                if let Some(message) = &self.message {
                    ui.colored_label(ui.visuals().warn_fg_color, message);
                }
            });
    }

    fn target_window(
        &mut self,
        ctx: &egui::Context,
        state: &PlayerState,
        config: &GameConfig,
        target: &WorldObject,
        now: DateTime<Utc>,
    ) {
        let (Some(mission), Some(home)) = (
            mission_for(target, now),
            self.view.as_ref().map(|view| view.home),
        ) else {
            self.target = None;
            return;
        };
        // Forget picks that are gone or went away meanwhile.
        let idle = |id: &UnitId| state.unit(*id).is_some_and(|unit| unit.march.is_none());
        self.picked.retain(idle);
        let mut open = true;
        let mut send = false;
        egui::Window::new(object_name(target))
            .anchor(egui::Align2::RIGHT_TOP, egui::vec2(-8.0, 8.0))
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .show(ctx, |ui| {
                if let ObjectKind::Pirates { level } = target.kind
                    && let Some(pirates) = config.world.pirate_level(level)
                {
                    ui.strong("Pirates");
                    force_lines(ui, config, &pirates.force);
                    ui.separator();
                }

                if mission == Mission::Raid {
                    ui.label("Every idle unit on the island defends it.");
                    ui.label(format!(
                        "A win takes up to {:.0}% of its gold, food and oil.",
                        config.pvp.loot_share * 100.0
                    ));
                    if let Some(until) = state.shield_until.filter(|until| *until > now) {
                        let text =
                            format!("Raiding ends your own shield ({} left).", span(until, now));
                        ui.colored_label(ui.visuals().warn_fg_color, text);
                    }
                    ui.separator();
                }

                ui.strong(format!(
                    "Your force ({} of {})",
                    self.picked.len(),
                    state.force_size(config)
                ));
                // The rows scroll, so that the button below stays on the screen.
                let room = (ctx.content_rect().height() - 340.0).max(120.0);
                egui::ScrollArea::vertical()
                    .max_height(room)
                    .show(ui, |ui| {
                        for group in groups(state) {
                            let picked = group.units.iter().filter(|id| self.picked.contains(id));
                            let picked = picked.count();
                            ui.horizontal(|ui| {
                                if ui.add_enabled(picked > 0, egui::Button::new("−")).clicked() {
                                    let last = group
                                        .units
                                        .iter()
                                        .rev()
                                        .find(|id| self.picked.contains(id));
                                    self.picked.retain(|id| Some(id) != last);
                                }
                                let more = picked < group.units.len();
                                if ui.add_enabled(more, egui::Button::new("+")).clicked() {
                                    let next =
                                        group.units.iter().find(|id| !self.picked.contains(id));
                                    self.picked.extend(next);
                                }
                                let sample = group.sample;
                                let elite = if sample.special { "Elite " } else { "" };
                                let name = describe(config, sample.branch, sample.level);
                                let text =
                                    format!("{picked} of {} {elite}{name}", group.units.len());
                                let text = egui::RichText::new(text);
                                let text = text.color(egui_color(branch_color(sample.branch)));
                                named(ui, Picture::unit(sample.branch, sample.level), text);
                            });
                        }
                    });

                let at_base: Vec<&str> = state
                    .heroes
                    .iter()
                    .filter(|hero| hero.march.is_none())
                    .map(|hero| hero.template.as_str())
                    .collect();
                if !at_base.is_empty() {
                    let name = |id: &str| {
                        let template = config.heroes.template(id);
                        template.map_or(id.to_owned(), |template| template.name.clone())
                    };
                    let shown = self.hero.as_deref().map_or("Nobody".to_owned(), name);
                    egui::ComboBox::from_label("leads the march")
                        .selected_text(shown)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.hero, None, "Nobody");
                            for id in at_base {
                                ui.selectable_value(&mut self.hero, Some(id.to_owned()), name(id));
                            }
                        });
                }

                // Try the order on a copy of the island: the shared rules
                // say whether it would be accepted and how fast it moves.
                ui.separator();
                let mut trial = state.clone();
                let hero = self.hero.as_deref();
                let refusal = rules::start_march(&mut trial, config, -1, &self.picked, hero).err();
                if let Some(speed) = rules::march_speed(&trial, config, -1) {
                    let cells = distance(home.point(), target.cell.point());
                    let seconds = travel_seconds(cells, speed);
                    ui.label(format!(
                        "{cells:.1} cells away: {}:{:02} each way.",
                        seconds / 60,
                        seconds % 60
                    ));
                    if mission != Mission::AttackPirates {
                        let carry = rules::march_carry(&trial, config, -1);
                        ui.label(format!("This force can carry {carry}."));
                    }
                }
                let label = match mission {
                    Mission::AttackPirates => "Attack",
                    Mission::Gather => "Gather",
                    Mission::Raid => "Raid",
                };
                let ready = refusal.is_none() && self.pending.is_none();
                send = ui.add_enabled(ready, egui::Button::new(label)).clicked();
                if let Some(refusal) = refusal {
                    ui.label(refusal.to_string());
                }
            });
        if send {
            self.outbox = Some(Order::Start(StartMarch {
                mission,
                target: target.cell,
                units: self.picked.clone(),
                hero: self.hero.clone(),
            }));
        }
        if !open {
            self.target = None;
        }
    }
}

/// A sprite colour as a text colour, lightened to read on a dark panel.
fn egui_color(color: Color) -> egui::Color32 {
    let rgb = color.to_srgba();
    let light = |channel: f32| ((0.4 + 0.6 * channel).clamp(0.0, 1.0) * 255.0) as u8;
    egui::Color32::from_rgb(light(rgb.red), light(rgb.green), light(rgb.blue))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_beaten_pirate_camp_smokes_and_one_lost_in_the_fog_does_not() {
        let camp = |x: i32| WorldObject {
            id: i64::from(x),
            cell: Cell { x, y: 0 },
            kind: ObjectKind::Pirates { level: 1 },
        };
        let old = WorldView {
            server_time: DateTime::UNIX_EPOCH,
            home: Cell { x: 0, y: 0 },
            radius: 10.0,
            march_radius: 3.0,
            // The last was seen by a march that is home now.
            objects: vec![camp(4), camp(5), camp(30)],
            marches: Vec::new(),
        };
        assert_eq!(beaten(&old, &old), []);
        let mut new = old.clone();
        new.objects = vec![camp(5)];
        new.server_time += chrono::Duration::seconds(5);
        assert_eq!(beaten(&old, &new), [Cell { x: 4, y: 0 }]);
        // The map was closed for a minute.
        new.server_time += chrono::Duration::seconds(60);
        assert_eq!(beaten(&old, &new), []);
    }
}
