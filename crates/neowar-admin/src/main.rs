//! Neo War admin client: sign in as an administrator, manage accounts, edit
//! the game config, inspect players and see what the server is doing.

mod game;

use std::sync::mpsc::Receiver;

use eframe::egui;
use neowar_net::{Client, Error};
use neowar_shared::protocol::{
    ConfigResponse, ConfigVersionInfo, CreateUserRequest, LoginResponse, MetricsResponse, Role,
    StateResponse, UpdateUserRequest, UserInfo,
};
use neowar_shared::state::{PlayerState, Resources};

fn main() -> eframe::Result {
    eframe::run_native(
        "Neo War Admin",
        eframe::NativeOptions::default(),
        Box::new(|_| Ok(Box::new(AdminApp::default()))),
    )
}

enum Screen {
    Login,
    ChangePassword,
    Users,
}

/// The pages of the signed-in screen.
#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Accounts,
    Config,
    Player,
    Server,
}

/// What a finished background call hands back to the user interface.
enum Outcome {
    /// The live config and the list of versions.
    Config(Result<(ConfigResponse, Vec<ConfigVersionInfo>), Error>),
    /// An old version, to put in the editor.
    OldConfig(Result<ConfigResponse, Error>),
    ConfigSaved(Result<ConfigResponse, Error>),
    Player(Result<StateResponse, Error>),
    Metrics(Result<MetricsResponse, Error>),
    LoggedIn(Result<LoginResponse, Error>),
    PasswordChanged(Result<(), Error>),
    Users(Result<Vec<UserInfo>, Error>),
    /// A user was created or changed; the list is reloaded on success.
    UserSaved(Result<UserInfo, Error>),
}

struct AdminApp {
    screen: Screen,
    client: Client,
    /// The call in flight, if any. Inputs are disabled while it runs.
    pending: Option<Receiver<Outcome>>,
    error: Option<String>,

    server: String,
    username: String,
    password: String,
    new_password: String,
    confirm_password: String,

    me: Option<UserInfo>,
    users: Vec<UserInfo>,
    new_user: CreateUserRequest,
    /// The user whose password is being reset, and the new temporary password.
    reset: Option<(i64, String)>,

    tab: Tab,
    /// The newest config version the server has, once loaded.
    live_version: Option<i32>,
    /// The config being edited, as text.
    config_text: String,
    config_note: Option<String>,
    history: Vec<ConfigVersionInfo>,
    /// The player being inspected: who is asked for, then their state.
    player: Option<(i64, PlayerState)>,
    player_text: String,
    inspecting: i64,
    grant: Resources,
    /// What the server counted when last asked.
    metrics: Option<MetricsResponse>,
}

impl Default for AdminApp {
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
            users: Vec::new(),
            new_user: blank_user(),
            reset: None,
            tab: Tab::Accounts,
            live_version: None,
            config_text: String::new(),
            config_note: None,
            history: Vec::new(),
            player: None,
            player_text: String::new(),
            inspecting: 0,
            grant: Resources::default(),
            metrics: None,
        }
    }
}

fn pretty(value: &impl serde::Serialize) -> String {
    serde_json::to_string_pretty(value).unwrap_or_default()
}

fn blank_user() -> CreateUserRequest {
    CreateUserRequest {
        username: String::new(),
        password: String::new(),
        role: Role::Player,
    }
}

fn password_field(text: &mut String) -> egui::TextEdit<'_> {
    egui::TextEdit::singleline(text).password(true)
}

impl eframe::App for AdminApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.receive();
        if self.pending.is_some() {
            ui.ctx().request_repaint();
        }
        egui::CentralPanel::default().show(ui, |ui| {
            // Above the page: a long config or island pushes what is below it
            // off the window.
            ui.horizontal_wrapped(|ui| {
                ui.heading("Neo War Admin");
                if self.pending.is_some() {
                    ui.spinner();
                }
                if let Some(error) = &self.error {
                    ui.colored_label(ui.visuals().error_fg_color, error);
                }
            });
            ui.separator();
            ui.add_enabled_ui(self.pending.is_none(), |ui| match self.screen {
                Screen::Login => self.login_screen(ui),
                Screen::ChangePassword => self.change_password_screen(ui),
                Screen::Users => self.signed_in_screen(ui),
            });
        });
    }
}

impl AdminApp {
    /// Starts a background call. Its outcome arrives in [`Self::receive`].
    fn start(&mut self, call: impl Future<Output = Outcome> + Send + 'static) {
        self.error = None;
        self.pending = Some(neowar_net::spawn(call));
    }

    fn load_users(&mut self) {
        let client = self.client.clone();
        self.start(async move { Outcome::Users(client.list_users().await) });
    }

    fn load_metrics(&mut self) {
        let client = self.client.clone();
        self.start(async move { Outcome::Metrics(client.metrics().await) });
    }

