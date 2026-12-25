//! God Mode: what an admin can do without leaving the game. They pick a
//! player, themselves included, and set what that player owns, and they
//! edit the game's config. Both go through the admin routes, where the
//! server checks the role on every request: hiding the button from players
//! is a courtesy, not the rule.

use std::sync::Mutex;
use std::sync::mpsc::Receiver;

use bevy::prelude::*;
use bevy_egui::{EguiContexts, EguiPrimaryContextPass, egui};
use neowar_net::Error;
use neowar_shared::config::GameConfig;
use neowar_shared::protocol::{ConfigResponse, Role, SaveConfigRequest, StateResponse, UserInfo};
use neowar_shared::state::Resources;

use crate::island::Island;
use crate::{Screen, Session};

pub struct GodPlugin;

impl Plugin for GodPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GodMode>()
            .add_systems(EguiPrimaryContextPass, god_ui);
    }
}

/// What a finished background call hands back.
enum Got {
    Users(Result<Vec<UserInfo>, Error>),
    /// A player's island, as read or as just changed.
    Player(i64, Result<StateResponse, Error>),
    Config(Result<ConfigResponse, Error>),
    Saved(Result<ConfigResponse, Error>),
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Tab {
    #[default]
    Players,
    Settings,
}

#[derive(Resource, Default)]
pub struct GodMode {
    /// The window is open.
    pub open: bool,
    tab: Tab,
    pending: Option<Mutex<Receiver<Got>>>,
    /// The accounts, asked for once each time the window opens.
    users: Vec<UserInfo>,
    asked: bool,
    /// The player picked, and what they own once it has arrived: the
    /// numbers in the form start from it.
    picked: Option<i64>,
    amounts: Option<Resources>,
    /// The live config as text, and the version it was read from.
    config_text: String,
    version: Option<i32>,
    note: Option<String>,
    error: Option<String>,
}

impl GodMode {
    fn start(&mut self, call: Receiver<Got>) {
        self.note = None;
        self.error = None;
        self.pending = Some(Mutex::new(call));
    }
}

/// Whether this session may see God Mode at all.
pub fn allowed(session: &Session) -> bool {
    let admin = session.me.as_ref().is_some_and(|me| me.role == Role::Admin);
    admin && matches!(session.screen, Screen::Home)
}

fn god_ui(
    mut contexts: EguiContexts,
    session: Res<Session>,
    mut god: ResMut<GodMode>,
    mut island: ResMut<Island>,
) -> Result {
    let god = &mut *god;
    if !allowed(&session) || !god.open {
        // Shut, or signed out: the next opening starts from nothing.
        if god.open || god.asked {
            *god = GodMode::default();
        }
        return Ok(());
    }
    let me = session.me.as_ref().map(|me| me.id);
    let arrived = |waiting: &Mutex<Receiver<Got>>| waiting.lock().ok()?.try_recv().ok();
    if let Some(got) = god.pending.as_ref().and_then(arrived) {
        god.pending = None;
        match got {
            Got::Users(Ok(users)) => god.users = users,
            Got::Player(id, Ok(response)) => {
                if god.picked == Some(id) {
                    god.amounts = Some(response.state.resources);
                }
                if me == Some(id) {
                    island.refetch = true;
                }
            }
            Got::Config(Ok(live)) | Got::Saved(Ok(live)) => {
                if god.version.is_some_and(|version| version != live.version) {
                    god.note = Some(format!("Saved as version {}.", live.version));
                    island.reload = true;
                }
                god.version = Some(live.version);
                god.config_text = serde_json::to_string_pretty(&live.config).unwrap_or_default();
            }
            Got::Users(Err(error))
            | Got::Player(_, Err(error))
            | Got::Config(Err(error))
            | Got::Saved(Err(error)) => god.error = Some(error.to_string()),
        }
    }
    if !god.asked {
        god.asked = true;
        let client = session.client.clone();
        god.start(neowar_net::spawn(async move {
            Got::Users(client.list_users().await)
        }));
    }

    let ctx = contexts.ctx_mut()?;
    let mut open = true;
    egui::Window::new("⚡ God Mode")
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .collapsible(false)
        .resizable(false)
        .default_width(520.0)
        .open(&mut open)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut god.tab, Tab::Players, "Players");
                ui.selectable_value(&mut god.tab, Tab::Settings, "Game settings");
            });
            ui.separator();
            ui.add_enabled_ui(god.pending.is_none(), |ui| match god.tab {
                Tab::Players => players_tab(ui, god, &session, me),
                Tab::Settings => settings_tab(ui, god, &session),
            });
            if god.pending.is_some() {
                ui.spinner();
            }
            if let Some(note) = &god.note {
                ui.label(note);
            }
            if let Some(error) = &god.error {
                ui.colored_label(ui.visuals().error_fg_color, error);
            }
        });
    god.open = open;
    Ok(())
}

