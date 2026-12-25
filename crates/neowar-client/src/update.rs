//! Looking for a newer release of the desktop client and installing it.
//! Not built for the browser, which always runs the server's own build.
//!
//! A release is published on Forgejo and on GitHub. A build looks for the
//! next one where it was published itself: the workflow that builds it
//! sets `NEOWAR_RELEASE_REPO` to its own repository.

use std::sync::Mutex;
use std::sync::mpsc::Receiver;

use bevy::prelude::*;
use bevy_egui::{EguiContexts, EguiPrimaryContextPass, egui};
use neowar_shared::version::{self, Version};
use serde::Deserialize;
use sha2::{Digest, Sha256};

/// Where a build made outside a release workflow looks.
const DEFAULT_REPO: &str = "https://git.zacx.net/owner/neo-war";
/// The files of a release that this client looks up by name.
const EXE_ASSET: &str = "neowar-client-windows-x64.exe";
const SUMS_ASSET: &str = "SHA256SUMS.txt";

/// The repository this build was published on. An unset workflow variable
/// arrives as an empty string, which means the default as well.
fn release_repo() -> &'static str {
    match option_env!("NEOWAR_RELEASE_REPO") {
        Some(repo) if !repo.is_empty() => repo,
        _ => DEFAULT_REPO,
    }
}

/// Where a forge answers with the newest release of `repo`. GitHub has its
/// API on a host of its own; anything else is taken for a Forgejo.
fn latest_release_url(repo: &str) -> Option<String> {
    let (scheme, rest) = repo.trim_end_matches('/').split_once("://")?;
    let (host, path) = rest.split_once('/')?;
    Some(match host {
        "github.com" => format!("https://api.github.com/repos/{path}/releases/latest"),
        _ => format!("{scheme}://{host}/api/v1/repos/{path}/releases/latest"),
    })
}

/// A release as both forges describe it.
#[derive(Deserialize)]
struct Described {
    tag_name: String,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

#[derive(Debug, Clone, PartialEq)]
struct Release {
    version: Version,
    exe_url: String,
    sums_url: String,
}

/// Reads a forge's answer. The two files must be downloads of `repo`
/// itself: a release cannot send the client anywhere else.
fn read_release(repo: &str, json: &[u8]) -> Result<Release, String> {
    let described: Described =
        serde_json::from_slice(json).map_err(|_| "The release could not be read.".to_owned())?;
    let version = Version::parse(&described.tag_name).ok_or_else(|| {
        format!(
            "The release is named {}, not a version.",
            described.tag_name
        )
    })?;
    let downloads = format!("{}/releases/download/", repo.trim_end_matches('/'));
    let url_of = |name: &str| {
        let asset = described.assets.iter().find(|asset| asset.name == name);
        asset
            .map(|asset| asset.browser_download_url.clone())
            .filter(|url| url.starts_with(&downloads))
            .ok_or_else(|| format!("Release {version} has no {name}."))
    };
    Ok(Release {
        version,
        exe_url: url_of(EXE_ASSET)?,
        sums_url: url_of(SUMS_ASSET)?,
    })
}

/// The checksum a `SHA256SUMS.txt` lists for `name`: lines of 64 hex
/// digits, a space, a space or `*`, and the file name.
fn sum_for(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let (sum, file) = line.trim().split_once(' ')?;
        let file = file.trim_start_matches([' ', '*']);
        let hex = sum.len() == 64 && sum.chars().all(|c| c.is_ascii_hexdigit());
        (hex && file == name).then(|| sum.to_ascii_lowercase())
    })
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

async fn get(url: &str) -> Result<Vec<u8>, String> {
    let mut request = ehttp::Request::get(url);
    // GitHub answers nobody who does not say what they are.
    request.headers.insert("User-Agent", "neowar-client");
    let response = ehttp::fetch_async(request).await?;
    match response.ok {
        true => Ok(response.bytes),
        false => Err(format!("{url} answered HTTP {}.", response.status)),
    }
}

