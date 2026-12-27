//! Neo War game client, for the desktop and (built for `wasm32`) the browser.
//! This file holds the sign-in screens; the island itself is in [`island`].

// A released game opens no console window beside its own.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod art;
mod god;
mod island;
mod iso;
mod toast;
#[cfg(not(target_arch = "wasm32"))]
mod update;
mod world;

use std::sync::Mutex;
use std::sync::mpsc::Receiver;

use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use bevy_egui::{EguiContexts, EguiPlugin, EguiPrimaryContextPass, egui};
use island::{Island, IslandPlugin, Rail};
use neowar_net::{Client, Error};
use neowar_shared::protocol::{LoginResponse, UserInfo};
use world::{WorldMap, WorldPlugin};

fn main() {
    let mut app = App::new();
    #[cfg(not(target_arch = "wasm32"))]
    app.add_plugins(update::UpdatePlugin);
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: "Neo War".into(),
            // In a browser, fill the page instead of a fixed-size canvas.
            fit_canvas_to_parent: true,
            // Left on, the browser never sees Ctrl+V, so nothing can be
            // pasted into a text field.
            prevent_default_event_handling: false,
            ..default()
        }),
        ..default()
    }))
    .add_plugins(EguiPlugin::default())
    .init_resource::<art::Art>()
    // The sea, around the island and on the world map.
    .insert_resource(ClearColor(Color::srgb(0.15, 0.23, 0.29)))
    .add_plugins(IslandPlugin)
    .add_plugins(WorldPlugin)
    .add_plugins(god::GodPlugin)
    .init_resource::<Session>()
    .add_systems(Startup, spawn_camera)
    .add_systems(PreUpdate, pointer_over_ui)
    .add_systems(PostUpdate, art::animate)
    .add_systems(
        EguiPrimaryContextPass,
        (art::share_icons, session_ui).chain(),
    );
    #[cfg(target_arch = "wasm32")]
    app.add_systems(EguiPrimaryContextPass, browser_bar);
    app.run();
}

fn spawn_camera(mut commands: Commands) {
    commands.spawn(Camera2d);
}

enum Screen {
    Login,
    ChangePassword,
    Home,
}

/// What a finished background call hands back to the user interface.
enum Outcome {
    LoggedIn(Result<LoginResponse, Error>),
    /// The session kept from the last visit was asked about.
    Resumed(Result<UserInfo, Error>),
    PasswordChanged(Result<(), Error>),
}

/// How often a signed-in client asks the server whether its session still
/// stands. An account has one session, so signing in elsewhere ends this one.
const SESSION_CHECK_SECONDS: f32 = 5.0;

/// The server this client talks to until the player types another one. A
/// release is built with the address of the public server; a build made by
/// hand looks for one on this machine.
#[cfg(not(target_arch = "wasm32"))]
fn default_server() -> String {
    match option_env!("NEOWAR_DEFAULT_SERVER") {
        Some(server) if !server.is_empty() => server.to_owned(),
        _ => "http://127.0.0.1:8080".to_owned(),
    }
}

/// In a browser the game is served by the game server itself.
#[cfg(target_arch = "wasm32")]
fn default_server() -> String {
    web_sys::window()
        .and_then(|window| window.location().origin().ok())
        .unwrap_or_default()
}

/// What "Stay signed in" keeps in the browser: the username and the session
/// token, never the password.
#[cfg(target_arch = "wasm32")]
mod remembered {
    const KEY: &str = "neowar.session";

    fn storage() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok()?
    }

    pub fn load() -> Option<(String, String)> {
        let text = storage()?.get_item(KEY).ok()??;
        let (username, token) = text.split_once('\n')?;
        Some((username.to_owned(), token.to_owned()))
    }

    pub fn save(username: &str, token: &str) {
        if let Some(storage) = storage() {
            let _ = storage.set_item(KEY, &format!("{username}\n{token}"));
        }
    }

    pub fn forget() {
        if let Some(storage) = storage() {
            let _ = storage.remove_item(KEY);
        }
    }
}