/// Pick a player and set what they own.
fn players_tab(ui: &mut egui::Ui, god: &mut GodMode, session: &Session, me: Option<i64>) {
    let mut pick = None;
    egui::ScrollArea::vertical()
        .id_salt("god_players")
        .max_height(160.0)
        .show(ui, |ui| {
            for user in &god.users {
                let you = if me == Some(user.id) { " · you" } else { "" };
                let label = format!("{} ({}){you}", user.username, user.role.as_str());
                let picked = god.picked == Some(user.id);
                if ui.selectable_label(picked, label).clicked() {
                    pick = Some(user.id);
                }
            }
        });
    if let Some(id) = pick {
        god.picked = Some(id);
        god.amounts = None;
        let client = session.client.clone();
        god.start(neowar_net::spawn(async move {
            Got::Player(id, client.player_state(id).await)
        }));
    }
    let (Some(id), Some(amounts)) = (god.picked, &mut god.amounts) else {
        ui.label("Pick a player to see and set what they own.");
        return;
    };
    ui.separator();
    egui::Grid::new("god_amounts")
        .num_columns(2)
        .show(ui, |ui| {
            for (label, amount) in [
                ("Gold", &mut amounts.gold),
                ("Food", &mut amounts.food),
                ("Oil", &mut amounts.oil),
                ("Build Tools", &mut amounts.build_tools),
                ("Tech Crates", &mut amounts.tech_crates),
                ("Gems", &mut amounts.gems),
                ("Pearls", &mut amounts.pearls),
            ] {
                ui.label(label);
                ui.add(egui::DragValue::new(amount).range(0..=1_000_000_000u64));
                ui.end_row();
            }
        });
    if ui.button("Set these amounts").clicked() {
        let (client, to) = (session.client.clone(), *amounts);
        god.start(neowar_net::spawn(async move {
            Got::Player(id, client.set_resources(id, &to).await)
        }));
    }
}

/// The whole config as text. Every number in the game is here; the server
/// checks it again when it is saved.
fn settings_tab(ui: &mut egui::Ui, god: &mut GodMode, session: &Session) {
    let Some(version) = god.version else {
        if ui.button("Load the live settings").clicked() {
            let client = session.client.clone();
            god.start(neowar_net::spawn(async move {
                Got::Config(client.get_config().await)
            }));
        }
        return;
    };
    let (mut reload, mut save) = (false, false);
    ui.horizontal(|ui| {
        ui.label(format!("Live version: {version}"));
        reload = ui.button("Reload").clicked();
        save = ui.button("Save as new version").clicked();
    });
    ui.label("Saving takes effect at once, for every player.");
    egui::ScrollArea::vertical()
        .id_salt("god_config")
        .max_height(320.0)
        .show(ui, |ui| {
            let editor = egui::TextEdit::multiline(&mut god.config_text).code_editor();
            ui.add(editor.desired_width(f32::INFINITY));
        });
    if reload {
        let client = session.client.clone();
        god.start(neowar_net::spawn(async move {
            Got::Config(client.get_config().await)
        }));
    }
    if save {
        // Catch mistakes here, where the message can point at the text.
        let config = match checked(&god.config_text) {
            Ok(config) => config,
            Err(problem) => {
                god.error = Some(problem);
                return;
            }
        };
        let client = session.client.clone();
        let request = SaveConfigRequest {
            base_version: version,
            config,
        };
        god.start(neowar_net::spawn(async move {
            Got::Saved(client.save_config(&request).await)
        }));
    }
}

/// The text as a config the game could run on, or what is wrong with it.
fn checked(text: &str) -> Result<GameConfig, String> {
    let config: GameConfig =
        serde_json::from_str(text).map_err(|error| format!("The text is not a config: {error}"))?;
    config
        .validate()
        .map_err(|problem| format!("The config is not valid: {problem}"))?;
    Ok(config)
}
