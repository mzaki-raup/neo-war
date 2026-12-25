//! Request and response bodies shared by the server and its clients.

use std::str::FromStr;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::config::GameConfig;
use crate::rules::Battle;
use crate::state::PlayerState;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HealthResponse {
    pub server_time: DateTime<Utc>,
    pub database: bool,
}

/// Body of every error response. `code` is stable; `message` is for people.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ErrorResponse {
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Admin,
    Player,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Role::Admin => "admin",
            Role::Player => "player",
        }
    }
}

impl FromStr for Role {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "admin" => Ok(Role::Admin),
            "player" => Ok(Role::Player),
            other => Err(format!("unknown role: {other}")),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UserInfo {
    pub id: i64,
    pub username: String,
    pub role: Role,
    pub must_change_password: bool,
    pub disabled: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoginResponse {
    pub token: String,
    pub user: UserInfo,
    /// For a guest: how many seconds are left before the game starts again.
    #[serde(default)]
    pub guest_seconds: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChangePasswordRequest {
    pub current_password: String,
    pub new_password: String,
}

/// The new account must change its password at first login.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateUserRequest {
    pub username: String,
    pub password: String,
    pub role: Role,
}

/// Fields left as `None` are not changed. Setting `password` forces the user
/// to change it at next login and ends their sessions.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UpdateUserRequest {
    pub disabled: Option<bool>,
    pub role: Option<Role>,
    pub password: Option<String>,
}

/// Answer to `GET /api/config`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConfigResponse {
    pub version: i32,
    pub config: GameConfig,
}

/// Answer to `GET /api/me/state` and `POST /api/me/commands`: the player's
/// whole island as it now stands.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StateResponse {
    pub state: PlayerState,
    pub server_time: DateTime<Utc>,
    /// The config version the server applied. A client holding another
    /// version should fetch the config again.
    pub config_version: i32,
    /// The fight this command caused, if it was an attack.
    #[serde(default)]
    pub battle: Option<Battle>,
}

/// `PUT /api/admin/players/{id}/xp`: the player's total XP from now on.
/// Their level follows from it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetXpRequest {
    pub xp: u64,
}

/// One entry of `GET /api/reports`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReportEntry {
    pub id: i64,
    pub created_at: DateTime<Utc>,
    pub battle: Battle,
    /// The reader was the defender: the battle is a raid on their island,
    /// told from the raider's side.
    #[serde(default)]
    pub defended: bool,
}

/// What the server pushes over the WebSocket. An event is a hint with no
/// content: the client fetches what changed through the usual routes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    /// The player's island changed without a command of theirs: a march
    /// fought or came home.
    StateChanged,
    /// Something the player can see on the world map changed.
    WorldChanged,
    /// The player has a new battle report.
    BattleReport,
    /// A new game config is in force.
    ConfigChanged,
}

/// One entry of `GET /api/admin/config/history`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConfigVersionInfo {
    pub version: i32,
    /// The admin who saved it; none for the built-in first version.
    pub updated_by: Option<String>,
    pub updated_at: DateTime<Utc>,
}

/// Body of `PUT /api/admin/config`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SaveConfigRequest {
    /// The version this config was edited from. The save is refused if a
    /// newer one exists, so two admins cannot overwrite each other.
    pub base_version: i32,
    pub config: GameConfig,
}

/// Answer to `GET /api/admin/metrics`: what the server is doing. The
/// counts since the start are lost when the server restarts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MetricsResponse {
    pub server_time: DateTime<Utc>,
    pub started_at: DateTime<Utc>,
    pub accounts: u64,
    pub disabled_accounts: u64,
    /// Players whose game is connected for push events right now.
    pub connected: u64,
    /// Marches on the map right now.
    pub marches: u64,
    /// API calls answered since the start, without the health check.
    pub requests: u64,
    /// Of those, the ones refused (a 4xx status).
    pub client_errors: u64,
    /// Of those, the ones that failed in the server (a 5xx status).
    pub server_errors: u64,
    /// The time those calls took, added up, in milliseconds.
    pub request_ms: u64,
    /// March steps resolved since the start.
    pub march_steps: u64,
    /// Passes of the march loop that failed since the start.
    pub march_failures: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn role_round_trips_through_json_and_str() {
        for role in [Role::Admin, Role::Player] {
            let json = serde_json::to_string(&role).unwrap();
            assert_eq!(json, format!("\"{}\"", role.as_str()));
            assert_eq!(serde_json::from_str::<Role>(&json).unwrap(), role);
            assert_eq!(role.as_str().parse::<Role>().unwrap(), role);
        }
    }

    #[test]
    fn update_user_request_fields_are_optional() {
        let request: UpdateUserRequest = serde_json::from_str(r#"{"disabled":true}"#).unwrap();
        assert_eq!(request.disabled, Some(true));
        assert!(request.role.is_none() && request.password.is_none());
    }
}
