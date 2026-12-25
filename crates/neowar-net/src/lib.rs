//! Typed client for the Neo War server API, used by the game client, the
//! admin client and the server's own integration tests.

use std::collections::BTreeMap;
use std::future::Future;
use std::sync::mpsc;

use ehttp::{Method, Request};
use neowar_shared::protocol::{
    ChangePasswordRequest, ConfigResponse, ConfigVersionInfo, CreateUserRequest, ErrorResponse,
    Event, HealthResponse, LoginRequest, LoginResponse, MetricsResponse, ReportEntry,
    SaveConfigRequest, SetXpRequest, StateResponse, UpdateUserRequest, UserInfo,
};
use neowar_shared::rules::Command;
use neowar_shared::state::{MarchId, Resources};
use neowar_shared::version;
use neowar_shared::world::{MarchView, StartMarch, WorldView};
use serde::Serialize;
use serde::de::DeserializeOwned;

#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    /// The server answered with an error. `code` is stable and safe to match on.
    Api {
        status: u16,
        code: String,
        message: String,
    },
    /// The server could not be reached, or its answer could not be understood.
    Transport(String),
}

impl Error {
    /// The API error code, if the server gave one.
    pub fn code(&self) -> Option<&str> {
        match self {
            Error::Api { code, .. } => Some(code),
            Error::Transport(_) => None,
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Api { message, .. } => f.write_str(message),
            Error::Transport(message) => write!(f, "Could not reach the server: {message}"),
        }
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone)]
pub struct Client {
    base_url: String,
    token: Option<String>,
}