    fn update_user(&mut self, id: i64, request: UpdateUserRequest) {
        let client = self.client.clone();
        self.start(async move { Outcome::UserSaved(client.update_user(id, &request).await) });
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
            .and_then(|pending| pending.try_recv().ok())
        else {
            return;
        };
        self.pending = None;
        match outcome {
            Outcome::LoggedIn(Ok(response)) if response.user.role != Role::Admin => {
                self.client = self.client.with_token(response.token);
                self.sign_out();
                self.error = Some("This account is not an administrator.".into());
            }
            Outcome::LoggedIn(Ok(response)) => {
                self.client = self.client.with_token(response.token);
                if response.user.must_change_password {
                    self.screen = Screen::ChangePassword;
                } else {
                    self.password.clear();
                    self.screen = Screen::Users;
                    self.load_users();
                }
                self.me = Some(response.user);
            }
            Outcome::PasswordChanged(Ok(())) => {
                self.password.clear();
                self.new_password.clear();
                self.confirm_password.clear();
                self.screen = Screen::Users;
                self.load_users();
            }
            Outcome::Users(Ok(users)) => self.users = users,
            Outcome::UserSaved(Ok(_)) => {
                self.new_user = blank_user();
                self.reset = None;
                self.load_users();
            }
            Outcome::Config(Ok((live, history))) => {
                self.live_version = Some(live.version);
                self.config_text = pretty(&live.config);
                self.config_note = Some(format!("Editing version {}.", live.version));
                self.history = history;
            }
            Outcome::OldConfig(Ok(old)) => {
                self.config_text = pretty(&old.config);
                self.config_note = Some(format!(
                    "Editing a copy of version {}. Save to make it the live version.",
                    old.version
                ));
            }
            Outcome::ConfigSaved(Ok(_)) => self.load_config(),
            Outcome::Player(Ok(response)) => {
                self.player_text = pretty(&response.state);
                self.player = Some((self.inspecting, response.state));
            }
            Outcome::Metrics(Ok(metrics)) => self.metrics = Some(metrics),
            Outcome::Config(Err(error))
            | Outcome::OldConfig(Err(error))
            | Outcome::ConfigSaved(Err(error))
            | Outcome::Player(Err(error))
            | Outcome::Metrics(Err(error))
            | Outcome::LoggedIn(Err(error))
            | Outcome::PasswordChanged(Err(error))
            | Outcome::Users(Err(error))
            | Outcome::UserSaved(Err(error)) => self.error = Some(error.to_string()),
        }
    }

    fn login_screen(&mut self, ui: &mut egui::Ui) {
        egui::Grid::new("login").num_columns(2).show(ui, |ui| {
            ui.label("Server");
            ui.text_edit_singleline(&mut self.server);
            ui.end_row();
            ui.label("Username");
            ui.text_edit_singleline(&mut self.username);
            ui.end_row();
            ui.label("Password");
            ui.add(password_field(&mut self.password));
            ui.end_row();
        });
        if ui.button("Sign in").clicked() {
            self.client = Client::new(&self.server);
            let (client, username, password) = (
                self.client.clone(),
                self.username.clone(),
                self.password.clone(),
            );
            self.start(async move { Outcome::LoggedIn(client.login(&username, &password).await) });
        }
    }

    fn change_password_screen(&mut self, ui: &mut egui::Ui) {
        ui.label("You must choose a new password before continuing.");
        egui::Grid::new("change_password")
            .num_columns(2)
            .show(ui, |ui| {
                ui.label("New password");
                ui.add(password_field(&mut self.new_password));
                ui.end_row();
                ui.label("Repeat it");
                ui.add(password_field(&mut self.confirm_password));
                ui.end_row();
            });
        ui.horizontal(|ui| {
            if ui.button("Change password").clicked() {
                if self.new_password != self.confirm_password {
                    self.error = Some("The two passwords do not match.".into());
                } else {
                    let (client, current, new) = (
                        self.client.clone(),
                        self.password.clone(),
                        self.new_password.clone(),
                    );
                    self.start(async move {
                        Outcome::PasswordChanged(client.change_password(&current, &new).await)
                    });
                }
            }
            if ui.button("Sign out").clicked() {
                self.sign_out();
            }
        });
    }