/// The desktop client keeps nothing: several can run side by side, each
/// signed in as someone else.
#[cfg(not(target_arch = "wasm32"))]
mod remembered {
    pub fn load() -> Option<(String, String)> {
        None
    }

    pub fn save(_username: &str, _token: &str) {}

    pub fn forget() {}
}

#[derive(Resource)]
struct Session {
    screen: Screen,
    client: Client,
    /// The call in flight, if any. Network calls never run on the main thread.
    pending: Option<Mutex<Receiver<Outcome>>>,
    /// The background session check in flight, if any. It never blocks the screen.
    check: Option<Mutex<Receiver<Result<UserInfo, Error>>>>,
    check_timer: Timer,
    /// The last session check could not reach the server.
    offline: bool,
    error: Option<String>,

    server: String,
    username: String,
    password: String,
    new_password: String,
    confirm_password: String,
    /// "Stay signed in" is ticked.
    remember: bool,
    me: Option<UserInfo>,
    /// For a guest: the seconds left before the game starts again.
    guest_left: Option<f32>,
}

impl Default for Session {
    fn default() -> Self {
        let server = default_server();
        let mut session = Self {
            screen: Screen::Login,
            client: Client::new(&server),
            pending: None,
            check: None,
            check_timer: Timer::from_seconds(SESSION_CHECK_SECONDS, TimerMode::Repeating),
            offline: false,
            error: None,
            server,
            username: String::new(),
            password: String::new(),
            new_password: String::new(),
            confirm_password: String::new(),
            remember: false,
            me: None,
            guest_left: None,
        };
        // A session kept from the last visit: ask the server whether it stands.
        if let Some((username, token)) = remembered::load() {
            session.client = session.client.with_token(token);
            session.username = username;
            session.remember = true;
            let client = session.client.clone();
            session.pending = Some(Mutex::new(neowar_net::spawn(async move {
                Outcome::Resumed(client.me().await)
            })));
        }
        session
    }
}

impl Session {
    fn start(&mut self, call: Receiver<Outcome>) {
        self.error = None;
        self.pending = Some(Mutex::new(call));
    }

    /// Back to the sign-in screen, keeping what the player typed there. The
    /// session kept for the next visit is over too.
    fn reset(&mut self) {
        remembered::forget();
        *self = Self {
            server: self.server.clone(),
            username: self.username.clone(),
            remember: self.remember,
            ..Self::default()
        };
    }

    /// Starts a guest game in the server's sandbox. Nothing of it is kept
    /// for the next visit.
    fn play_as_guest(&mut self) {
        let sandbox = format!("{}/sandbox", self.server.trim_end_matches('/'));
        self.client = Client::new(sandbox);
        let client = self.client.clone();
        self.start(neowar_net::spawn(async move {
            Outcome::LoggedIn(client.guest().await)
        }));
    }

    /// The server no longer knows this session: say why and ask to sign in
    /// again. A guest's time was up: the next game starts at once.
    fn signed_out_by_server(&mut self) {
        let guest = self.guest_left.is_some();
        self.reset();
        if guest {
            self.play_as_guest();
            self.error =
                Some("Your guest time was up. The game has started again from nothing.".into());
            return;
        }
        self.error = Some(
            "You were signed out: this account signed in somewhere else, or the session expired."
                .into(),
        );
    }

    /// While signed in, asks the server now and then whether the session still stands.
    fn check_session(&mut self, time: &Time) {
        if matches!(self.screen, Screen::Login) {
            return;
        }
        if let Some(left) = &mut self.guest_left {
            *left = (*left - time.delta_secs()).max(0.0);
        }
        if let Some(result) = self
            .check
            .as_ref()
            .and_then(|check| check.lock().unwrap().try_recv().ok())
        {
            self.check = None;
            if is_signed_out(&result) {
                self.signed_out_by_server();
                return;
            }
            self.offline = matches!(result, Err(Error::Transport(_)));
        }
        if self.check_timer.tick(time.delta()).just_finished() && self.check.is_none() {
            let client = self.client.clone();
            self.check = Some(Mutex::new(neowar_net::spawn(
                async move { client.me().await },
            )));
        }
    }