/// The newest release where this build was published, if it is newer.
async fn check() -> Result<Option<Release>, String> {
    let repo = release_repo();
    let url = latest_release_url(repo).ok_or("This build does not know where it came from.")?;
    let release = read_release(repo, &get(&url).await?)?;
    let running = Version::parse(version::CURRENT);
    Ok(running
        .is_none_or(|running| release.version > running)
        .then_some(release))
}

/// Downloads `release`, checks it against its published checksum, puts it
/// in place of this program and starts it.
async fn install(release: Release) -> Result<(), String> {
    let sums = String::from_utf8(get(&release.sums_url).await?).unwrap_or_default();
    let expected = sum_for(&sums, EXE_ASSET)
        .ok_or("The release lists no checksum for the game; nothing was changed.")?;
    let exe = get(&release.exe_url).await?;
    if sha256_hex(&exe) != expected {
        return Err(
            "The download does not match its published checksum; nothing was changed.".into(),
        );
    }
    replace_and_restart(&exe)
}

/// A running program cannot be overwritten on Windows, but it can be
/// renamed: this one steps aside as `.old`, the new one takes its name and
/// is started. The next start removes the `.old` file.
#[cfg(windows)]
fn replace_and_restart(new: &[u8]) -> Result<(), String> {
    let failed = |what: &str, error: std::io::Error| format!("Could not {what}: {error}.");
    let exe = std::env::current_exe().map_err(|e| failed("find the game's own file", e))?;
    let (staged, old) = (exe.with_extension("exe.new"), exe.with_extension("exe.old"));
    std::fs::write(&staged, new).map_err(|e| failed("save the download", e))?;
    let _ = std::fs::remove_file(&old);
    std::fs::rename(&exe, &old).map_err(|e| failed("move the old version aside", e))?;
    if let Err(error) = std::fs::rename(&staged, &exe) {
        let _ = std::fs::rename(&old, &exe);
        return Err(failed("put the new version in place", error));
    }
    // A virus scanner may hold a new program for a few seconds.
    let mut started = std::process::Command::new(&exe).spawn();
    for _ in 0..10 {
        if started.is_ok() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
        started = std::process::Command::new(&exe).spawn();
    }
    match started {
        Ok(_) => Ok(()),
        Err(error) => {
            // Back to the version that was running.
            let _ = std::fs::remove_file(&exe);
            let _ = std::fs::rename(&old, &exe);
            Err(failed("start the new version; the old one was kept", error))
        }
    }
}

#[cfg(not(windows))]
fn replace_and_restart(_new: &[u8]) -> Result<(), String> {
    Err(format!(
        "Updating itself is only built for Windows. Get the new version from {}/releases.",
        release_repo()
    ))
}

/// Removes what is left of the version this one replaced. That version
/// started this one and is still on its way out, holding its file, so the
/// file is tried for a few seconds, off the main thread.
fn remove_old_version() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let old = exe.with_extension("exe.old");
    std::thread::spawn(move || {
        for _ in 0..10 {
            if !old.exists() || std::fs::remove_file(&old).is_ok() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
    });
}

/// A background call whose answer is still to come.
type Waiting<T> = Mutex<Receiver<Result<T, String>>>;

enum State {
    Checking,
    UpToDate,
    Available(Release),
    Installing(Version),
    Failed(String),
}

#[derive(Resource)]
struct Updater {
    state: State,
    checking: Option<Waiting<Option<Release>>>,
    installing: Option<Waiting<()>>,
    /// The settings window is open.
    open: bool,
}

impl Updater {
    fn check(&mut self) {
        self.state = State::Checking;
        self.checking = Some(Mutex::new(neowar_net::spawn(check())));
    }

