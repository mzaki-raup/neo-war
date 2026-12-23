//! Server push over a WebSocket: `GET /api/ws`. The client sends its session
//! token as the first message (a browser cannot set a header on a
//! WebSocket); after that only the server sends. An event says that
//! something changed and carries nothing else: the client fetches the state
//! or the view again, through the routes that apply the fog.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::response::Response;
use neowar_shared::protocol::Event;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use crate::AppState;
use crate::auth;

/// How long a new connection has to send its token.
const TOKEN_WAIT: Duration = Duration::from_secs(10);

/// The connected players: at most one socket each, like sessions.
#[derive(Default)]
pub struct Hub {
    next_id: AtomicU64,
    sockets: Mutex<HashMap<i64, (u64, UnboundedSender<Event>)>>,
}

impl Hub {
    /// Registers a socket for `user`. One they already had is closed.
    fn connect(&self, user: i64) -> (u64, UnboundedReceiver<Event>) {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (sender, receiver) = unbounded_channel();
        // The previous sender is dropped here, which ends its socket's task.
        self.sockets.lock().unwrap().insert(user, (id, sender));
        (id, receiver)
    }

    /// Forgets socket `id` of `user`, unless a newer one took its place.
    fn disconnect(&self, user: i64, id: u64) {
        let mut sockets = self.sockets.lock().unwrap();
        if sockets
            .get(&user)
            .is_some_and(|(current, _)| *current == id)
        {
            sockets.remove(&user);
        }
    }

    /// Closes the socket of `user`, if any: their session has ended.
    pub fn close(&self, user: i64) {
        self.sockets.lock().unwrap().remove(&user);
    }

    pub fn send(&self, user: i64, event: Event) {
        if let Some((_, sender)) = self.sockets.lock().unwrap().get(&user) {
            // The socket's task may just have ended; it is removed soon.
            let _ = sender.send(event);
        }
    }

    pub fn send_all(&self, event: Event) {
        for (_, sender) in self.sockets.lock().unwrap().values() {
            let _ = sender.send(event);
        }
    }

    /// The players who are connected right now.
    pub fn users(&self) -> Vec<i64> {
        self.sockets.lock().unwrap().keys().copied().collect()
    }
}

pub async fn connect(State(state): State<AppState>, upgrade: WebSocketUpgrade) -> Response {
    upgrade.on_upgrade(|socket| serve(state, socket))
}

async fn serve(state: AppState, mut socket: WebSocket) {
    let first = tokio::time::timeout(TOKEN_WAIT, socket.recv()).await;
    let Ok(Some(Ok(Message::Text(token)))) = first else {
        return;
    };
    let user = match auth::user_for_token(&state, token.as_str()).await {
        Ok(Some(user)) if !user.must_change_password => user,
        // Dropping the socket closes it.
        _ => return,
    };

    let (id, mut events) = state.hub.connect(user.id);
    loop {
        tokio::select! {
            event = events.recv() => {
                // No sender left: a newer socket replaced this one, or the
                // session ended.
                let Some(event) = event else { break };
                let text = serde_json::to_string(&event).expect("an event is plain data");
                if socket.send(Message::Text(text.into())).await.is_err() {
                    break;
                }
            }
            incoming = socket.recv() => {
                // The client has nothing to say after its token.
                if !matches!(incoming, Some(Ok(Message::Ping(_) | Message::Pong(_)))) {
                    break;
                }
            }
        }
    }
    state.hub.disconnect(user.id, id);
}