    fn sign_out(&mut self) {
        // Best effort: the session also expires on its own.
        let client = self.client.clone();
        drop(neowar_net::spawn(async move { client.logout().await }));
        self.reset();
    }

    fn receive(&mut self) {
        let Some(outcome) = self
            .pending
            .as_ref()
            .and_then(|pending| pending.lock().unwrap().try_recv().ok())
        else {
            return;
        };
        self.pending = None;
        match outcome {
            Outcome::LoggedIn(Ok(response)) => {
                self.guest_left = response.guest_seconds.map(|seconds| seconds as f32);
                if self.remember && self.guest_left.is_none() {
                    remembered::save(&response.user.username, &response.token);
                }
                self.client = self.client.with_token(response.token);
                if response.user.must_change_password {
                    self.screen = Screen::ChangePassword;
                } else {
                    self.password.clear();
                    self.screen = Screen::Home;
                }
                self.me = Some(response.user);
            }
            Outcome::Resumed(Ok(user)) => {
                self.me = Some(user);
                self.screen = Screen::Home;
            }
            // It ended meanwhile: sign in as usual.
            Outcome::Resumed(result @ Err(_)) if is_signed_out(&result) => {
                remembered::forget();
                self.client = Client::new(&self.server);
            }
            Outcome::PasswordChanged(Ok(())) => {
                self.password.clear();
                self.new_password.clear();
                self.confirm_password.clear();
                self.screen = Screen::Home;
            }
            Outcome::PasswordChanged(result @ Err(_)) if is_signed_out(&result) => {
                self.signed_out_by_server();
            }
            Outcome::LoggedIn(Err(error))
            | Outcome::Resumed(Err(error))
            | Outcome::PasswordChanged(Err(error)) => {
                self.error = Some(error.to_string());
            }
        }
    }
}

/// Whether the server refused a call because the session is gone.
fn is_signed_out<T>(result: &Result<T, Error>) -> bool {
    matches!(result, Err(error) if error.code() == Some("unauthorized"))
}

fn password_field(text: &mut String) -> egui::TextEdit<'_> {
    egui::TextEdit::singleline(text).password(true)
}

fn session_ui(
    mut contexts: EguiContexts,
    mut session: ResMut<Session>,
    mut island: ResMut<Island>,
    mut map: ResMut<WorldMap>,
    time: Res<Time>,
) -> Result {
    let session = &mut *session;
    session.receive();
    session.check_session(&time);
    let ctx = contexts.ctx_mut()?;
    // Signing in is the whole screen's business, so its panel is larger
    // than the pane that shares the screen with the island.
    let signing_in = !matches!(session.screen, Screen::Home);
    if !signing_in {
        rail(ctx, &mut island, &mut map);
    }
    // In the game the window is the rail's Status panel, beside the rail.
    let (anchor, offset) = match session.screen {
        Screen::Home => (egui::Align2::LEFT_TOP, island.panel_at),
        _ => (egui::Align2::CENTER_CENTER, egui::Vec2::ZERO),
    };
    let mut title = egui::RichText::new(if signing_in { "Neo War" } else { "Status" });
    if signing_in {
        title = title.size(26.0);
    }
    let mut window = egui::Window::new(title)
        .anchor(anchor, offset)
        .collapsible(false)
        .resizable(false);
    if signing_in {
        window = window.default_width(460.0);
    }
    let shown = signing_in || island.shows == Some(Rail::Status);
    let window = shown.then(|| {
        window.show(ctx, |ui| {
            if signing_in {
                larger(ui.style_mut());
            }
            // The pane is never taller than the screen: what does not fit
            // is reached by scrolling.
            let room = (ctx.content_rect().height() - 80.0).max(120.0);
            ui.add_enabled_ui(session.pending.is_none(), |ui| match session.screen {
                Screen::Login => login_screen(ui, session),
                Screen::ChangePassword => change_password_screen(ui, session),
                Screen::Home => {
                    let pane = egui::ScrollArea::vertical().max_height(room);
                    pane.show(ui, |ui| home_screen(ui, session, &mut island, &mut map));
                }
            });
            if session.pending.is_some() {
                ui.spinner();
            }
            if let Some(error) = &session.error {
                ui.colored_label(ui.visuals().error_fg_color, error);
            }
        })
    });
    if let (Some(Some(window)), false) = (window, signing_in) {
        island.panel_rect = Some(window.response.rect);
    }
    if matches!(session.screen, Screen::Home) {
        // With the Status panel shut, what went wrong is still said.
        island.trouble = match session.offline {
            true => Some(NO_CONNECTION.to_owned()),
            false => session.error.clone(),
        };
        island.windows(ctx);
        map.windows(ctx, &mut island);
    }
    Ok(())
}