    fn receive(&mut self) {
        let arrived = |waiting: &Mutex<Receiver<_>>| waiting.lock().ok()?.try_recv().ok();
        if let Some(found) = self.checking.as_ref().and_then(arrived) {
            self.checking = None;
            self.state = match found {
                Ok(Some(release)) => State::Available(release),
                Ok(None) => State::UpToDate,
                Err(error) => State::Failed(error),
            };
        }
        let arrived = |waiting: &Mutex<Receiver<_>>| waiting.lock().ok()?.try_recv().ok();
        if let Some(done) = self.installing.as_ref().and_then(arrived) {
            self.installing = None;
            match done {
                // The new version is running: this one makes room for it.
                Ok(()) => std::process::exit(0),
                Err(error) => self.state = State::Failed(error),
            }
        }
    }
}

pub struct UpdatePlugin;

impl Plugin for UpdatePlugin {
    fn build(&self, app: &mut App) {
        remove_old_version();
        let mut updater = Updater {
            state: State::Checking,
            checking: None,
            installing: None,
            open: false,
        };
        // Asked once at each start; nothing is downloaded until the player
        // says so.
        updater.check();
        app.insert_resource(updater)
            .add_systems(EguiPrimaryContextPass, settings_ui);
    }
}

/// How tall the status bar along the bottom of the screen is.
pub const BAR_HEIGHT: f32 = 40.0;

/// The status bar along the bottom of the screen: the version on the left,
/// what is known about updates and the Settings button on the right.
fn status_bar(ctx: &egui::Context, updater: &mut Updater) {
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
                    ui.label(format!("Neo War {}", version::CURRENT));
                    let right = egui::Layout::right_to_left(egui::Align::Center);
                    ui.with_layout(right, |ui| {
                        ui.spacing_mut().button_padding = egui::vec2(10.0, 5.0);
                        let label = egui::RichText::new("⚙ Settings").size(16.0);
                        let settings = egui::Button::new(label).selected(updater.open);
                        if ui.add(settings).clicked() {
                            updater.open = !updater.open;
                        }
                        match &updater.state {
                            State::Available(release) => {
                                let text = format!("⬇ Update to {}", release.version);
                                let text = egui::RichText::new(text).size(16.0).strong();
                                if ui.button(text).clicked() {
                                    updater.open = true;
                                }
                            }
                            State::Installing(version) => {
                                ui.label(format!("Downloading version {version}…"));
                                ui.spinner();
                            }
                            State::Failed(_) => {
                                ui.colored_label(ui.visuals().warn_fg_color, "Update failed");
                            }
                            State::Checking | State::UpToDate => {}
                        }
                    });
                });
            });
        });
}

