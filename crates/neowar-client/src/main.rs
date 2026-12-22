//! Neo War game client. So far: sign in, forced password change, and an
//! empty signed-in screen. The island arrives in the next milestone.

use std::sync::Mutex;
use std::sync::mpsc::Receiver;

use bevy::prelude::*;
use bevy_egui::{EguiContexts, EguiPlugin, EguiPrimaryContextPass, egui};
use neowar_net::{Client, Error};
use neowar_shared::protocol::{LoginResponse, UserInfo};

fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Neo War".into(),
                ..default()
            }),
            ..default()
        }))
        .add_plugins(EguiPlugin::default())
        .init_resource::<Session>()
        .add_systems(Startup, spawn_camera)
        .add_systems(EguiPrimaryContextPass, session_ui)
        .run();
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
    PasswordChanged(Result<(), Error>),
}

#[derive(Resource)]
struct Session {
    screen: Screen,
    client: Client,
    /// The call in flight, if any. Network calls never run on the main thread.
    pending: Option<Mutex<Receiver<Outcome>>>,
    error: Option<String>,

    server: String,
    username: String,
    password: String,
    new_password: String,
    confirm_password: String,
    me: Option<UserInfo>,
}

impl Default for Session {
    fn default() -> Self {
        let server = "http://127.0.0.1:8080".to_owned();
        Self {
            screen: Screen::Login,
            client: Client::new(&server),
            pending: None,
            error: None,
            server,
            username: String::new(),
            password: String::new(),
            new_password: String::new(),
            confirm_password: String::new(),
            me: None,
        }
    }
}

impl Session {
    fn start(&mut self, call: impl Future<Output = Outcome> + Send + 'static) {
        self.error = None;
        self.pending = Some(Mutex::new(neowar_net::spawn(call)));
    }

    fn sign_out(&mut self) {
        // Best effort: the session also expires on its own.
        let client = self.client.clone();
        drop(neowar_net::spawn(async move { client.logout().await }));
        *self = Self {
            server: self.server.clone(),
            username: self.username.clone(),
            ..Self::default()
        };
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
                self.client = self.client.with_token(response.token);
                if response.user.must_change_password {
                    self.screen = Screen::ChangePassword;
                } else {
                    self.password.clear();
                    self.screen = Screen::Home;
                }
                self.me = Some(response.user);
            }
            Outcome::PasswordChanged(Ok(())) => {
                self.password.clear();
                self.new_password.clear();
                self.confirm_password.clear();
                self.screen = Screen::Home;
            }
            Outcome::LoggedIn(Err(error)) | Outcome::PasswordChanged(Err(error)) => {
                self.error = Some(error.to_string());
            }
        }
    }
}

fn password_field(text: &mut String) -> egui::TextEdit<'_> {
    egui::TextEdit::singleline(text).password(true)
}

fn session_ui(mut contexts: EguiContexts, mut session: ResMut<Session>) -> Result {
    let session = &mut *session;
    session.receive();
    egui::Window::new("Neo War")
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .collapsible(false)
        .resizable(false)
        .show(contexts.ctx_mut()?, |ui| {
            ui.add_enabled_ui(session.pending.is_none(), |ui| match session.screen {
                Screen::Login => login_screen(ui, session),
                Screen::ChangePassword => change_password_screen(ui, session),
                Screen::Home => home_screen(ui, session),
            });
            if session.pending.is_some() {
                ui.spinner();
            }
            if let Some(error) = &session.error {
                ui.colored_label(ui.visuals().error_fg_color, error);
            }
        });
    Ok(())
}

fn login_screen(ui: &mut egui::Ui, session: &mut Session) {
    egui::Grid::new("login").num_columns(2).show(ui, |ui| {
        ui.label("Server");
        ui.text_edit_singleline(&mut session.server);
        ui.end_row();
        ui.label("Username");
        ui.text_edit_singleline(&mut session.username);
        ui.end_row();
        ui.label("Password");
        ui.add(password_field(&mut session.password));
        ui.end_row();
    });
    if ui.button("Sign in").clicked() {
        session.client = Client::new(&session.server);
        let (client, username, password) = (
            session.client.clone(),
            session.username.clone(),
            session.password.clone(),
        );
        session.start(async move { Outcome::LoggedIn(client.login(&username, &password).await) });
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
                session.start(async move {
                    Outcome::PasswordChanged(client.change_password(&current, &new).await)
                });
            }
        }
        if ui.button("Sign out").clicked() {
            session.sign_out();
        }
    });
}

fn home_screen(ui: &mut egui::Ui, session: &mut Session) {
    if let Some(me) = &session.me {
        ui.label(format!(
            "Signed in as {} ({}).",
            me.username,
            me.role.as_str()
        ));
    }
    ui.label("Your island is not built yet.");
    if ui.button("Sign out").clicked() {
        session.sign_out();
    }
}