/// The rail down the left of the screen: a strip each for Status, Research,
/// the Stronghold and Reports. Hovering over a strip shows its panel beside the rail for
/// as long as the pointer stays on the strip or the panel; a click keeps it.
fn rail(ctx: &egui::Context, island: &mut Island, map: &mut WorldMap) {
    let top = 14.0 + island.hud_height;
    let last_panel = island.panel_rect.take();
    let kept = if island.show_tech {
        Some(Rail::Research)
    } else if island.show_stronghold {
        Some(Rail::Stronghold)
    } else if map.show_reports {
        Some(Rail::Reports)
    } else {
        (!island.status_shut).then_some(Rail::Status)
    };
    let unread = island.state.as_ref().map_or(0, |state| state.unread_raids);
    let (mut hovered, mut clicked) = (None, None);
    let drawn = egui::Area::new(egui::Id::new("rail"))
        .anchor(egui::Align2::LEFT_TOP, egui::vec2(8.0, top))
        .show(ctx, |ui| {
            egui::Frame::window(ui.style()).show(ui, |ui| {
                let strips = [
                    (Rail::Status, "🏠 Status".to_owned()),
                    (Rail::Research, "🔬 Research".to_owned()),
                    (Rail::Stronghold, "🏰 Stronghold".to_owned()),
                    (
                        Rail::Reports,
                        match unread {
                            0 => "✉ Reports".to_owned(),
                            unread => format!("✉ Reports ({unread})"),
                        },
                    ),
                ];
                for (which, label) in strips {
                    let label = egui::RichText::new(label).size(16.0);
                    let strip = egui::Button::new(label).selected(kept == Some(which));
                    let strip = ui.add_sized([132.0, 36.0], strip);
                    if strip.hovered() {
                        hovered = Some(which);
                    }
                    if strip.clicked() {
                        clicked = Some(which);
                    }
                }
            });
        });
    let rail = drawn.response.rect;

    if let Some(which) = clicked {
        let open = kept != Some(which);
        island.show_tech = open && which == Rail::Research;
        island.show_stronghold = open && which == Rail::Stronghold;
        map.show_reports = open && which == Rail::Reports;
        island.status_shut = !(open && which == Rail::Status) && which == Rail::Status;
        if open && which == Rail::Reports {
            map.open_reports(island);
        }
    }
    let was = island.peek;
    if hovered.is_some() {
        island.peek = hovered;
    } else if island.peek.is_some() {
        // Still looking as long as the pointer is on the panel, or on the
        // way to it.
        let on = |rect: egui::Rect| {
            ctx.pointer_latest_pos()
                .is_some_and(|at| rect.expand(10.0).contains(at))
        };
        if !(on(rail) || last_panel.is_some_and(on)) {
            island.peek = None;
        }
    }
    if island.peek == Some(Rail::Reports) && was != island.peek {
        map.want_report = true;
    }
    let kept = if island.show_tech {
        Some(Rail::Research)
    } else if island.show_stronghold {
        Some(Rail::Stronghold)
    } else if map.show_reports {
        Some(Rail::Reports)
    } else {
        (!island.status_shut).then_some(Rail::Status)
    };
    island.shows = island.peek.or(kept);
    island.panel_at = egui::vec2(rail.right() + 6.0, top);
}

