//! The game-side screens: the config editor with its history, and the player
//! inspector with grants.

use eframe::egui;
use neowar_shared::config::GameConfig;
use neowar_shared::protocol::SaveConfigRequest;
use neowar_shared::state::Resources;

use crate::{AdminApp, Outcome, Tab};

impl AdminApp {
    pub(crate) fn load_config(&mut self) {
        let client = self.client.clone();
        self.start(async move {
            let live = client.get_config().await;
            let history = client.config_history().await;
            Outcome::Config(live.and_then(|live| Ok((live, history?))))
        });
    }

    pub(crate) fn inspect(&mut self, user_id: i64) {
        self.tab = Tab::Player;
        self.inspecting = user_id;
        self.player = None;
        self.grant = Resources::default();
        let client = self.client.clone();
        self.start(async move { Outcome::Player(client.player_state(user_id).await) });
    }

    /// The whole config as editable text. Every number in the game is here;
    /// the server checks it again on save.
    pub(crate) fn config_screen(&mut self, ui: &mut egui::Ui) {
        let Some(live_version) = self.live_version else {
            if ui.button("Load config").clicked() {
                self.load_config();
            }
            return;
        };
        ui.horizontal(|ui| {
            ui.label(format!("Live version: {live_version}"));
            if ui.button("Reload live version").clicked() {
                self.load_config();
            }
            if ui.button("Save as new version").clicked() {
                self.save_config(live_version);
            }
        });
        ui.label("Saving takes effect at once, for every action after it.");
        if let Some(note) = &self.config_note {
            ui.label(note);
        }
        ui.separator();

        ui.columns(2, |columns| {
            egui::ScrollArea::vertical()
                .id_salt("config_text")
                .show(&mut columns[0], |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut self.config_text)
                            .code_editor()
                            .desired_width(f32::INFINITY),
                    );
                });

            let ui = &mut columns[1];
            ui.strong("History");
            ui.label("Loading an old version puts it in the editor. Save to roll back to it.");
            let mut load = None;
            egui::ScrollArea::vertical()
                .id_salt("config_history")
                .show(ui, |ui| {
                    egui::Grid::new("history").striped(true).show(ui, |ui| {
                        for entry in &self.history {
                            ui.label(format!("Version {}", entry.version));
                            ui.label(entry.updated_at.format("%Y-%m-%d %H:%M").to_string());
                            ui.label(entry.updated_by.as_deref().unwrap_or("built-in"));
                            if ui.button("Load into editor").clicked() {
                                load = Some(entry.version);
                            }
                            ui.end_row();
                        }
                    });
                });
            if let Some(version) = load {
                let client = self.client.clone();
                self.start(async move { Outcome::OldConfig(client.config_version(version).await) });
            }
        });
    }

    fn save_config(&mut self, base_version: i32) {
        self.config_note = None;
        // Catch mistakes here, where the message can point at the text.
        let config = match serde_json::from_str::<GameConfig>(&self.config_text) {
            Ok(config) => config,
            Err(error) => {
                self.error = Some(format!("The text is not a config: {error}"));
                return;
            }
        };
        if let Err(problem) = config.validate() {
            self.error = Some(format!("The config is not valid: {problem}"));
            return;
        }
        let client = self.client.clone();
        let request = SaveConfigRequest {
            base_version,
            config,
        };
        self.start(async move { Outcome::ConfigSaved(client.save_config(&request).await) });
    }

    pub(crate) fn player_screen(&mut self, ui: &mut egui::Ui) {
        let Some((user_id, _)) = &self.player else {
            ui.label("Pick a player with Inspect on the Accounts tab.");
            return;
        };
        let user_id = *user_id;
        let name = self
            .users
            .iter()
            .find(|user| user.id == user_id)
            .map_or_else(|| "?".to_owned(), |user| user.username.clone());
        let mut refresh = false;
        ui.horizontal(|ui| {
            ui.strong(format!("Player {name}"));
            refresh = ui.button("Refresh").clicked();
        });
        if refresh {
            self.inspect(user_id);
            return;
        }
        let Some((_, state)) = &self.player else {
            return;
        };
        let r = &state.resources;
        ui.label(format!(
            "XP {} · {} units on the grid · {} in reserve · {} wounded",
            state.xp,
            state.units.len(),
            state.reserve.len(),
            state.wounded.len()
        ));
        ui.label(format!(
            "Gold {} · Food {} · Oil {} · Gems {} · Pearls {} · Build tools {} · Tech crates {}",
            r.gold, r.food, r.oil, r.gems, r.pearls, r.build_tools, r.tech_crates
        ));

        ui.separator();
        ui.strong("Grant");
        ui.horizontal_wrapped(|ui| {
            let grant = &mut self.grant;
            for (label, amount) in [
                ("Gold", &mut grant.gold),
                ("Food", &mut grant.food),
                ("Oil", &mut grant.oil),
                ("Gems", &mut grant.gems),
                ("Pearls", &mut grant.pearls),
                ("Build tools", &mut grant.build_tools),
                ("Tech crates", &mut grant.tech_crates),
            ] {
                ui.label(label);
                ui.add(egui::DragValue::new(amount).range(0..=1_000_000_000u64));
            }
        });
        if ui.button("Grant").clicked() {
            let (client, grant) = (self.client.clone(), self.grant);
            self.start(async move { Outcome::Player(client.grant(user_id, &grant).await) });
        }

        ui.separator();
        ui.strong("Whole state");
        egui::ScrollArea::vertical()
            .id_salt("player_state")
            .show(ui, |ui| {
                ui.add(
                    egui::TextEdit::multiline(&mut self.player_text.as_str())
                        .code_editor()
                        .desired_width(f32::INFINITY),
                );
            });
    }
}