/// The status bar and the Settings window its button opens.
fn settings_ui(mut contexts: EguiContexts, mut updater: ResMut<Updater>) -> Result {
    let updater = &mut *updater;
    updater.receive();
    let ctx = contexts.ctx_mut()?;
    status_bar(ctx, updater);
    if !updater.open {
        return Ok(());
    }
    let mut open = true;
    let (mut check, mut wanted) = (false, None);
    egui::Window::new("Settings")
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .collapsible(false)
        .resizable(false)
        .open(&mut open)
        .show(ctx, |ui| {
            // A quarter larger than the rest of the game's text.
            for font in ui.style_mut().text_styles.values_mut() {
                font.size *= 1.25;
            }
            ui.spacing_mut().button_padding = egui::vec2(12.0, 6.0);
            ui.spacing_mut().item_spacing.y = 8.0;
            ui.label(format!("Neo War {}", version::CURRENT));
            ui.label(format!("Updates come from {}", release_repo()));
            // The update form stands apart on its own background.
            let form = egui::Frame::new()
                .fill(egui::Color32::from_rgb(30, 44, 62))
                .stroke(ui.visuals().window_stroke)
                .corner_radius(6)
                .inner_margin(egui::Margin::same(10));
            form.show(ui, |ui| {
                ui.set_width(ui.available_width());
                match &updater.state {
                    State::Checking => {
                        ui.label("Looking for a newer version…");
                    }
                    State::UpToDate => {
                        ui.label("This is the newest version.");
                    }
                    State::Available(release) => {
                        ui.label(format!("Version {} is available.", release.version));
                        let label = format!("Update to {} and restart", release.version);
                        if ui.button(label).clicked() {
                            wanted = Some(release.clone());
                        }
                    }
                    State::Installing(version) => {
                        ui.label(format!("Downloading version {version}…"));
                        ui.spinner();
                    }
                    State::Failed(error) => {
                        ui.colored_label(ui.visuals().warn_fg_color, error);
                    }
                }
                let busy = matches!(updater.state, State::Checking | State::Installing(_));
                if ui
                    .add_enabled(!busy, egui::Button::new("Check for updates"))
                    .clicked()
                {
                    check = true;
                }
            });
        });
    updater.open = open;
    if check {
        updater.check();
    }
    if let Some(release) = wanted {
        updater.state = State::Installing(release.version);
        updater.installing = Some(Mutex::new(neowar_net::spawn(install(release))));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_forge_is_asked_at_its_own_address() {
        assert_eq!(
            latest_release_url("https://git.zacx.net/owner/neo-war").as_deref(),
            Some("https://git.zacx.net/api/v1/repos/owner/neo-war/releases/latest")
        );
        assert_eq!(
            latest_release_url("https://github.com/mzaki-raup/neo-war/").as_deref(),
            Some("https://api.github.com/repos/mzaki-raup/neo-war/releases/latest")
        );
        assert_eq!(latest_release_url("neo-war"), None);
        assert!(latest_release_url(release_repo()).is_some());
    }

    fn described(tag: &str, exe: &str) -> Vec<u8> {
        format!(
            r#"{{"tag_name":"{tag}","draft":false,"body":"notes","assets":[
                {{"name":"SHA256SUMS.txt","size":90,
                  "browser_download_url":"https://git.example/o/game/releases/download/{tag}/SHA256SUMS.txt"}},
                {{"name":"neowar-client-windows-x64.exe","size":5,"browser_download_url":"{exe}"}}]}}"#
        )
        .into_bytes()
    }

    #[test]
    fn a_release_is_read_only_with_both_files_from_its_own_repository() {
        let repo = "https://git.example/o/game";
        let exe =
            "https://git.example/o/game/releases/download/v0.3.0/neowar-client-windows-x64.exe";
        let release = read_release(repo, &described("v0.3.0", exe)).unwrap();
        assert_eq!(release.version, Version::parse("0.3.0").unwrap());
        assert_eq!(release.exe_url, exe);
        assert!(release.sums_url.ends_with("/v0.3.0/SHA256SUMS.txt"));

        // A download that points somewhere else is not taken.
        let elsewhere = "https://evil.example/neowar-client-windows-x64.exe";
        assert!(read_release(repo, &described("v0.3.0", elsewhere)).is_err());
        assert!(read_release(repo, &described("nightly", exe)).is_err());
        assert!(read_release(repo, br#"{"tag_name":"v0.3.0"}"#).is_err());
        assert!(read_release(repo, b"<html>").is_err());
    }

    #[test]
    fn a_download_is_matched_against_the_published_checksum() {
        // The SHA-256 of "hello".
        let hello = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";
        assert_eq!(sha256_hex(b"hello"), hello);
        let sums = format!(
            "{}  other.zip\n{}  neowar-client-windows-x64.exe\r\n",
            "0".repeat(64),
            hello.to_uppercase()
        );
        assert_eq!(sum_for(&sums, EXE_ASSET).as_deref(), Some(hello));
        assert_eq!(
            sum_for(&format!("{hello} *{EXE_ASSET}"), EXE_ASSET).as_deref(),
            Some(hello)
        );
        assert_eq!(sum_for(&sums, "missing.exe"), None);
        assert_eq!(
            sum_for("abc  neowar-client-windows-x64.exe", EXE_ASSET),
            None
        );
        assert_ne!(sha256_hex(b"hellp"), hello);
    }
}