/// Whether the pointer belongs to a window rather than to the island. It is
/// asked before each frame's input is used, about where the pointer is now:
/// what egui itself reports is a frame old, and a tap arrives and presses in
/// the same frame.
fn pointer_over_ui(
    mut island: ResMut<Island>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut contexts: EguiContexts,
) {
    let Ok(ctx) = contexts.ctx_mut() else { return };
    // The background layer covers the whole screen; only windows count.
    let over_window = window.cursor_position().is_some_and(|at| {
        ctx.layer_id_at(egui::pos2(at.x, at.y))
            .is_some_and(|layer| layer.order != egui::Order::Background)
    });
    island.pointer_over_ui = over_window || ctx.egui_is_using_pointer();
}

/// Says `text` in a small frame beside the pointer: what the thing under it
/// is. Drawn clear of the pointer, so it never counts as a window under it.
fn pointer_hint(ctx: &egui::Context, text: &str) {
    let Some(at) = ctx.pointer_latest_pos() else {
        return;
    };
    egui::Area::new(egui::Id::new("pointer_hint"))
        .order(egui::Order::Tooltip)
        .fixed_pos(at + egui::vec2(16.0, 20.0))
        .interactable(false)
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                // Near the edge of the screen it would otherwise be folded
                // into a column a word wide.
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                ui.label(text);
            });
        });
}

/// How far above the bottom of the screen a window or the dock sits: clear
/// of the status bar, which only the desktop client has.
const ABOVE_BAR: f32 = 8.0 + BAR_HEIGHT;

/// How tall the status bar along the bottom of the screen is.
const BAR_HEIGHT: f32 = 40.0;

/// The status bar along the bottom of the screen: the version on the left;
/// in the right corner whatever `items` draws first (the desktop's Settings
/// button), then God Mode for an admin, then Sign out while signed in, then what `items` draws when
/// asked again (the update notice).
fn status_bar(
    ctx: &egui::Context,
    session: &mut Session,
    god: &mut god::GodMode,
    items: &mut dyn FnMut(&mut egui::Ui, bool),
) {
    let screen = ctx.content_rect();
    egui::Area::new(egui::Id::new("status_bar"))
        .fixed_pos(egui::pos2(screen.left(), screen.bottom() - BAR_HEIGHT))
        .show(ctx, |ui| {
            let frame = egui::Frame::new()
                .fill(ui.visuals().panel_fill)
                .stroke(ui.visuals().window_stroke)
                .inner_margin(egui::Margin::symmetric(10, 0));
            frame.show(ui, |ui| {
                ui.set_width(screen.width() - 20.0);
                ui.set_height(BAR_HEIGHT);
                ui.horizontal_centered(|ui| {
                    let version = neowar_shared::version::CURRENT;
                    ui.label(format!("Neo War {version}"));
                    let right = egui::Layout::right_to_left(egui::Align::Center);
                    ui.with_layout(right, |ui| {
                        ui.spacing_mut().button_padding = egui::vec2(10.0, 5.0);
                        items(ui, false);
                        if god::allowed(session) {
                            let label = egui::RichText::new("⚡ God Mode").size(16.0);
                            let button = egui::Button::new(label).selected(god.open);
                            if ui.add(button).clicked() {
                                god.open = !god.open;
                            }
                        }
                        if matches!(session.screen, Screen::Home) {
                            let label = egui::RichText::new("🚪 Sign out").size(16.0);
                            if ui.button(label).clicked() {
                                session.sign_out();
                            }
                        }
                        items(ui, true);
                    });
                });
            });
        });
}