impl Client {
    /// The server address this client talks to, without a path.
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// `base_url` is the server address without a path, for example `http://127.0.0.1:8080`.
    pub fn new(base_url: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into().trim_end_matches('/').to_owned(),
            token: None,
        }
    }

    /// The same client, sending `token` with every request.
    pub fn with_token(&self, token: impl Into<String>) -> Self {
        Self {
            base_url: self.base_url.clone(),
            token: Some(token.into()),
        }
    }

    pub async fn health(&self) -> Result<HealthResponse> {
        self.get("/api/health").await
    }

    /// Does not sign this client in: continue with `with_token(response.token)`.
    pub async fn login(&self, username: &str, password: &str) -> Result<LoginResponse> {
        let body = LoginRequest {
            username: username.into(),
            password: password.into(),
        };
        parse(
            self.send(Method::POST, "/api/auth/login", Some(&body))
                .await?,
        )
    }

    /// Starts a guest game. Only the sandbox answers this: a client made
    /// for `<server>/sandbox`.
    /// Does not sign this client in: continue with `with_token(response.token)`.
    pub async fn guest(&self) -> Result<LoginResponse> {
        parse(
            self.send(Method::POST, "/api/auth/guest", None::<&()>)
                .await?,
        )
    }

    pub async fn logout(&self) -> Result<()> {
        self.send(Method::POST, "/api/auth/logout", None::<&()>)
            .await
            .map(drop)
    }

    pub async fn change_password(&self, current_password: &str, new_password: &str) -> Result<()> {
        let body = ChangePasswordRequest {
            current_password: current_password.into(),
            new_password: new_password.into(),
        };
        self.send(Method::POST, "/api/auth/password", Some(&body))
            .await
            .map(drop)
    }

    pub async fn me(&self) -> Result<UserInfo> {
        self.get("/api/me").await
    }

    pub async fn get_config(&self) -> Result<ConfigResponse> {
        self.get("/api/config").await
    }

    /// The caller's island.
    pub async fn get_state(&self) -> Result<StateResponse> {
        self.get("/api/me/state").await
    }

    /// Asks the server to perform one island action; answers with the new island.
    pub async fn send_command(&self, command: &Command) -> Result<StateResponse> {
        parse(
            self.send(Method::POST, "/api/me/commands", Some(command))
                .await?,
        )
    }

    /// The caller's battle reports, newest first.
    pub async fn get_reports(&self) -> Result<Vec<ReportEntry>> {
        self.get("/api/reports").await
    }

    pub async fn list_users(&self) -> Result<Vec<UserInfo>> {
        self.get("/api/admin/users").await
    }

    pub async fn create_user(&self, request: &CreateUserRequest) -> Result<UserInfo> {
        parse(
            self.send(Method::POST, "/api/admin/users", Some(request))
                .await?,
        )
    }

    pub async fn update_user(&self, id: i64, request: &UpdateUserRequest) -> Result<UserInfo> {
        parse(
            self.send(
                Method::PATCH,
                &format!("/api/admin/users/{id}"),
                Some(request),
            )
            .await?,
        )
    }

    /// Opens the push connection of the signed-in player. Nothing blocks:
    /// poll the result each frame.
    pub fn events(&self) -> Result<Events> {
        let token = self.token.clone();
        let token = token.ok_or_else(|| Error::Transport("not signed in".into()))?;
        // http://host becomes ws://host, and https wss.
        let url = format!("ws{}/api/ws", self.base_url.trim_start_matches("http"));
        let (sender, receiver) =
            ewebsock::connect(url, ewebsock::Options::default()).map_err(Error::Transport)?;
        Ok(Events {
            sender,
            receiver,
            token: Some(token),
            opened: false,
        })
    }

    /// Everything the signed-in player can see of the world map.
    pub async fn world_view(&self) -> Result<WorldView> {
        self.get("/api/world/view").await
    }

    /// Sends units to something on the world map.
    pub async fn start_march(&self, order: &StartMarch) -> Result<StateResponse> {
        parse(
            self.send(Method::POST, "/api/world/marches", Some(order))
                .await?,
        )
    }

    /// Calls a march home.
    pub async fn recall_march(&self, id: MarchId) -> Result<MarchView> {
        let path = format!("/api/world/marches/{id}/recall");
        parse(self.send(Method::POST, &path, None::<&()>).await?)
    }

    /// Every stored config version, newest first.
    pub async fn config_history(&self) -> Result<Vec<ConfigVersionInfo>> {
        self.get("/api/admin/config/history").await
    }

    /// The content of one stored config version.
    pub async fn config_version(&self, version: i32) -> Result<ConfigResponse> {
        self.get(&format!("/api/admin/config/{version}")).await
    }

    /// Saves a new config version, which takes effect at once.
    pub async fn save_config(&self, request: &SaveConfigRequest) -> Result<ConfigResponse> {
        parse(
            self.send(Method::PUT, "/api/admin/config", Some(request))
                .await?,
        )
    }

    pub async fn player_state(&self, user_id: i64) -> Result<StateResponse> {
        self.get(&format!("/api/admin/players/{user_id}/state"))
            .await
    }

    /// Adds resources and items to a player.
    pub async fn grant(&self, user_id: i64, grant: &Resources) -> Result<StateResponse> {
        parse(
            self.send(
                Method::POST,
                &format!("/api/admin/players/{user_id}/grant"),
                Some(grant),
            )
            .await?,
        )
    }

    /// Sets what a player owns to exactly these amounts.
    pub async fn set_resources(&self, user_id: i64, to: &Resources) -> Result<StateResponse> {
        parse(
            self.send(
                Method::PUT,
                &format!("/api/admin/players/{user_id}/resources"),
                Some(to),
            )
            .await?,
        )
    }

    /// Sets a player's total XP; their level follows from it.
    pub async fn set_xp(&self, user_id: i64, xp: u64) -> Result<StateResponse> {
        parse(
            self.send(
                Method::PUT,
                &format!("/api/admin/players/{user_id}/xp"),
                Some(&SetXpRequest { xp }),
            )
            .await?,
        )
    }

    /// Sets the level of every research a player has; a node left out is
    /// not researched.
    pub async fn set_tech(
        &self,
        user_id: i64,
        levels: &BTreeMap<String, u8>,
    ) -> Result<StateResponse> {
        parse(
            self.send(
                Method::PUT,
                &format!("/api/admin/players/{user_id}/tech"),
                Some(levels),
            )
            .await?,
        )
    }

    /// What the server is doing, for an admin.
    pub async fn metrics(&self) -> Result<MetricsResponse> {
        self.get("/api/admin/metrics").await
    }

    async fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        parse(self.send(Method::GET, path, None::<&()>).await?)
    }

    /// Sends one request and turns any non-2xx answer into [`Error::Api`].
    async fn send(
        &self,
        method: Method,
        path: &str,
        body: Option<&impl Serialize>,
    ) -> Result<ehttp::Response> {
        let mut request = Request::new(
            method,
            format!("{}{path}", self.base_url),
            &[
                ("Accept", "application/json"),
                (version::CLIENT_VERSION_HEADER, version::CURRENT),
            ],
        );
        if let Some(body) = body {
            request.body =
                serde_json::to_vec(body).map_err(|error| Error::Transport(error.to_string()))?;
            request.headers.insert("Content-Type", "application/json");
        }
        if let Some(token) = &self.token {
            request
                .headers
                .insert("Authorization", format!("Bearer {token}"));
        }

        let response = ehttp::fetch_async(request)
            .await
            .map_err(Error::Transport)?;
        if response.ok {
            return Ok(response);
        }
        Err(
            match serde_json::from_slice::<ErrorResponse>(&response.bytes) {
                Ok(error) => Error::Api {
                    status: response.status,
                    code: error.code,
                    message: error.message,
                },
                Err(_) => {
                    Error::Transport(format!("unexpected response: HTTP {}", response.status))
                }
            },
        )
    }
}