    fn signed_in_screen(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if let Some(me) = &self.me {
                ui.label(format!("Signed in as {}", me.username));
            }
            let before = self.tab;
            ui.selectable_value(&mut self.tab, Tab::Accounts, "Accounts");
            ui.selectable_value(&mut self.tab, Tab::Config, "Game config");
            ui.selectable_value(&mut self.tab, Tab::Player, "Player");
            ui.selectable_value(&mut self.tab, Tab::Server, "Server");
            if self.tab != before {
                self.error = None;
            }
            if self.tab == Tab::Server && before != Tab::Server {
                self.load_metrics();
            }
            if self.tab == Tab::Config && before != Tab::Config && self.live_version.is_none() {
                self.load_config();
            }
            if ui.button("Sign out").clicked() {
                self.sign_out();
            }
        });
        ui.separator();
        match self.tab {
            Tab::Accounts => self.users_screen(ui),
            Tab::Config => self.config_screen(ui),
            Tab::Player => self.player_screen(ui),
            Tab::Server => self.server_screen(ui),
        }
    }

    /// What the server is doing, as of the last time it was asked.
    fn server_screen(&mut self, ui: &mut egui::Ui) {
        if ui.button("Refresh").clicked() {
            self.load_metrics();
        }
        let Some(metrics) = &self.metrics else { return };
        let up = metrics.server_time - metrics.started_at;
        let average = metrics
            .request_ms
            .checked_div(metrics.requests)
            .unwrap_or(0);
        let rows = [
            (
                "Running for",
                format!("{} h {} min", up.num_hours(), up.num_minutes() % 60),
            ),
            (
                "Started",
                metrics.started_at.format("%Y-%m-%d %H:%M UTC").to_string(),
            ),
            (
                "Accounts",
                format!(
                    "{} ({} disabled)",
                    metrics.accounts, metrics.disabled_accounts
                ),
            ),
            ("Players connected now", metrics.connected.to_string()),
            ("Marches on the map now", metrics.marches.to_string()),
            (
                "Calls answered since the start",
                metrics.requests.to_string(),
            ),
            ("  refused", metrics.client_errors.to_string()),
            ("  failed in the server", metrics.server_errors.to_string()),
            ("  average time", format!("{average} ms")),
            (
                "March steps resolved since the start",
                metrics.march_steps.to_string(),
            ),
            ("  march loop failures", metrics.march_failures.to_string()),
        ];
        egui::Grid::new("server")
            .num_columns(2)
            .striped(true)
            .show(ui, |ui| {
                for (name, value) in rows {
                    ui.label(name);
                    ui.label(value);
                    ui.end_row();
                }
            });
    }

    fn users_screen(&mut self, ui: &mut egui::Ui) {
        let my_id = self.me.as_ref().map(|me| me.id);
        if ui.button("Refresh").clicked() {
            self.load_users();
        }

        // Collected here and applied after the table, which borrows `self.users`.
        let mut update: Option<(i64, UpdateUserRequest)> = None;
        let mut inspect = None;
        egui::Grid::new("users")
            .num_columns(5)
            .striped(true)
            .show(ui, |ui| {
                for heading in ["Username", "Role", "Status", "Created", "Actions"] {
                    ui.strong(heading);
                }
                ui.end_row();
                for user in &self.users {
                    ui.label(&user.username);
                    ui.label(user.role.as_str());
                    ui.label(match (user.disabled, user.must_change_password) {
                        (true, _) => "disabled",
                        (false, true) => "must change password",
                        (false, false) => "active",
                    });
                    ui.label(user.created_at.format("%Y-%m-%d %H:%M").to_string());
                    ui.horizontal(|ui| {
                        // The server refuses these on your own account; do not offer them.
                        if Some(user.id) != my_id {
                            let toggle = if user.disabled { "Enable" } else { "Disable" };
                            if ui.button(toggle).clicked() {
                                let request = UpdateUserRequest {
                                    disabled: Some(!user.disabled),
                                    ..Default::default()
                                };
                                update = Some((user.id, request));
                            }
                            let (label, role) = match user.role {
                                Role::Player => ("Make admin", Role::Admin),
                                Role::Admin => ("Make player", Role::Player),
                            };
                            if ui.button(label).clicked() {
                                update = Some((
                                    user.id,
                                    UpdateUserRequest {
                                        role: Some(role),
                                        ..Default::default()
                                    },
                                ));
                            }
                        }
                        if ui.button("Reset password").clicked() {
                            self.reset = Some((user.id, String::new()));
                        }
                        if ui.button("Inspect").clicked() {
                            inspect = Some(user.id);
                        }
                    });
                    ui.end_row();
                }
            });

        if let Some((id, password)) = &mut self.reset {
            let id = *id;
            let name = self
                .users
                .iter()
                .find(|user| user.id == id)
                .map_or("", |user| user.username.as_str());
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(format!("Temporary password for {name}"));
                ui.add(password_field(password));
                if ui.button("Reset").clicked() {
                    update = Some((
                        id,
                        UpdateUserRequest {
                            password: Some(password.clone()),
                            ..Default::default()
                        },
                    ));
                }
            });
            if ui.button("Cancel").clicked() {
                self.reset = None;
            }
        }
        if let Some((id, request)) = update {
            self.update_user(id, request);
        }
        if let Some(id) = inspect {
            self.inspect(id);
        }

        ui.separator();
        ui.strong("New account");
        ui.horizontal_wrapped(|ui| {
            ui.label("Username");
            ui.text_edit_singleline(&mut self.new_user.username);
            ui.label("Temporary password");
            ui.add(password_field(&mut self.new_user.password));
            ui.radio_value(&mut self.new_user.role, Role::Player, "Player");
            ui.radio_value(&mut self.new_user.role, Role::Admin, "Admin");
            if ui.button("Create").clicked() {
                let (client, request) = (self.client.clone(), self.new_user.clone());
                self.start(async move { Outcome::UserSaved(client.create_user(&request).await) });
            }
        });
        ui.label("New and reset accounts must change their password at first sign-in.");
    }
}
