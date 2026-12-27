# Neo War — Technical Architecture

This document defines how the game in [DESIGN.md](DESIGN.md) is built. Reasons for departing from the original proposal are in [PROPOSAL.md §5](PROPOSAL.md#5-what-changed-from-the-original-documents).

## 1. Topology

```text
+------------------+                       +---------------------------+
|  neowar-client   |  HTTP  (commands)     |       neowar-server       |
|  Bevy + egui     | <-------------------> |       Tokio + Axum        |
+------------------+  WS    (push events)  |                           |
                                           |  auth · commands · world  |
+------------------+                       |  march loop · populator   |
|  neowar-admin    |  HTTP only            |                           |
|  eframe / egui   | <-------------------> +-------------+-------------+
+------------------+                                     |
                                                         v
                                               +-------------------+
                                               |    PostgreSQL     |
                                               +-------------------+
```

The game client is one codebase with two builds: a native desktop program and a browser (WebAssembly) build. The server serves the browser build itself at `/`, so the page and the API share one origin and need no CORS rules. Several desktop clients can run on one machine at once; each holds its own session in memory.

One server process, one database. No cache, no message broker. In production a reverse proxy (for example Caddy) terminates TLS in front of the server; in development everything runs over plain HTTP on localhost.

## 2. Workspace

```text
neo-war/
├── Cargo.toml              workspace; pins every shared dependency version
├── crates/
│   ├── neowar-shared/      types, config, pure rules. No I/O, no async.
│   ├── neowar-net/         HTTP + WebSocket API client
│   ├── neowar-server/      binary
│   ├── neowar-client/      binary (Bevy)
│   └── neowar-admin/       binary (eframe)
├── migrations/             SQLx migrations
├── assets/                 client art: three sheets, drawn by scripts/draw-art.py
├── db/                     local database environment (already present)
└── docs/
```

Dependency direction:

```text
neowar-shared  <──  neowar-net  <──  neowar-client
      ^                  ^─────────  neowar-admin
      └── neowar-server              (server tests use neowar-net as a bot)
```

### What each crate owns

**`neowar-shared`**

- `config`: `GameConfig` and its parts (units, buildings, tech nodes, loot tables, heroes, world settings), `GameConfig::default()`, and `GameConfig::validate()`.
- `state`: `PlayerState` — the whole of one player's island (grid, units, buildings, reserve, wounded, queues, tech, heroes, resources, items, level, shield).
- `rules`: pure functions. The two central ones:
  - `settle(&mut PlayerState, &GameConfig, now)` completes every timer that is due.
  - `apply(&mut PlayerState, &GameConfig, &Command, now, seed) -> Result<Option<Battle>, RuleError>` validates and performs one player command. The seed drives every random outcome, so a fight can be replayed.
- `combat`: `resolve(attacker, defender, &GameConfig, seed) -> BattleReport`.
- `world`: distance, travel time, visibility.
- `protocol`: request and response bodies, the `Command` enum, the `ServerEvent` enum.

The rules take the time and the random generator as arguments. They never read a clock or a global. This is what makes them testable and usable from the client.

**`neowar-net`** — a typed client: `login`, `get_state`, `send_command`, `world_view`, `start_march`, admin calls, and a WebSocket event stream. Built on `ehttp` and `ewebsock`, which work on native and in the browser, so a WASM client stays possible.

**`neowar-server`** — authentication, loading and saving state, calling the rules, the world, the march loop, pushing events.

**`neowar-client`** — rendering and input. It keeps a copy of `PlayerState` and `GameConfig` and calls the shared rules only to **preview**: grey out an invalid merge, show a cost, count down a timer. It never decides an outcome.

**`neowar-admin`** — forms over the admin API.

## 3. Authority and the command pipeline

The client sends an intent; the server decides.

```text
client                          server                               database
  │  POST /api/me/commands        │                                     │
  │  { Merge { from, to } }       │                                     │
  │ ────────────────────────────> │  BEGIN                              │
  │                               │  SELECT state … FOR UPDATE ───────> │
  │                               │  settle(state, config, now)         │
  │                               │  apply(state, config, cmd, now,rng) │
  │                               │  UPDATE players SET state … ──────> │
  │                               │  COMMIT                             │
  │  200 { state, events }        │                                     │
  │ <──────────────────────────── │                                     │
```

- The row lock serialises commands per player. Two requests for the same player cannot interleave.
- A rule failure returns an error and changes nothing.
- The response carries the full new `PlayerState`. It is a few kilobytes; sending deltas is an optimisation for later, if ever needed.
- The client applies no optimistic changes in version 1. It may animate while waiting.

Operations touching two players (a raid arriving) lock both player rows in ascending id order to avoid deadlock. Ordering a raid touches only the raider's row; the defender's is locked when the march arrives.

## 4. Data model

### Principle

**A player's island is one JSON document.** Data that must be queried across players is relational.

Why: island rules read and write many parts of a player's state at once (a merge touches the grid, units and level caps; a battle touches units, wounded, resources, items and XP). With one document the rules are plain Rust over one struct, they are identical on client and server, and saving is one `UPDATE`. A document is at most a few hundred units and a few dozen buildings.

Cost: SQL cannot easily query inside player state. That is acceptable; nothing in version 1 needs it. The document carries a `schema_version`, and new fields use serde defaults, so old documents keep loading. A change defaults cannot cover raises the version, and `PlayerState::from_stored` brings an older island forward when it is next loaded (ADR-028).

### Tables

| Table | Columns (main) | Notes |
|---|---|---|
| `users` | `id`, `username` (unique), `password_hash`, `role`, `must_change_password`, `disabled`, `created_at` | Argon2id hashes. |
| `sessions` | `token_hash` (pk), `user_id` (unique), `created_at`, `expires_at` | The token is random; only its SHA-256 is stored. One row per user. |
| `players` | `user_id` (pk), `state` (jsonb), `world_x`, `world_y`, `updated_at` | `state` is `PlayerState`. The island's position is a column because world queries need it. The shield is a field of the state, not a column (ADR-027); the map reads it from there. The row is created, and the island placed, the first time the user plays. |
| `world_objects` | `id`, `kind`, `x`, `y`, `level`, `owner_id`, `node`, `amount`, `occupied_by`, unique `(x, y)` | Player islands, pirate camps, resource nodes. `occupied_by` is the march gathering at a node. |
| `marches` | `id`, `owner_id`, `mission`, `state`, `target_x`, `target_y`, `from_x`, `from_y`, `to_x`, `to_y`, `cargo` (jsonb), `departed_at`, `next_event_at` | Index on `next_event_at`. `from` and `to` are the ends of the leg it is on. The units are in the owner's `PlayerState`, marked with the march's id. The row is deleted when the march is home (ADR-022). |
| `battle_reports` | `id`, `attacker_id`, `defender_id`, `report` (jsonb), `created_at` | `defender_id` is null for pirates and bandits. |
| `game_configs` | `version` (pk), `config` (jsonb), `updated_by`, `updated_at` | Append-only. The highest version is live. At start, a newest version whose `balance` is behind the build's `config::BALANCE` is followed by the build's defaults as a new version. |

## 5. Time

### Server clock

All timestamps are UTC, set by the server. The server reads time through a `Clock` trait. Production uses the system clock; tests use a clock they can advance. Every response includes `server_time` so the client can correct its own clock for countdowns.

### Two kinds of timer

**Player-local timers** — training, construction, research, healing, bandit respawn. Each is a `completes_at` timestamp inside `PlayerState`. Nothing runs when they expire. `settle` completes all that are due the next time the state is loaded: on any command, on a state fetch, or when the player is raided. An offline player costs no CPU.

The client knows each `completes_at`, shows the countdown, and re-fetches state when one passes.

**World timers** — marches. A march affects other players and the map, so it must resolve on time even if its owner is offline. One background task, the **march loop**, runs once per second:

```sql
SELECT … FROM marches
WHERE next_event_at <= $now
ORDER BY next_event_at, id LIMIT 1
FOR UPDATE SKIP LOCKED
```

Each due march is handled in its own transaction: lock the players involved, settle them, resolve the arrival (fight, start gathering, or deliver cargo and release units), save, and push events. Because the timers are rows, a server restart loses nothing; overdue marches resolve on the first pass after startup, in time order. What happens is dated at the moment it was due, not when the loop reached it, so the next leg is not delayed by downtime.

Locks are always taken in the same order: the march's row, the player rows it needs (its owner's and, for a raid that arrives, the defender's, lower user id first), then a world object. Recalling a march follows it too. Placing an island and restocking the map hold one advisory lock, so two of them never pick the same cell.

A second background task, the **populator**, runs once per minute and restores pirate camps and resource nodes to their target density.

### March states

```text
outbound ──arrive──> (attack/raid: fight) ──────────────> returning ──arrive──> done
    │                (gather: occupy node) ─> gathering ─────^
    └──recall────────────────────────────────────────────────┘
```

## 6. Protocol

JSON over HTTP for requests, JSON over WebSocket for server push. All types live in `neowar-shared::protocol`.

Every request from a client names its version in the header `x-neowar-client-version`. The server answers one older than `neowar_shared::version::MIN_CLIENT` with HTTP 426 and the code `client_too_old`, before anything else is looked at; a caller that names no version is let through (ADR-042).

### HTTP

| Method and path | Purpose |
|---|---|
| `POST /api/auth/login` | Username and password → session token, role, `must_change_password`. |
| `POST /api/auth/logout` | Ends the session. |
| `POST /sandbox/api/auth/guest` | A new guest account in the sandbox and its session, with the seconds it lasts. No body. Every other route exists again under `/sandbox`, for the sandbox world. |
| `POST /api/auth/password` | Change own password. |
| `GET /api/me` | The signed-in user's account details. |
| `GET /api/config` | Live `GameConfig` and its version. |
| `GET /api/me/state` | Settled `PlayerState`, `server_time`, config version. |
| `POST /api/me/commands` | One `Command` → new state and events. |
| `GET /api/world/view` | Visible world objects and marches. |
| `POST /api/world/marches` | Start a march. |
| `POST /api/world/marches/{id}/recall` | Recall a march. |
| `GET /api/reports` | Own battle reports, newest first: the fights the caller started and the raids on their island, each marked with the side the caller was on. |
| `GET /api/admin/users`, `POST /api/admin/users` | List and create accounts. |
| `PATCH /api/admin/users/{id}` | Disable, enable, reset password, set role. An admin cannot disable or demote themselves. |
| `GET /api/admin/config/history` | Config versions. |
| `GET /api/admin/config/{version}` | The content of one version, to look at or roll back to. |
| `PUT /api/admin/config` | Save a new version. Carries the version it was edited from; rejected if that is no longer the latest. |
| `GET /api/admin/players/{id}/state` | Inspect a player. |
| `POST /api/admin/players/{id}/grant` | Grant resources or items. |
| `PUT /api/admin/players/{id}/resources` | Set a player's resources and items to exact amounts. |
| `PUT /api/admin/players/{id}/xp` | Set a player's XP, and with it their level. |
| `PUT /api/admin/players/{id}/tech` | Set the level of every research a player has. |
| `GET /api/admin/metrics` | What the server is doing: accounts, players connected, marches on the map, and counts kept in memory since the start (calls answered, refused and failed, their time, march steps and failures). |

`Command` covers every island action: `Merge`, `Move`, `PlaceFromReserve`, `Build`, `Upgrade`, `Train`, `Research`, `Heal`, `ConvertSpecial`, `HireHero`, `AssignHero`, `AttackStronghold`, `AttackBandits`.

Errors are a JSON body with a stable code (`not_enough_resources`, `level_cap_reached`, `tile_occupied`, …) and an HTTP status.

### WebSocket

`GET /api/ws`. The client sends its session token as the first message (browsers cannot set headers on a WebSocket). After that, only the server sends:

| Event | Meaning |
|---|---|
| `state_changed` | Something changed the player's state from outside (a march fought or came home, a raid landed). The client re-fetches state. |
| `world_changed` | Something the player can see on the map changed: an object appeared, changed or vanished, or a march started, turned or ended. The client re-fetches the view. |
| `battle_report` | A new report for this player. The client fetches it. |
| `config_changed` | A new config version is live. The client re-fetches config. |

An event is a name and nothing else (ADR-025): it never carries an object, a march or a place, so the fog has one door, the view route. `world_changed` goes only to connected players whose sight contains the place that changed. An account has one connection; it is closed when the session ends (a new login, a logout, a disabled account, a reset password), and a connection that does not send a valid token within ten seconds, or sends anything afterwards, is closed too.

Events are hints. The client can always recover the truth with `GET /api/me/state` and `GET /api/world/view`, so a dropped connection needs no replay logic: reconnect and re-fetch.

## 7. Authentication and authorisation

- Passwords are hashed with Argon2id.
- Login creates a random 256-bit token. The server stores its SHA-256 and an expiry (7 days by default). The token travels in the `Authorization: Bearer` header.
- **One session per account.** Signing in replaces the account's previous session, whichever client held it (desktop, browser or the admin client). The replaced client gets `401 unauthorized` on its next call and returns to its sign-in screen. The game client asks `GET /api/me` every 5 seconds while signed in so it notices within moments. The WebSocket of a replaced session is closed at once, but the client still relies on this check: a closed socket alone does not say why. The same check tells the client whether the server answers at all: while it does not, the client says so and keeps trying, and when it answers again, or a dropped WebSocket opens again, the client fetches the island and the map, because events are not kept for a client that was away.
- Every request looks up the session and the user. A disabled user or a reset password takes effect on the next request.
- Routes under `/api/admin` require the admin role.
- **Bootstrap:** if `users` is empty at startup, the server creates an admin from `NEOWAR_ADMIN_USERNAME` and `NEOWAR_ADMIN_PASSWORD` with `must_change_password` set. While that flag is set, the only calls allowed are password change and logout.
- Accounts created by an admin, and passwords reset by an admin, also get `must_change_password`, so the admin never knows a password that stays in use.
- Login attempts are rate-limited per username and per address.
- **The guest sandbox** is the whole API a second time under `/sandbox`, on a state of its own: the same tables in the schema `sandbox`, reached through a pool whose search path names only that schema, with its own push hub and loops. It shares the clock and the live config with the real world and nothing else. Its accounts are made by the server only: guests (`guest_…`, a session of `sandbox.guest_minutes`, removed with everything they own once it has ended) and computer players (`npc_…`, no session). Neither has a password that can match, and the sandbox has no admin. A token of one world is unknown in the other. One address starts one guest game a minute, and `sandbox.max_guests` play at once.
- Clients keep the token in memory only, with one exception: in a browser, with "Stay signed in" ticked, the game keeps the username and the token in the browser's local storage and asks the server at the next visit whether the session stands (ADR-034). The password is never stored. Without the tick, reloading the page means signing in again.

## 8. Configuration

- `GameConfig::default()` in the shared crate is the baseline. On first start the server stores it as version 1.
- The server holds the live config in memory behind `Arc<RwLock<…>>` (or `ArcSwap`), loaded at startup.
- `PUT /api/admin/config` validates the new config (`validate()` checks references between tech nodes and buildings, positive costs, monotonic tables), inserts a new row, swaps the in-memory value, and sends `ConfigChanged` to all sockets.
- Rollback is saving an old version's content as a new version.
- Running timers hold absolute end times, so a config change never rewrites the past.

## 9. World and fog

- The map is sparse: only cells with objects have rows. Sea is implied.
- `GET /api/world/view` computes the caller's visible area — a disc around their island, with the radius from their Communication Center level, plus small discs around their own marches — and returns only objects and marches inside it.
- Fog is enforced on the server. The client draws fog over everything it was not given.
- A march's position is not stored. The client interpolates it from the endpoints and timestamps; the server does the same to decide whether a march is inside someone's visible area.
- Only the owner is sent a march's endpoints. Anyone else who can see it is sent the point where it is now, because either end may lie in their fog (ADR-021).
- A march order on a target outside the caller's visible area is refused exactly like one on an empty cell.
- Push events go only to connected players for whom the object or march is visible.

## 10. Game client structure

- **Bevy states:** `Login` → `Island` ⇄ `World`, with overlay screens (tech tree, reports, hero list) drawn in egui.
- **Network:** `neowar-net` calls run off the main thread and deliver results through channels into Bevy events. No system blocks on the network.
- **Resources:** `PlayerState`, `GameConfig`, `WorldView`, `ServerTimeOffset`. Rendering systems rebuild sprites from these when they change.
- **Isometric projection:** grid `(x, y)` ↔ screen via the standard 2:1 diamond transform. Picking inverts the transform on the cursor position; it never tests sprite bounds. Draw order is by `x + y`.
- **Art:** three sheets, `assets/atlas-0.png` to `-2.png`, drawn by `scripts/draw-art.py` (Python with Pillow and numpy) and built into the program, so neither a build nor a player needs anything else. They have the same pictures in the same places and differ in what moves: showing one after the other turns the rotors and waves the flags (ADR-060). `art.rs` lists the pictures in the sheets' order: six or seven looks for each branch, one for each building kind, and what stands on the world map. A unit has a front and a back; mirrored, they make the four directions it can face. A sheet stays under 2048 pixels each way, the most every browser can show. The exact level is a number on a plate, always above every picture. A tint shows a state: wounded, away, in training, under a shield. The land is one mesh, so no gaps show between its tiles (ADR-059). The windows use a fourth sheet, `assets/icons.png`, from the same script: units, buildings, camps and islands, each trimmed and scaled to 64 pixels, as the large ones would be rough at the size of text.

## 11. Testing

| Layer | What | How |
|---|---|---|
| Rules | Merge, costs, timers, level caps, loot, combat | Unit tests in `neowar-shared`. Property tests for invariants: a merge conserves total unit value; combat with the same seed gives the same report; no command leaves resources negative. |
| Config | Default config is valid; invalid configs are rejected | Unit tests on `validate()`. |
| Server | Auth, commands, admin, marches, raids, fog | Integration tests against a real PostgreSQL, with the test clock. Each test gets a fresh database. |
| End to end | A whole progression | A headless **bot** built on `neowar-net`: log in, merge, fight, build, march. Used in tests and for balance simulation. |
| Client | Projection and picking math | Unit tests. Screens are checked by hand. |

Continuous integration runs `cargo fmt --check`, `cargo clippy -- -D warnings` and `cargo test` for the workspace.

## 12. Deployment

- The server is a single binary configured by environment variables: database URL, listen address, bootstrap admin credentials, the folder of the browser build (`NEOWAR_WEB_DIR`, default `web`), and where the reverse proxy in front of it connects from, if there is one (`NEOWAR_TRUSTED_PROXY`, an address or a network; only from there is `X-Forwarded-For` believed, for the login limit). On a development machine they are read from `infra/.env`.
- `scripts/build-web.ps1` builds the browser client into `web/pkg` (it needs the `wasm32-unknown-unknown` target and `wasm-bindgen-cli`). It uses the size-focused `web-release` profile and writes a gzip copy of the game file, which the server sends to browsers that accept gzip (about 10 MB instead of 52 MB). Running `wasm-opt` on the output would shrink it further; that is left for M8.
- Migrations run at startup.
- `infra/docker-compose.yml` is the production stack, in the layout of the owner's other self-hosted projects: `nw-server` (the image `git.zacx.net/owner/nw-server`, built from the root `Dockerfile` with the browser client inside), `nw-postgres` and, under the `backup` profile, `nw-backup`. The server joins the shared edge network `docker_app_net`, where the reverse proxy reaches it by name and ends TLS; PostgreSQL is only on the stack's own `nw_data` network. No port is published on the host.
- On Forgejo a push to `main` that passes the gate builds and pushes the image and restarts `nw-server` pinned to that commit. PostgreSQL is never recreated by a deploy. Told to stop, the server takes no new requests, answers those it has, and ends.
- The desktop client is released apart from the server. A tag `v<version>` matching the workspace version starts `release.yml` on each forge, which runs `scripts/package-release.ps1` and publishes `neowar-client-windows-x64.exe` and `SHA256SUMS.txt` as a release of that forge's repository. The build has that repository's address baked in (`NEOWAR_RELEASE_REPO`) and the public server as its sign-in default (`NEOWAR_DEFAULT_SERVER`). At start, and from its Settings window, the client asks that forge for the latest release; on the player's click it downloads the game, compares its SHA-256 with the published one, renames itself aside, puts the new file in its place and starts it (`crates/neowar-client/src/update.rs`, ADR-042).
- Logging uses `tracing`, with a request id per HTTP call and a march id per march-loop step. Each HTTP call gives one line with its method, path, status and milliseconds (the health check only at debug level), and each resolved march step gives one; whatever else is logged while handling either carries the same id. A query string, a header or a body is never logged.
- Backups are PostgreSQL dumps; the whole game state is in the one database. `nw-backup` writes one each day at 02:00 UTC into the `nw_backups` volume and keeps seven days. `infra/scripts/restore.sh`, run by hand in the same container with the server stopped, restores one into an empty database, or over the present one when told to `replace` it, and refuses a dump without the last line `pg_dump` writes. A backup that fails deletes no older one. A server test backs a game up, restores it into a clean server and plays on.

## 13. Decisions deferred

| Topic | When to revisit |
|---|---|
| State deltas instead of full state | If responses become slow or large. |
| Binary protocol | If JSON size or parsing shows up in profiles. |
| More than one server process | If one process cannot hold the player count. The march loop already uses `SKIP LOCKED`, so it is safe to run twice. |
| Optimistic client updates | If command latency makes merging feel slow. |