/// The browser has no Settings: its bar holds the version and Sign out.
#[cfg(target_arch = "wasm32")]
fn browser_bar(
    mut contexts: EguiContexts,
    mut session: ResMut<Session>,
    mut god: ResMut<god::GodMode>,
) -> Result {
    status_bar(contexts.ctx_mut()?, &mut session, &mut god, &mut |_, _| {});
    Ok(())
}

/// Text, fields and buttons half as large again, for the sign-in panel.
fn larger(style: &mut egui::Style) {
    for font in style.text_styles.values_mut() {
        font.size *= 1.5;
    }
    let spacing = &mut style.spacing;
    spacing.item_spacing = egui::vec2(12.0, 10.0);
    spacing.button_padding = egui::vec2(14.0, 8.0);
    spacing.interact_size.y = 34.0;
    spacing.text_edit_width = 360.0;
}

fn login_screen(ui: &mut egui::Ui, session: &mut Session) {
    egui::Grid::new("login").num_columns(2).show(ui, |ui| {
        // A browser always plays on the server that served the page.
        if cfg!(not(target_arch = "wasm32")) {
            ui.label("Server");
            ui.text_edit_singleline(&mut session.server);
            ui.end_row();
        }
        ui.label("Username");
        ui.text_edit_singleline(&mut session.username);
        ui.end_row();
        ui.label("Password");
        ui.add(password_field(&mut session.password));
        ui.end_row();
    });
    // Only a browser keeps a session: see `remembered`.
    if cfg!(target_arch = "wasm32") {
        ui.checkbox(&mut session.remember, "Stay signed in")
            .on_hover_text(
                "Keeps you signed in on this device for up to a week. Your password is not stored.",
            );
    }
    if ui.button("Sign in").clicked() {
        session.client = Client::new(&session.server);
        let (client, username, password) = (
            session.client.clone(),
            session.username.clone(),
            session.password.clone(),
        );
        session.start(neowar_net::spawn(async move {
            Outcome::LoggedIn(client.login(&username, &password).await)
        }));
    }
    ui.separator();
    let guest = ui.button("Play as guest").on_hover_text(
        "Try the game without an account, against computer players. \
         After 15 minutes it starts again from nothing.",
    );
    if guest.clicked() {
        session.play_as_guest();
    }
}

fn change_password_screen(ui: &mut egui::Ui, session: &mut Session) {
    ui.label("You must choose a new password before playing.");
    egui::Grid::new("change_password")
        .num_columns(2)
        .show(ui, |ui| {
            ui.label("New password");
            ui.add(password_field(&mut session.new_password));
            ui.end_row();
            ui.label("Repeat it");
            ui.add(password_field(&mut session.confirm_password));
            ui.end_row();
        });
    ui.horizontal(|ui| {
        if ui.button("Change password").clicked() {
            if session.new_password != session.confirm_password {
                session.error = Some("The two passwords do not match.".into());
            } else {
                let (client, current, new) = (
                    session.client.clone(),
                    session.password.clone(),
                    session.new_password.clone(),
                );
                session.start(neowar_net::spawn(async move {
                    Outcome::PasswordChanged(client.change_password(&current, &new).await)
                }));
            }
        }
        if ui.button("Sign out").clicked() {
            session.sign_out();
        }
    });
}

const NO_CONNECTION: &str = "No connection to the server. Trying again…";

fn home_screen(ui: &mut egui::Ui, session: &mut Session, island: &mut Island, map: &mut WorldMap) {
    if let Some(left) = session.guest_left {
        let left = left.ceil() as u32;
        ui.label(format!(
            "Playing as a guest. The game starts again in {}:{:02}.",
            left / 60,
            left % 60
        ));
    } else if let Some(me) = &session.me {
        ui.label(format!(
            "Signed in as {} ({}).",
            me.username,
            me.role.as_str()
        ));
    }
    if session.offline {
        ui.colored_label(ui.visuals().warn_fg_color, NO_CONNECTION);
    }
    map.switch(ui, island);
    island.summary(ui);
}