/// The server's push connection. It ends when the session does; open a new
/// one after signing in again, or after a while if the network dropped it.
pub struct Events {
    /// Dropping it closes the connection.
    sender: ewebsock::WsSender,
    receiver: ewebsock::WsReceiver,
    /// Sent as the first message once the connection is open.
    token: Option<String>,
    /// The connection opened and nobody has asked yet.
    opened: bool,
}

/// What [`Events::poll`] found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Push {
    Event(Event),
    /// The connection is over. Nothing more will come from it.
    Closed,
}

impl Events {
    /// The next thing the server sent, if anything is waiting.
    pub fn poll(&mut self) -> Option<Push> {
        use ewebsock::{WsEvent, WsMessage};
        while let Some(event) = self.receiver.try_recv() {
            match event {
                WsEvent::Opened => {
                    if let Some(token) = self.token.take() {
                        self.sender.send(WsMessage::Text(token));
                    }
                    self.opened = true;
                }
                WsEvent::Message(WsMessage::Text(text)) => {
                    // An event from a newer server is skipped, not an error.
                    if let Ok(event) = serde_json::from_str(&text) {
                        return Some(Push::Event(event));
                    }
                }
                WsEvent::Message(_) => {}
                WsEvent::Error(_) | WsEvent::Closed => return Some(Push::Closed),
            }
        }
        None
    }

    /// True once, after [`Events::poll`] found the connection open. Events
    /// from before that moment were never sent here: a caller that depends
    /// on them fetches what it shows again.
    pub fn take_opened(&mut self) -> bool {
        std::mem::take(&mut self.opened)
    }
}

fn parse<T: DeserializeOwned>(response: ehttp::Response) -> Result<T> {
    serde_json::from_slice(&response.bytes)
        .map_err(|error| Error::Transport(format!("unreadable response: {error}")))
}

/// Runs an API call in the background, for user interfaces that must not
/// block. Poll the receiver with `try_recv` each frame. Natively the call runs
/// on its own thread; in a browser it runs on the page's event loop.
#[cfg(not(target_arch = "wasm32"))]
pub fn spawn<T: Send + 'static>(
    call: impl Future<Output = T> + Send + 'static,
) -> mpsc::Receiver<T> {
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        // The receiver is gone if the user interface stopped waiting.
        let _ = sender.send(pollster::block_on(call));
    });
    receiver
}

#[cfg(target_arch = "wasm32")]
pub fn spawn<T: 'static>(call: impl Future<Output = T> + 'static) -> mpsc::Receiver<T> {
    let (sender, receiver) = mpsc::channel();
    wasm_bindgen_futures::spawn_local(async move {
        let _ = sender.send(call.await);
    });
    receiver
}
